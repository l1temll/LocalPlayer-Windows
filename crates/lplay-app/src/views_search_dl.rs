use crate::state::{LplayApp, SearchScope};
use crate::theme_ui::{
    accent, accent_button, card_frame, danger_red, font_bold, font_display, font_medium,
    glass_button, offline_green, text_primary, text_secondary,
};
use egui::{RichText, Ui};
use lplay_core::{format_seconds, DownloadState, WaveMode};
use lplay_storage::format_bytes;

pub fn render_search(ui: &mut Ui, app: &mut LplayApp) {
    let theme = app.theme.clone();
    ui.add_space(6.0);
    ui.heading(RichText::new("Поиск").font(font_display(32.0)).color(text_primary(&theme)));
    ui.add_space(10.0);

    // Search box
    ui.horizontal(|ui| {
        let te = egui::TextEdit::singleline(&mut app.search_query)
            .hint_text("Артисты, песни или ссылка SoundCloud / YouTube / Spotify...")
            .desired_width((ui.available_width() - 180.0).max(240.0));
        let resp = ui.add(te);
        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            app.trigger_search();
        }
        if accent_button(ui, &theme, "Найти").clicked() {
            app.trigger_search();
        }
        if glass_button(ui, &theme, "Импорт URL").clicked() {
            app.show_import_modal = true;
            if app.search_query.starts_with("http") || app.search_query.starts_with("spotify:") {
                app.import_url = app.search_query.clone();
            }
        }
    });

    ui.add_space(8.0);
    ui.horizontal(|ui| {
        for (scope, label) in [
            (SearchScope::Library, "Медиатека"),
            (SearchScope::SoundCloud, "SoundCloud"),
            (SearchScope::YouTube, "YouTube Music"),
        ] {
            let selected = app.search_scope == scope;
            if ui
                .selectable_label(selected, RichText::new(label).strong())
                .clicked()
            {
                app.search_scope = scope;
                if !app.search_query.trim().is_empty() {
                    app.trigger_search();
                }
            }
        }
        if app.search_busy {
            ui.spinner();
            ui.label(RichText::new("Ищем...").color(text_secondary(&theme)));
        }
    });
    ui.add_space(12.0);

    egui::ScrollArea::vertical().show(ui, |ui| {
        if app.search_query.trim().is_empty() {
            // Recent queries
            if !app.settings.recent_searches.is_empty() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Недавние запросы").strong().color(text_primary(&theme)));
                    if ui.small_button("Очистить").clicked() {
                        app.settings.recent_searches.clear();
                        app.save_settings();
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    let queries = app.settings.recent_searches.clone();
                    for q in queries {
                        if glass_button(ui, &theme, &q).clicked() {
                            app.search_query = q;
                            app.trigger_search();
                        }
                    }
                });
                ui.add_space(14.0);
            }

            // Quick access 2x3 grid
            ui.label(RichText::new("Быстрый доступ").size(16.0).strong().color(text_primary(&theme)));
            ui.add_space(6.0);
            egui::Grid::new("quick_access_grid")
                .num_columns(3)
                .spacing([12.0, 12.0])
                .show(ui, |ui| {
                    if quick_tile(ui, &theme, "Моя волна", "Умный поток").clicked() {
                        app.start_wave(WaveMode::MyWave);
                    }
                    if quick_tile(ui, &theme, "Импорт плейлиста", "SC / YT / Spotify").clicked() {
                        app.show_import_modal = true;
                    }
                    if quick_tile(ui, &theme, "Перемешать всё", "Вся медиатека").clicked() {
                        app.shuffle_all_library();
                    }
                    ui.end_row();
                    if quick_tile(ui, &theme, "Забытое", "Давно не звучало").clicked() {
                        app.start_wave(WaveMode::Forgotten);
                    }
                    if quick_tile(ui, &theme, "Новое для меня", "Редкие треки").clicked() {
                        app.start_wave(WaveMode::Discovery);
                    }
                    if quick_tile(ui, &theme, "Оформление", "Темы и эффекты").clicked() {
                        app.show_customization = true;
                    }
                    ui.end_row();
                });
            return;
        }

        if app.search_scope == SearchScope::Library {
            let q = app.search_query.to_lowercase();
            let hits: Vec<_> = app
                .tracks
                .iter()
                .filter(|t| {
                    t.title.to_lowercase().contains(&q)
                        || t.artist.to_lowercase().contains(&q)
                        || t.album.to_lowercase().contains(&q)
                })
                .cloned()
                .collect();
            if hits.is_empty() {
                ui.label(RichText::new("В медиатеке ничего не найдено").color(text_secondary(&theme)));
            } else {
                for t in hits {
                    app.render_track_row(ui, &t, None);
                }
            }
        } else {
            let results = app.remote_search_results.clone();
            if let Some(err) = &app.search_error {
                ui.label(RichText::new(format!("Ошибка: {err}")).color(danger_red()));
            }
            if results.is_empty() && !app.search_busy {
                ui.label(RichText::new("Нажмите Enter или «Найти» для поиска").color(text_secondary(&theme)));
            }
            for rt in results {
                card_frame(&theme)
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&rt.title).strong().color(text_primary(&theme)));
                                ui.label(
                                    RichText::new(format!(
                                        "{}  ·  {}  ·  {}",
                                        rt.artist,
                                        format_seconds(rt.duration),
                                        if rt.source_id == "soundcloud" { "SC" } else { "YT" }
                                    ))
                                    .small()
                                    .color(text_secondary(&theme)),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if accent_button(ui, &theme, "↓ В медиатеку").clicked() {
                                    app.add_and_download_remote(rt.clone(), false);
                                }
                                if glass_button(ui, &theme, "▶").clicked() {
                                    app.add_and_download_remote(rt.clone(), true);
                                }
                            });
                        });
                    });
                ui.add_space(6.0);
            }
        }
    });
}

