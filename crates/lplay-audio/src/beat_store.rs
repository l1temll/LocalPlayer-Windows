use parking_lot::Mutex;
use rustfft::{num_complex::Complex, Fft, FftPlanner};
use std::f32::consts::PI;
use std::sync::Arc;
use std::time::Instant;

pub const FFT_SIZE: usize = 1024;
pub const BAND_COUNT: usize = 32;
const HISTORY_CAPACITY: usize = 32;

#[derive(Debug, Clone)]
pub struct BeatFrame {
    pub timestamp: Instant,
    pub bands: [f32; BAND_COUNT],
    pub beat_punch: f32,
    pub bass_level: f32,
    pub has_signal: bool,
}

impl Default for BeatFrame {
    fn default() -> Self {
        Self {
            timestamp: Instant::now(),
            bands: [0.0; BAND_COUNT],
            beat_punch: 0.0,
            bass_level: 0.0,
            has_signal: false,
        }
    }
}

/// Real-time lock-free-friendly FFT beat analyzer mirroring `AudioTapProcessor` + `AudioBeatStore`.
/// Audio thread calls `push_samples` with `try_lock` so it NEVER blocks.
pub struct BeatAnalyzer {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    ring: [f32; FFT_SIZE],
    ring_pos: usize,
    samples_since_fft: usize,
    fft_buf: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    sample_rate: f32,
    sensitivity: f32,
    agc_peak_db: f32,
    bass_agc: f32,
    avg_bass: f32,
    display_punch: f32,
    display_bass: f32,
    history: Arc<Mutex<HistoryRing>>,
}

struct HistoryRing {
    frames: [BeatFrame; HISTORY_CAPACITY],
    write_idx: usize,
    last_sample_time: Option<Instant>,
    sensitivity: f32,
}

#[derive(Clone)]
pub struct AudioBeatStore {
    history: Arc<Mutex<HistoryRing>>,
}

impl AudioBeatStore {
    pub fn new() -> (Self, BeatAnalyzer) {
        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(FFT_SIZE);
        let scratch_len = fft.get_inplace_scratch_len();
        let window: Vec<f32> = (0..FFT_SIZE)
            .map(|i| 0.5 * (1.0 - (2.0 * PI * i as f32 / (FFT_SIZE - 1) as f32).cos()))
            .collect();
        let history = Arc::new(Mutex::new(HistoryRing {
            frames: std::array::from_fn(|_| BeatFrame::default()),
            write_idx: 0,
            last_sample_time: None,
            sensitivity: 1.15,
        }));
        let store = Self {
            history: history.clone(),
        };
        let analyzer = BeatAnalyzer {
            fft,
            window,
            ring: [0.0; FFT_SIZE],
            ring_pos: 0,
            samples_since_fft: 0,
            fft_buf: vec![Complex::new(0.0, 0.0); FFT_SIZE],
            scratch: vec![Complex::new(0.0, 0.0); scratch_len],
            sample_rate: 44_100.0,
            sensitivity: 1.15,
            agc_peak_db: -18.0,
            bass_agc: 0.08,
            avg_bass: 0.02,
            display_punch: 0.0,
            display_bass: 0.0,
            history,
        };
        (store, analyzer)
    }

    pub fn set_sensitivity(&self, s: f32) {
        self.history.lock().sensitivity = s.clamp(0.3, 2.5);
    }

    /// Fetch the latency-compensated beat frame matching `outputLatency` sync from iOS `AudioBeatStore`.
    pub fn snapshot(&self, output_latency_sec: f32) -> BeatFrame {
        let guard = self.history.lock();
        let now = Instant::now();
        let Some(last) = guard.last_sample_time else {
            return BeatFrame::default();
        };
        if now.duration_since(last).as_secs_f32() > 0.30 {
            return BeatFrame::default();
        }
        let target = now
            .checked_sub(std::time::Duration::from_secs_f32(
                output_latency_sec.clamp(0.0, 0.35),
            ))
            .unwrap_or(now);

        let mut best_idx = guard.write_idx.wrapping_sub(1) % HISTORY_CAPACITY;
        let mut best_diff = f32::MAX;
        for (i, f) in guard.frames.iter().enumerate() {
            if !f.has_signal {
                continue;
            }
            let diff = if target >= f.timestamp {
                target.duration_since(f.timestamp).as_secs_f32()
            } else {
                f.timestamp.duration_since(target).as_secs_f32()
            };
            if diff < best_diff {
                best_diff = diff;
                best_idx = i;
            }
        }
        guard.frames[best_idx].clone()
    }
}

impl BeatAnalyzer {
    pub fn set_sample_rate(&mut self, sr: f32) {
        self.sample_rate = sr.max(8000.0);
    }

    /// Called on audio thread — zero heap allocations, never blocks!
    pub fn push_mono(&mut self, sample: f32) {
        self.ring[self.ring_pos] = sample;
        self.ring_pos = (self.ring_pos + 1) % FFT_SIZE;
        self.samples_since_fft += 1;

        // Compute ~every 20 ms (~50 Hz)
        let hop = (self.sample_rate * 0.020) as usize;
        if self.samples_since_fft >= hop.max(256) {
            self.samples_since_fft = 0;
            self.compute_fft();
        }
    }

