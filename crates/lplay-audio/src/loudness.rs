use anyhow::{Context, Result};
use std::fs::File;
use std::path::Path;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

/// Sound Check target level matching LocalPlayer (`-15.0 dBFS` gated RMS, gate `-50 dBFS`).
pub const TARGET_DBFS: f64 = -15.0;
const GATE_THRESHOLD_LINEAR: f64 = 0.003_162_277_66; // -50 dBFS
const CHUNK_FRAMES: usize = 65_536;

#[derive(Debug, Clone, Copy)]
pub struct LoudnessResult {
    pub loudness_db: f64,
    pub peak_linear: f64,
}

/// Analyze gated RMS loudness & peak of a local audio file using Symphonia.
pub fn analyze_file(path: &Path) -> Result<LoudnessResult> {
    let file = File::open(path).context("open audio file for loudness")?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .context("probe audio for loudness")?;
    let mut format = probed.format;
    let track = format
        .default_track()
        .context("no audio track found")?
        .clone();
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .context("create decoder for loudness")?;

    let mut active_energy_sum = 0.0f64;
    let mut active_chunks = 0u64;
    let mut all_energy_sum = 0.0f64;
    let mut all_chunks = 0u64;
    let mut peak = 0.0001f64;
    let mut chunk_sq = 0.0f64;
    let mut chunk_n = 0usize;

    let mut sample_buf: Option<SampleBuffer<f32>> = None;

    while let Ok(packet) = format.next_packet() {
        if packet.track_id() != track.id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(_) => continue,
        };
        let spec = *decoded.spec();
        let buf = sample_buf.get_or_insert_with(|| {
            SampleBuffer::<f32>::new(decoded.capacity() as u64, spec)
        });
        if buf.capacity() < decoded.capacity() {
            *buf = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
        }
        buf.copy_interleaved_ref(decoded);
        for &s in buf.samples() {
            let v = s as f64;
            let a = v.abs();
            if a > peak {
                peak = a;
            }
            chunk_sq += v * v;
            chunk_n += 1;
            if chunk_n >= CHUNK_FRAMES {
                let rms = (chunk_sq / chunk_n as f64).sqrt();
                all_energy_sum += rms * rms;
                all_chunks += 1;
                if rms >= GATE_THRESHOLD_LINEAR {
                    active_energy_sum += rms * rms;
                    active_chunks += 1;
                }
                chunk_sq = 0.0;
                chunk_n = 0;
            }
        }
    }

    if chunk_n > 0 {
        let rms = (chunk_sq / chunk_n as f64).sqrt();
        all_energy_sum += rms * rms;
        all_chunks += 1;
        if rms >= GATE_THRESHOLD_LINEAR {
            active_energy_sum += rms * rms;
            active_chunks += 1;
        }
    }

    let final_rms = if active_chunks > 0 {
        (active_energy_sum / active_chunks as f64).sqrt()
    } else if all_chunks > 0 {
        (all_energy_sum / all_chunks as f64).sqrt()
    } else {
        0.1778 // fallback ~ -15 dBFS
    };

    let loudness_db = 20.0 * final_rms.max(1e-6).log10();
    Ok(LoudnessResult {
        loudness_db,
        peak_linear: peak.clamp(0.0001, 1.5),
    })
}

/// Computes Sound Check gain in dB matching LocalPlayer's `normalizationGain`.
pub fn normalization_gain_db(
    loudness_db: Option<f64>,
    peak_linear: Option<f64>,
    is_stream: bool,
    enabled: bool,
) -> f32 {
    if !enabled {
        return 0.0;
    }
    if let Some(ldb) = loudness_db {
        let raw_db = (TARGET_DBFS - ldb).clamp(-12.0, 9.0);
        let desired_lin = 10.0f64.powf(raw_db / 20.0);
        let peak = peak_linear.unwrap_or(0.95).max(0.001);
        let max_safe = 0.98 / peak;
        let safe_lin = desired_lin.min(max_safe).clamp(0.05, 2.5);
        (20.0 * safe_lin.log10()) as f32
    } else if is_stream {
        -3.1
    } else {
        0.0
    }
}
