use crate::state::LplayApp;
use crate::theme_ui::{
    accent, accent_button, card_frame, danger_red, glass_button, hex_color, offline_green,
    text_primary, text_secondary,
};
use egui::{Color32, Pos2, Rect, RichText, Stroke, Ui};
use lplay_audio::BAND_COUNT;
use lplay_core::{
    format_seconds, ArtworkStageStyle, EqualizerPreset, GlowColorSource, NowPlayingBackdropStyle,
    TrackFeedbackStatus, EQ_BAND_LABELS,
};

pub fn render_now_playing(ui: &mut Ui, app: &mut LplayApp) {
    let theme = app.theme.clone();
    let Some(track) = app.current_track().cloned() else {
        ui.centered_and_justified(|ui| {
            ui.label(RichText::new("Ничего не играет").size(20.0).color(text_secondary(&theme)));
        });
        return;
    };

    let playing = app.is_playing();
    let beat = app.engine.beat_store.snapshot(app.engine.output_latency_sec());
    let time = ui.input(|i| i.time);
    let pos = app.engine.position_sec();
    let dur = app.engine.duration_sec().max(track.duration);

    let full_rect = ui.max_rect();
    let painter = ui.painter();

    // Dynamic backdrop colors (matching iOS NowPlayingBackdropView)
    let glow_rgb = match theme.glow_color_source {
        GlowColorSource::AccentColor => {
            let c = accent(&theme);
            [c.r(), c.g(), c.b()]
        }
        GlowColorSource::Custom => {
            let c = hex_color(&theme.custom_glow_hex, 255);
            [c.r(), c.g(), c.b()]
        }
        GlowColorSource::ArtworkColors => app
            .artwork_colors
            .get(&track.id)
            .map(|cs| cs[0])
            .unwrap_or([139, 92, 246]),
    };

    match theme.now_playing_backdrop {
        NowPlayingBackdropStyle::PureOled => {
            painter.rect_filled(full_rect, 0.0, Color32::BLACK);
        }
        _ => {
            let bg = crate::theme_ui::bg_color(&theme);
            painter.rect_filled(full_rect, 0.0, bg);
            let intensity = theme.cover_glow_intensity.clamp(0.2, 1.8);
            let pulse = if playing && theme.cover_glow_pulse && beat.has_signal {
                1.0 + beat.beat_punch * 0.45 * theme.pulse_sensitivity
            } else if playing {
                1.0 + 0.08 * (time * 2.8).sin() as f32
            } else {
                0.85
            };
            let spread = theme.cover_glow_spread.clamp(0.5, 1.6);
            let center = Pos2::new(full_rect.center().x - full_rect.width() * 0.14, full_rect.center().y - 30.0);
            for step in (0..10).rev() {
                let frac = (step + 1) as f32 / 10.0;
                let r = 340.0 * spread * frac * pulse;
                let a = ((1.0 - frac) * 28.0 * intensity * pulse).clamp(0.0, 95.0) as u8;
                painter.circle_filled(
                    center,
                    r,
                    Color32::from_rgba_unmultiplied(glow_rgb[0], glow_rgb[1], glow_rgb[2], a),
                );
            }
        }
    }

    // Top bar
    ui.horizontal(|ui| {
        if glass_button(ui, &theme, "↓  Свернуть").clicked() {
            app.show_now_playing = false;
        }
        ui.add_space(12.0);
        let q_label = if theme.show_quality_badge {
            format!(
                "{}  ·  {}",
                track.source_badge(),
                if track.is_available_offline() {
                    format!("Офлайн {}", track.format.to_uppercase())
                } else {
                    "Онлайн".into()
                }
            )
        } else {
            track.source_badge().to_string()
        };
        ui.label(RichText::new(q_label).color(text_secondary(&theme)));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if glass_button(ui, &theme, "EQ").clicked() {
                app.show_eq_modal = true;
            }
            if glass_button(ui, &theme, if app.np_show_lyrics { "Обложка" } else { "Текст" }).clicked() {
                app.np_show_lyrics = !app.np_show_lyrics;
                if app.np_show_lyrics {
                    app.ensure_lyrics_for_current();
                }
            }
            if glass_button(ui, &theme, if app.np_show_queue { "Скрыть очередь" } else { "Очередь" }).clicked() {
                app.np_show_queue = !app.np_show_queue;
            }
            if glass_button(ui, &theme, "Открыть файл").clicked() {
                app.reveal_track_in_explorer(&track);
            }
        });
    });

    ui.add_space(18.0);

    // Main split layout: Artwork/Lyrics + optional Queue panel
    ui.columns(if app.np_show_queue { 2 } else { 1 }, |cols| {
        let left = &mut cols[0];
        left.vertical_centered(|ui| {
            if !app.np_show_lyrics {
                // Stage: Square / Vinyl / Neon Frame
                let base_size = 310.0f32;
                let scale = if !playing && theme.animate_artwork_scale_on_pause {
                    0.90
                } else if playing && beat.has_signal {
                    1.0 + beat.beat_punch * 0.03 * theme.pulse_sensitivity
                } else {
                    1.0
                };
                let size = base_size * scale;
                let (stage_rect, _) = ui.allocate_exact_size(
                    egui::vec2(base_size + 40.0, base_size + 40.0),
                    egui::Sense::hover(),
                );
                let art_rect = Rect::from_center_size(stage_rect.center(), egui::vec2(size, size));

                // 72-point cover border equalizer (matching iOS CoverBorderEqualizerView!)
                if theme.cover_border_equalizer && playing && beat.has_signal {
                    draw_cover_border_eq(
                        ui.painter(),
                        art_rect,
                        &beat.bands,
                        Color32::from_rgb(glow_rgb[0], glow_rgb[1], glow_rgb[2]),
                        theme.large_artwork_corner_radius,
                    );
                }

                match theme.artwork_stage_style {
                    ArtworkStageStyle::VinylDisc => {
                        let radius = size * 0.5;
                        ui.painter().circle_filled(art_rect.center(), radius, Color32::from_rgb(16, 16, 22));
                        for ring in 1..6 {
                            ui.painter().circle_stroke(
                                art_rect.center(),
                                radius * (0.45 + ring as f32 * 0.09),
                                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 22)),
                            );
                        }
                        let inner_r = radius * 0.42;
                        let inner_rect = Rect::from_center_size(art_rect.center(), egui::vec2(inner_r * 2.0, inner_r * 2.0));
                        app.draw_track_artwork(ui, inner_rect, &track, inner_r);
                        ui.painter().circle_filled(art_rect.center(), 9.0, Color32::from_rgb(10, 10, 16));
                    }
                    ArtworkStageStyle::NeonFrame => {
                        let glow_col = Color32::from_rgb(glow_rgb[0], glow_rgb[1], glow_rgb[2]);
                        ui.painter().rect_stroke(
                            art_rect.expand(4.0),
                            theme.large_artwork_corner_radius + 4.0,
                            Stroke::new(3.0_f32, glow_col),
                            egui::StrokeKind::Outside,
                        );
                        app.draw_track_artwork(ui, art_rect, &track, theme.large_artwork_corner_radius);
                    }
                    ArtworkStageStyle::AppleSquare => {
                        app.draw_track_artwork(ui, art_rect, &track, theme.large_artwork_corner_radius);
                    }
                }
            } else {
                // Synced LRC Lyrics view
                render_lyrics_stage(ui, app, &track.id, pos);
            }

            ui.add_space(16.0);

            // Title + Artist + Favorite star
            ui.label(
                RichText::new(track.display_title())
                    .size(24.0)
                    .strong()
                    .color(text_primary(&theme)),
            );
            ui.horizontal(|ui| {
                if ui
                    .link(
                        RichText::new(track.display_artist())
                            .size(16.0)
                            .color(text_secondary(&theme)),
                    )
                    .clicked()
                {
                    app.show_now_playing = false;
                    app.active_tab = lplay_core::AppTabId::Library;
                    app.library_route = crate::state::LibraryRoute::Artist {
                        artist_key: track.effective_artist_key(),
                        display_name: track.display_artist().to_string(),
                    };
                }
                let star = if track.is_favorite { "★" } else { "☆" };
                let star_col = if track.is_favorite {
                    Color32::from_rgb(255, 200, 60)
                } else {
                    text_secondary(&theme)
                };
                if ui.button(RichText::new(star).size(18.0).color(star_col)).clicked() {
                    app.toggle_favorite(&track.id);
                }
            });

            ui.add_space(14.0);

            // Scrubber
            let max_d = dur.max(1.0);
            let mut seek_val = pos.clamp(0.0, max_d);
            let slider = egui::Slider::new(&mut seek_val, 0.0..=max_d).show_value(false);
            let s_resp = ui.add_sized([420.0, 20.0], slider);
            if s_resp.changed() {
                app.engine.seek(seek_val);
            }
            ui.horizontal(|ui| {
                ui.set_width(420.0);
                ui.label(RichText::new(format_seconds(pos)).small().color(text_secondary(&theme)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(format_seconds(dur)).small().color(text_secondary(&theme)));
                });
            });

            ui.add_space(14.0);

            // Transport controls
            ui.horizontal(|ui| {
                let fb = app.feedback.get(&track.id).copied().unwrap_or(TrackFeedbackStatus::Neutral);
                if theme.show_feedback_buttons {
                    let dis_col = if fb == TrackFeedbackStatus::Disliked { danger_red() } else { text_secondary(&theme) };
                    if ui.button(RichText::new("👎").size(18.0).color(dis_col)).clicked() {
                        app.set_feedback(&track.id, if fb == TrackFeedbackStatus::Disliked { TrackFeedbackStatus::Neutral } else { TrackFeedbackStatus::Disliked });
                    }
                }
                if ui.button(RichText::new("⏮").size(22.0)).clicked() {
                    app.prev_track();
                }
                let play_lbl = if playing { "  ⏸  " } else { "  ▶  " };
                if accent_button(ui, &theme, play_lbl).clicked() {
                    app.engine.toggle_play_pause();
                }
                if ui.button(RichText::new("⏭").size(22.0)).clicked() {
                    app.next_track();
                }
                if theme.show_feedback_buttons {
                    let like_col = if fb == TrackFeedbackStatus::Liked { offline_green() } else { text_secondary(&theme) };
                    if ui.button(RichText::new("👍").size(18.0).color(like_col)).clicked() {
                        app.set_feedback(&track.id, if fb == TrackFeedbackStatus::Liked { TrackFeedbackStatus::Neutral } else { TrackFeedbackStatus::Liked });
                    }
                }
            });

            if theme.show_volume_bar {
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("🔊").color(text_secondary(&theme)));
                    let mut v = app.engine.get_volume();
                    if ui.add_sized([180.0, 16.0], egui::Slider::new(&mut v, 0.0..=1.0).show_value(false)).changed() {
                        app.engine.set_volume(v);
                    }
                    ui.label(RichText::new(format!("{}%", (v * 100.0).round() as i32)).small().color(text_secondary(&theme)));
                });
            }
        });

        if app.np_show_queue {
            let right = &mut cols[1];
            card_frame(&theme).show(right, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Очередь").size(17.0).strong().color(text_primary(&theme)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if glass_button(ui, &theme, &format!("Повтор: {}", app.repeat_mode.label())).clicked() {
                            app.repeat_mode = app.repeat_mode.next();
                            app.persist_queue();
                        }
                        if glass_button(ui, &theme, &format!("Shuffle: {}", app.shuffle_mode.label())).clicked() {
                            app.cycle_shuffle();
                        }
                    });
                });
                ui.add_space(8.0);
                egui::ScrollArea::vertical().max_height(460.0).show(ui, |ui| {
                    let q_snap = app.queue.clone();
                    let cur_idx = app.current_index;
                    for (idx, item) in q_snap.iter().enumerate() {
                        let is_cur = idx == cur_idx;
                        let lbl = format!(
                            "{} {} — {}",
                            if is_cur { "▶" } else { "·" },
                            item.track.display_artist(),
                            item.track.display_title()
                        );
                        let color = if is_cur { accent(&theme) } else { text_primary(&theme) };
                        if ui.selectable_label(is_cur, RichText::new(lbl).color(color)).clicked() {
                            app.jump_to_queue_index(idx);
                        }
                    }
                });
            });
        }
    });
}

