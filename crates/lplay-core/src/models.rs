use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AudioQualityTier {
    #[default]
    #[serde(rename = "Максимум")]
    Maximum,
    #[serde(rename = "Высокое")]
    High,
    #[serde(rename = "Экономия")]
    Standard,
}

impl AudioQualityTier {
    pub const ALL: [AudioQualityTier; 3] = [Self::Maximum, Self::High, Self::Standard];

    pub fn label(self) -> &'static str {
        match self {
            Self::Maximum => "Максимум",
            Self::High => "Высокое",
            Self::Standard => "Экономия",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::Maximum => "Лучший доступный битрейт (HQ / 160–256k+)",
            Self::High => "Сбалансированное (128–192 kbps)",
            Self::Standard => "Экономия трафика и памяти (до 96–128 kbps)",
        }
    }

    pub fn target_hls_bitrate_bps(self) -> u32 {
        match self {
            Self::Maximum => 320_000,
            Self::High => 192_000,
            Self::Standard => 96_000,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum StreamingQualityMode {
    #[serde(rename = "Максимум")]
    Maximum,
    #[serde(rename = "Высокое")]
    High,
    #[serde(rename = "Экономия")]
    Standard,
    #[default]
    #[serde(rename = "Авто (Wi-Fi Макс / 4G Эконом)")]
    AutoNetwork,
}

impl StreamingQualityMode {
    pub const ALL: [StreamingQualityMode; 4] = [
        Self::Maximum,
        Self::High,
        Self::Standard,
        Self::AutoNetwork,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Maximum => "Максимум",
            Self::High => "Высокое",
            Self::Standard => "Экономия",
            Self::AutoNetwork => "Авто (обычная сеть / лимитная)",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioQualitySettings {
    pub download_quality: AudioQualityTier,
    pub depend_stream_quality_on_settings: bool,
    pub streaming_mode: StreamingQualityMode,
}

impl Default for AudioQualitySettings {
    fn default() -> Self {
        Self {
            download_quality: AudioQualityTier::Maximum,
            depend_stream_quality_on_settings: false,
            streaming_mode: StreamingQualityMode::AutoNetwork,
        }
    }
}

impl AudioQualitySettings {
    pub fn effective_streaming_tier(&self, is_unmetered: bool) -> AudioQualityTier {
        if !self.depend_stream_quality_on_settings {
            return AudioQualityTier::Maximum;
        }
        match self.streaming_mode {
            StreamingQualityMode::Maximum => AudioQualityTier::Maximum,
            StreamingQualityMode::High => AudioQualityTier::High,
            StreamingQualityMode::Standard => AudioQualityTier::Standard,
            StreamingQualityMode::AutoNetwork => {
                if is_unmetered {
                    AudioQualityTier::Maximum
                } else {
                    AudioQualityTier::Standard
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum DownloadState {
    #[default]
    NotDownloaded,
    Queued,
    Downloading,
    Downloaded,
    Failed,
}

impl DownloadState {
    pub fn as_db_str(self) -> &'static str {
        match self {
            Self::NotDownloaded => "notDownloaded",
            Self::Queued => "queued",
            Self::Downloading => "downloading",
            Self::Downloaded => "downloaded",
            Self::Failed => "failed",
        }
    }

    pub fn from_db_str(s: &str) -> Self {
        match s {
            "queued" => Self::Queued,
            "downloading" => Self::Downloading,
            "downloaded" => Self::Downloaded,
            "failed" => Self::Failed,
            _ => Self::NotDownloaded,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TrackFeedbackStatus {
    Disliked = -1,
    #[default]
    Neutral = 0,
    Liked = 1,
}

impl TrackFeedbackStatus {
    pub fn from_i32(v: i32) -> Self {
        match v {
            -1 => Self::Disliked,
            1 => Self::Liked,
            _ => Self::Neutral,
        }
    }

    pub fn as_i32(self) -> i32 {
        self as i32
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

impl RepeatMode {
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Выкл",
            Self::All => "Повтор",
            Self::One => "Повтор 1",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ShuffleMode {
    #[default]
    Off,
    Standard,
    Smart,
}

impl ShuffleMode {
    pub fn next(self, allow_smart: bool) -> Self {
        match (self, allow_smart) {
            (Self::Off, _) => Self::Standard,
            (Self::Standard, true) => Self::Smart,
            (Self::Standard, false) => Self::Off,
            (Self::Smart, _) => Self::Off,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Выкл",
            Self::Standard => "Перемешать",
            Self::Smart => "Умный микс",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SmartPlaylistKind {
    TopMonth,
    NeverPlayed,
    RecentlyAdded,
    Liked,
    SoundCloud,
    YouTubeMusic,
    LocalFiles,
}

impl SmartPlaylistKind {
    pub const ALL: [SmartPlaylistKind; 7] = [
        Self::TopMonth,
        Self::NeverPlayed,
        Self::RecentlyAdded,
        Self::Liked,
        Self::SoundCloud,
        Self::YouTubeMusic,
        Self::LocalFiles,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::TopMonth => "Топ-25 за месяц",
            Self::NeverPlayed => "Ни разу не слушал",
            Self::RecentlyAdded => "Добавлено недавно",
            Self::Liked => "Любимое",
            Self::SoundCloud => "Из SoundCloud",
            Self::YouTubeMusic => "Из YouTube Music",
            Self::LocalFiles => "Локальные файлы",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::TopMonth => "Самые прослушиваемые за 30 дней",
            Self::NeverPlayed => "Ещё не звучали в плеере",
            Self::RecentlyAdded => "Последние 40 добавленных",
            Self::Liked => "Добавленные звёздочкой ★",
            Self::SoundCloud => "Треки из SoundCloud",
            Self::YouTubeMusic => "Треки из YouTube Music",
            Self::LocalFiles => "Импортированные аудиофайлы",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum WaveMode {
    #[default]
    MyWave,
    Forgotten,
    Discovery,
    Similar,
}

impl WaveMode {
    pub const ALL: [WaveMode; 4] = [
        Self::MyWave,
        Self::Forgotten,
        Self::Discovery,
        Self::Similar,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::MyWave => "Моя волна",
            Self::Forgotten => "Забытое",
            Self::Discovery => "Новое для меня",
            Self::Similar => "Похожее",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::MyWave => "Бесконечный микс на основе вкуса",
            Self::Forgotten => "Любимое, что давно не звучало",
            Self::Discovery => "Мало прослушанное из медиатеки",
            Self::Similar => "Похожее на текущий трек",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    #[serde(default)]
    pub album: String,
    #[serde(default)]
    pub duration: f64,
    #[serde(default)]
    pub genre: String,
    #[serde(default)]
    pub tags: String,
    #[serde(rename = "sourceID", default = "default_local_source")]
    pub source_id: String,
    #[serde(rename = "remoteID", default)]
    pub remote_id: String,
    #[serde(rename = "remoteURL", default)]
    pub remote_url: Option<String>,
    #[serde(rename = "artworkRemoteURL", default)]
    pub artwork_remote_url: Option<String>,
    #[serde(default)]
    pub relative_artwork_path: Option<String>,
    #[serde(default)]
    pub relative_audio_path: Option<String>,
    #[serde(default)]
    pub hls_bookmark_data: Option<Vec<u8>>,
    #[serde(default)]
    pub hls_relative_path: Option<String>,
    #[serde(default)]
    pub content_hash: Option<String>,
    #[serde(default)]
    pub format: String,
    #[serde(default)]
    pub file_size: i64,
    #[serde(default)]
    pub download_state: DownloadState,
    #[serde(default)]
    pub download_error: Option<String>,
    #[serde(default = "now_unix")]
    pub date_added: f64,
    #[serde(default)]
    pub is_discovery: bool,
    #[serde(default)]
    pub canonical_artist: Option<String>,
    #[serde(default)]
    pub clean_title: Option<String>,
    #[serde(default)]
    pub artist_key: Option<String>,
    #[serde(default)]
    pub featured_artist_keys: Vec<String>,
    #[serde(default)]
    pub version_tag: Option<String>,
    #[serde(rename = "loudnessDB", default)]
    pub loudness_db: Option<f64>,
    #[serde(default)]
    pub peak_linear: Option<f64>,
    #[serde(default)]
    pub is_favorite: bool,
    #[serde(default)]
    pub favorited_at: Option<f64>,
}

fn default_local_source() -> String {
    "local".to_string()
}

pub fn now_unix() -> f64 {
    chrono::Utc::now().timestamp_millis() as f64 / 1000.0
}

impl Track {
    pub fn source_pair(&self) -> String {
        format!("{}:{}", self.source_id, self.remote_id)
    }

    pub fn is_available_offline(&self) -> bool {
        self.download_state == DownloadState::Downloaded
            && (self.relative_audio_path.is_some()
                || self.hls_relative_path.is_some()
                || self.hls_bookmark_data.is_some())
    }

    pub fn can_stream(&self) -> bool {
        self.source_id != "local"
    }

    pub fn source_badge(&self) -> &'static str {
        match self.source_id.as_str() {
            "soundcloud" => "SC",
            "youtube" => "YT",
            _ => "Локально",
        }
    }

    pub fn formatted_duration(&self) -> String {
        format_seconds(self.duration)
    }

    pub fn display_artist(&self) -> &str {
        self.canonical_artist
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(&self.artist)
    }

    pub fn display_title(&self) -> &str {
        self.clean_title
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(&self.title)
    }

    pub fn effective_artist_key(&self) -> String {
        if let Some(k) = self.artist_key.as_deref().map(str::trim) {
            if !k.is_empty() {
                return k.to_string();
            }
        }
        crate::artist_resolver::artist_key(self.display_artist())
    }

    pub fn dedup_key(&self) -> String {
        crate::artist_resolver::dedup_key(&self.effective_artist_key(), self.display_title())
    }
}

pub fn format_seconds(sec: f64) -> String {
    if !sec.is_finite() || sec <= 0.0 {
        return "--:--".to_string();
    }
    let total = sec as u64;
    let mins = total / 60;
    let secs = total % 60;
    format!("{mins}:{secs:02}")
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QueueItem {
    pub id: String,
    pub track: Track,
    pub is_smart_recommendation: bool,
}

impl QueueItem {
    pub fn new(track: Track, is_smart_recommendation: bool) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            track,
            is_smart_recommendation,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PersistedQueueState {
    #[serde(rename = "queueIDs", default)]
    pub queue_ids: Vec<String>,
    #[serde(rename = "originalQueueIDs", default)]
    pub original_queue_ids: Vec<String>,
    #[serde(default)]
    pub current_index: usize,
    #[serde(default)]
    pub current_time: f64,
    #[serde(default)]
    pub is_shuffle: bool,
    #[serde(default)]
    pub shuffle_mode: Option<ShuffleMode>,
    #[serde(default)]
    pub repeat_mode: RepeatMode,
}

impl PersistedQueueState {
    pub fn effective_shuffle_mode(&self) -> ShuffleMode {
        if let Some(m) = self.shuffle_mode {
            m
        } else if self.is_shuffle {
            ShuffleMode::Standard
        } else {
            ShuffleMode::Off
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Playlist {
    pub id: String,
    pub title: String,
    #[serde(rename = "sourceURL")]
    pub source_url: Option<String>,
    pub artwork_path: Option<String>,
    pub created_at: f64,
    #[serde(default)]
    pub track_count: usize,
    #[serde(default)]
    pub offline_count: usize,
    #[serde(default)]
    pub missing_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistMissingTrack {
    pub id: String,
    #[serde(rename = "playlistID")]
    pub playlist_id: String,
    pub original_title: String,
    pub original_artist: String,
    pub duration_ms: i64,
    pub source_platform: String,
    pub reason: String,
    pub position: i64,
    pub created_at: f64,
}

impl PlaylistMissingTrack {
    pub fn duration_sec(&self) -> f64 {
        self.duration_ms as f64 / 1000.0
    }

    pub fn formatted_duration(&self) -> String {
        format_seconds(self.duration_sec())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ListeningEvent {
    pub id: i64,
    #[serde(rename = "trackID")]
    pub track_id: String,
    pub started_at: f64,
    pub listened_duration: f64,
    pub completion_ratio: f64,
    pub was_skipped: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FollowedArtist {
    pub artist_key: String,
    pub display_name: String,
    pub followed_at: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ArtistProfile {
    pub artist_key: String,
    pub display_name: String,
    pub avatar_url: Option<String>,
    pub sc_user_id: Option<String>,
    pub is_verified: bool,
    pub updated_at: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ArtistGroup {
    pub artist_key: String,
    pub display_name: String,
    pub tracks: Vec<Track>,
    pub is_followed: bool,
    pub avatar_url: Option<String>,
    pub is_verified: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AlbumGroup {
    pub key: String,
    pub title: String,
    pub artist: String,
    pub tracks: Vec<Track>,
    pub artwork_track_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RemoteTrack {
    pub source_id: String,
    pub remote_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: f64,
    pub genre: String,
    pub tags: String,
    pub remote_url: Option<String>,
    pub artwork_url: Option<String>,
    pub publisher_artist: Option<String>,
    pub uploader_avatar_url: Option<String>,
    pub uploader_user_id: Option<String>,
    pub uploader_verified: bool,
}

impl RemoteTrack {
    pub fn id(&self) -> String {
        format!("{}:{}", self.source_id, self.remote_id)
    }

    pub fn to_track(&self, is_discovery: bool) -> Track {
        let trimmed_title = self.title.trim();
        let trimmed_artist = self.artist.trim();
        let resolved = crate::artist_resolver::resolve(
            trimmed_title,
            trimmed_artist,
            self.publisher_artist.as_deref(),
        );
        Track {
            id: Uuid::new_v4().to_string(),
            title: if trimmed_title.is_empty() {
                "Без названия".to_string()
            } else {
                trimmed_title.to_string()
            },
            artist: if trimmed_artist.is_empty() {
                "Неизвестный исполнитель".to_string()
            } else {
                trimmed_artist.to_string()
            },
            album: self.album.trim().to_string(),
            duration: self.duration,
            genre: self.genre.trim().to_string(),
            tags: self.tags.clone(),
            source_id: self.source_id.clone(),
            remote_id: self.remote_id.clone(),
            remote_url: self.remote_url.clone(),
            artwork_remote_url: self.artwork_url.clone(),
            relative_artwork_path: None,
            relative_audio_path: None,
            hls_bookmark_data: None,
            hls_relative_path: None,
            content_hash: None,
            format: String::new(),
            file_size: 0,
            download_state: DownloadState::NotDownloaded,
            download_error: None,
            date_added: now_unix(),
            is_discovery,
            canonical_artist: (!resolved.canonical_artist.is_empty())
                .then_some(resolved.canonical_artist),
            clean_title: (!resolved.clean_title.is_empty()).then_some(resolved.clean_title),
            artist_key: (!resolved.artist_key.is_empty()).then_some(resolved.artist_key),
            featured_artist_keys: resolved.featured_artist_keys,
            version_tag: resolved.version_tag,
            loudness_db: None,
            peak_linear: None,
            is_favorite: false,
            favorited_at: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct RemoteSearchPage {
    pub tracks: Vec<RemoteTrack>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone)]
pub struct RemotePlaylist {
    pub source_id: String,
    pub title: String,
    pub source_url: String,
    pub artwork_url: Option<String>,
    pub tracks: Vec<RemoteTrack>,
}

#[derive(Debug, Clone)]
pub enum PlaybackAssetKind {
    LocalFile(std::path::PathBuf),
    RemoteDirect {
        url: String,
        headers: HashMap<String, String>,
        format: String,
    },
    RemoteHls {
        url: String,
        headers: HashMap<String, String>,
        format: String,
    },
}

#[derive(Debug, Clone)]
pub struct PlaybackAsset {
    pub kind: PlaybackAssetKind,
    pub bitrate_kbps: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LyricsSource {
    #[serde(rename = "LRCLIB")]
    Lrclib,
    #[serde(rename = "Genius")]
    Genius,
}

impl LyricsSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lrclib => "LRCLIB",
            Self::Genius => "Genius",
        }
    }

    pub fn from_db_str(s: &str) -> Self {
        if s.eq_ignore_ascii_case("genius") {
            Self::Genius
        } else {
            Self::Lrclib
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LyricLine {
    pub id: usize,
    pub time_sec: Option<f64>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrackLyrics {
    pub track_id: String,
    pub source: LyricsSource,
    pub plain_text: String,
    pub lrc_text: Option<String>,
    pub lines: Vec<LyricLine>,
}

impl TrackLyrics {
    pub fn is_synced(&self) -> bool {
        self.lines.iter().any(|l| l.time_sec.is_some())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RemoteExtractorConfig {
    #[serde(rename = "soundCloudClientID", default)]
    pub sound_cloud_client_id: Option<String>,
    #[serde(rename = "youtubeIOSClientVersion", default)]
    pub youtube_ios_client_version: Option<String>,
    #[serde(default)]
    pub youtube_web_remix_version: Option<String>,
    #[serde(default)]
    pub youtube_visitor_data: Option<String>,
    #[serde(default)]
    pub youtube_region: Option<String>,
    #[serde(rename = "youtubeIOSUserAgent", default)]
    pub youtube_ios_user_agent: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryBackupPayload {
    pub exported_at: f64,
    pub tracks: Vec<Track>,
    pub playlists: Vec<PlaylistBackup>,
    pub feedback: HashMap<String, i32>,
    #[serde(default)]
    pub feedback_by_source_pair: Option<HashMap<String, i32>>,
    #[serde(default)]
    pub listening_events: Option<Vec<ListeningEventBackup>>,
    #[serde(default)]
    pub followed_artists: Option<Vec<FollowedArtistBackup>>,
    #[serde(default)]
    pub artist_profiles: Option<Vec<ArtistProfileBackup>>,
    #[serde(default)]
    pub missing_tracks: Option<Vec<MissingTrackBackup>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistBackup {
    pub title: String,
    #[serde(rename = "sourceURL")]
    pub source_url: Option<String>,
    pub track_source_pairs: Vec<String>,
    #[serde(default)]
    pub created_at: Option<f64>,
    #[serde(default)]
    pub artwork_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListeningEventBackup {
    pub track_source_pair: String,
    pub started_at: f64,
    pub listened_duration: f64,
    pub completion_ratio: f64,
    pub was_skipped: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowedArtistBackup {
    pub artist_key: String,
    pub display_name: String,
    pub followed_at: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistProfileBackup {
    pub artist_key: String,
    pub display_name: String,
    #[serde(rename = "avatarURL")]
    pub avatar_url: Option<String>,
    #[serde(rename = "scUserID")]
    pub sc_user_id: Option<String>,
    pub is_verified: bool,
    pub updated_at: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MissingTrackBackup {
    pub playlist_title: String,
    #[serde(rename = "playlistSourceURL")]
    pub playlist_source_url: Option<String>,
    pub original_title: String,
    pub original_artist: String,
    pub duration_ms: i64,
    pub source_platform: String,
    pub reason: String,
    pub position: i64,
    pub created_at: f64,
}
