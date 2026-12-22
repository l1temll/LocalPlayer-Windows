use crate::state::{LibraryRoute, LplayApp};
use crate::theme_ui::{
    accent, accent_button, card_frame, glass_button, offline_green, surface_fill, surface_stroke,
    text_primary, text_secondary,
};
use egui::{Color32, RichText, Ui};
use lplay_core::{HomeSectionId, LibraryCategoryId, SmartPlaylistKind, WaveMode};

pub fn render_home(ui: &mut Ui, app: &mut LplayApp) {
    let theme = app.theme.clone();
    let time = ui.input(|i| i.time);

    // Header
    ui.horizontal(|ui| {
        ui.heading(RichText::new("lplay").size(28.0).strong().color(text_primary(&theme)));
        if !app.is_online {
            egui::Frame::new()
                .fill(Color32::from_rgba_unmultiplied(255, 165, 0, 45))
                .corner_radius(10)
                .inner_margin(egui::Margin::symmetric(8, 3))
                .show(ui, |ui| {
                    ui.label(RichText::new("Офлайн").small().color(Color32::from_rgb(255, 190, 90)));
                });
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if glass_button(ui, &theme, "Оформление").clicked() {
                app.show_customization = true;
            }
            if glass_button(ui, &theme, "EQ").clicked() {
                app.show_eq_modal = true;
            }
            if glass_button(ui, &theme, "Импорт URL").clicked() {
                app.show_import_modal = true;
            }
        });
    });
    ui.add_space(10.0);

    egui::ScrollArea::vertical().show(ui, |ui| {
        let sections: Vec<HomeSectionId> = theme
            .home_section_order
            .iter()
            .copied()
            .filter(|s| theme.enabled_home_sections.contains(s))
            .collect();

        for sec in sections {
            match sec {
                HomeSectionId::StatusPill => {
                    let pending = app.pending_downloads_count();
                    if pending > 0 {
                        card_frame(&theme)
                            .inner_margin(egui::Margin::symmetric(12, 8))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("Загружается/в очереди: {pending} трек(ов)"))
                                            .color(text_primary(&theme)),
                                    );
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.small_button("Открыть").clicked() {
                                            app.active_tab = lplay_core::AppTabId::Downloads;
                                        }
                                    });
                                });
                            });
                        ui.add_space(10.0);
                    }
                }
                HomeSectionId::TopPicks => {
                    render_wave_hero(ui, app, time);
                    ui.add_space(14.0);
                }
                HomeSectionId::RecentlyPlayed => {
                    if !app.recent_tracks.is_empty() {
                        ui.label(
                            RichText::new("Вы недавно слушали")
                                .size(17.0)
                                .strong()
                                .color(text_primary(&theme)),
                        );
                        ui.add_space(6.0);
                        egui::ScrollArea::horizontal().id_salt("recent_scroll").show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let recent = app.recent_tracks.clone();
                                for t in recent.iter().take(14) {
                                    let (rect, resp) = ui.allocate_exact_size(egui::vec2(126.0, 162.0), egui::Sense::click());
                                    let art_rect = egui::Rect::from_min_size(rect.min, egui::vec2(122.0, 122.0));
                                    app.draw_track_artwork(ui, art_rect, t, theme.artwork_corner_radius);
                                    ui.painter().text(
                                        egui::pos2(rect.left() + 2.0, rect.top() + 132.0),
                                        egui::Align2::LEFT_CENTER,
                                        truncate_str(t.display_title(), 16),
                                        egui::FontId::proportional(13.0),
                                        text_primary(&theme),
                                    );
                                    ui.painter().text(
                                        egui::pos2(rect.left() + 2.0, rect.top() + 149.0),
                                        egui::Align2::LEFT_CENTER,
                                        truncate_str(t.display_artist(), 18),
                                        egui::FontId::proportional(11.5),
                                        text_secondary(&theme),
                                    );
                                    if resp.clicked() {
                                        app.play_track_list(vec![t.clone()], 0);
                                    }
                                    ui.add_space(6.0);
                                }
                            });
                        });
                        ui.add_space(14.0);
                    }
                }
                HomeSectionId::FavoriteArtists => {
                    let artists = app.artist_names_top(12);
                    if !artists.is_empty() {
                        ui.label(
                            RichText::new("Любимые артисты")
                                .size(17.0)
                                .strong()
                                .color(text_primary(&theme)),
                        );
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            for (key, name, count) in artists {
                                if glass_button(ui, &theme, &format!("{name} ({count})")).clicked() {
                                    app.active_tab = lplay_core::AppTabId::Library;
                                    app.library_route = LibraryRoute::Artist {
                                        artist_key: key,
                                        display_name: name,
                                    };
                                }
                            }
                        });
                        ui.add_space(14.0);
                    }
                }
                HomeSectionId::SmartPlaylists => {
                    ui.label(
                        RichText::new("Умные плейлисты")
                            .size(17.0)
                            .strong()
                            .color(text_primary(&theme)),
                    );
                    ui.add_space(6.0);
                    egui::ScrollArea::horizontal().id_salt("smart_pl_home").show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for kind in SmartPlaylistKind::ALL {
                                let count = app.smart_playlist_tracks(kind).len();
                                let (rect, resp) = ui.allocate_exact_size(egui::vec2(168.0, 82.0), egui::Sense::click());
                                let fill = if resp.hovered() {
                                    accent(&theme).linear_multiply(0.28)
                                } else {
                                    surface_fill(&theme)
                                };
                                ui.painter().rect(
                                    rect,
                                    theme.card_corner_radius * 0.75,
                                    fill,
                                    surface_stroke(&theme),
                                    egui::StrokeKind::Inside,
                                );
                                ui.painter().text(
                                    egui::pos2(rect.left() + 12.0, rect.top() + 26.0),
                                    egui::Align2::LEFT_CENTER,
                                    kind.title(),
                                    egui::FontId::proportional(14.0),
                                    text_primary(&theme),
                                );
                                ui.painter().text(
                                    egui::pos2(rect.left() + 12.0, rect.top() + 52.0),
                                    egui::Align2::LEFT_CENTER,
                                    format!("{count} трек(ов)"),
                                    egui::FontId::proportional(12.0),
                                    text_secondary(&theme),
                                );
                                if resp.clicked() {
                                    app.active_tab = lplay_core::AppTabId::Library;
                                    app.library_route = LibraryRoute::SmartPlaylist(kind);
                                }
                                ui.add_space(4.0);
                            }
                        });
                    });
                    ui.add_space(14.0);
                }
                HomeSectionId::QuickImport => {
                    card_frame(&theme).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new("Быстрый импорт").strong().color(text_primary(&theme)));
                                ui.label(
                                    RichText::new("Перетащите MP3/FLAC/M4A/Opus прямо в окно или вставьте ссылку плейлиста")
                                        .small()
                                        .color(text_secondary(&theme)),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if accent_button(ui, &theme, "По ссылке").clicked() {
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
                    });
                    ui.add_space(14.0);
                }
                HomeSectionId::Playlists => {
                    if !app.playlists.is_empty() {
                        ui.label(
                            RichText::new("Ваши плейлисты")
                                .size(17.0)
                                .strong()
                                .color(text_primary(&theme)),
                        );
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            let pls = app.playlists.clone();
                            for p in pls.iter().take(6) {
                                if glass_button(ui, &theme, &format!("{} ({})", p.title, p.track_count)).clicked() {
                                    app.active_tab = lplay_core::AppTabId::Library;
                                    app.library_route = LibraryRoute::Playlist(p.id.clone());
                                }
                            }
                        });
                    }
                }
            }
        }

        if app.tracks.is_empty() {
            ui.add_space(20.0);
            card_frame(&theme).show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(8.0);
                    ui.label(RichText::new("Медиатека пока пуста").size(18.0).strong().color(text_primary(&theme)));
                    ui.label(
                        RichText::new("Импортируйте локальные аудиофайлы или найдите треки в SoundCloud / YouTube Music")
                            .color(text_secondary(&theme)),
                    );
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if accent_button(ui, &theme, "Импортировать файлы").clicked() {
                            app.pick_and_import_files();
                        }
                        if glass_button(ui, &theme, "Открыть поиск").clicked() {
                            app.active_tab = lplay_core::AppTabId::Search;
                        }
                    });
                    ui.add_space(8.0);
                });
            });
        }
    });
}

