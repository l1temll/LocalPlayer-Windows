use egui::{
    epaint::{Mesh, Vertex},
    Color32, FontData, FontDefinitions, FontFamily, FontId, Pos2, Rect, RichText, Shape, Stroke,
    Ui, Vec2,
};
use lplay_core::{parse_hex_rgb, AppFontDesign, ThemeConfig};
use std::f32::consts::PI;
use std::sync::Arc;

// Embedded Onest (full Latin + Cyrillic) for razor-sharp modern typography
const ONEST_400: &[u8] = include_bytes!("../assets/fonts/Onest-400.ttf");
const ONEST_500: &[u8] = include_bytes!("../assets/fonts/Onest-500.ttf");
const ONEST_600: &[u8] = include_bytes!("../assets/fonts/Onest-600.ttf");
const ONEST_700: &[u8] = include_bytes!("../assets/fonts/Onest-700.ttf");
const ONEST_800: &[u8] = include_bytes!("../assets/fonts/Onest-800.ttf");
const ONEST_900: &[u8] = include_bytes!("../assets/fonts/Onest-900.ttf");

pub fn font_display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("display".into()))
}

pub fn font_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

pub fn font_semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn font_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}

pub fn hex_color(hex: &str, alpha: u8) -> Color32 {
    let (r, g, b) = parse_hex_rgb(hex);
    Color32::from_rgba_unmultiplied(r, g, b, alpha)
}

pub fn accent(theme: &ThemeConfig) -> Color32 {
    hex_color(&theme.accent_hex, 255)
}

pub fn bg_color(theme: &ThemeConfig) -> Color32 {
    hex_color(&theme.background_hex, 255)
}

pub fn elevated(theme: &ThemeConfig) -> Color32 {
    hex_color(&theme.elevated_hex, 255)
}

pub fn text_primary(theme: &ThemeConfig) -> Color32 {
    if theme.is_light_background() {
        Color32::from_rgb(16, 20, 32)
    } else {
        Color32::from_rgb(246, 248, 255)
    }
}

pub fn text_secondary(theme: &ThemeConfig) -> Color32 {
    if theme.is_light_background() {
        Color32::from_rgb(94, 102, 122)
    } else {
        Color32::from_rgb(138, 151, 178)
    }
}

pub fn text_muted(theme: &ThemeConfig) -> Color32 {
    if theme.is_light_background() {
        Color32::from_rgb(130, 138, 158)
    } else {
        Color32::from_rgb(104, 118, 146)
    }
}

pub fn offline_green() -> Color32 {
    Color32::from_rgb(70, 224, 135)
}

pub fn danger_red() -> Color32 {
    Color32::from_rgb(255, 92, 108)
}

pub fn on_accent(theme: &ThemeConfig) -> Color32 {
    if theme.on_accent_is_dark() {
        Color32::from_rgb(11, 18, 33)
    } else {
        Color32::WHITE
    }
}

pub fn surface_fill(theme: &ThemeConfig) -> Color32 {
    if theme.is_light_background() {
        Color32::from_rgba_unmultiplied(255, 255, 255, 220)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 13)
    }
}

pub fn surface_hover(theme: &ThemeConfig) -> Color32 {
    if theme.is_light_background() {
        Color32::from_rgba_unmultiplied(15, 23, 42, 14)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 24)
    }
}

pub fn surface_stroke(theme: &ThemeConfig) -> Stroke {
    if theme.is_light_background() {
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(15, 23, 42, 22))
    } else {
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 16))
    }
}

pub fn card_frame(theme: &ThemeConfig) -> egui::Frame {
    egui::Frame::new()
        .fill(surface_fill(theme))
        .stroke(surface_stroke(theme))
        .corner_radius(egui::CornerRadius::same(14))
        .inner_margin(egui::Margin::same(16))
}