    fn compute_fft(&mut self) {
        for i in 0..FFT_SIZE {
            let idx = (self.ring_pos + i) % FFT_SIZE;
            self.fft_buf[i] = Complex::new(self.ring[idx] * self.window[i], 0.0);
        }
        self.fft
            .process_with_scratch(&mut self.fft_buf, &mut self.scratch);

        let half = FFT_SIZE / 2;
        let min_freq = 35.0f32;
        let max_freq = (14_000.0f32).min(self.sample_rate * 0.45);
        let log_ratio = (max_freq / min_freq).ln();
        let bin_hz = self.sample_rate / FFT_SIZE as f32;

        let mut frame_peak_db = -90.0f32;
        let mut raw_bands = [0.0f32; BAND_COUNT];
        let mut raw_db = [-90.0f32; BAND_COUNT];

        for b in 0..BAND_COUNT {
            let f0 = min_freq * (log_ratio * b as f32 / BAND_COUNT as f32).exp();
            let f1 = min_freq * (log_ratio * (b + 1) as f32 / BAND_COUNT as f32).exp();
            let bin0 = ((f0 / bin_hz) as usize).clamp(1, half - 1);
            let bin1 = ((f1 / bin_hz) as usize).clamp(bin0 + 1, half);
            let mut sum = 0.0f32;
            let mut peak = 0.0f32;
            let count = (bin1 - bin0) as f32;
            for k in bin0..bin1 {
                let mag = self.fft_buf[k].norm() / (FFT_SIZE as f32 * 0.25);
                let p = mag * mag;
                sum += p;
                if p > peak {
                    peak = p;
                }
            }
            let mean = sum / count.max(1.0);
            let blended = (0.65 * mean + 0.35 * peak).max(1e-10);
            raw_bands[b] = blended.sqrt();
            let db = 10.0 * blended.log10();
            raw_db[b] = db;
            if db > frame_peak_db {
                frame_peak_db = db;
            }
        }

        let sens = if let Some(g) = self.history.try_lock() {
            self.sensitivity = g.sensitivity;
            g.sensitivity
        } else {
            self.sensitivity
        };

        let mut bands = [0.0f32; BAND_COUNT];
        if frame_peak_db < -68.0 {
            self.display_punch *= 0.68;
            self.display_bass *= 0.72;
            self.avg_bass *= 0.90;
        } else {
            // AGC window (~2.5s)
            if frame_peak_db > self.agc_peak_db {
                self.agc_peak_db += 0.38 * (frame_peak_db - self.agc_peak_db);
            } else {
                self.agc_peak_db = (self.agc_peak_db - 0.08).max(-38.0);
            }
            let floor_db = (-68.0f32).max(self.agc_peak_db - 38.0);
            let range_db = (self.agc_peak_db - floor_db).max(12.0);
            for b in 0..BAND_COUNT {
                let norm = ((raw_db[b] - floor_db) / range_db).clamp(0.0, 1.0);
                bands[b] = (norm * (0.85 + 0.55 * sens)).tanh().clamp(0.0, 1.0);
            }

            // Kick / Sub-bass onset (bands 0..8, weighted 1.30 on 1..=5)
            let mut bass_sum = 0.0f32;
            let mut weight_sum = 0.0f32;
            for b in 0..8 {
                let w = if (1..=5).contains(&b) { 1.30 } else { 0.85 };
                bass_sum += raw_bands[b] * w;
                weight_sum += w;
            }
            let bass_energy = bass_sum / weight_sum;
            if bass_energy > self.bass_agc {
                self.bass_agc += 0.45 * (bass_energy - self.bass_agc);
            } else {
                self.bass_agc = (self.bass_agc * 0.990).max(0.008);
            }
            let norm_bass = (bass_energy / self.bass_agc).clamp(0.0, 1.8);
            self.avg_bass = self.avg_bass * 0.88 + norm_bass * 0.12;
            let ratio = norm_bass / self.avg_bass.max(0.05);
            let flux = (ratio - 1.12).max(0.0);
            let raw_punch = (flux * 2.15).min(2.4);
            let punch = (raw_punch * sens).tanh().clamp(0.0, 1.0);
            self.display_punch = if punch > self.display_punch {
                punch
            } else {
                self.display_punch * 0.76
            };
            self.display_bass = if norm_bass > self.display_bass {
                norm_bass.clamp(0.0, 1.0)
            } else {
                self.display_bass * 0.82
            };
        }

        if let Some(mut guard) = self.history.try_lock() {
            let idx = guard.write_idx;
            let now = Instant::now();
            guard.frames[idx] = BeatFrame {
                timestamp: now,
                bands,
                beat_punch: self.display_punch,
                bass_level: self.display_bass,
                has_signal: true,
            };
            guard.write_idx = (idx + 1) % HISTORY_CAPACITY;
            guard.last_sample_time = Some(now);
        }
    }
}
