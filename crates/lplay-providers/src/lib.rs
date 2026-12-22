pub mod downloads;
pub mod http_client;
pub mod local_import;
pub mod lyrics;
pub mod soundcloud;
pub mod spotify;
pub mod youtube;

pub use downloads::{check_online_connectivity, DownloadProgressStore, DownloadService};
pub use http_client::{build_http_client, detect_windows_proxy_url, BROWSER_USER_AGENT};
pub use local_import::{import_paths, is_supported_audio, LocalImportSummary};
pub use lyrics::LyricsService;
pub use soundcloud::SoundCloudProvider;
pub use spotify::{match_track, SpotifyImportService, SpotifyMatchSource, SpotifyPlaylistMeta};
pub use youtube::YouTubeMusicProvider;
