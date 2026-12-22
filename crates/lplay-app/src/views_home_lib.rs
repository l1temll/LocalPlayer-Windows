use crate::state::{LibraryRoute, LplayApp};
use crate::theme_ui::{
    accent, accent_button, circle_icon_button, draw_halftone_card_art, draw_hero_dot_matrix,
    draw_icon_sliders, font_bold, font_display, font_medium, font_semibold, glass_button,
    offline_green, pill_primary_white, surface_fill, surface_hover, text_muted, text_primary,
    text_secondary,
};
use chrono::Timelike;
use egui::{Color32, Pos2, Rect, RichText, Ui};
use lplay_core::{AppTabId, LibraryCategoryId, SmartPlaylistKind, WaveMode};

fn greeting_pair() -> (&'static str, &'static str, &'static str) {
    let hour = chrono::Local::now().hour();
    let g = match hour {
        5..=11 => "Доброе утро,",
        12..=17 => "Добрый день,",
        18..=22 => "Добрый вечер,",
        _ => "Доброй ночи,",
    };
    (g, "это для", "вас")
}

pub fn render_home(ui: &mut Ui, app: &mut LplayApp) {
    let theme = app.theme.clone();
    let time = ui.input(|i| i.time);
    let playing = app.is_playing();
    let beat = if playing {
        app.engine
            .beat_store
            .snapshot(app.engine.output_latency_sec())
            .beat_punch
    } else {
        0.0
    };

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add_space(6.0);

            // =====================================================
            // Dotify-style Hero: Giant two-tone typography + Dot-Matrix graphic
            // =====================================================
            let avail_w = ui.available_width();
            let hero_h = 250.0;
            let (hero_rect, _) =
                ui.allocate_exact_size(egui::vec2(avail_w, hero_h), egui::Sense::hover());

            // Right side: glowing animated halftone wave/heart emblem
            let matrix_rect = Rect::from_min_max(
                Pos2::new(hero_rect.right() - (hero_rect.width() * 0.44).min(380.0), hero_rect.top() - 8.0),
                Pos2::new(hero_rect.right() - 10.0, hero_rect.bottom() + 10.0),
            );
            draw_hero_dot_matrix(ui.painter(), matrix_rect, &theme, beat, time);

            // Left side: bold greeting + subtitle + pure white Play pill + sliders circle
            let left_rect = Rect::from_min_max(
                Pos2::new(hero_rect.left() + 4.0, hero_rect.top() + 16.0),
                Pos2::new(matrix_rect.left() + 20.0, hero_rect.bottom()),
            );
            let mut left_ui = ui.new_child(egui::UiBuilder::new().max_rect(left_rect));
            let (g1, g2, g3) = greeting_pair();
            left_ui.label(
                RichText::new(g1)
                    .font(font_display(48.0))
                    .color(text_primary(&theme)),
            );
            left_ui.add_space(-8.0);
            left_ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                ui.label(
                    RichText::new(g2)
                        .font(font_display(48.0))
                        .color(text_primary(&theme)),
                );
                ui.label(
                    RichText::new(g3)
                        .font(font_display(48.0))
                        .color(text_muted(&theme)),
                );
            });
            left_ui.add_space(4.0);
            let track_info = if app.tracks.is_empty() {
                "Мой вкус  ·  добавьте треки или плейлист".to_string()
            } else {
                format!("Моя волна  ·  {} треков в медиатеке", app.tracks.len())
            };
            left_ui.label(
                RichText::new(track_info)
                    .font(font_medium(15.5))
                    .color(text_secondary(&theme)),
            );
            left_ui.add_space(20.0);
            left_ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                if pill_primary_white(ui, "Слушать", true).clicked() {
                    if app.tracks.is_empty() {
                        app.show_import_modal = true;
                    } else {
                        app.start_wave(WaveMode::MyWave);
                    }
                }
                if circle_icon_button(ui, &theme, app.settings.wave_more_discovery, 42.0, draw_icon_sliders)
                    .on_hover_text("Больше нового в волне / Эквалайзер")
                    .clicked()
                {
                    app.show_eq_modal = true;
                }
                if glass_button(ui, &theme, "Импорт URL").clicked() {
                    app.show_import_modal = true;
                }
                if glass_button(ui, &theme, "Добавить файлы").clicked() {
                    app.pick_and_import_files();
                }
            });

            ui.add_space(18.0);

            // =====================================================
            // 3 Featured Halftone Cards (Для вас / Открытия / Забытое)
            // =====================================================
            let gap = 18.0;
            let card_w = ((avail_w - gap * 2.0) / 3.0).clamp(210.0, 320.0);
            let art_h = (card_w * 0.60).clamp(124.0, 180.0);

            let top_artists: Vec<String> = app
                .artist_names_top(4)
                .into_iter()
                .map(|(_, n, _)| n)
                .collect();
            let sub_default = if top_artists.is_empty() {
                "Импортируйте музыку или вставьте ссылку Spotify".to_string()
            } else {
                top_artists.join(", ")
            };

            let featured = [
                ("Для вас", sub_default.as_str(), WaveMode::MyWave, 0usize),
                ("Открытия", "Редко звучащие и новые треки", WaveMode::Discovery, 1usize),
                ("Забытое", "Любимое, что давно не включали", WaveMode::Forgotten, 2usize),
            ];

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (title, sub, mode, seed) in featured {
                    let (card_rect, resp) = ui.allocate_exact_size(
                        egui::vec2(card_w, art_h + 54.0),
                        egui::Sense::click(),
                    );
                    let art_rect = Rect::from_min_size(card_rect.min, egui::vec2(card_w, art_h));
                    draw_halftone_card_art(ui.painter(), art_rect, seed, accent(&theme));
                    if resp.hovered() {
                        ui.painter().rect_filled(
                            art_rect,
                            14.0,
                            Color32::from_rgba_unmultiplied(255, 255, 255, 18),
                        );
                    }
                    ui.painter().text(
                        Pos2::new(card_rect.left() + 2.0, art_rect.bottom() + 18.0),
                        egui::Align2::LEFT_CENTER,
                        title,
                        font_bold(15.5),
                        text_primary(&theme),
                    );
                    ui.painter().text(
                        Pos2::new(card_rect.left() + 2.0, art_rect.bottom() + 38.0),
                        egui::Align2::LEFT_CENTER,
                        truncate_str(sub, 34),
                        font_medium(12.5),
                        text_secondary(&theme),
                    );
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        if app.tracks.is_empty() {
                            app.show_import_modal = true;
                        } else {
                            app.start_wave(mode);
                        }
                    }
                }
            });

            ui.add_space(28.0);

            // =====================================================
            // Shelf: Релизы / Недавно добавленные (square clean covers!)
            // =====================================================
            if !app.tracks.is_empty() {
                ui.label(
                    RichText::new("Недавно добавленные")
                        .font(font_bold(22.0))
                        .color(text_primary(&theme)),
                );
                ui.add_space(12.0);
                egui::ScrollArea::horizontal()
                    .id_salt("home_recent_shelf")
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 16.0;
                            let items: Vec<_> = app.tracks.iter().take(12).cloned().collect();
                            for t in items {
                                let sz = 148.0;
                                let (r, resp) = ui.allocate_exact_size(
                                    egui::vec2(sz, sz + 48.0),
                                    egui::Sense::click(),
                                );
                                let art_r = Rect::from_min_size(r.min, egui::vec2(sz, sz));
                                app.draw_track_artwork(ui, art_r, &t, 12.0);
                                ui.painter().text(
                                    Pos2::new(r.left(), art_r.bottom() + 16.0),
                                    egui::Align2::LEFT_CENTER,
                                    truncate_str(t.display_title(), 17),
                                    font_semibold(13.5),
                                    text_primary(&theme),
                                );
                                ui.painter().text(
                                    Pos2::new(r.left(), art_r.bottom() + 34.0),
                                    egui::Align2::LEFT_CENTER,
                                    truncate_str(t.display_artist(), 19),
                                    font_medium(12.0),
                                    text_secondary(&theme),
                                );
                                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    app.play_track_list(vec![t], 0);
                                }
                            }
                        });
                    });
                ui.add_space(26.0);
            }

            // =====================================================
            // Shelf: Ваши плейлисты & Умные плейлисты
            // =====================================================
            ui.label(
                RichText::new("Умные плейлисты")
                    .font(font_bold(22.0))
                    .color(text_primary(&theme)),
            );
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(10.0, 10.0);
                for kind in SmartPlaylistKind::ALL {
                    let count = app.smart_playlist_tracks(kind).len();
                    let label = format!("{}  ·  {count}", kind.title());
                    if glass_button(ui, &theme, &label).clicked() {
                        app.active_tab = AppTabId::Library;
                        app.library_route = LibraryRoute::SmartPlaylist(kind);
                    }
                }
            });

            if !app.playlists.is_empty() {
                ui.add_space(24.0);
                ui.label(
                    RichText::new("Ваши плейлисты")
                        .font(font_bold(22.0))
                        .color(text_primary(&theme)),
                );
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    let pls = app.playlists.clone();
                    for p in pls {
                        let (r, resp) = ui.allocate_exact_size(egui::vec2(210.0, 62.0), egui::Sense::click());
                        let fill = if resp.hovered() {
                            surface_hover(&theme)
                        } else {
                            surface_fill(&theme)
                        };
                        ui.painter().rect_filled(r, 12.0, fill);
                        ui.painter().text(
                            Pos2::new(r.left() + 14.0, r.top() + 23.0),
                            egui::Align2::LEFT_CENTER,
                            truncate_str(&p.title, 20),
                            font_semibold(14.0),
                            text_primary(&theme),
                        );
                        ui.painter().text(
                            Pos2::new(r.left() + 14.0, r.top() + 43.0),
                            egui::Align2::LEFT_CENTER,
                            format!("{} треков  ·  {} офлайн", p.track_count, p.offline_count),
                            font_medium(12.0),
                            text_secondary(&theme),
                        );
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            app.active_tab = AppTabId::Library;
                            app.library_route = LibraryRoute::Playlist(p.id);
                        }
                    }
                });
            }

            ui.add_space(24.0);
        });
}