pub fn modal_frame(theme: &ThemeConfig) -> egui::Frame {
    egui::Frame::new()
        .fill(if theme.is_light_background() {
            Color32::from_rgb(248, 250, 255)
        } else {
            Color32::from_rgb(16, 24, 42)
        })
        .stroke(Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(255, 255, 255, 28),
        ))
        .corner_radius(egui::CornerRadius::same(20))
        .inner_margin(egui::Margin::same(22))
        .shadow(egui::Shadow {
            offset: [0, 18],
            blur: 48,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(0, 0, 0, 150),
        })
}

pub fn install_windows_fonts(ctx: &egui::Context, _design: AppFontDesign) {
    let mut fonts = FontDefinitions::default();
    fonts
        .font_data
        .insert("onest_400".into(), Arc::new(FontData::from_static(ONEST_400)));
    fonts
        .font_data
        .insert("onest_500".into(), Arc::new(FontData::from_static(ONEST_500)));
    fonts
        .font_data
        .insert("onest_600".into(), Arc::new(FontData::from_static(ONEST_600)));
    fonts
        .font_data
        .insert("onest_700".into(), Arc::new(FontData::from_static(ONEST_700)));
    fonts
        .font_data
        .insert("onest_800".into(), Arc::new(FontData::from_static(ONEST_800)));
    fonts
        .font_data
        .insert("onest_900".into(), Arc::new(FontData::from_static(ONEST_900)));

    fonts.families.insert(
        FontFamily::Name("display".into()),
        vec!["onest_900".into(), "onest_800".into()],
    );
    fonts.families.insert(
        FontFamily::Name("bold".into()),
        vec!["onest_700".into(), "onest_800".into()],
    );
    fonts.families.insert(
        FontFamily::Name("semibold".into()),
        vec!["onest_600".into(), "onest_700".into()],
    );
    fonts.families.insert(
        FontFamily::Name("medium".into()),
        vec!["onest_500".into(), "onest_400".into()],
    );
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "onest_400".into());

    // Keep system monospace fallback
    for path in [
        r"C:\Windows\Fonts\CascadiaMono.ttf",
        r"C:\Windows\Fonts\consola.ttf",
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("win_mono".into(), Arc::new(FontData::from_owned(bytes)));
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .insert(0, "win_mono".into());
            break;
        }
    }

    ctx.set_fonts(fonts);
}