fn draw_cover_border_eq(
    painter: &egui::Painter,
    rect: Rect,
    bands: &[f32; BAND_COUNT],
    color: Color32,
    corner_r: f32,
) {
    let r = rect.expand(4.0);
    let points_per_side = 18;
    for i in 0..points_per_side {
        let t = (i as f32 + 0.5) / points_per_side as f32;
        let b_idx = ((i * BAND_COUNT) / points_per_side).min(BAND_COUNT - 1);
        let mag = 4.0 + bands[b_idx] * 26.0;
        let col = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), (110.0 + bands[b_idx] * 145.0) as u8);

        // Top
        let tx = r.left() + corner_r * 0.4 + (r.width() - corner_r * 0.8) * t;
        painter.line_segment([Pos2::new(tx, r.top()), Pos2::new(tx, r.top() - mag)], Stroke::new(3.0_f32, col));
        // Bottom
        let bx = r.right() - corner_r * 0.4 - (r.width() - corner_r * 0.8) * t;
        painter.line_segment([Pos2::new(bx, r.bottom()), Pos2::new(bx, r.bottom() + mag)], Stroke::new(3.0_f32, col));
        // Left
        let ly = r.top() + corner_r * 0.4 + (r.height() - corner_r * 0.8) * t;
        painter.line_segment([Pos2::new(r.left(), ly), Pos2::new(r.left() - mag, ly)], Stroke::new(3.0_f32, col));
        // Right
        let ry = r.bottom() - corner_r * 0.4 - (r.height() - corner_r * 0.8) * t;
        painter.line_segment([Pos2::new(r.right(), ry), Pos2::new(r.right() + mag, ry)], Stroke::new(3.0_f32, col));
    }
}

