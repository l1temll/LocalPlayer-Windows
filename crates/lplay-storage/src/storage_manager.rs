use anyhow::{Context, Result};
use directories::BaseDirs;
use lplay_core::{AudioQualitySettings, EqualizerConfig, PersistedQueueState, RemoteExtractorConfig, ThemeConfig};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct StorageManager {
    pub root_dir: PathBuf,
    pub music_dir: PathBuf,
    pub artwork_dir: PathBuf,
    pub temp_dir: PathBuf,
    pub db_path: PathBuf,
    pub queue_state_path: PathBuf,
    pub theme_path: PathBuf,
    pub eq_path: PathBuf,
    pub quality_path: PathBuf,
    pub extractor_config_path: PathBuf,
    pub app_settings_path: PathBuf,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub crossfade_enabled: bool,
    pub crossfade_seconds: f32,
    pub sound_check_enabled: bool,
    pub wifi_only_downloads: bool,
    pub max_concurrent_downloads: usize,
    pub auto_download_favorites: bool,
    pub online_discovery_enabled: bool,
    pub auto_offline_poor_network: bool,
    pub wave_more_discovery: bool,
    pub remote_config_url: String,
    pub recent_searches: Vec<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            crossfade_enabled: true,
            crossfade_seconds: 3.0,
            sound_check_enabled: true,
            wifi_only_downloads: false,
            max_concurrent_downloads: 3,
            auto_download_favorites: false,
            online_discovery_enabled: true,
            auto_offline_poor_network: true,
            wave_more_discovery: false,
            remote_config_url: String::new(),
            recent_searches: Vec::new(),
        }
    }
}

impl StorageManager {
    pub fn open_default() -> Result<Self> {
        let base = BaseDirs::new()
            .map(|d| d.data_local_dir().to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."));
        Self::open_at(base.join("lplay"))
    }

    pub fn open_at(root_dir: PathBuf) -> Result<Self> {
        let music_dir = root_dir.join("Music");
        let artwork_dir = root_dir.join("Artwork");
        let temp_dir = root_dir.join("Temp");
        fs::create_dir_all(&music_dir).context("create Music dir")?;
        fs::create_dir_all(&artwork_dir).context("create Artwork dir")?;
        fs::create_dir_all(&temp_dir).context("create Temp dir")?;

        Ok(Self {
            db_path: root_dir.join("library.sqlite"),
            queue_state_path: root_dir.join("queue_state.json"),
            theme_path: root_dir.join("theme_config.json"),
            eq_path: root_dir.join("equalizer_config.json"),
            quality_path: root_dir.join("audio_quality.json"),
            extractor_config_path: root_dir.join("extractor_config.json"),
            app_settings_path: root_dir.join("app_settings.json"),
            root_dir,
            music_dir,
            artwork_dir,
            temp_dir,
        })
    }

    pub fn audio_path(&self, relative: &str) -> PathBuf {
        self.music_dir.join(relative)
    }

    pub fn artwork_path(&self, relative: &str) -> PathBuf {
        self.artwork_dir.join(relative)
    }

    pub fn artwork_filename_for_track(track_id: &str) -> String {
        let mut hasher = Sha256::new();
        hasher.update(track_id.as_bytes());
        let digest = hasher.finalize();
        format!("{}.jpg", hex::encode(&digest[..16]))
    }

    pub fn artwork_filename_for_artist(artist_key: &str) -> String {
        let mut hasher = Sha256::new();
        hasher.update(artist_key.as_bytes());
        let digest = hasher.finalize();
        format!("artist_{}.jpg", hex::encode(&digest[..16]))
    }

    pub fn save_downsampled_jpeg(
        &self,
        bytes: &[u8],
        filename: &str,
        max_px: u32,
    ) -> Result<String> {
        let img = image::load_from_memory(bytes).context("decode artwork image")?;
        let resized = if img.width() > max_px || img.height() > max_px {
            img.resize(max_px, max_px, image::imageops::FilterType::Lanczos3)
        } else {
            img
        };
        let rgb = resized.to_rgb8();
        let target = self.artwork_dir.join(filename);
        let mut out = File::create(&target)?;
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 82);
        enc.encode_image(&rgb).context("encode jpeg artwork")?;
        Ok(filename.to_string())
    }

    pub fn sha256_file(path: &Path) -> Result<String> {
        let mut file = File::open(path)?;
        let mut hasher = Sha256::new();
        let mut buf = [0u8; 65_536];
        loop {
            let n = file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        Ok(hex::encode(hasher.finalize()))
    }

    /// Validates audio header bytes. Unlike iOS, Windows lplay allows WebM/Opus & Ogg/Opus too!
    pub fn validate_audio_header(path: &Path) -> Result<String> {
        let mut f = File::open(path)?;
        let mut head = [0u8; 64];
        let n = f.read(&mut head)?;
        if n < 12 {
            anyhow::bail!("Файл слишком короткий ({n} байт)");
        }
        let slice = &head[..n];
        let lower_prefix = String::from_utf8_lossy(&slice[..n.min(24)]).to_lowercase();
        let trimmed = lower_prefix.trim_start();
        if trimmed.starts_with("<!doctype")
            || trimmed.starts_with("<html")
            || trimmed.starts_with("<?xml")
            || trimmed.starts_with('{')
            || trimmed.starts_with('[')
        {
            anyhow::bail!("Получена веб-страница/JSON вместо аудиофайла");
        }
        if &slice[4..8] == b"ftyp" {
            return Ok("m4a".into());
        }
        if &slice[..3] == b"ID3" {
            return Ok("mp3".into());
        }
        if slice[0] == 0xFF && (slice[1] & 0xE0) == 0xE0 {
            return Ok("mp3".into());
        }
        if &slice[..4] == b"fLaC" {
            return Ok("flac".into());
        }
        if &slice[..4] == b"RIFF" && &slice[8..12] == b"WAVE" {
            return Ok("wav".into());
        }
        if &slice[..4] == b"OggS" {
            return Ok("ogg".into());
        }
        if slice[0..4] == [0x1A, 0x45, 0xDF, 0xA3] {
            return Ok("webm".into());
        }
        if &slice[..4] == b"FORM" {
            return Ok("aiff".into());
        }
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            let e = ext.to_lowercase();
            if matches!(
                e.as_str(),
                "m4a" | "mp3" | "mp4" | "aac" | "flac" | "wav" | "aiff" | "aif" | "ogg" | "opus" | "webm"
            ) {
                return Ok(e);
            }
        }
        anyhow::bail!("Неподдерживаемый формат аудиофайла")
    }