pub fn apply_egui_theme(ctx: &egui::Context, theme: &ThemeConfig) {
    let mut visuals = if theme.is_light_background() {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    let bg = bg_color(theme);
    let acc = accent(theme);

    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.window_fill = if theme.is_light_background() {
        Color32::from_rgb(248, 250, 255)
    } else {
        Color32::from_rgb(15, 23, 40)
    };
    visuals.extreme_bg_color = Color32::from_rgba_unmultiplied(0, 0, 0, 90);
    visuals.faint_bg_color = surface_fill(theme);
    visuals.override_text_color = Some(text_primary(theme));
    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(acc.r(), acc.g(), acc.b(), 85);
    visuals.selection.stroke = Stroke::new(1.0_f32, acc);
    visuals.widgets.noninteractive.bg_stroke = Stroke::NONE;
    visuals.widgets.inactive.bg_fill = surface_fill(theme);
    visuals.widgets.inactive.weak_bg_fill = surface_fill(theme);
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    visuals.widgets.hovered.bg_fill = surface_hover(theme);
    visuals.widgets.hovered.weak_bg_fill = surface_hover(theme);
    visuals.widgets.hovered.bg_stroke = Stroke::NONE;
    visuals.widgets.active.bg_fill = acc;
    visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(10);
    visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(10);
    visuals.widgets.active.corner_radius = egui::CornerRadius::same(10);
    visuals.window_corner_radius = egui::CornerRadius::same(18);
    visuals.window_stroke = Stroke::new(
        1.0_f32,
        Color32::from_rgba_unmultiplied(255, 255, 255, 24),
    );
    visuals.window_shadow = egui::Shadow {
        offset: [0, 16],
        blur: 40,
        spread: 0,
        color: Color32::from_rgba_unmultiplied(0, 0, 0, 140),
    };
    let _ = bg;
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(10.0, 8.0);
    style.spacing.button_padding = egui::vec2(14.0, 8.0);
    style.spacing.interact_size = egui::vec2(36.0, 32.0);
    style.spacing.scroll.bar_width = 5.0;
    style.spacing.scroll.floating = true;
    ctx.set_style(style);
}

/// High-contrast Dotify-style pure white pill button with dark ink & vector play icon option.
pub fn pill_primary_white(ui: &mut Ui, label: &str, with_play: bool) -> egui::Response {
    let font = font_bold(14.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), Color32::from_rgb(11, 18, 33));
    let icon_w = if with_play { 18.0 } else { 0.0 };
    let pad_x = 24.0;
    let height = 42.0;
    let size = egui::vec2(galley.size().x + icon_w + pad_x * 2.0, height);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());

    let fill = if resp.hovered() {
        Color32::from_rgb(232, 238, 252)
    } else {
        Color32::WHITE
    };
    ui.painter().rect_filled(rect, height * 0.5, fill);

    let mut x = rect.left() + pad_x;
    if with_play {
        draw_play_triangle(
            ui.painter(),
            Pos2::new(x + 4.0, rect.center().y),
            11.0,
            Color32::from_rgb(11, 18, 33),
        );
        x += icon_w;
    }
    ui.painter().galley(
        Pos2::new(x, rect.center().y - galley.size().y * 0.5),
        galley,
        Color32::from_rgb(11, 18, 33),
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn accent_button(ui: &mut Ui, theme: &ThemeConfig, label: &str) -> egui::Response {
    let btn = egui::Button::new(
        RichText::new(label)
            .font(font_semibold(13.5))
            .color(on_accent(theme)),
    )
    .fill(accent(theme))
    .corner_radius(egui::CornerRadius::same(20))
    .min_size(egui::vec2(0.0, 36.0));
    ui.add(btn).on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn glass_button(ui: &mut Ui, theme: &ThemeConfig, label: &str) -> egui::Response {
    let (rect, resp) = {
        let g = ui.painter().layout_no_wrap(
            label.to_string(),
            font_medium(13.5),
            text_primary(theme),
        );
        let sz = egui::vec2(g.size().x + 28.0, 36.0);
        let (r, resp) = ui.allocate_exact_size(sz, egui::Sense::click());
        let bg = if resp.hovered() {
            surface_hover(theme)
        } else {
            surface_fill(theme)
        };
        ui.painter().rect_filled(r, 18.0, bg);
        ui.painter().galley(
            Pos2::new(r.center().x - g.size().x * 0.5, r.center().y - g.size().y * 0.5),
            g,
            text_primary(theme),
        );
        (r, resp)
    };
    let _ = rect;
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn circle_icon_button(
    ui: &mut Ui,
    theme: &ThemeConfig,
    active: bool,
    size: f32,
    draw_icon: impl FnOnce(&egui::Painter, Pos2, f32, Color32),
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
    let bg = if active {
        let a = accent(theme);
        Color32::from_rgba_unmultiplied(a.r(), a.g(), a.b(), 65)
    } else if resp.hovered() {
        surface_hover(theme)
    } else {
        surface_fill(theme)
    };
    ui.painter().circle_filled(rect.center(), size * 0.5, bg);
    let col = if active {
        Color32::WHITE
    } else {
        text_secondary(theme)
    };
    draw_icon(ui.painter(), rect.center(), size * 0.44, col);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Smooth GPU vertex-interpolated midnight-navy gradient (ZERO banding, ZERO stacked circles!).
pub fn draw_ambient_backdrop(
    ctx: &egui::Context,
    rect: Rect,
    theme: &ThemeConfig,
    playing: bool,
    t: f64,
) {
    let painter = ctx.layer_painter(egui::LayerId::background());
    let (tl, tr, bl, br) = if theme.is_light_background() {
        (
            Color32::from_rgb(238, 243, 252),
            Color32::from_rgb(225, 234, 250),
            Color32::from_rgb(245, 247, 252),
            Color32::from_rgb(236, 240, 248),
        )
    } else {
        let base = bg_color(theme);
        let acc = accent(theme);
        let pulse = if playing {
            0.09 + 0.04 * (t * 1.4).sin() as f32
        } else {
            0.07
        };
        let blend = |c: Color32, k: f32| {
            Color32::from_rgb(
                (base.r() as f32 + (c.r() as f32 - base.r() as f32) * k).clamp(0.0, 255.0) as u8,
                (base.g() as f32 + (c.g() as f32 - base.g() as f32) * k).clamp(0.0, 255.0) as u8,
                (base.b() as f32 + (c.b() as f32 - base.b() as f32) * k).clamp(0.0, 255.0) as u8,
            )
        };
        (
            blend(Color32::from_rgb(24, 38, 66), 0.55),
            blend(acc, pulse + 0.14),
            blend(Color32::from_rgb(7, 11, 22), 0.85),
            blend(Color32::from_rgb(10, 17, 34), 0.65),
        )
    };

    let mut mesh = Mesh::default();
    mesh.vertices.push(Vertex { pos: rect.left_top(), uv: Pos2::ZERO, color: tl });
    mesh.vertices.push(Vertex { pos: rect.right_top(), uv: Pos2::ZERO, color: tr });
    mesh.vertices.push(Vertex { pos: rect.right_bottom(), uv: Pos2::ZERO, color: br });
    mesh.vertices.push(Vertex { pos: rect.left_bottom(), uv: Pos2::ZERO, color: bl });
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

/// Signature Dotify-inspired glowing halftone dot-matrix wave/heart emblem on the hero right side!
/// Reacts live to FFT beat punch when music plays.
pub fn draw_hero_dot_matrix(
    painter: &egui::Painter,
    rect: Rect,
    theme: &ThemeConfig,
    beat: f32,
    time: f64,
) {
    let acc = accent(theme);
    let cols = 26;
    let rows = 20;
    let cell = (rect.width() / cols as f32).min(rect.height() / rows as f32);
    let grid_w = cell * cols as f32;
    let grid_h = cell * rows as f32;
    let origin = Pos2::new(
        rect.center().x - grid_w * 0.5,
        rect.center().y - grid_h * 0.5,
    );

    let pulse = 1.0 + beat * 0.24;
    let drift = (time * 1.1).sin() as f32 * 0.04;

    for r in 0..rows {
        for c in 0..cols {
            let nx = ((c as f32 + 0.5) / cols as f32) * 2.0 - 1.0; // -1..1
            let ny = ((r as f32 + 0.5) / rows as f32) * 2.0 - 1.0; // -1..1

            // Organic sculpted tilted heart/wave blob silhouette (inspired by Dotify!)
            let x = nx * 1.12;
            let y = -ny * 1.15 - 0.08;
            // Smooth dual-lobe organic form
            let lobe_l = 1.0 - (((x + 0.36 + drift) / 0.56).powi(2) + ((y - 0.16) / 0.68).powi(2));
            let lobe_r = 1.0 - (((x - 0.38 - drift) / 0.50).powi(2) + ((y - 0.34) / 0.64).powi(2));
            let base = 1.0 - ((x / 0.86).powi(2) + ((y + 0.28) / 0.66).powi(2));
            let field = lobe_l.max(lobe_r).max(base) * pulse;

            // Gentle animated wave shimmer across the dots
            let shimmer = 0.84 + 0.16 * ((nx * 2.4 + ny * 1.6 + time as f32 * 2.1).sin());
            let v = (field * shimmer).clamp(0.0, 1.0);
            if v < 0.10 {
                continue;
            }
            let dot_r = cell * 0.40 * v.powf(0.65);
            let center = Pos2::new(
                origin.x + (c as f32 + 0.5) * cell,
                origin.y + (r as f32 + 0.5) * cell,
            );
            // Bright icy white core fading smoothly to accent blue/violet at the rim
            let core = v.powf(1.8);
            let col = Color32::from_rgba_unmultiplied(
                (acc.r() as f32 + (248.0 - acc.r() as f32) * core) as u8,
                (acc.g() as f32 + (250.0 - acc.g() as f32) * core) as u8,
                (acc.b() as f32 + (255.0 - acc.b() as f32) * core) as u8,
                (v * 235.0) as u8,
            );
            painter.circle_filled(center, dot_r, col);
        }
    }
}

/// Renders a Dotify-style halftone dot-matrix card artwork (procedural palette or cover-tinted).
pub fn draw_halftone_card_art(
    painter: &egui::Painter,
    rect: Rect,
    seed: usize,
    accent_c: Color32,
) {
    let base = match seed % 3 {
        0 => Color32::from_rgb(20, 26, 40),
        1 => Color32::from_rgb(18, 22, 34),
        _ => Color32::from_rgb(22, 24, 38),
    };
    painter.rect_filled(rect, 14.0, base);

    let cols = 28;
    let rows = 15;
    let cell_x = rect.width() / cols as f32;
    let cell_y = rect.height() / rows as f32;
    let max_r = cell_x.min(cell_y) * 0.44;

    let secondary = match seed % 3 {
        0 => Color32::from_rgb(240, 120, 74),
        1 => Color32::from_rgb(244, 180, 68),
        _ => Color32::from_rgb(172, 198, 255),
    };

    for r in 0..rows {
        for c in 0..cols {
            let fx = c as f32 / (cols - 1) as f32;
            let fy = r as f32 / (rows - 1) as f32;
            let s = seed as f32 * 1.7;
            let w1 = ((fx * 4.2 + s).sin() * (fy * 3.1 + s * 0.5).cos() + 1.0) * 0.5;
            let w2 = (1.0 - ((fx - 0.55).powi(2) * 3.0 + (fy - 0.45).powi(2) * 3.0)).clamp(0.0, 1.0);
            let intensity = (w1 * 0.65 + w2 * 0.55).clamp(0.08, 1.0);
            let rad = max_r * intensity;
            let center = Pos2::new(
                rect.left() + (c as f32 + 0.5) * cell_x,
                rect.top() + (r as f32 + 0.5) * cell_y,
            );
            let col = if intensity > 0.72 {
                Color32::from_rgba_unmultiplied(245, 248, 255, (intensity * 230.0) as u8)
            } else if (c + r + seed) % 5 == 0 {
                Color32::from_rgba_unmultiplied(
                    secondary.r(),
                    secondary.g(),
                    secondary.b(),
                    (intensity * 195.0) as u8,
                )
            } else if fx > 0.68 && (seed % 3 == 2) {
                Color32::from_rgba_unmultiplied(
                    accent_c.r(),
                    accent_c.g(),
                    accent_c.b(),
                    (intensity * 185.0) as u8,
                )
            } else {
                Color32::from_rgba_unmultiplied(150, 165, 195, (intensity * 165.0) as u8)
            };
            painter.circle_filled(center, rad, col);
        }
    }
}

/// Draw crisp mini 3-bar equalizer indicator.
pub fn draw_mini_eq_bars(ui: &mut Ui, color: Color32, playing: bool, time: f64) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(18.0, 16.0), egui::Sense::hover());
    let painter = ui.painter();
    for i in 0..3 {
        let phase = time * (4.2 + i as f64 * 1.1) + i as f64 * 1.7;
        let h_frac = if playing {
            (0.28 + 0.72 * ((phase.sin() * 0.5 + 0.5) as f32)).clamp(0.2, 1.0)
        } else {
            0.22
        };
        let bar_h = rect.height() * h_frac;
        let x = rect.left() + i as f32 * 6.0 + 1.0;
        let bar_rect = Rect::from_min_max(
            Pos2::new(x, rect.bottom() - bar_h),
            Pos2::new(x + 3.5, rect.bottom()),
        );
        painter.rect_filled(bar_rect, 2.0, color);
    }
}

// ============================================================
// Crisp minimalist line-vector icons (matching Dotify rail!)
// ============================================================

pub fn draw_logo_wave(painter: &egui::Painter, c: Pos2, sz: f32, col: Color32) {
    painter.circle_filled(c, sz * 0.56, Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 36));
    let stroke = Stroke::new(2.0_f32, col);
    for dy in [-3.5_f32, 0.5, 4.5] {
        let mut pts = Vec::with_capacity(12);
        for i in 0..12 {
            let t = i as f32 / 11.0;
            let x = c.x - sz * 0.34 + sz * 0.68 * t;
            let y = c.y + dy + (t * PI * 2.0 - 0.6).sin() * 2.2;
            pts.push(Pos2::new(x, y));
        }
        painter.add(Shape::line(pts, stroke));
    }
}

pub fn draw_icon_home(painter: &egui::Painter, c: Pos2, sz: f32, col: Color32) {
    let h = sz * 0.48;
    let pts = vec![
        Pos2::new(c.x, c.y - h),
        Pos2::new(c.x + h, c.y - h * 0.1),
        Pos2::new(c.x + h * 0.78, c.y - h * 0.1),
        Pos2::new(c.x + h * 0.78, c.y + h * 0.9),
        Pos2::new(c.x - h * 0.78, c.y + h * 0.9),
        Pos2::new(c.x - h * 0.78, c.y - h * 0.1),
        Pos2::new(c.x - h, c.y - h * 0.1),
    ];
    painter.add(Shape::convex_polygon(pts, col, Stroke::NONE));
}

pub fn draw_icon_wave(painter: &egui::Painter, c: Pos2, sz: f32, col: Color32) {
    let s = sz * 0.45;
    let pts = vec![
        Pos2::new(c.x - s * 0.6, c.y - s),
        Pos2::new(c.x + s * 0.95, c.y),
        Pos2::new(c.x - s * 0.6, c.y + s),
    ];
    painter.add(Shape::closed_line(pts, Stroke::new(1.7_f32, col)));
}

pub fn draw_icon_search(painter: &egui::Painter, c: Pos2, sz: f32, col: Color32) {
    let r = sz * 0.34;
    let cc = Pos2::new(c.x - sz * 0.08, c.y - sz * 0.08);
    painter.circle_stroke(cc, r, Stroke::new(1.8_f32, col));
    let dir = Vec2::new(1.0, 1.0).normalized();
    painter.line_segment(
        [cc + dir * r, cc + dir * (r + sz * 0.28)],
        Stroke::new(1.8_f32, col),
    );
}

pub fn draw_icon_library(painter: &egui::Painter, c: Pos2, sz: f32, col: Color32) {
    let w = sz * 0.46;
    let h = sz * 0.36;
    let rect = Rect::from_center_size(Pos2::new(c.x, c.y + sz * 0.05), egui::vec2(w * 2.0, h * 2.0));
    painter.rect_stroke(rect, 3.0, Stroke::new(1.7_f32, col), egui::StrokeKind::Inside);
    painter.line_segment(
        [
            Pos2::new(rect.left() + 1.0, rect.top() - 3.5),
            Pos2::new(rect.left() + w * 0.9, rect.top() - 3.5),
        ],
        Stroke::new(1.7_f32, col),
    );
}

pub fn draw_icon_downloads(painter: &egui::Painter, c: Pos2, sz: f32, col: Color32) {
    let s = sz * 0.42;
    painter.line_segment(
        [Pos2::new(c.x, c.y - s), Pos2::new(c.x, c.y + s * 0.45)],
        Stroke::new(1.8_f32, col),
    );
    painter.line_segment(
        [Pos2::new(c.x - s * 0.55, c.y - s * 0.05), Pos2::new(c.x, c.y + s * 0.5)],
        Stroke::new(1.8_f32, col),
    );
    painter.line_segment(
        [Pos2::new(c.x + s * 0.55, c.y - s * 0.05), Pos2::new(c.x, c.y + s * 0.5)],
        Stroke::new(1.8_f32, col),
    );
    painter.line_segment(
        [Pos2::new(c.x - s * 0.85, c.y + s * 0.9), Pos2::new(c.x + s * 0.85, c.y + s * 0.9)],
        Stroke::new(1.8_f32, col),
    );
}

pub fn draw_icon_settings(painter: &egui::Painter, c: Pos2, sz: f32, col: Color32) {
    let r_out = sz * 0.44;
    let r_in = sz * 0.18;
    let mut pts = Vec::with_capacity(6);
    for i in 0..6 {
        let a = i as f32 * PI / 3.0;
        pts.push(Pos2::new(c.x + a.cos() * r_out, c.y + a.sin() * r_out));
    }
    painter.add(Shape::closed_line(pts, Stroke::new(1.7_f32, col)));
    painter.circle_stroke(c, r_in, Stroke::new(1.7_f32, col));
}

pub fn draw_icon_sliders(painter: &egui::Painter, c: Pos2, sz: f32, col: Color32) {
    let w = sz * 0.55;
    let st = Stroke::new(1.6_f32, col);
    for (dy, kx) in [(-sz * 0.28, -0.25_f32), (0.0, 0.30), (sz * 0.28, -0.10)] {
        let y = c.y + dy;
        painter.line_segment([Pos2::new(c.x - w, y), Pos2::new(c.x + w, y)], st);
        painter.circle_filled(Pos2::new(c.x + w * kx, y), 2.5, col);
    }
}

pub fn draw_play_triangle(painter: &egui::Painter, c: Pos2, sz: f32, col: Color32) {
    let s = sz * 0.52;
    let pts = vec![
        Pos2::new(c.x - s * 0.65, c.y - s),
        Pos2::new(c.x + s * 0.95, c.y),
        Pos2::new(c.x - s * 0.65, c.y + s),
    ];
    painter.add(Shape::convex_polygon(pts, col, Stroke::NONE));
}

pub fn draw_pause_bars(painter: &egui::Painter, c: Pos2, sz: f32, col: Color32) {
    let h = sz * 0.52;
    let w = (sz * 0.22).max(2.5);
    painter.rect_filled(
        Rect::from_center_size(Pos2::new(c.x - w * 1.15, c.y), egui::vec2(w, h * 2.0)),
        1.5,
        col,
    );
    painter.rect_filled(
        Rect::from_center_size(Pos2::new(c.x + w * 1.15, c.y), egui::vec2(w, h * 2.0)),
        1.5,
        col,
    );
}

pub fn draw_skip_icon(painter: &egui::Painter, c: Pos2, sz: f32, col: Color32, next: bool) {
    let dir = if next { 1.0_f32 } else { -1.0_f32 };
    let s = sz * 0.42;
    let pts = vec![
        Pos2::new(c.x - s * dir, c.y - s),
        Pos2::new(c.x + s * 0.55 * dir, c.y),
        Pos2::new(c.x - s * dir, c.y + s),
    ];
    painter.add(Shape::convex_polygon(pts, col, Stroke::NONE));
    painter.line_segment(
        [
            Pos2::new(c.x + s * 0.72 * dir, c.y - s),
            Pos2::new(c.x + s * 0.72 * dir, c.y + s),
        ],
        Stroke::new(2.0_f32, col),
    );
}