fn render_lyrics_stage(ui: &mut Ui, app: &mut LplayApp, track_id: &str, pos: f64) {
    let theme = app.theme.clone();
    card_frame(&theme).show(ui, |ui| {
        ui.set_min_size(egui::vec2(420.0, 320.0));
        if app.lyrics_loading {
            ui.centered_and_justified(|ui| {
                ui.spinner();
                ui.label("Ищем текст песни (LRCLIB / Genius)...");
            });
            return;
        }
        let Some(ly) = app.lyrics_cache.get(track_id).cloned() else {
            ui.centered_and_justified(|ui| {
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("Текст не найден").color(text_secondary(&theme)));
                    if glass_button(ui, &theme, "Повторить поиск").clicked() {
                        app.force_fetch_lyrics();
                    }
                });
            });
            return;
        };
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "Источник: {} {}",
                    ly.source.as_str(),
                    if ly.is_synced() { "· Синхронизирован" } else { "" }
                ))
                .small()
                .color(text_secondary(&theme)),
            );
        });
        ui.add_space(6.0);
        // Find active synced line
        let active_idx = ly
            .lines
            .iter()
            .enumerate()
            .filter_map(|(i, l)| l.time_sec.map(|t| (i, t)))
            .filter(|(_, t)| *t <= pos + 0.15)
            .map(|(i, _)| i)
            .last();

        egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
            for (idx, line) in ly.lines.iter().enumerate() {
                let is_active = active_idx == Some(idx);
                let rt = RichText::new(&line.text)
                    .size(if is_active { 19.0 } else { 15.0 })
                    .strong()
                    .color(if is_active {
                        accent(&theme)
                    } else {
                        text_secondary(&theme)
                    });
                let resp = ui.add(egui::Label::new(rt).sense(egui::Sense::click()));
                if is_active {
                    resp.scroll_to_me(Some(egui::Align::Center));
                }
                if resp.clicked() {
                    if let Some(t) = line.time_sec {
                        app.engine.seek(t);
                    }
                }
                ui.add_space(5.0);
            }
        });
    });
}

