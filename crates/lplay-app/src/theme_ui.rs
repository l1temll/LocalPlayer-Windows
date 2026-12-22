use egui::{Color32, FontData, FontDefinitions, FontFamily, RichText, Stroke, Ui};
use lplay_core::{parse_hex_rgb, AppFontDesign, CardSurfaceStyle, ThemeConfig};
use std::sync::Arc;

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
        Color32::from_rgb(20, 20, 28)
    } else {
        Color32::from_rgb(245, 244, 250)
    }
}

pub fn text_secondary(theme: &ThemeConfig) -> Color32 {
    if theme.is_light_background() {
        Color32::from_rgb(95, 92, 112)
    } else {
        Color32::from_rgb(150, 147, 165)
    }
}

pub fn offline_green() -> Color32 {
    Color32::from_rgb(48, 214, 117)
}

pub fn danger_red() -> Color32 {
    Color32::from_rgb(255, 69, 84)
}

pub fn on_accent(theme: &ThemeConfig) -> Color32 {
    if theme.on_accent_is_dark() {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}

pub fn surface_fill(theme: &ThemeConfig) -> Color32 {
    match theme.card_style {
        CardSurfaceStyle::AppleElevated => elevated(theme),
        CardSurfaceStyle::UltraThinGlass => {
            let a = (theme.surface_opacity.clamp(0.03, 0.45) * 255.0) as u8;
            if theme.is_light_background() {
                Color32::from_rgba_unmultiplied(255, 255, 255, a.max(180))
            } else {
                Color32::from_rgba_unmultiplied(24, 24, 34, a.max(135))
            }
        }
        CardSurfaceStyle::Bordered => elevated(theme),
        CardSurfaceStyle::Flat => {
            if theme.is_light_background() {
                Color32::from_rgba_unmultiplied(0, 0, 0, 10)
            } else {
                Color32::from_rgba_unmultiplied(255, 255, 255, 10)
            }
        }
    }
}

pub fn surface_stroke(theme: &ThemeConfig) -> Stroke {
    let a = (theme.border_opacity.clamp(0.0, 0.4) * 255.0) as u8;
    let c = if theme.is_light_background() {
        Color32::from_rgba_unmultiplied(0, 0, 0, a)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, a)
    };
    Stroke::new(1.0_f32, c)
}

pub fn card_frame(theme: &ThemeConfig) -> egui::Frame {
    egui::Frame::new()
        .fill(surface_fill(theme))
        .stroke(surface_stroke(theme))
        .corner_radius(egui::CornerRadius::same(theme.card_corner_radius as u8))
        .inner_margin(egui::Margin::same(14))
}

pub fn install_windows_fonts(ctx: &egui::Context, design: AppFontDesign) {
    let mut fonts = FontDefinitions::default();
    let candidates: &[&str] = match design {
        AppFontDesign::SegoeUi => &[
            r"C:\Windows\Fonts\SegUIVar.ttf",
            r"C:\Windows\Fonts\segoeui.ttf",
        ],
        AppFontDesign::Rounded => &[
            r"C:\Windows\Fonts\segoeui.ttf",
            r"C:\Windows\Fonts\arial.ttf",
        ],
        AppFontDesign::Monospaced => &[
            r"C:\Windows\Fonts\CascadiaMono.ttf",
            r"C:\Windows\Fonts\consola.ttf",
        ],
    };

    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("win_primary".to_owned(), Arc::new(FontData::from_owned(bytes)));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "win_primary".to_owned());
            break;
        }
    }

    for path in [
        r"C:\Windows\Fonts\CascadiaMono.ttf",
        r"C:\Windows\Fonts\consola.ttf",
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("win_mono".to_owned(), Arc::new(FontData::from_owned(bytes)));
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .insert(0, "win_mono".to_owned());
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
    let elev = elevated(theme);
    let acc = accent(theme);
    visuals.panel_fill = bg;
    visuals.window_fill = elev;
    visuals.extreme_bg_color = bg;
    visuals.faint_bg_color = surface_fill(theme);
    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(acc.r(), acc.g(), acc.b(), 95);
    visuals.selection.stroke = Stroke::new(1.0_f32, acc);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, acc.linear_multiply(0.7));
    visuals.widgets.active.bg_fill = acc;
    visuals.widgets.inactive.corner_radius =
        egui::CornerRadius::same((theme.card_corner_radius * 0.55).clamp(4.0, 14.0) as u8);
    visuals.widgets.hovered.corner_radius = visuals.widgets.inactive.corner_radius;
    visuals.widgets.active.corner_radius = visuals.widgets.inactive.corner_radius;
    visuals.window_corner_radius = egui::CornerRadius::same(theme.card_corner_radius as u8);
    ctx.set_visuals(visuals);
}

pub fn accent_button(ui: &mut Ui, theme: &ThemeConfig, label: &str) -> egui::Response {
    let btn = egui::Button::new(RichText::new(label).color(on_accent(theme)).strong())
        .fill(accent(theme))
        .corner_radius(egui::CornerRadius::same(18))
        .min_size(egui::vec2(0.0, 34.0));
    ui.add(btn)
}

pub fn glass_button(ui: &mut Ui, theme: &ThemeConfig, label: &str) -> egui::Response {
    let btn = egui::Button::new(RichText::new(label).color(text_primary(theme)))
        .fill(surface_fill(theme))
        .stroke(surface_stroke(theme))
        .corner_radius(egui::CornerRadius::same(18))
        .min_size(egui::vec2(0.0, 34.0));
    ui.add(btn)
}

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
        let bar_rect = egui::Rect::from_min_max(
            egui::pos2(x, rect.bottom() - bar_h),
            egui::pos2(x + 3.5, rect.bottom()),
        );
        painter.rect_filled(bar_rect, 2.0, color);
    }
}

pub fn draw_ambient_backdrop(ctx: &egui::Context, rect: egui::Rect, theme: &ThemeConfig, playing: bool, t: f64) {
    let painter = ctx.layer_painter(egui::LayerId::background());
    painter.rect_filled(rect, 0.0, bg_color(theme));
    if theme.is_light_background() {
        return;
    }
    let acc = accent(theme);
    let pulse = if playing {
        0.82 + 0.18 * (t * 1.8).sin() as f32
    } else {
        0.65
    };
    let center1 = egui::pos2(rect.right() - rect.width() * 0.14, rect.top() + rect.height() * 0.16);
    let center2 = egui::pos2(rect.right() - rect.width() * 0.25, rect.top() + rect.height() * 0.42);
    for step in (0..8).rev() {
        let frac = (step + 1) as f32 / 8.0;
        let r1 = 360.0 * frac * (0.95 + 0.08 * pulse);
        let a1 = ((1.0 - frac) * 18.0 * pulse) as u8;
        painter.circle_filled(center1, r1, Color32::from_rgba_unmultiplied(acc.r(), acc.g(), acc.b(), a1));

        let r2 = 280.0 * frac;
        let a2 = ((1.0 - frac) * 11.0 * pulse) as u8;
        painter.circle_filled(center2, r2, Color32::from_rgba_unmultiplied(49, 46, 129, a2));
    }
}
