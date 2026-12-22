use crate::beat_store::AudioBeatStore;
use crate::dsp::DspChain;
use anyhow::{Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};
use lplay_core::EqualizerConfig;
use parking_lot::Mutex;
use ringbuf::traits::{Consumer, Observer, Producer, Split};
use ringbuf::HeapRb;
use std::fs::File;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::formats::{FormatOptions, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;

const RING_CAPACITY_SAMPLES: usize = 48_000 * 2 * 3; // ~3s stereo buffer

#[derive(Debug, Clone)]
pub enum PlayerEvent {
    TrackEnded { generation: u64 },
    Error { generation: u64, message: String },
    Loaded { generation: u64, duration_sec: f64 },
}

enum DecodeCommand {
    Load {
        generation: u64,
        source: AudioSourceInput,
        start_sec: f64,
        auto_play: bool,
        crossfade_sec: f32,
    },
    Seek {
        position_sec: f64,
    },
    Stop,
    Shutdown,
}

#[derive(Debug, Clone)]
pub enum AudioSourceInput {
    LocalFile(PathBuf),
    /// Progressive stream already written or proxied to a local seekable file by stream loader.
    StreamFile { path: PathBuf, total_duration_hint: f64 },
}

pub struct SharedAudioState {
    pub is_playing: AtomicBool,
    pub position_ms: AtomicU64,
    pub duration_ms: AtomicU64,
    pub volume_bits: AtomicU32,
    pub eq_config: Mutex<EqualizerConfig>,
    pub global_gain_db_bits: AtomicU32,
    pub generation: AtomicU64,
    pub output_latency_bits: AtomicU32,
    pub device_name: Mutex<String>,
    pub crossfade_progress_bits: AtomicU32,
}

impl Default for SharedAudioState {
    fn default() -> Self {
        Self {
            is_playing: AtomicBool::new(false),
            position_ms: AtomicU64::new(0),
            duration_ms: AtomicU64::new(0),
            volume_bits: AtomicU32::new(0.85f32.to_bits()),
            eq_config: Mutex::new(EqualizerConfig::default()),
            global_gain_db_bits: AtomicU32::new(0.0f32.to_bits()),
            generation: AtomicU64::new(0),
            output_latency_bits: AtomicU32::new(0.045f32.to_bits()),
            device_name: Mutex::new("По умолчанию".to_string()),
            crossfade_progress_bits: AtomicU32::new(1.0f32.to_bits()),
        }
    }
}

pub struct AudioEngine {
    cmd_tx: Sender<DecodeCommand>,
    event_rx: Mutex<Receiver<PlayerEvent>>,
    pub state: Arc<SharedAudioState>,
    pub beat_store: AudioBeatStore,
    _stream: Option<Stream>,
    pub output_sample_rate: u32,
}

impl AudioEngine {
    pub fn new(initial_eq: EqualizerConfig) -> Result<Self> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .context("Аудиоустройство вывода не найдено")?;
        let device_name = device.name().unwrap_or_else(|_| "По умолчанию".to_string());
        let supported = device
            .default_output_config()
            .context("Не удалось получить конфигурацию аудиовыхода")?;
        let sample_rate = supported.sample_rate().0;
        let channels = supported.channels() as usize;

        let state = Arc::new(SharedAudioState::default());
        *state.eq_config.lock() = initial_eq.clone();
        *state.device_name.lock() = device_name;

        let (beat_store, mut beat_analyzer) = AudioBeatStore::new();
        beat_analyzer.set_sample_rate(sample_rate as f32);

        let rb = HeapRb::<f32>::new(RING_CAPACITY_SAMPLES);
        let (mut prod, mut cons) = rb.split();

        let (cmd_tx, cmd_rx) = mpsc::channel::<DecodeCommand>();
        let (event_tx, event_rx) = mpsc::channel::<PlayerEvent>();

        // Fade-in / crossfade control
        let fade_gain = Arc::new(AtomicU32::new(0.0f32.to_bits()));
        let mut dsp = DspChain::new(sample_rate as f32);
        dsp.update_config(sample_rate as f32, &initial_eq, 0.0);

        let state_cb = state.clone();
        let fade_cb = fade_gain.clone();
        let sr_f = sample_rate as f32;
        let mut last_eq = initial_eq.clone();
        let mut last_gain_db = 0.0f32;
        let mut current_fade = 0.0f32;
        let mut sample_counter: u64 = 0;

        let stream_config: StreamConfig = supported.clone().into();
        let build_err_cb = |err| tracing::warn!("cpal stream error: {err}");

        let stream = match supported.sample_format() {
            SampleFormat::F32 => device.build_output_stream(
                &stream_config,
                move |data: &mut [f32], info: &cpal::OutputCallbackInfo| {
                    let _ = info;
                    let playing = state_cb.is_playing.load(Ordering::Relaxed);
                    let target_fade = if playing { 1.0f32 } else { 0.0f32 };
                    let vol = f32::from_bits(state_cb.volume_bits.load(Ordering::Relaxed)).clamp(0.0, 1.0);
                    let gain_db = f32::from_bits(state_cb.global_gain_db_bits.load(Ordering::Relaxed));
                    let eq_dirty = if let Some(g) = state_cb.eq_config.try_lock() {
                        if *g != last_eq {
                            last_eq = g.clone();
                            true
                        } else {
                            false
                        }
                    } else {
                        false
                    };
                    if eq_dirty || (gain_db - last_gain_db).abs() > 0.05 {
                        last_gain_db = gain_db;
                        dsp.update_config(sr_f, &last_eq, gain_db);
                    }

                    // 0.25s play/pause smooth fade step
                    let fade_step = 1.0 / (0.25 * sr_f).max(1.0);
                    let mut played_frames = 0u64;
                    let out_ch = channels.max(1);

                    for frame in data.chunks_mut(out_ch) {
                        if current_fade < target_fade {
                            current_fade = (current_fade + fade_step).min(target_fade);
                        } else if current_fade > target_fade {
                            current_fade = (current_fade - fade_step).max(target_fade);
                        }

                        let (mut l, mut r) = if current_fade > 0.0005 && cons.occupied_len() >= 2 {
                            let sl = cons.try_pop().unwrap_or(0.0);
                            let sr_s = cons.try_pop().unwrap_or(sl);
                            played_frames += 1;
                            (sl, sr_s)
                        } else {
                            (0.0, 0.0)
                        };

                        if current_fade > 0.0005 {
                            beat_analyzer.push_mono((l + r) * 0.5);
                            let (dl, dr) = dsp.process_stereo(l, r);
                            l = dl * current_fade * vol;
                            r = dr * current_fade * vol;
                        }

                        if out_ch == 1 {
                            frame[0] = (l + r) * 0.5;
                        } else {
                            frame[0] = l;
                            frame[1] = r;
                            for extra in frame.iter_mut().skip(2) {
                                *extra = (l + r) * 0.5;
                            }
                        }
                    }

                    fade_cb.store(current_fade.to_bits(), Ordering::Relaxed);
                    sample_counter += played_frames;
                    if played_frames > 0 && sample_counter > (sr_f as u64 / 20) {
                        let delta_ms = (sample_counter as f64 / sr_f as f64 * 1000.0) as u64;
                        state_cb.position_ms.fetch_add(delta_ms, Ordering::Relaxed);
                        sample_counter = 0;
                    }
                    let buf_latency = (cons.occupied_len() as f32 / 2.0) / sr_f;
                    state_cb
                        .output_latency_bits
                        .store((buf_latency + 0.025).clamp(0.01, 0.35).to_bits(), Ordering::Relaxed);
                },
                build_err_cb,
                None,
            )?,
            _ => {
                // Fallback I16 output devices
                let sr_f = sample_rate as f32;
                let state_cb2 = state.clone();
                let mut dsp2 = DspChain::new(sr_f);
                dsp2.update_config(sr_f, &initial_eq, 0.0);
                let mut last_eq2 = initial_eq.clone();
                let mut last_gain2 = 0.0f32;
                let mut cur_fade2 = 0.0f32;
                device.build_output_stream(
                    &stream_config,
                    move |data: &mut [i16], _info: &cpal::OutputCallbackInfo| {
                        let playing = state_cb2.is_playing.load(Ordering::Relaxed);
                        let target = if playing { 1.0f32 } else { 0.0f32 };
                        let vol = f32::from_bits(state_cb2.volume_bits.load(Ordering::Relaxed)).clamp(0.0, 1.0);
                        let gain_db = f32::from_bits(state_cb2.global_gain_db_bits.load(Ordering::Relaxed));
                        if let Some(g) = state_cb2.eq_config.try_lock() {
                            if *g != last_eq2 || (gain_db - last_gain2).abs() > 0.05 {
                                last_eq2 = g.clone();
                                last_gain2 = gain_db;
                                dsp2.update_config(sr_f, &last_eq2, gain_db);
                            }
                        }
                        let step = 1.0 / (0.25 * sr_f).max(1.0);
                        let out_ch = channels.max(1);
                        let mut played_frames = 0u64;
                        for frame in data.chunks_mut(out_ch) {
                            cur_fade2 = if cur_fade2 < target {
                                (cur_fade2 + step).min(target)
                            } else {
                                (cur_fade2 - step).max(target)
                            };
                            let (l, r) = if cur_fade2 > 0.0005 && cons.occupied_len() >= 2 {
                                let sl = cons.try_pop().unwrap_or(0.0);
                                let sr_s = cons.try_pop().unwrap_or(sl);
                                played_frames += 1;
                                beat_analyzer.push_mono((sl + sr_s) * 0.5);
                                let (dl, dr) = dsp2.process_stereo(sl, sr_s);
                                (dl * cur_fade2 * vol, dr * cur_fade2 * vol)
                            } else {
                                (0.0, 0.0)
                            };
                            let li = (l.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
                            let ri = (r.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
                            if out_ch == 1 {
                                frame[0] = ((li as i32 + ri as i32) / 2) as i16;
                            } else {
                                frame[0] = li;
                                frame[1] = ri;
                            }
                        }
                        if played_frames > 0 {
                            let delta_ms = (played_frames as f64 / sr_f as f64 * 1000.0) as u64;
                            state_cb2.position_ms.fetch_add(delta_ms, Ordering::Relaxed);
                        }
                    },
                    build_err_cb,
                    None,
                )?
            }
        };

        stream.play()?;

        // Spawn decoder thread (never blocks UI or audio callback)
        let state_dec = state.clone();
        std::thread::Builder::new()
            .name("lplay-decoder".into())
            .spawn(move || {
                run_decoder_loop(cmd_rx, event_tx, state_dec, &mut prod, sample_rate);
            })?;

        Ok(Self {
            cmd_tx,
            event_rx: Mutex::new(event_rx),
            state,
            beat_store,
            _stream: Some(stream),
            output_sample_rate: sample_rate,
        })
    }

    pub fn load_file(&self, path: PathBuf, start_sec: f64, auto_play: bool, crossfade_sec: f32) -> u64 {
        let gen = self.state.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = self.cmd_tx.send(DecodeCommand::Load {
            generation: gen,
            source: AudioSourceInput::LocalFile(path),
            start_sec,
            auto_play,
            crossfade_sec,
        });
        gen
    }

    pub fn play(&self) {
        self.state.is_playing.store(true, Ordering::Relaxed);
    }

    pub fn pause(&self) {
        self.state.is_playing.store(false, Ordering::Relaxed);
    }

    pub fn toggle_play_pause(&self) -> bool {
        let prev = self.state.is_playing.load(Ordering::Relaxed);
        let next = !prev;
        self.state.is_playing.store(next, Ordering::Relaxed);
        next
    }

    pub fn seek(&self, position_sec: f64) {
        self.state
            .position_ms
            .store((position_sec.max(0.0) * 1000.0) as u64, Ordering::Relaxed);
        let _ = self.cmd_tx.send(DecodeCommand::Seek { position_sec });
    }

    pub fn stop(&self) {
        self.state.is_playing.store(false, Ordering::Relaxed);
        let _ = self.cmd_tx.send(DecodeCommand::Stop);
    }

    pub fn set_volume(&self, vol: f32) {
        self.state
            .volume_bits
            .store(vol.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    pub fn get_volume(&self) -> f32 {
        f32::from_bits(self.state.volume_bits.load(Ordering::Relaxed))
    }

    pub fn set_eq(&self, cfg: EqualizerConfig) {
        let mut c = cfg;
        c.clamp();
        *self.state.eq_config.lock() = c;
    }

    pub fn set_sound_check_gain_db(&self, gain_db: f32) {
        self.state
            .global_gain_db_bits
            .store(gain_db.clamp(-24.0, 12.0).to_bits(), Ordering::Relaxed);
    }

    pub fn is_playing(&self) -> bool {
        self.state.is_playing.load(Ordering::Relaxed)
    }

    pub fn position_sec(&self) -> f64 {
        self.state.position_ms.load(Ordering::Relaxed) as f64 / 1000.0
    }

    pub fn duration_sec(&self) -> f64 {
        self.state.duration_ms.load(Ordering::Relaxed) as f64 / 1000.0
    }

    pub fn output_latency_sec(&self) -> f32 {
        f32::from_bits(self.state.output_latency_bits.load(Ordering::Relaxed))
    }

    pub fn device_name(&self) -> String {
        self.state.device_name.lock().clone()
    }

    pub fn poll_events(&self) -> Vec<PlayerEvent> {
        let mut out = Vec::new();
        let rx = self.event_rx.lock();
        while let Ok(ev) = rx.try_recv() {
            out.push(ev);
        }
        out
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(DecodeCommand::Shutdown);
    }
}

struct ActiveDecoder {
    generation: u64,
    format: Box<dyn symphonia::core::formats::FormatReader>,
    decoder: Box<dyn symphonia::core::codecs::Decoder>,
    track_id: u32,
    src_sample_rate: f64,
    src_channels: usize,
    duration_sec: f64,
    pending_stereo: Vec<f32>,
    read_cursor: f64, // fractional frame index for linear resampling + rate/pitch
    ended_sent: bool,
}

fn open_decoder(
    source: &AudioSourceInput,
    generation: u64,
    start_sec: f64,
) -> Result<ActiveDecoder> {
    let (path, duration_hint) = match source {
        AudioSourceInput::LocalFile(p) => (p.clone(), 0.0),
        AudioSourceInput::StreamFile {
            path,
            total_duration_hint,
        } => (path.clone(), *total_duration_hint),
    };
    let file = File::open(&path).with_context(|| format!("Не удалось открыть {:?}", path))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .context("Не удалось определить формат аудио")?;
    let mut format = probed.format;
    let track = format
        .default_track()
        .context("Аудиодорожка не найдена")?
        .clone();
    let src_sample_rate = track.codec_params.sample_rate.unwrap_or(44_100) as f64;
    let src_channels = track
        .codec_params
        .channels
        .map(|c| c.count())
        .unwrap_or(2)
        .max(1);
    let duration_sec = track
        .codec_params
        .n_frames
        .map(|n| n as f64 / src_sample_rate)
        .unwrap_or(duration_hint);

    let decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .context("Не удалось создать аудиодекодер")?;

    if start_sec > 0.2 {
        let secs = start_sec as u64;
        let frac = start_sec - secs as f64;
        let _ = format.seek(
            SeekMode::Accurate,
            SeekTo::Time {
                time: Time::new(secs, frac),
                track_id: Some(track.id),
            },
        );
    }

    Ok(ActiveDecoder {
        generation,
        format,
        decoder,
        track_id: track.id,
        src_sample_rate,
        src_channels,
        duration_sec,
        pending_stereo: Vec::with_capacity(16_384),
        read_cursor: 0.0,
        ended_sent: false,
    })
}

fn run_decoder_loop(
    cmd_rx: Receiver<DecodeCommand>,
    event_tx: Sender<PlayerEvent>,
    state: Arc<SharedAudioState>,
    prod: &mut ringbuf::HeapProd<f32>,
    out_sample_rate: u32,
) {
    let mut active: Option<ActiveDecoder> = None;
    let mut sample_buf: Option<SampleBuffer<f32>> = None;
    let out_sr = out_sample_rate as f64;
    let mut fade_in_remaining = 0usize;
    let mut fade_in_total = 1usize;

    loop {
        // Handle all pending commands immediately
        loop {
            match cmd_rx.try_recv() {
                Ok(DecodeCommand::Load {
                    generation,
                    source,
                    start_sec,
                    auto_play,
                    crossfade_sec,
                }) => {
                    match open_decoder(&source, generation, start_sec) {
                        Ok(dec) => {
                            state
                                .duration_ms
                                .store((dec.duration_sec.max(0.0) * 1000.0) as u64, Ordering::Relaxed);
                            state
                                .position_ms
                                .store((start_sec.max(0.0) * 1000.0) as u64, Ordering::Relaxed);
                            let _ = event_tx.send(PlayerEvent::Loaded {
                                generation,
                                duration_sec: dec.duration_sec,
                            });
                            if crossfade_sec > 0.2 {
                                fade_in_total = (crossfade_sec.min(10.0) * out_sr as f32) as usize;
                                fade_in_remaining = fade_in_total;
                            } else {
                                fade_in_remaining = 0;
                            }
                            active = Some(dec);
                            state.is_playing.store(auto_play, Ordering::Relaxed);
                        }
                        Err(err) => {
                            let _ = event_tx.send(PlayerEvent::Error {
                                generation,
                                message: err.to_string(),
                            });
                            active = None;
                        }
                    }
                }
                Ok(DecodeCommand::Seek { position_sec }) => {
                    if let Some(dec) = active.as_mut() {
                        let clamped = position_sec.clamp(0.0, dec.duration_sec.max(0.0));
                        let secs = clamped as u64;
                        let frac = clamped - secs as f64;
                        let _ = dec.format.seek(
                            SeekMode::Accurate,
                            SeekTo::Time {
                                time: Time::new(secs, frac),
                                track_id: Some(dec.track_id),
                            },
                        );
                        dec.decoder.reset();
                        dec.pending_stereo.clear();
                        dec.read_cursor = 0.0;
                        dec.ended_sent = false;
                        state
                            .position_ms
                            .store((clamped * 1000.0) as u64, Ordering::Relaxed);
                    }
                }
                Ok(DecodeCommand::Stop) => {
                    active = None;
                    state.is_playing.store(false, Ordering::Relaxed);
                }
                Ok(DecodeCommand::Shutdown) => return,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => return,
            }
        }

        let Some(dec) = active.as_mut() else {
            std::thread::sleep(Duration::from_millis(12));
            continue;
        };

        // Keep ring buffer comfortably filled
        if prod.vacant_len() < 4096 {
            std::thread::sleep(Duration::from_millis(6));
            continue;
        }

        // Read rate & pitch multiplier for unified Slowed+Reverb / Nightcore playback!
        let (speed_rate, pitch_cents) = {
            let eq = state.eq_config.lock();
            (eq.speed_rate.clamp(0.60, 1.50) as f64, eq.pitch_cents.clamp(-600.0, 600.0) as f64)
        };
        let pitch_ratio = 2.0f64.powf(pitch_cents / 1200.0);
        // Combined step ratio in source frames per output frame
        let step = (dec.src_sample_rate / out_sr) * speed_rate * (pitch_ratio.powf(0.35));

        // Decode more packets if pending buffer is low
        while dec.pending_stereo.len() < 16_384 && !dec.ended_sent {
            match dec.format.next_packet() {
                Ok(packet) => {
                    if packet.track_id() != dec.track_id {
                        continue;
                    }
                    let decoded = match dec.decoder.decode(&packet) {
                        Ok(d) => d,
                        Err(symphonia::core::errors::Error::DecodeError(_)) => continue,
                        Err(_) => {
                            dec.ended_sent = true;
                            break;
                        }
                    };
                    let spec = *decoded.spec();
                    let buf = sample_buf.get_or_insert_with(|| {
                        SampleBuffer::<f32>::new(decoded.capacity() as u64, spec)
                    });
                    if buf.capacity() < decoded.capacity() {
                        *buf = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
                    }
                    buf.copy_interleaved_ref(decoded);
                    let samples = buf.samples();
                    let ch = dec.src_channels;
                    for frame in samples.chunks(ch) {
                        let l = frame[0];
                        let r = if ch >= 2 { frame[1] } else { l };
                        dec.pending_stereo.push(l);
                        dec.pending_stereo.push(r);
                    }
                }
                Err(_) => {
                    dec.ended_sent = true;
                    break;
                }
            }
        }

        // Resample and push to ring buffer
        let total_src_frames = dec.pending_stereo.len() / 2;
        if total_src_frames >= 2 {
            let mut pushed = 0usize;
            while prod.vacant_len() >= 2 {
                let i0 = dec.read_cursor as usize;
                let i1 = i0 + 1;
                if i1 >= total_src_frames {
                    break;
                }
                let frac = (dec.read_cursor - i0 as f64) as f32;
                let l0 = dec.pending_stereo[i0 * 2];
                let r0 = dec.pending_stereo[i0 * 2 + 1];
                let l1 = dec.pending_stereo[i1 * 2];
                let r1 = dec.pending_stereo[i1 * 2 + 1];
                let mut l = l0 + (l1 - l0) * frac;
                let mut r = r0 + (r1 - r0) * frac;

                if fade_in_remaining > 0 && fade_in_total > 0 {
                    let t = 1.0 - (fade_in_remaining as f32 / fade_in_total as f32);
                    // Smoothstep curve matching LocalPlayer
                    let g = t * t * (3.0 - 2.0 * t);
                    l *= g;
                    r *= g;
                    fade_in_remaining -= 1;
                }

                let _ = prod.try_push(l);
                let _ = prod.try_push(r);
                dec.read_cursor += step;
                pushed += 1;
                if pushed >= 2048 {
                    break;
                }
            }

            let consumed = dec.read_cursor as usize;
            if consumed > 0 && consumed < total_src_frames {
                dec.pending_stereo.drain(0..consumed * 2);
                dec.read_cursor -= consumed as f64;
            } else if consumed >= total_src_frames {
                dec.pending_stereo.clear();
                dec.read_cursor = 0.0;
            }
        } else if dec.ended_sent {
            let _ = event_tx.send(PlayerEvent::TrackEnded {
                generation: dec.generation,
            });
            active = None;
            let _ = Instant::now();
        }
    }
}
