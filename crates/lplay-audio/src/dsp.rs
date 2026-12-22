use lplay_core::{EqualizerConfig, EQ_FREQUENCIES_HZ};
use std::f32::consts::PI;

/// RBJ Audio EQ Cookbook peaking biquad filter (stereo).
#[derive(Debug, Clone, Copy)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    x1: [f32; 2],
    x2: [f32; 2],
    y1: [f32; 2],
    y2: [f32; 2],
}

impl Biquad {
    fn identity() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            x1: [0.0; 2],
            x2: [0.0; 2],
            y1: [0.0; 2],
            y2: [0.0; 2],
        }
    }

    fn set_peaking(&mut self, sample_rate: f32, freq_hz: f32, q: f32, gain_db: f32) {
        if gain_db.abs() < 0.05 || freq_hz >= sample_rate * 0.48 {
            self.b0 = 1.0;
            self.b1 = 0.0;
            self.b2 = 0.0;
            self.a1 = 0.0;
            self.a2 = 0.0;
            return;
        }
        let a = 10.0f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * freq_hz / sample_rate.max(8000.0);
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q.max(0.1));

        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w0;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha / a;

        self.b0 = b0 / a0;
        self.b1 = b1 / a0;
        self.b2 = b2 / a0;
        self.a1 = a1 / a0;
        self.a2 = a2 / a0;
    }

    #[inline]
    fn process(&mut self, ch: usize, x: f32) -> f32 {
        let y = self.b0 * x + self.b1 * self.x1[ch] + self.b2 * self.x2[ch]
            - self.a1 * self.y1[ch]
            - self.a2 * self.y2[ch];
        self.x2[ch] = self.x1[ch];
        self.x1[ch] = x;
        self.y2[ch] = self.y1[ch];
        self.y1[ch] = y;
        y
    }

    fn reset(&mut self) {
        self.x1 = [0.0; 2];
        self.x2 = [0.0; 2];
        self.y1 = [0.0; 2];
        self.y2 = [0.0; 2];
    }
}

/// Lightweight Schroeder/Freeverb-inspired stereo hall reverb tuned for `largeHall2` feel.
struct StereoReverb {
    comb_bufs: Vec<Vec<f32>>,
    comb_idx: Vec<usize>,
    comb_lp: Vec<f32>,
    ap_bufs: Vec<Vec<f32>>,
    ap_idx: Vec<usize>,
    sample_rate: f32,
}

impl StereoReverb {
    fn new(sample_rate: f32) -> Self {
        let scale = (sample_rate / 44_100.0).max(0.5);
        // 4 stereo pairs (8 comb filters)
        let comb_lens = [1557, 1617, 1491, 1422, 1580, 1640, 1514, 1445];
        let ap_lens = [556, 441, 579, 464];
        Self {
            comb_bufs: comb_lens
                .iter()
                .map(|&l| vec![0.0; ((l as f32 * scale) as usize).max(16)])
                .collect(),
            comb_idx: vec![0; comb_lens.len()],
            comb_lp: vec![0.0; comb_lens.len()],
            ap_bufs: ap_lens
                .iter()
                .map(|&l| vec![0.0; ((l as f32 * scale) as usize).max(16)])
                .collect(),
            ap_idx: vec![0; ap_lens.len()],
            sample_rate,
        }
    }

    fn reset(&mut self) {
        for b in &mut self.comb_bufs {
            b.fill(0.0);
        }
        for b in &mut self.ap_bufs {
            b.fill(0.0);
        }
        self.comb_lp.fill(0.0);
        self.comb_idx.fill(0);
        self.ap_idx.fill(0);
    }

    #[inline]
    fn process_stereo(&mut self, l: f32, r: f32, wet_pct: f32) -> (f32, f32) {
        if wet_pct <= 0.5 {
            return (l, r);
        }
        let wet = (wet_pct / 100.0).clamp(0.0, 0.6);
        let dry = 1.0 - wet * 0.45;
        let inp = (l + r) * 0.015;
        let feedback = 0.84;
        let damp = 0.25;

        let mut out_l = 0.0f32;
        let mut out_r = 0.0f32;
        for i in 0..4 {
            // Left comb
            let idx = self.comb_idx[i];
            let y = self.comb_bufs[i][idx];
            self.comb_lp[i] = y * (1.0 - damp) + self.comb_lp[i] * damp;
            self.comb_bufs[i][idx] = inp + self.comb_lp[i] * feedback;
            self.comb_idx[i] = (idx + 1) % self.comb_bufs[i].len();
            out_l += y;

            // Right comb
            let ri = i + 4;
            let idx_r = self.comb_idx[ri];
            let yr = self.comb_bufs[ri][idx_r];
            self.comb_lp[ri] = yr * (1.0 - damp) + self.comb_lp[ri] * damp;
            self.comb_bufs[ri][idx_r] = inp + self.comb_lp[ri] * feedback;
            self.comb_idx[ri] = (idx_r + 1) % self.comb_bufs[ri].len();
            out_r += yr;
        }

        // Allpass diffusion
        for i in 0..2 {
            let idx = self.ap_idx[i];
            let buf_out = self.ap_bufs[i][idx];
            let tmp = out_l + buf_out * 0.5;
            self.ap_bufs[i][idx] = tmp;
            out_l = buf_out - out_l;
            self.ap_idx[i] = (idx + 1) % self.ap_bufs[i].len();

            let ri = i + 2;
            let idx_r = self.ap_idx[ri];
            let buf_out_r = self.ap_bufs[ri][idx_r];
            let tmp_r = out_r + buf_out_r * 0.5;
            self.ap_bufs[ri][idx_r] = tmp_r;
            out_r = buf_out_r - out_r;
            self.ap_idx[ri] = (idx_r + 1) % self.ap_bufs[ri].len();
        }

        (
            l * dry + out_l * wet * 3.0,
            r * dry + out_r * wet * 3.0,
        )
    }

