pub mod artist_resolver;
pub mod equalizer;
pub mod models;
pub mod recommendation;
pub mod theme;

pub use equalizer::{EqualizerConfig, EqualizerPreset, EQ_BAND_LABELS, EQ_FREQUENCIES_HZ};
pub use models::*;
pub use theme::{
    extract_dominant_colors, parse_hex_rgb, AppFontDesign, AppTabId, ArtworkStageStyle,
    CardSurfaceStyle, GlowColorSource, HomeSectionId, LibraryCategoryId, MiniPlayerStyle,
    NowPlayingBackdropStyle, RowDensity, SidebarStyle, ThemeConfig, ThemePreset, ACCENT_SWATCHES,
    BG_SWATCHES,
};
