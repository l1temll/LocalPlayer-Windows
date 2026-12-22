use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ThemePreset {
    AppleMusic,
    AppleMidnight,
    #[default]
    LiquidGlass,
    EmeraldDark,
    PureOled,
    FluentLight,
}

impl ThemePreset {
    pub const ALL: [ThemePreset; 6] = [
        Self::LiquidGlass,
        Self::AppleMusic,
        Self::AppleMidnight,
        Self::EmeraldDark,
        Self::PureOled,
        Self::FluentLight,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::LiquidGlass => "Liquid Glass Фиолет",
            Self::AppleMusic => "Apple Music",
            Self::AppleMidnight => "Apple Music Графит",
            Self::EmeraldDark => "Тёмный Изумруд",
            Self::PureOled => "Ультра Чёрный",
            Self::FluentLight => "Windows 11 Светлая",
        }
    }

    pub fn config(self) -> ThemeConfig {
        let mut c = ThemeConfig::base_defaults();
        c.preset = self;
        match self {
            Self::LiquidGlass => {
                c.accent_hex = "#8FB3FF".into();
                c.background_hex = "#0C1526".into();
                c.elevated_hex = "#141F35".into();
                c.card_style = CardSurfaceStyle::UltraThinGlass;
                c.surface_opacity = 0.08;
                c.border_opacity = 0.07;
                c.card_corner_radius = 16.0;
                c.artwork_corner_radius = 10.0;
                c.large_artwork_corner_radius = 20.0;
                c.now_playing_backdrop = NowPlayingBackdropStyle::DynamicCoverMesh;
                c.glow_color_source = GlowColorSource::ArtworkColors;
                c.custom_glow_hex = "#8FB3FF".into();
                c.cover_glow_intensity = 1.05;
                c.cover_glow_spread = 1.05;
                c.cover_glow_pulse = true;
                c.cover_border_equalizer = true;
                c.mini_player_style = MiniPlayerStyle::AppleFloating;
                c.sidebar_style = SidebarStyle::FloatingPill;
            }
            Self::AppleMusic => {
                c.accent_hex = "#FA243C".into();
                c.background_hex = "#000000".into();
                c.elevated_hex = "#1C1C1E".into();
                c.card_style = CardSurfaceStyle::AppleElevated;
                c.card_corner_radius = 14.0;
                c.artwork_corner_radius = 8.0;
                c.large_artwork_corner_radius = 14.0;
                c.now_playing_backdrop = NowPlayingBackdropStyle::DynamicCoverMesh;
                c.mini_player_style = MiniPlayerStyle::AppleFloating;
            }
            Self::AppleMidnight => {
                c.accent_hex = "#FF375F".into();
                c.background_hex = "#0F1014".into();
                c.elevated_hex = "#1E2028".into();
                c.card_style = CardSurfaceStyle::AppleElevated;
                c.card_corner_radius = 18.0;
                c.now_playing_backdrop = NowPlayingBackdropStyle::BlurredArtwork;
                c.mini_player_style = MiniPlayerStyle::AppleFloating;
            }
            Self::EmeraldDark => {
                c.accent_hex = "#1DB954".into();
                c.background_hex = "#121212".into();
                c.elevated_hex = "#242424".into();
                c.row_density = RowDensity::Compact;
                c.card_corner_radius = 12.0;
                c.artwork_corner_radius = 6.0;
                c.mini_player_style = MiniPlayerStyle::DockedFullWidth;
                c.now_playing_backdrop = NowPlayingBackdropStyle::DynamicCoverMesh;
            }
            Self::PureOled => {
                c.accent_hex = "#FA243C".into();
                c.background_hex = "#000000".into();
                c.elevated_hex = "#141416".into();
                c.card_style = CardSurfaceStyle::Bordered;
                c.border_opacity = 0.14;
                c.now_playing_backdrop = NowPlayingBackdropStyle::PureOled;
                c.mini_player_style = MiniPlayerStyle::CompactPill;
            }
            Self::FluentLight => {
                c.accent_hex = "#7C3AED".into();
                c.background_hex = "#F3F3F8".into();
                c.elevated_hex = "#FFFFFF".into();
                c.card_style = CardSurfaceStyle::Bordered;
                c.surface_opacity = 0.85;
                c.border_opacity = 0.10;
                c.card_corner_radius = 12.0;
                c.artwork_corner_radius = 8.0;
                c.large_artwork_corner_radius = 18.0;
                c.now_playing_backdrop = NowPlayingBackdropStyle::FullCoverColor;
                c.glow_color_source = GlowColorSource::ArtworkColors;
                c.cover_glow_intensity = 0.65;
                c.mini_player_style = MiniPlayerStyle::DockedFullWidth;
            }
        }
        c
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum CardSurfaceStyle {
    AppleElevated,
    #[default]
    UltraThinGlass,
    Bordered,
    Flat,
}

impl CardSurfaceStyle {
    pub const ALL: [CardSurfaceStyle; 4] = [
        Self::AppleElevated,
        Self::UltraThinGlass,
        Self::Bordered,
        Self::Flat,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::AppleElevated => "Apple Elevated",
            Self::UltraThinGlass => "Liquid Glass",
            Self::Bordered => "Контурная",
            Self::Flat => "Плоская",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum AppFontDesign {
    #[default]
    SegoeUi,
    Rounded,
    Monospaced,
}

impl AppFontDesign {
    pub const ALL: [AppFontDesign; 3] = [Self::SegoeUi, Self::Rounded, Self::Monospaced];
    pub fn label(self) -> &'static str {
        match self {
            Self::SegoeUi => "Segoe UI Variable",
            Self::Rounded => "Мягкий",
            Self::Monospaced => "Cascadia Mono",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum RowDensity {
    Compact,
    #[default]
    Standard,
    Spacious,
}

impl RowDensity {
    pub const ALL: [RowDensity; 3] = [Self::Compact, Self::Standard, Self::Spacious];
    pub fn label(self) -> &'static str {
        match self {
            Self::Compact => "Компактная",
            Self::Standard => "Стандартная",
            Self::Spacious => "Просторная",
        }
    }
    pub fn artwork_size(self) -> f32 {
        match self {
            Self::Compact => 38.0,
            Self::Standard => 46.0,
            Self::Spacious => 56.0,
        }
    }
    pub fn v_pad(self) -> f32 {
        match self {
            Self::Compact => 3.0,
            Self::Standard => 6.0,
            Self::Spacious => 9.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum MiniPlayerStyle {
    #[default]
    AppleFloating,
    DockedFullWidth,
    CompactPill,
}

impl MiniPlayerStyle {
    pub const ALL: [MiniPlayerStyle; 3] = [
        Self::AppleFloating,
        Self::DockedFullWidth,
        Self::CompactPill,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::AppleFloating => "Плавающая панель",
            Self::DockedFullWidth => "На всю ширину",
            Self::CompactPill => "Компактная капсула",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum SidebarStyle {
    Standard,
    #[default]
    FloatingPill,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum NowPlayingBackdropStyle {
    #[default]
    DynamicCoverMesh,
    FullCoverColor,
    BlurredArtwork,
    PulsingEqualizer,
    AccentGlow,
    PureOled,
}

impl NowPlayingBackdropStyle {
    pub const ALL: [NowPlayingBackdropStyle; 6] = [
        Self::DynamicCoverMesh,
        Self::FullCoverColor,
        Self::BlurredArtwork,
        Self::PulsingEqualizer,
        Self::AccentGlow,
        Self::PureOled,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::DynamicCoverMesh => "Динамический меш",
            Self::FullCoverColor => "Цвет обложки",
            Self::BlurredArtwork => "Размытая обложка",
            Self::PulsingEqualizer => "Пульс эквалайзера",
            Self::AccentGlow => "Акцентное свечение",
            Self::PureOled => "Чистый OLED",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ArtworkStageStyle {
    #[default]
    AppleSquare,
    VinylDisc,
    NeonFrame,
}

impl ArtworkStageStyle {
    pub const ALL: [ArtworkStageStyle; 3] = [Self::AppleSquare, Self::VinylDisc, Self::NeonFrame];
    pub fn label(self) -> &'static str {
        match self {
            Self::AppleSquare => "Квадрат",
            Self::VinylDisc => "Виниловая пластинка",
            Self::NeonFrame => "Неоновая рамка",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum GlowColorSource {
    #[default]
    ArtworkColors,
    AccentColor,
    Custom,
}

impl GlowColorSource {
    pub const ALL: [GlowColorSource; 3] = [Self::ArtworkColors, Self::AccentColor, Self::Custom];
    pub fn label(self) -> &'static str {
        match self {
            Self::ArtworkColors => "Цвета обложки",
            Self::AccentColor => "Акцент темы",
            Self::Custom => "Свой цвет",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AppTabId {
    Listen,
    Library,
    Search,
    Downloads,
    Settings,
}

impl AppTabId {
    pub const ALL: [AppTabId; 5] = [
        Self::Listen,
        Self::Library,
        Self::Search,
        Self::Downloads,
        Self::Settings,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Listen => "Слушать",
            Self::Library => "Медиатека",
            Self::Search => "Поиск",
            Self::Downloads => "Загрузки",
            Self::Settings => "Настройки",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HomeSectionId {
    StatusPill,
    TopPicks,
    RecentlyPlayed,
    FavoriteArtists,
    SmartPlaylists,
    QuickImport,
    Playlists,
}

impl HomeSectionId {
    pub const DEFAULT_ORDER: [HomeSectionId; 7] = [
        Self::StatusPill,
        Self::TopPicks,
        Self::RecentlyPlayed,
        Self::FavoriteArtists,
        Self::SmartPlaylists,
        Self::QuickImport,
        Self::Playlists,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::StatusPill => "Статус сети и загрузок",
            Self::TopPicks => "Моя волна (Hero)",
            Self::RecentlyPlayed => "Недавно прослушанные",
            Self::FavoriteArtists => "Любимые артисты",
            Self::SmartPlaylists => "Умные плейлисты",
            Self::QuickImport => "Быстрый импорт",
            Self::Playlists => "Ваши плейлисты",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LibraryCategoryId {
    Playlists,
    Artists,
    Albums,
    Songs,
    Downloaded,
    Liked,
}

impl LibraryCategoryId {
    pub const ALL: [LibraryCategoryId; 6] = [
        Self::Playlists,
        Self::Artists,
        Self::Albums,
        Self::Songs,
        Self::Downloaded,
        Self::Liked,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Playlists => "Плейлисты",
            Self::Artists => "Артисты",
            Self::Albums => "Альбомы",
            Self::Songs => "Все треки",
            Self::Downloaded => "Загрузки",
            Self::Liked => "Избранное",
        }
    }
}

pub const ACCENT_SWATCHES: [(&str, &str); 10] = [
    ("Electric Violet", "#8B5CF6"),
    ("Apple Crimson", "#FA243C"),
    ("Apple Rose", "#FF375F"),
    ("Spotify Green", "#1DB954"),
    ("Ocean Blue", "#0A84FF"),
    ("Sunset Orange", "#FF6B2C"),
    ("Gold Amber", "#FFB300"),
    ("Mint Cyan", "#00D4AA"),
    ("Pure White", "#FFFFFF"),
    ("Hot Magenta", "#FF2D95"),
];

pub const BG_SWATCHES: [(&str, &str); 5] = [
    ("Obsidian", "#05050A"),
    ("OLED Чёрный", "#000000"),
    ("Графит", "#111114"),
    ("Ночной Синий", "#090D16"),
    ("Глубокий Бордо", "#14090E"),
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ThemeConfig {
    pub preset: ThemePreset,
    pub accent_hex: String,
    pub background_hex: String,
    pub elevated_hex: String,
    pub card_style: CardSurfaceStyle,
    pub surface_opacity: f32,
    pub border_opacity: f32,
    pub card_corner_radius: f32,
    pub artwork_corner_radius: f32,
    pub large_artwork_corner_radius: f32,
    pub font_design: AppFontDesign,
    pub animation_speed: f32,
    pub sidebar_style: SidebarStyle,
    pub tab_order: Vec<AppTabId>,
    pub enabled_tabs: Vec<AppTabId>,
    pub home_section_order: Vec<HomeSectionId>,
    pub enabled_home_sections: Vec<HomeSectionId>,
    pub enabled_library_categories: Vec<LibraryCategoryId>,
    pub library_recent_grid: bool,
    pub row_density: RowDensity,
    pub show_row_artwork: bool,
    pub show_source_badge: bool,
    pub show_offline_icon: bool,
    pub show_duration: bool,
    pub show_row_menu: bool,
    pub mini_player_style: MiniPlayerStyle,
    pub mini_player_progress: bool,
    pub mini_player_next_btn: bool,
    pub show_cover_glow: bool,
    pub cover_glow_pulse: bool,
    pub glow_color_source: GlowColorSource,
    pub custom_glow_hex: String,
    pub cover_glow_intensity: f32,
    pub cover_glow_spread: f32,
    pub pulse_sensitivity: f32,
    pub cover_border_equalizer: bool,
    pub now_playing_backdrop: NowPlayingBackdropStyle,
    pub artwork_stage_style: ArtworkStageStyle,
    pub animate_artwork_scale_on_pause: bool,
    pub show_volume_bar: bool,
    pub show_feedback_buttons: bool,
    pub show_quality_badge: bool,
}

impl Default for ThemeConfig {
    fn default() -> Self {
        ThemePreset::LiquidGlass.config()
    }
}

impl ThemeConfig {
    fn base_defaults() -> Self {
        Self {
            preset: ThemePreset::LiquidGlass,
            accent_hex: "#8B5CF6".into(),
            background_hex: "#05050A".into(),
            elevated_hex: "#12111C".into(),
            card_style: CardSurfaceStyle::UltraThinGlass,
            surface_opacity: 0.06,
            border_opacity: 0.10,
            card_corner_radius: 16.0,
            artwork_corner_radius: 10.0,
            large_artwork_corner_radius: 20.0,
            font_design: AppFontDesign::SegoeUi,
            animation_speed: 0.35,
            sidebar_style: SidebarStyle::FloatingPill,
            tab_order: AppTabId::ALL.to_vec(),
            enabled_tabs: AppTabId::ALL.to_vec(),
            home_section_order: HomeSectionId::DEFAULT_ORDER.to_vec(),
            enabled_home_sections: HomeSectionId::DEFAULT_ORDER.to_vec(),
            enabled_library_categories: LibraryCategoryId::ALL.to_vec(),
            library_recent_grid: false,
            row_density: RowDensity::Standard,
            show_row_artwork: true,
            show_source_badge: true,
            show_offline_icon: true,
            show_duration: true,
            show_row_menu: true,
            mini_player_style: MiniPlayerStyle::AppleFloating,
            mini_player_progress: true,
            mini_player_next_btn: true,
            show_cover_glow: true,
            cover_glow_pulse: true,
            glow_color_source: GlowColorSource::ArtworkColors,
            custom_glow_hex: "#8B5CF6".into(),
            cover_glow_intensity: 1.05,
            cover_glow_spread: 1.05,
            pulse_sensitivity: 1.15,
            cover_border_equalizer: true,
            now_playing_backdrop: NowPlayingBackdropStyle::DynamicCoverMesh,
            artwork_stage_style: ArtworkStageStyle::AppleSquare,
            animate_artwork_scale_on_pause: true,
            show_volume_bar: true,
            show_feedback_buttons: true,
            show_quality_badge: true,
        }
    }

    pub fn is_light_background(&self) -> bool {
        let (r, g, b) = parse_hex_rgb(&self.background_hex);
        let lum = 0.2126 * (r as f32 / 255.0)
            + 0.7152 * (g as f32 / 255.0)
            + 0.0722 * (b as f32 / 255.0);
        lum > 0.58
    }

    pub fn on_accent_is_dark(&self) -> bool {
        let (r, g, b) = parse_hex_rgb(&self.accent_hex);
        let lum = 0.2126 * (r as f32 / 255.0)
            + 0.7152 * (g as f32 / 255.0)
            + 0.0722 * (b as f32 / 255.0);
        lum > 0.65
    }

    pub fn export_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn import_json(s: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(s)
    }
}

pub fn parse_hex_rgb(hex: &str) -> (u8, u8, u8) {
    let h = hex.trim().trim_start_matches('#');
    if h.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&h[0..2], 16),
            u8::from_str_radix(&h[2..4], 16),
            u8::from_str_radix(&h[4..6], 16),
        ) {
            return (r, g, b);
        }
    }
    (139, 92, 246)
}

/// Extract 3 vibrant dominant RGB colors from raw image pixel buffer (width x height RGBA/RGB).
pub fn extract_dominant_colors(rgb_pixels: &[[u8; 3]]) -> [[u8; 3]; 3] {
    if rgb_pixels.is_empty() {
        return [[139, 92, 246], [91, 33, 182], [49, 46, 129]];
    }
    let mut buckets: Vec<(u64, u64, u64, u64)> = vec![(0, 0, 0, 0); 12];
    let mut sat_sum = 0.0f32;
    for &[r, g, b] in rgb_pixels {
        let (h, s, v) = rgb_to_hsv(r, g, b);
        sat_sum += s;
        if v < 0.14 || s < 0.18 {
            continue;
        }
        let idx = ((h / 30.0) as usize).min(11);
        let weight = (s * v * 10.0) as u64 + 1;
        buckets[idx].0 += r as u64 * weight;
        buckets[idx].1 += g as u64 * weight;
        buckets[idx].2 += b as u64 * weight;
        buckets[idx].3 += weight;
    }

    let avg_sat = sat_sum / rgb_pixels.len() as f32;
    if avg_sat < 0.12 {
        // Monochrome cover -> lavender / silver / indigo fallback (matching iOS)
        return [[167, 139, 250], [196, 181, 253], [79, 70, 229]];
    }

    let mut ranked: Vec<(u64, [u8; 3])> = buckets
        .into_iter()
        .filter(|b| b.3 > 0)
        .map(|(rs, gs, bs, w)| {
            let r = (rs / w) as u8;
            let g = (gs / w) as u8;
            let b = (bs / w) as u8;
            let (h, s, v) = rgb_to_hsv(r, g, b);
            let boosted = hsv_to_rgb(h, s.clamp(0.68, 0.95), v.clamp(0.76, 1.0));
            (w, boosted)
        })
        .collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0));

    let c0 = ranked.first().map(|x| x.1).unwrap_or([139, 92, 246]);
    let c1 = ranked.get(1).map(|x| x.1).unwrap_or_else(|| {
        let (h, s, v) = rgb_to_hsv(c0[0], c0[1], c0[2]);
        hsv_to_rgb((h + 28.0) % 360.0, s, (v * 0.85).max(0.62))
    });
    let c2 = ranked.get(2).map(|x| x.1).unwrap_or_else(|| {
        let (h, s, v) = rgb_to_hsv(c0[0], c0[1], c0[2]);
        hsv_to_rgb((h + 330.0) % 360.0, s, (v * 0.65).max(0.45))
    });
    [c0, c1, c2]
}

fn rgb_to_hsv(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let delta = max - min;
    let h = if delta < 1e-5 {
        0.0
    } else if (max - rf).abs() < 1e-5 {
        60.0 * (((gf - bf) / delta) % 6.0)
    } else if (max - gf).abs() < 1e-5 {
        60.0 * (((bf - rf) / delta) + 2.0)
    } else {
        60.0 * (((rf - gf) / delta) + 4.0)
    };
    let h = if h < 0.0 { h + 360.0 } else { h };
    let s = if max < 1e-5 { 0.0 } else { delta / max };
    (h, s, max)
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [u8; 3] {
    let c = v * s;
    let x = c * (1.0 - (((h / 60.0) % 2.0) - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h as i32) / 60 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [
        ((r + m) * 255.0).clamp(0.0, 255.0) as u8,
        ((g + m) * 255.0).clamp(0.0, 255.0) as u8,
        ((b + m) * 255.0).clamp(0.0, 255.0) as u8,
    ]
}