    pub fn dir_size(dir: &Path) -> u64 {
        let mut total = 0u64;
        if let Ok(entries) = fs::read_dir(dir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.is_file() {
                    total += e.metadata().map(|m| m.len()).unwrap_or(0);
                } else if p.is_dir() {
                    total += Self::dir_size(&p);
                }
            }
        }
        total
    }

    pub fn total_music_bytes(&self) -> u64 {
        Self::dir_size(&self.music_dir)
    }

    pub fn total_artwork_bytes(&self) -> u64 {
        Self::dir_size(&self.artwork_dir)
    }

    pub fn cleanup_temp(&self) {
        if let Ok(entries) = fs::read_dir(&self.temp_dir) {
            let cutoff = std::time::SystemTime::now()
                .checked_sub(std::time::Duration::from_secs(3600));
            for e in entries.flatten() {
                if let (Some(cut), Ok(meta)) = (cutoff, e.metadata()) {
                    if let Ok(modified) = meta.modified() {
                        if modified < cut {
                            let _ = fs::remove_file(e.path());
                        }
                    }
                }
            }
        }
    }

    pub fn cleanup_orphaned_files(
        &self,
        keep_audio: &HashSet<String>,
        keep_artwork: &HashSet<String>,
    ) -> usize {
        let mut removed = 0;
        if let Ok(entries) = fs::read_dir(&self.music_dir) {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if !keep_audio.contains(&name) && fs::remove_file(e.path()).is_ok() {
                    removed += 1;
                }
            }
        }
        if let Ok(entries) = fs::read_dir(&self.artwork_dir) {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if !name.starts_with("artist_")
                    && !keep_artwork.contains(&name)
                    && fs::remove_file(e.path()).is_ok()
                {
                    removed += 1;
                }
            }
        }
        removed
    }

    pub fn clear_artwork_cache(&self, preserving: &HashSet<String>) -> usize {
        let mut removed = 0;
        if let Ok(entries) = fs::read_dir(&self.artwork_dir) {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if !preserving.contains(&name) && fs::remove_file(e.path()).is_ok() {
                    removed += 1;
                }
            }
        }
        removed
    }

    fn read_json<T: serde::de::DeserializeOwned + Default>(path: &Path) -> T {
        fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    fn write_json_atomic<T: serde::Serialize>(path: &Path, value: &T) -> Result<()> {
        let data = serde_json::to_string_pretty(value)?;
        let tmp = path.with_extension("json.tmp");
        let mut f = File::create(&tmp)?;
        f.write_all(data.as_bytes())?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)?;
        Ok(())
    }

    pub fn load_queue_state(&self) -> PersistedQueueState {
        Self::read_json(&self.queue_state_path)
    }
    pub fn save_queue_state(&self, s: &PersistedQueueState) -> Result<()> {
        Self::write_json_atomic(&self.queue_state_path, s)
    }

    pub fn load_theme(&self) -> ThemeConfig {
        Self::read_json(&self.theme_path)
    }
    pub fn save_theme(&self, c: &ThemeConfig) -> Result<()> {
        Self::write_json_atomic(&self.theme_path, c)
    }

    pub fn load_eq(&self) -> EqualizerConfig {
        let mut eq: EqualizerConfig = Self::read_json(&self.eq_path);
        eq.clamp();
        eq
    }
    pub fn save_eq(&self, c: &EqualizerConfig) -> Result<()> {
        Self::write_json_atomic(&self.eq_path, c)
    }

    pub fn load_quality(&self) -> AudioQualitySettings {
        Self::read_json(&self.quality_path)
    }
    pub fn save_quality(&self, c: &AudioQualitySettings) -> Result<()> {
        Self::write_json_atomic(&self.quality_path, c)
    }

    pub fn load_extractor_config(&self) -> RemoteExtractorConfig {
        Self::read_json(&self.extractor_config_path)
    }
    pub fn save_extractor_config(&self, c: &RemoteExtractorConfig) -> Result<()> {
        Self::write_json_atomic(&self.extractor_config_path, c)
    }

    pub fn load_app_settings(&self) -> AppSettings {
        Self::read_json(&self.app_settings_path)
    }
    pub fn save_app_settings(&self, s: &AppSettings) -> Result<()> {
        Self::write_json_atomic(&self.app_settings_path, s)
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} ГБ", b / GB)
    } else if b >= MB {
        format!("{:.1} МБ", b / MB)
    } else if b >= KB {
        format!("{:.0} КБ", b / KB)
    } else {
        format!("{bytes} Б")
    }
}