    fn ensure_sample_rate(&mut self, sr: f32) {
        if (self.sample_rate - sr).abs() > 1.0 {
            *self = Self::new(sr);
        }
    }
}

/// Soft brickwall limiter: threshold -1.0 dB, attack 2 ms, release 50 ms.
struct BrickwallLimiter {
    gain: f32,
    threshold: f32,
    attack_coeff: f32,
    release_coeff: f32,
}

impl BrickwallLimiter {
    fn new(sample_rate: f32) -> Self {
        let sr = sample_rate.max(8000.0);
        Self {
            gain: 1.0,
            threshold: 10.0f32.powf(-1.0 / 20.0), // ~0.891
            attack_coeff: (-1.0 / (0.002 * sr)).exp(),
            release_coeff: (-1.0 / (0.050 * sr)).exp(),
        }
    }

    #[inline]
    fn process_stereo(&mut self, l: f32, r: f32) -> (f32, f32) {
        let peak = l.abs().max(r.abs());
        let target = if peak > self.threshold {
            self.threshold / peak
        } else {
            1.0
        };
        let coeff = if target < self.gain {
            self.attack_coeff
        } else {
            self.release_coeff
        };
        self.gain = coeff * self.gain + (1.0 - coeff) * target;
        (
            (l * self.gain).clamp(-0.99, 0.99),
            (r * self.gain).clamp(-0.99, 0.99),
        )
    }
}

/// Complete real-time DSP chain mirroring LocalPlayer's `AudioEffectsEngine`.
/// Zero allocations inside `process_stereo`!
pub struct DspChain {
    bands: [Biquad; 8],
    reverb: StereoReverb,
    limiter: BrickwallLimiter,
    sample_rate: f32,
    global_gain_linear: f32,
    reverb_mix: f32,
    eq_active: bool,
}

impl DspChain {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            bands: [Biquad::identity(); 8],
            reverb: StereoReverb::new(sample_rate),
            limiter: BrickwallLimiter::new(sample_rate),
            sample_rate,
            global_gain_linear: 1.0,
            reverb_mix: 0.0,
            eq_active: false,
        }
    }

    pub fn update_config(&mut self, sample_rate: f32, cfg: &EqualizerConfig, global_gain_db: f32) {
        if (self.sample_rate - sample_rate).abs() > 1.0 {
            self.sample_rate = sample_rate;
            self.reverb.ensure_sample_rate(sample_rate);
            self.limiter = BrickwallLimiter::new(sample_rate);
        }
        // iOS uses bandwidth = 1.0 octave -> Q ≈ 1.414
        let q = 1.414f32;
        let mut any_eq = false;
        for i in 0..8 {
            let g = cfg.band_gains[i].clamp(-12.0, 12.0);
            if g.abs() > 0.05 {
                any_eq = true;
            }
            self.bands[i].set_peaking(sample_rate, EQ_FREQUENCIES_HZ[i], q, g);
        }
        self.eq_active = any_eq;
        self.reverb_mix = cfg.reverb_mix.clamp(0.0, 60.0);
        let clamped_db = global_gain_db.clamp(-24.0, 12.0);
        self.global_gain_linear = 10.0f32.powf(clamped_db / 20.0);
    }

    pub fn reset(&mut self) {
        for b in &mut self.bands {
            b.reset();
        }
        self.reverb.reset();
        self.limiter.gain = 1.0;
    }

    #[inline]
    pub fn process_stereo(&mut self, mut l: f32, mut r: f32) -> (f32, f32) {
        if self.eq_active {
            for b in &mut self.bands {
                l = b.process(0, l);
                r = b.process(1, r);
            }
        }
        l *= self.global_gain_linear;
        r *= self.global_gain_linear;
        if self.reverb_mix > 0.5 {
            let (rl, rr) = self.reverb.process_stereo(l, r, self.reverb_mix);
            l = rl;
            r = rr;
        }
        self.limiter.process_stereo(l, r)
    }
}
