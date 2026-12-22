use crate::state::LplayApp;
use crate::theme_ui::{
    accent_button, card_frame, danger_red, font_display, glass_button, hex_color, text_primary,
    text_secondary,
};
use egui::{RichText, Ui};
use lplay_core::{
    AppFontDesign, ArtworkStageStyle, AudioQualityTier, CardSurfaceStyle, GlowColorSource,
    MiniPlayerStyle, NowPlayingBackdropStyle, RowDensity, StreamingQualityMode, ThemeConfig,
    ThemePreset, ACCENT_SWATCHES, BG_SWATCHES,
};
use lplay_storage::{
    format_bytes, save_secret, SECRET_SPOTIFY_CLIENT_ID, SECRET_SPOTIFY_CLIENT_SECRET,
    SECRET_SPOTIFY_SP_DC, SECRET_YOUTUBE_COOKIE, SECRET_YOUTUBE_PO_TOKEN,
};

pub fn render_settings(ui: &mut Ui, app: &mut LplayApp) {
    let theme = app.theme.clone();
    ui.add_space(6.0);
    ui.heading(RichText::new("Настройки").font(font_display(32.0)).color(text_primary(&theme)));
    ui.add_space(10.0);

    egui::ScrollArea::vertical().show(ui, |ui| {
        // 1. Внешний вид
        card_frame(&theme).show(ui, |ui| {
            ui.label(RichText::new("Внешний вид и интерфейс").size(16.0).strong().color(text_primary(&theme)));
            ui.add_space(4.0);
            if accent_button(ui, &theme, "Открыть конструктор интерфейса").clicked() {
                app.show_customization = true;
            }
        });
        ui.add_space(8.0);

        // 2. Звук и эффекты
        card_frame(&theme).show(ui, |ui| {
            ui.label(RichText::new("Звук и эффекты").size(16.0).strong().color(text_primary(&theme)));
            ui.horizontal(|ui| {
                ui.label(format!("Пресет EQ: {}", app.eq.preset.label()));
                if glass_button(ui, &theme, "Эквалайзер и эффекты").clicked() {
                    app.show_eq_modal = true;
                }
            });
            ui.label(
                RichText::new(format!("Устройство вывода: {}", app.engine.device_name()))
                    .small()
                    .color(text_secondary(&theme)),
            );
            let mut sc_changed = false;
            if ui
                .checkbox(&mut app.settings.sound_check_enabled, "Нормализация громкости (Sound Check −15 dBFS)")
                .changed()
            {
                sc_changed = true;
            }
            if ui
                .checkbox(&mut app.settings.crossfade_enabled, "Плавные переходы (Crossfade)")
                .changed()
            {
                app.save_settings();
            }
            if app.settings.crossfade_enabled
                && ui
                    .add(egui::Slider::new(&mut app.settings.crossfade_seconds, 1.0..=10.0).text("Длительность (сек)"))
                    .changed()
            {
                app.save_settings();
            }
            if sc_changed {
                app.save_settings();
                app.apply_sound_check_for_current();
            }
        });
        ui.add_space(8.0);

        // 3. Качество аудио
        card_frame(&theme).show(ui, |ui| {
            ui.label(RichText::new("Качество аудио").size(16.0).strong().color(text_primary(&theme)));
            ui.horizontal(|ui| {
                ui.label("Качество скачивания:");
                for t in AudioQualityTier::ALL {
                    if ui.selectable_label(app.quality.download_quality == t, t.label()).clicked() {
                        app.quality.download_quality = t;
                        app.save_quality();
                    }
                }
            });
            if ui
                .checkbox(
                    &mut app.quality.depend_stream_quality_on_settings,
                    "Отдельное качество для потока",
                )
                .changed()
            {
                app.save_quality();
            }
            if app.quality.depend_stream_quality_on_settings {
                ui.horizontal_wrapped(|ui| {
                    for m in StreamingQualityMode::ALL {
                        if ui.selectable_label(app.quality.streaming_mode == m, m.label()).clicked() {
                            app.quality.streaming_mode = m;
                            app.save_quality();
                        }
                    }
                });
            }
        });
        ui.add_space(8.0);

        // 4. Загрузки и «Моя волна»
        card_frame(&theme).show(ui, |ui| {
            ui.label(RichText::new("Загрузки и «Моя волна»").size(16.0).strong().color(text_primary(&theme)));
            let mut ch = false;
            ch |= ui
                .add(egui::Slider::new(&mut app.settings.max_concurrent_downloads, 1..=4).text("Параллельных загрузок"))
                .changed();
            ch |= ui
                .checkbox(&mut app.settings.auto_download_favorites, "Автоматически скачивать избранное")
                .changed();
            ch |= ui
                .checkbox(&mut app.settings.online_discovery_enabled, "Подмешивать похожие треки из сети в волну")
                .changed();
            ch |= ui
                .checkbox(&mut app.settings.auto_offline_poor_network, "Авто-офлайн при слабой сети")
                .changed();
            if ch {
                app.save_settings();
            }
        });
        ui.add_space(8.0);

        // 5. Хранилище
        card_frame(&theme).show(ui, |ui| {
            ui.label(RichText::new("Хранилище и целостность").size(16.0).strong().color(text_primary(&theme)));
            ui.label(format!(
                "Папка данных: {}",
                app.storage.root_dir.to_string_lossy()
            ));
            ui.label(format!(
                "Музыка: {}  ·  Обложки: {}",
                format_bytes(app.cached_music_bytes),
                format_bytes(app.cached_artwork_bytes)
            ));
            ui.horizontal(|ui| {
                if glass_button(ui, &theme, "Открыть папку данных").clicked() {
                    let _ = open::that(&app.storage.root_dir);
                }
                if glass_button(ui, &theme, "Очистить сироты").clicked() {
                    app.cleanup_orphaned_storage();
                }
            });
        });
        ui.add_space(8.0);

        // 6. Парсеры (YouTube / Credential Manager)
        card_frame(&theme).show(ui, |ui| {
            ui.label(RichText::new("Настройки парсеров (Windows Credential Manager)").size(16.0).strong().color(text_primary(&theme)));
            let mut reg = app.extractor_config.youtube_region.clone().unwrap_or_else(|| "US".into());
            if ui.add(egui::TextEdit::singleline(&mut reg).hint_text("Регион YouTube (gl), напр. US")).changed() {
                app.extractor_config.youtube_region = Some(reg);
                let _ = app.storage.save_extractor_config(&app.extractor_config);
            }
            ui.add(egui::TextEdit::singleline(&mut app.input_yt_cookie).password(true).hint_text("YouTube Cookie"));
            ui.add(egui::TextEdit::singleline(&mut app.input_yt_po_token).password(true).hint_text("YouTube PO Token"));
            if glass_button(ui, &theme, "Сохранить ключи YouTube").clicked() {
                let _ = save_secret(SECRET_YOUTUBE_COOKIE, &app.input_yt_cookie);
                let _ = save_secret(SECRET_YOUTUBE_PO_TOKEN, &app.input_yt_po_token);
                app.refresh_providers();
                app.toast("Ключи YouTube сохранены в Credential Manager");
            }
        });
        ui.add_space(8.0);

        // 7. Spotify Import Keys
        card_frame(&theme).show(ui, |ui| {
            ui.label(RichText::new("Импорт Spotify 400+ треков").size(16.0).strong().color(text_primary(&theme)));
            ui.add(egui::TextEdit::singleline(&mut app.input_sp_client_id).hint_text("Spotify Client ID"));
            ui.add(egui::TextEdit::singleline(&mut app.input_sp_client_secret).password(true).hint_text("Spotify Client Secret"));
            ui.add(egui::TextEdit::singleline(&mut app.input_sp_sp_dc).password(true).hint_text("Spotify sp_dc Cookie"));
            if glass_button(ui, &theme, "Сохранить ключи Spotify").clicked() {
                let _ = save_secret(SECRET_SPOTIFY_CLIENT_ID, &app.input_sp_client_id);
                let _ = save_secret(SECRET_SPOTIFY_CLIENT_SECRET, &app.input_sp_client_secret);
                let _ = save_secret(SECRET_SPOTIFY_SP_DC, &app.input_sp_sp_dc);
                app.toast("Ключи Spotify сохранены в Credential Manager");
            }
        });
        ui.add_space(8.0);

        // 8. Бэкап и история
        card_frame(&theme).show(ui, |ui| {
            ui.label(RichText::new("Рекомендации и резервная копия (JSON, совместимо с iOS)").size(16.0).strong().color(text_primary(&theme)));
            ui.horizontal(|ui| {
                if accent_button(ui, &theme, "Экспортировать JSON").clicked() {
                    app.export_backup_dialog();
                }
                if glass_button(ui, &theme, "Восстановить из JSON").clicked() {
                    app.import_backup_dialog();
                }
                if ui.button(RichText::new("Сбросить историю").color(danger_red())).clicked() {
                    let _ = app.db.clear_listening_history();
                    app.reload_library();
                    app.toast("История прослушиваний и «Моя волна» сброшены");
                }
            });
        });
        ui.add_space(8.0);

        // 9. О приложении
        card_frame(&theme).show(ui, |ui| {
            ui.label(RichText::new("Приложение").size(16.0).strong().color(text_primary(&theme)));
            ui.label(RichText::new("lplay v1.0.0 — Rust + wgpu (без Chromium и удалённых серверов)").color(text_secondary(&theme)));
        });
    });
}