pub fn render_eq_modal(ctx: &egui::Context, app: &mut LplayApp) {
    if !app.show_eq_modal {
        return;
    }
    let theme = app.theme.clone();
    let mut open = app.show_eq_modal;
    egui::Window::new("Эквалайзер и эффекты")
        .open(&mut open)
        .resizable(false)
        .collapsible(false)
        .default_width(540.0)
        .show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                for p in EqualizerPreset::ALL {
                    let sel = app.eq.preset == p;
                    if ui.selectable_label(sel, p.label()).clicked() {
                        app.eq.apply_preset(p);
                        app.apply_eq();
                    }
                }
            });
            ui.separator();

            // 8 parametric bands
            let mut changed = false;
            ui.horizontal(|ui| {
                for i in 0..8 {
                    ui.vertical(|ui| {
                        let s = egui::Slider::new(&mut app.eq.band_gains[i], -12.0..=12.0)
                            .vertical()
                            .show_value(false);
                        if ui.add_sized([48.0, 120.0], s).changed() {
                            app.eq.preset = EqualizerPreset::Custom;
                            changed = true;
                        }
                        ui.label(RichText::new(EQ_BAND_LABELS[i]).small().color(text_secondary(&theme)));
                        ui.label(RichText::new(format!("{:+.0}", app.eq.band_gains[i])).small());
                    });
                }
            });
            ui.separator();

            if ui
                .add(egui::Slider::new(&mut app.eq.speed_rate, 0.60..=1.50).text("Скорость (Rate)"))
                .changed()
            {
                app.eq.preset = EqualizerPreset::Custom;
                changed = true;
            }
            if ui
                .add(egui::Slider::new(&mut app.eq.pitch_cents, -600.0..=600.0).text("Тональность (Pitch, ct)"))
                .changed()
            {
                app.eq.preset = EqualizerPreset::Custom;
                changed = true;
            }
            if ui
                .add(egui::Slider::new(&mut app.eq.reverb_mix, 0.0..=60.0).text("Эхо / Reverb (%)"))
                .changed()
            {
                app.eq.preset = EqualizerPreset::Custom;
                changed = true;
            }
            if changed {
                app.apply_eq();
            }
            ui.add_space(6.0);
            if glass_button(ui, &theme, "Сбросить (Flat)").clicked() {
                app.eq.apply_preset(EqualizerPreset::Flat);
                app.apply_eq();
            }
        });
    app.show_eq_modal = open;
}