fn render_wave_hero(ui: &mut Ui, app: &mut LplayApp, time: f64) {
    let theme = app.theme.clone();
    let acc = accent(&theme);
    let avail_w = ui.available_width().max(320.0);
    let hero_h = 172.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(avail_w, hero_h), egui::Sense::hover());

    // Background rounded card
    ui.painter().rect(
        rect,
        theme.card_corner_radius,
        Color32::from_rgba_unmultiplied(18, 15, 32, if theme.is_light_background() { 235 } else { 215 }),
        egui::Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(acc.r(), acc.g(), acc.b(), 90)),
        egui::StrokeKind::Inside,
    );

    // 3 animated periodic sine waves (matching iOS AbstractSoundWaveHeroView!)
    let playing = app.is_playing();
    let beat = if playing {
        app.engine.beat_store.snapshot(app.engine.output_latency_sec()).beat_punch
    } else {
        0.0
    };
    let amp_boost = 1.0 + beat * 0.65;
    for w_idx in 0..3 {
        let freq = 0.011 + w_idx as f32 * 0.004;
        let speed = (1.1 + w_idx as f64 * 0.45) * if playing { 1.4 } else { 0.45 };
        let base_amp = (18.0 + w_idx as f32 * 7.0) * amp_boost;
        let alpha = (110 - w_idx * 28) as u8;
        let col = Color32::from_rgba_unmultiplied(acc.r(), acc.g(), acc.b(), alpha);
        let mut pts = Vec::with_capacity(64);
        for s in 0..64 {
            let x = rect.left() + (rect.width() * s as f32 / 63.0);
            let y = rect.center().y
                + 18.0
                + ((x - rect.left()) * freq + (time * speed) as f32 + w_idx as f32 * 1.4).sin()
                    * base_amp;
            pts.push(egui::pos2(x, y));
        }
        ui.painter().add(egui::Shape::line(pts, egui::Stroke::new(2.2_f32, col)));
    }

    // Text & buttons overlaid cleanly
    let inner = rect.shrink2(egui::vec2(24.0, 20.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    child.label(
        RichText::new("ПЕРСОНАЛЬНЫЙ ПОТОК")
            .small()
            .strong()
            .color(acc),
    );
    child.add_space(4.0);
    child.label(
        RichText::new("Моя волна")
            .size(30.0)
            .strong()
            .color(Color32::WHITE),
    );
    child.label(
        RichText::new("Локальный алгоритм подбирает треки по лайкам, дослушиваниям, артистам и настроению")
            .color(Color32::from_rgb(200, 196, 218)),
    );
    child.add_space(12.0);
    child.horizontal(|ui| {
        if accent_button(ui, &theme, "▶  Слушать").clicked() {
            app.start_wave(WaveMode::MyWave);
        }
        let more_label = if app.settings.wave_more_discovery {
            "★ Больше нового: Вкл"
        } else {
            "☆ Больше нового"
        };
        if glass_button(ui, &theme, more_label).clicked() {
            app.settings.wave_more_discovery = !app.settings.wave_more_discovery;
            app.save_settings();
        }
        if glass_button(ui, &theme, "Забытое").clicked() {
            app.start_wave(WaveMode::Forgotten);
        }
        if glass_button(ui, &theme, "Похожее").clicked() {
            app.start_wave(WaveMode::Similar);
        }
    });
}

pub fn render_library(ui: &mut Ui, app: &mut LplayApp) {
    let theme = app.theme.clone();
    let route = app.library_route.clone();

    ui.horizontal(|ui| {
        if route != LibraryRoute::Root {
            if glass_button(ui, &theme, "← Назад").clicked() {
                app.library_route = LibraryRoute::Root;
            }
        }
        let title = match &route {
            LibraryRoute::Root => "Медиатека".to_string(),
            LibraryRoute::Playlists => "Плейлисты".to_string(),
            LibraryRoute::Artists => "Артисты".to_string(),
            LibraryRoute::Albums => "Альбомы".to_string(),
            LibraryRoute::AllTracks => "Все треки".to_string(),
            LibraryRoute::Downloaded => "Загрузки (офлайн)".to_string(),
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
        ui.heading(RichText::new(title).size(26.0).strong().color(text_primary(&theme)));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if glass_button(ui, &theme, "+ Плейлист").clicked() {
                app.show_new_playlist_modal = true;
            }
            if glass_button(ui, &theme, "Импорт файлов").clicked() {
                app.pick_and_import_files();
            }
            if glass_button(ui, &theme, "Импорт папки").clicked() {
                app.pick_and_import_folder();
            }
        });
    });
    ui.add_space(10.0);

    egui::ScrollArea::vertical().show(ui, |ui| match route {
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
            ui.add_space(14.0);

            if !app.playlists.is_empty() {
                ui.label(RichText::new("Плейлисты").size(16.0).strong().color(text_primary(&theme)));
                ui.add_space(4.0);
                let pls = app.playlists.clone();
                for p in pls.iter().take(5) {
                    card_frame(&theme)
                        .inner_margin(egui::Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&p.title).strong().color(text_primary(&theme)));
                                ui.label(
                                    RichText::new(format!("{} треков · {} офлайн", p.track_count, p.offline_count))
                                        .small()
                                        .color(text_secondary(&theme)),
                                );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.small_button("Открыть").clicked() {
                                        app.library_route = LibraryRoute::Playlist(p.id.clone());
                                    }
                                });
                            });
                        });
                    ui.add_space(4.0);
                }
                ui.add_space(10.0);
            }

            ui.label(RichText::new("Недавно добавленные").size(16.0).strong().color(text_primary(&theme)));
            ui.add_space(4.0);
            let recent: Vec<_> = app.tracks.iter().take(20).cloned().collect();
            if recent.is_empty() {
                ui.label(RichText::new("Пока нет треков — добавьте файлы или воспользуйтесь поиском.").color(text_secondary(&theme)));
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
                    if accent_button(ui, &theme, "▶ Слушать все").clicked() {
                        app.play_track_list(list.clone(), 0);
                    }
                    if glass_button(ui, &theme, "Перемешать").clicked() {
                        app.shuffle_all_library();
                    }
                });
                ui.add_space(8.0);
            }
            for t in list {
                app.render_track_row(ui, &t, None);
            }
        }
        LibraryRoute::Downloaded => {
            let list: Vec<_> = app.tracks.iter().filter(|t| t.is_available_offline()).cloned().collect();
            ui.label(RichText::new(format!("Доступно без интернета: {}", list.len())).color(offline_green()));
            ui.add_space(6.0);
            for t in list {
                app.render_track_row(ui, &t, None);
            }
        }
        LibraryRoute::Favorites => {
            let list: Vec<_> = app.tracks.iter().filter(|t| t.is_favorite).cloned().collect();
            if !list.is_empty() {
                if accent_button(ui, &theme, "▶ Слушать избранное").clicked() {
                    app.play_track_list(list.clone(), 0);
                }
                ui.add_space(8.0);
            }
            for t in list {
                app.render_track_row(ui, &t, None);
            }
        }
        LibraryRoute::Playlists => {
            let pls = app.playlists.clone();
            for p in pls {
                card_frame(&theme).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&p.title).size(16.0).strong().color(text_primary(&theme)));
                            ui.label(
                                RichText::new(format!("{} треков · {} офлайн", p.track_count, p.offline_count))
                                    .small()
                                    .color(text_secondary(&theme)),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Удалить").clicked() {
                                app.delete_playlist(&p.id);
                            }
                            if accent_button(ui, &theme, "Открыть").clicked() {
                                app.library_route = LibraryRoute::Playlist(p.id.clone());
                            }
                        });
                    });
                });
                ui.add_space(6.0);
            }
        }
        LibraryRoute::Artists => {
            for (k, name, count) in app.artist_names_top(120) {
                card_frame(&theme)
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&name).strong().color(text_primary(&theme)));
                            ui.label(RichText::new(format!("{count} трек(ов)")).small().color(text_secondary(&theme)));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("Открыть").clicked() {
                                    app.library_route = LibraryRoute::Artist {
                                        artist_key: k,
                                        display_name: name,
                                    };
                                }
                            });
                        });
                    });
                ui.add_space(4.0);
            }
        }
        LibraryRoute::Albums => {
            let albums = app.album_groups();
            for (title, artist, tracks) in albums {
                card_frame(&theme)
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&title).strong().color(text_primary(&theme)));
                                ui.label(RichText::new(format!("{artist} · {} треков", tracks.len())).small().color(text_secondary(&theme)));
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if accent_button(ui, &theme, "▶").clicked() {
                                    app.play_track_list(tracks.clone(), 0);
                                }
                            });
                        });
                    });
                ui.add_space(4.0);
            }
        }
        LibraryRoute::SmartPlaylist(kind) => {
            let list = app.smart_playlist_tracks(kind);
            if !list.is_empty() {
                if accent_button(ui, &theme, "▶ Слушать").clicked() {
                    app.play_track_list(list.clone(), 0);
                }
                ui.add_space(8.0);
            }
            for t in list {
                app.render_track_row(ui, &t, None);
            }
        }
        LibraryRoute::Playlist(pid) => {
            let list = app.db.get_playlist_tracks(&pid).unwrap_or_default();
            if !list.is_empty() {
                ui.horizontal(|ui| {
                    if accent_button(ui, &theme, "▶ Слушать").clicked() {
                        app.play_track_list(list.clone(), 0);
                    }
                    if glass_button(ui, &theme, "Скачать всё").clicked() {
                        for t in &list {
                            if !t.is_available_offline() && t.can_stream() {
                                app.enqueue_download(&t.id);
                            }
                        }
                    }
                });
                ui.add_space(8.0);
            }
            for t in list {
                app.render_track_row(ui, &t, Some(&pid));
            }
        }
        LibraryRoute::Artist { artist_key, display_name } => {
            let list: Vec<_> = app
                .tracks
                .iter()
                .filter(|t| t.effective_artist_key() == artist_key)
                .cloned()
                .collect();
            let followed = app.followed_artist_keys.contains(&artist_key);
            ui.horizontal(|ui| {
                if !list.is_empty() && accent_button(ui, &theme, "▶ Слушать").clicked() {
                    app.play_track_list(list.clone(), 0);
                }
                let f_lbl = if followed { "✓ В подписках" } else { "+ Подписаться" };
                if glass_button(ui, &theme, f_lbl).clicked() {
                    app.toggle_follow_artist(&artist_key, &display_name);
                }
            });
            ui.add_space(8.0);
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