pub fn render_library(ui: &mut Ui, app: &mut LplayApp) {
    let theme = app.theme.clone();
    let route = app.library_route.clone();

    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if route != LibraryRoute::Root && glass_button(ui, &theme, "← Назад").clicked() {
            app.library_route = LibraryRoute::Root;
        }
        let title = match &route {
            LibraryRoute::Root => "Медиатека".to_string(),
            LibraryRoute::Playlists => "Плейлисты".to_string(),
            LibraryRoute::Artists => "Артисты".to_string(),
            LibraryRoute::Albums => "Альбомы".to_string(),
            LibraryRoute::AllTracks => "Все треки".to_string(),
            LibraryRoute::Downloaded => "Загрузки".to_string(),
            LibraryRoute::Favorites => "Избранное".to_string(),
            LibraryRoute::SmartPlaylist(k) => k.title().to_string(),
            LibraryRoute::Playlist(id) => app
                .playlists
                .iter()
                .find(|p| p.id == *id)
                .map(|p| p.title.clone())
                .unwrap_or_else(|| "Плейлист".into()),
            LibraryRoute::Artist { display_name, .. } => display_name.clone(),
        };
        ui.label(
            RichText::new(title)
                .font(font_display(32.0))
                .color(text_primary(&theme)),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if glass_button(ui, &theme, "+ Плейлист").clicked() {
                app.show_new_playlist_modal = true;
            }
            if glass_button(ui, &theme, "Импорт URL").clicked() {
                app.show_import_modal = true;
            }
            if glass_button(ui, &theme, "Файлы").clicked() {
                app.pick_and_import_files();
            }
            if glass_button(ui, &theme, "Папка").clicked() {
                app.pick_and_import_folder();
            }
        });
    });
    ui.add_space(12.0);

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| match route {
            LibraryRoute::Root => {
                ui.horizontal_wrapped(|ui| {
                    for cat in LibraryCategoryId::ALL {
                        if !theme.enabled_library_categories.contains(&cat) {
                            continue;
                        }
                        let target = match cat {
                            LibraryCategoryId::Playlists => LibraryRoute::Playlists,
                            LibraryCategoryId::Artists => LibraryRoute::Artists,
                            LibraryCategoryId::Albums => LibraryRoute::Albums,
                            LibraryCategoryId::Songs => LibraryRoute::AllTracks,
                            LibraryCategoryId::Downloaded => LibraryRoute::Downloaded,
                            LibraryCategoryId::Liked => LibraryRoute::Favorites,
                        };
                        if glass_button(ui, &theme, cat.label()).clicked() {
                            app.library_route = target;
                        }
                    }
                });
                ui.add_space(18.0);

                if !app.playlists.is_empty() {
                    ui.label(
                        RichText::new("Плейлисты")
                            .font(font_bold(18.0))
                            .color(text_primary(&theme)),
                    );
                    ui.add_space(6.0);
                    let pls = app.playlists.clone();
                    for p in pls.iter().take(6) {
                        let (r, resp) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 52.0),
                            egui::Sense::click(),
                        );
                        if resp.hovered() {
                            ui.painter().rect_filled(r, 10.0, surface_hover(&theme));
                        }
                        ui.painter().text(
                            Pos2::new(r.left() + 12.0, r.center().y),
                            egui::Align2::LEFT_CENTER,
                            &p.title,
                            font_semibold(14.5),
                            text_primary(&theme),
                        );
                        ui.painter().text(
                            Pos2::new(r.right() - 16.0, r.center().y),
                            egui::Align2::RIGHT_CENTER,
                            format!("{} треков · {} офлайн", p.track_count, p.offline_count),
                            font_medium(12.5),
                            text_secondary(&theme),
                        );
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            app.library_route = LibraryRoute::Playlist(p.id.clone());
                        }
                    }
                    ui.add_space(16.0);
                }

                ui.label(
                    RichText::new("Недавно добавленные")
                        .font(font_bold(18.0))
                        .color(text_primary(&theme)),
                );
                ui.add_space(6.0);
                let recent: Vec<_> = app.tracks.iter().take(30).cloned().collect();
                if recent.is_empty() {
                    ui.label(
                        RichText::new("Пока пусто — перетащите аудиофайлы или импортируйте плейлист по ссылке.")
                            .color(text_secondary(&theme)),
                    );
                } else {
                    for t in recent {
                        app.render_track_row(ui, &t, None);
                    }
                }
            }
            LibraryRoute::AllTracks => {
                let list = app.tracks.clone();
                if !list.is_empty() {
                    ui.horizontal(|ui| {
                        if pill_primary_white(ui, "Слушать все", true).clicked() {
                            app.play_track_list(list.clone(), 0);
                        }
                        if glass_button(ui, &theme, "Перемешать").clicked() {
                            app.shuffle_all_library();
                        }
                    });
                    ui.add_space(12.0);
                }
                for t in list {
                    app.render_track_row(ui, &t, None);
                }
            }
            LibraryRoute::Downloaded => {
                let list: Vec<_> = app
                    .tracks
                    .iter()
                    .filter(|t| t.is_available_offline())
                    .cloned()
                    .collect();
                ui.label(
                    RichText::new(format!("Доступно без интернета: {}", list.len()))
                        .color(offline_green()),
                );
                ui.add_space(8.0);
                for t in list {
                    app.render_track_row(ui, &t, None);
                }
            }
            LibraryRoute::Favorites => {
                let list: Vec<_> = app.tracks.iter().filter(|t| t.is_favorite).cloned().collect();
                if !list.is_empty() {
                    if pill_primary_white(ui, "Слушать избранное", true).clicked() {
                        app.play_track_list(list.clone(), 0);
                    }
                    ui.add_space(12.0);
                }
                for t in list {
                    app.render_track_row(ui, &t, None);
                }
            }
            LibraryRoute::Playlists => {
                let pls = app.playlists.clone();
                for p in pls {
                    ui.horizontal(|ui| {
                        if glass_button(ui, &theme, &format!("{} ({} треков)", p.title, p.track_count))
                            .clicked()
                        {
                            app.library_route = LibraryRoute::Playlist(p.id.clone());
                        }
                        if ui.small_button("Удалить").clicked() {
                            app.delete_playlist(&p.id);
                        }
                    });
                    ui.add_space(4.0);
                }
            }
            LibraryRoute::Artists => {
                for (k, name, count) in app.artist_names_top(150) {
                    if glass_button(ui, &theme, &format!("{name}  ·  {count}")).clicked() {
                        app.library_route = LibraryRoute::Artist {
                            artist_key: k,
                            display_name: name,
                        };
                    }
                    ui.add_space(4.0);
                }
            }
            LibraryRoute::Albums => {
                for (title, artist, tracks) in app.album_groups() {
                    ui.horizontal(|ui| {
                        if accent_button(ui, &theme, "▶").clicked() {
                            app.play_track_list(tracks.clone(), 0);
                        }
                        ui.label(
                            RichText::new(format!("{title} — {artist} ({} треков)", tracks.len()))
                                .font(font_medium(14.0))
                                .color(text_primary(&theme)),
                        );
                    });
                    ui.add_space(4.0);
                }
            }
            LibraryRoute::SmartPlaylist(kind) => {
                let list = app.smart_playlist_tracks(kind);
                if !list.is_empty() {
                    if pill_primary_white(ui, "Слушать", true).clicked() {
                        app.play_track_list(list.clone(), 0);
                    }
                    ui.add_space(12.0);
                }
                for t in list {
                    app.render_track_row(ui, &t, None);
                }
            }
            LibraryRoute::Playlist(pid) => {
                let list = app.db.get_playlist_tracks(&pid).unwrap_or_default();
                if !list.is_empty() {
                    ui.horizontal(|ui| {
                        if pill_primary_white(ui, "Слушать", true).clicked() {
                            app.play_track_list(list.clone(), 0);
                        }
                        if glass_button(ui, &theme, "Скачать всё офлайн").clicked() {
                            for t in &list {
                                if !t.is_available_offline() && t.can_stream() {
                                    app.enqueue_download(&t.id);
                                }
                            }
                        }
                    });
                    ui.add_space(12.0);
                }
                for t in list {
                    app.render_track_row(ui, &t, Some(&pid));
                }
            }
            LibraryRoute::Artist {
                artist_key,
                display_name,
            } => {
                let list: Vec<_> = app
                    .tracks
                    .iter()
                    .filter(|t| t.effective_artist_key() == artist_key)
                    .cloned()
                    .collect();
                let followed = app.followed_artist_keys.contains(&artist_key);
                ui.horizontal(|ui| {
                    if !list.is_empty() && pill_primary_white(ui, "Слушать", true).clicked() {
                        app.play_track_list(list.clone(), 0);
                    }
                    let f_lbl = if followed {
                        "✓ В подписках"
                    } else {
                        "+ Подписаться"
                    };
                    if glass_button(ui, &theme, f_lbl).clicked() {
                        app.toggle_follow_artist(&artist_key, &display_name);
                    }
                });
                ui.add_space(12.0);
                for t in list {
                    app.render_track_row(ui, &t, None);
                }
            }
        });
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let cut: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{cut}…")
    }
}