pub fn render_customization_modal(ctx: &egui::Context, app: &mut LplayApp) {
    if !app.show_customization {
        return;
    }
    let mut open = app.show_customization;
    let mut changed = false;
    let mut font_changed = false;

    egui::Window::new("Конструктор интерфейса lplay")
        .open(&mut open)
        .default_size([620.0, 580.0])
        .show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                // 1. Presets
                ui.label(RichText::new("1. Готовые темы в 1 клик").strong());
                ui.horizontal_wrapped(|ui| {
                    for p in ThemePreset::ALL {
                        let sel = app.theme.preset == p;
                        if ui.selectable_label(sel, p.label()).clicked() {
                            app.theme = p.config();
                            changed = true;
                            font_changed = true;
                        }
                    }
                });
                ui.separator();

                // 2. Colors
                ui.label(RichText::new("2. Цвета и палитра").strong());
                ui.horizontal_wrapped(|ui| {
                    for (name, hex) in ACCENT_SWATCHES {
                        let col = hex_color(hex, 255);
                        if ui.add(egui::Button::new(RichText::new(name).small().color(egui::Color32::WHITE)).fill(col)).clicked() {
                            app.theme.accent_hex = hex.to_string();
                            changed = true;
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    for (name, hex) in BG_SWATCHES {
                        let col = hex_color(hex, 255);
                        if ui.add(egui::Button::new(RichText::new(name).small().color(egui::Color32::WHITE)).fill(col)).clicked() {
                            app.theme.background_hex = hex.to_string();
                            changed = true;
                        }
                    }
                });
                ui.separator();

                // 3. Surfaces & typography
                ui.label(RichText::new("3. Поверхности и шрифты").strong());
                ui.horizontal_wrapped(|ui| {
                    for s in CardSurfaceStyle::ALL {
                        if ui.selectable_label(app.theme.card_style == s, s.label()).clicked() {
                            app.theme.card_style = s;
                            changed = true;
                        }
                    }
                });
                changed |= ui.add(egui::Slider::new(&mut app.theme.card_corner_radius, 4.0..=28.0).text("Скругление карточек")).changed();
                changed |= ui.add(egui::Slider::new(&mut app.theme.border_opacity, 0.0..=0.35).text("Яркость обводки")).changed();
                ui.horizontal(|ui| {
                    ui.label("Шрифт:");
                    for f in AppFontDesign::ALL {
                        if ui.selectable_label(app.theme.font_design == f, f.label()).clicked() {
                            app.theme.font_design = f;
                            changed = true;
                            font_changed = true;
                        }
                    }
                });
                ui.separator();

                // 4. Rows
                ui.label(RichText::new("4. Списки треков").strong());
                ui.horizontal(|ui| {
                    for d in RowDensity::ALL {
                        if ui.selectable_label(app.theme.row_density == d, d.label()).clicked() {
                            app.theme.row_density = d;
                            changed = true;
                        }
                    }
                });
                changed |= ui.checkbox(&mut app.theme.show_row_artwork, "Обложки в списке").changed();
                changed |= ui.checkbox(&mut app.theme.show_source_badge, "Бейдж источника (SC/YT)").changed();
                changed |= ui.checkbox(&mut app.theme.show_offline_icon, "Иконка офлайна").changed();
                changed |= ui.checkbox(&mut app.theme.show_duration, "Длительность").changed();
                ui.separator();

                // 5. Mini player
                ui.label(RichText::new("5. Мини-плеер").strong());
                ui.horizontal(|ui| {
                    for m in MiniPlayerStyle::ALL {
                        if ui.selectable_label(app.theme.mini_player_style == m, m.label()).clicked() {
                            app.theme.mini_player_style = m;
                            changed = true;
                        }
                    }
                });
                changed |= ui.checkbox(&mut app.theme.mini_player_progress, "Полоска прогресса снизу").changed();
                changed |= ui.checkbox(&mut app.theme.mini_player_next_btn, "Кнопка «Следующий трек»").changed();
                ui.separator();

                // 6. Now Playing & Glow
                ui.label(RichText::new("6. Экран «Сейчас играет» и свечение").strong());
                changed |= ui.checkbox(&mut app.theme.show_cover_glow, "Свечение за обложкой").changed();
                changed |= ui.checkbox(&mut app.theme.cover_glow_pulse, "Пульсация под бит (FFT)").changed();
                changed |= ui.checkbox(&mut app.theme.cover_border_equalizer, "Эквалайзер в обводке обложки").changed();
                changed |= ui.add(egui::Slider::new(&mut app.theme.cover_glow_intensity, 0.2..=1.8).text("Яркость свечения")).changed();
                changed |= ui.add(egui::Slider::new(&mut app.theme.cover_glow_spread, 0.5..=1.6).text("Размах ореола")).changed();
                changed |= ui.add(egui::Slider::new(&mut app.theme.pulse_sensitivity, 0.3..=2.0).text("Чувствительность пульса")).changed();
                ui.horizontal_wrapped(|ui| {
                    ui.label("Источник цвета:");
                    for g in GlowColorSource::ALL {
                        if ui.selectable_label(app.theme.glow_color_source == g, g.label()).clicked() {
                            app.theme.glow_color_source = g;
                            changed = true;
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label("Фон:");
                    for b in NowPlayingBackdropStyle::ALL {
                        if ui.selectable_label(app.theme.now_playing_backdrop == b, b.label()).clicked() {
                            app.theme.now_playing_backdrop = b;
                            changed = true;
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label("Обложка:");
                    for s in ArtworkStageStyle::ALL {
                        if ui.selectable_label(app.theme.artwork_stage_style == s, s.label()).clicked() {
                            app.theme.artwork_stage_style = s;
                            changed = true;
                        }
                    }
                });
                changed |= ui.add(egui::Slider::new(&mut app.theme.large_artwork_corner_radius, 8.0..=30.0).text("Скругление большой обложки")).changed();
                changed |= ui.checkbox(&mut app.theme.animate_artwork_scale_on_pause, "Сжимать обложку на паузе").changed();
                changed |= ui.checkbox(&mut app.theme.show_volume_bar, "Ползунок громкости").changed();
                changed |= ui.checkbox(&mut app.theme.show_feedback_buttons, "Кнопки Нравится / Не нравится").changed();
                changed |= ui.checkbox(&mut app.theme.show_quality_badge, "Бейдж качества").changed();
                ui.separator();

                // 7. JSON export / import
                ui.label(RichText::new("7. Перенос темы (JSON)").strong());
                ui.horizontal(|ui| {
                    if ui.button("Скопировать JSON").clicked() {
                        if let Ok(mut cb) = arboard::Clipboard::new() {
                            let _ = cb.set_text(app.theme.export_json());
                            app.toast("JSON темы скопирован");
                        }
                    }
                    if ui.button("Вставить JSON").clicked() {
                        if let Ok(mut cb) = arboard::Clipboard::new() {
                            if let Ok(txt) = cb.get_text() {
                                if let Ok(parsed) = ThemeConfig::import_json(&txt) {
                                    app.theme = parsed;
                                    changed = true;
                                    font_changed = true;
                                    app.toast("Тема импортирована");
                                } else {
                                    app.toast("Некорректный JSON темы");
                                }
                            }
                        }
                    }
                    if ui.button("Сброс (Liquid Glass)").clicked() {
                        app.theme = ThemePreset::LiquidGlass.config();
                        changed = true;
                        font_changed = true;
                    }
                });
            });
        });

    if font_changed {
        crate::theme_ui::install_windows_fonts(ctx, app.theme.font_design);
    }
    if changed {
        crate::theme_ui::apply_egui_theme(ctx, &app.theme);
        let _ = app.storage.save_theme(&app.theme);
    }
    app.show_customization = open;
}