fn quick_tile(ui: &mut Ui, theme: &lplay_core::ThemeConfig, title: &str, sub: &str) -> egui::Response {
    let desired = egui::vec2(190.0, 68.0);
    let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click());
    let fill = if resp.hovered() {
        accent(theme).linear_multiply(0.28)
    } else {
        crate::theme_ui::surface_fill(theme)
    };
    ui.painter().rect(
        rect,
        theme.card_corner_radius * 0.75,
        fill,
        crate::theme_ui::surface_stroke(theme),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        egui::pos2(rect.left() + 14.0, rect.top() + 24.0),
        egui::Align2::LEFT_CENTER,
        title,
        font_bold(15.0),
        text_primary(theme),
    );
    ui.painter().text(
        egui::pos2(rect.left() + 14.0, rect.top() + 46.0),
        egui::Align2::LEFT_CENTER,
        sub,
        font_medium(12.0),
        text_secondary(theme),
    );
    resp
}

pub fn render_downloads(ui: &mut Ui, app: &mut LplayApp) {
    let theme = app.theme.clone();
    ui.add_space(6.0);
    ui.heading(RichText::new("Загрузки").font(font_display(32.0)).color(text_primary(&theme)));
    ui.add_space(10.0);

    let total = app.tracks.len();
    let offline = app.tracks.iter().filter(|t| t.is_available_offline()).count();
    let active: Vec<_> = app
        .tracks
        .iter()
        .filter(|t| t.download_state == DownloadState::Downloading)
        .cloned()
        .collect();
    let queued: Vec<_> = app
        .tracks
        .iter()
        .filter(|t| t.download_state == DownloadState::Queued)
        .cloned()
        .collect();
    let failed: Vec<_> = app
        .tracks
        .iter()
        .filter(|t| t.download_state == DownloadState::Failed)
        .cloned()
        .collect();

    card_frame(&theme).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(format!("{offline} из {total} треков офлайн"))
                        .size(17.0)
                        .strong()
                        .color(text_primary(&theme)),
                );
                ui.label(
                    RichText::new(format!(
                        "Музыка: {}  ·  Обложки: {}",
                        format_bytes(app.cached_music_bytes),
                        format_bytes(app.cached_artwork_bytes)
                    ))
                    .color(text_secondary(&theme)),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !failed.is_empty() && accent_button(ui, &theme, &format!("Повторить ({})", failed.len())).clicked() {
                    app.retry_failed_downloads();
                }
                if glass_button(ui, &theme, "Импорт файлов").clicked() {
                    app.pick_and_import_files();
                }
                if glass_button(ui, &theme, "Импорт папки").clicked() {
                    app.pick_and_import_folder();
                }
            });
        });
        ui.add_space(8.0);
        let frac = if total > 0 {
            offline as f32 / total as f32
        } else {
            0.0
        };
        ui.add(egui::ProgressBar::new(frac).fill(offline_green()));
    });

    ui.add_space(12.0);
    egui::ScrollArea::vertical().show(ui, |ui| {
        if !active.is_empty() {
            ui.label(RichText::new("Скачиваются сейчас").strong().color(text_primary(&theme)));
            for t in &active {
                let p = app.downloads.progress.get(&t.id).unwrap_or(0.0);
                card_frame(&theme)
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.label(RichText::new(format!("{} — {}", t.display_artist(), t.display_title())).color(text_primary(&theme)));
                        ui.add(egui::ProgressBar::new(p).show_percentage());
                    });
                ui.add_space(4.0);
            }
            ui.add_space(8.0);
        }
        if !queued.is_empty() {
            ui.label(RichText::new(format!("В очереди ({})", queued.len())).strong().color(text_primary(&theme)));
            for t in queued.iter().take(60) {
                ui.label(
                    RichText::new(format!("⏳  {} — {}", t.display_artist(), t.display_title()))
                        .color(text_secondary(&theme)),
                );
            }
            ui.add_space(8.0);
        }
        if !failed.is_empty() {
            ui.label(RichText::new(format!("Ошибки ({})", failed.len())).strong().color(danger_red()));
            for t in &failed {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "⚠ {} — {} ({})",
                            t.display_artist(),
                            t.display_title(),
                            t.download_error.as_deref().unwrap_or("ошибка")
                        ))
                        .color(text_secondary(&theme)),
                    );
                    if ui.small_button("Повторить").clicked() {
                        app.enqueue_download(&t.id);
                    }
                });
            }
        }
        if active.is_empty() && queued.is_empty() && failed.is_empty() {
            ui.label(
                RichText::new("Очередь загрузок пуста. Перетащите аудиофайлы прямо в окно или найдите музыку в «Поиске».")
                    .color(text_secondary(&theme)),
            );
        }
    });
}
