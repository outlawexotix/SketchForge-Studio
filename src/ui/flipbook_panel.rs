use crate::state::{ActiveDialog, StudioState};
use crate::types::{FlipBookTrack, MAX_FLIPBOOK_FRAMES};

/// Renders the docked bottom FlipBook 2D Animation Timeline (up to 1,000 frames).
pub fn show_flipbook_panel(ctx: &egui::Context, state: &mut StudioState) {
    if !state.panels.flipbook || state.ui_hidden || state.presentation_mode || state.auto_hiding_now
    {
        return;
    }

    egui::TopBottomPanel::bottom("sketchforge_flipbook_timeline")
        .resizable(true)
        .default_height(132.0)
        .min_height(106.0)
        .max_height(240.0)
        .show(ctx, |ui| {
            // ---- Top Transport & Controls Row ----
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(5.0, 4.0);

                // Enable FlipBook mode toggle
                let fb_on = state.flipbook.enabled;
                if ui
                    .selectable_label(fb_on, if fb_on { "● FlipBook ON" } else { "○ FlipBook OFF" })
                    .on_hover_text("Toggle FlipBook Animation Canvas Mode")
                    .clicked()
                {
                    state.toggle_flipbook();
                }

                ui.separator();

                // Transport buttons
                if ui.button("⏮").on_hover_text("First Frame").clicked() {
                    state.set_flipbook_frame(0);
                }
                if ui.button("◀").on_hover_text("Previous Frame").clicked() {
                    let prev = state.flipbook.current_frame.saturating_sub(1);
                    state.set_flipbook_frame(prev);
                }
                let play_label = if state.is_playing_flipbook { "⏸ Pause" } else { "▶ Play" };
                if ui.button(play_label).clicked() {
                    if !state.flipbook.enabled {
                        state.flipbook.enabled = true;
                    }
                    state.is_playing_flipbook = !state.is_playing_flipbook;
                    state.last_frame_time = std::time::Instant::now();
                }
                if ui.button("▶").on_hover_text("Next Frame").clicked() {
                    let next = (state.flipbook.current_frame + 1)
                        .min(state.flipbook.frames.len().saturating_sub(1));
                    state.set_flipbook_frame(next);
                }
                if ui.button("⏭").on_hover_text("Last Frame").clicked() {
                    let last = state.flipbook.frames.len().saturating_sub(1);
                    state.set_flipbook_frame(last);
                }

                ui.checkbox(&mut state.flipbook.loop_playback, "Loop");

                ui.add(
                    egui::DragValue::new(&mut state.flipbook.fps)
                        .range(1..=60)
                        .suffix(" FPS"),
                );

                ui.separator();

                // Track switcher: FG / MG / BG
                ui.label("Track:");
                for (tr, lbl) in [
                    (FlipBookTrack::Foreground, "FG"),
                    (FlipBookTrack::Midground, "MG"),
                    (FlipBookTrack::Background, "BG"),
                ] {
                    if ui
                        .selectable_label(state.flipbook.active_track == tr, lbl)
                        .clicked()
                    {
                        state.flipbook.active_track = tr;
                    }
                }

                ui.separator();

                // Frame actions
                if ui
                    .add_enabled(
                        state.flipbook.frames.len() < MAX_FLIPBOOK_FRAMES,
                        egui::Button::new("+ Frame"),
                    )
                    .clicked()
                {
                    state.add_frame();
                }
                if ui
                    .add_enabled(
                        state.flipbook.frames.len() < MAX_FLIPBOOK_FRAMES,
                        egui::Button::new("Dup"),
                    )
                    .clicked()
                {
                    state.duplicate_frame();
                }
                if ui
                    .add_enabled(state.flipbook.frames.len() > 1, egui::Button::new("Del"))
                    .clicked()
                {
                    state.delete_frame();
                }
                if ui.small_button("←").on_hover_text("Move Frame Left").clicked()
                    && state.flipbook.current_frame > 0
                {
                    let cur = state.flipbook.current_frame;
                    state.reorder_frame(cur, cur - 1);
                    state.flipbook.current_frame = cur - 1;
                }
                if ui.small_button("→").on_hover_text("Move Frame Right").clicked()
                    && state.flipbook.current_frame + 1 < state.flipbook.frames.len()
                {
                    let cur = state.flipbook.current_frame;
                    state.reorder_frame(cur, cur + 1);
                    state.flipbook.current_frame = cur + 1;
                }

                ui.separator();

                if ui.button("Add Images...").clicked() {
                    state.import_images_as_frames_dialog();
                }
                if ui.button("Props...").clicked() {
                    state.active_dialog = ActiveDialog::FlipBookProps;
                }
                if ui.button("Export...").clicked() {
                    state.active_dialog = ActiveDialog::FlipBookExport;
                }
            });

            // ---- Onion Skin Row ----
            ui.horizontal(|ui| {
                let mut changed = false;
                changed |= ui
                    .checkbox(&mut state.flipbook.onion_skin_enabled, "Onion Skin")
                    .changed();
                ui.label(
                    egui::RichText::new("Prev (Red):")
                        .color(egui::Color32::from_rgb(235, 110, 110))
                        .small(),
                );
                changed |= ui
                    .add(egui::DragValue::new(&mut state.flipbook.onion_prev_frames).range(0..=5))
                    .changed();
                ui.label(
                    egui::RichText::new("Next (Blue):")
                        .color(egui::Color32::from_rgb(110, 175, 245))
                        .small(),
                );
                changed |= ui
                    .add(egui::DragValue::new(&mut state.flipbook.onion_next_frames).range(0..=5))
                    .changed();
                changed |= ui
                    .add(
                        egui::Slider::new(&mut state.flipbook.onion_opacity, 0.05..=0.85)
                            .text("Ghost Opacity"),
                    )
                    .changed();
                if changed {
                    state.composite_dirty = true;
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "Frame {} / {} (max {})",
                            state.flipbook.current_frame + 1,
                            state.flipbook.frames.len().max(1),
                            MAX_FLIPBOOK_FRAMES
                        ))
                        .small()
                        .weak(),
                    );
                });
            });

            ui.separator();

            // ---- Scrollable Frame Strip ----
            let mut jump_to = None;
            egui::ScrollArea::horizontal()
                .id_salt("sf_flipbook_frames_strip")
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(4.0, 2.0);
                        for (i, frame) in state.flipbook.frames.iter().enumerate() {
                            let is_cur = i == state.flipbook.current_frame;
                            let fill = if is_cur {
                                egui::Color32::from_rgb(60, 118, 210)
                            } else {
                                egui::Color32::from_rgb(38, 42, 50)
                            };
                            let (rect, resp) = ui.allocate_exact_size(
                                egui::vec2(44.0, 38.0),
                                egui::Sense::click(),
                            );
                            ui.painter().rect_filled(rect, 4.0, fill);
                            ui.painter().rect_stroke(
                                rect,
                                4.0,
                                egui::Stroke::new(
                                    if is_cur { 2.0_f32 } else { 1.0_f32 },
                                    if is_cur {
                                        egui::Color32::WHITE
                                    } else {
                                        egui::Color32::from_rgb(76, 82, 96)
                                    },
                                ),
                            );
                            let label = if frame.keyframe {
                                format!("◆ {}", i + 1)
                            } else {
                                format!("{}", i + 1)
                            };
                            ui.painter().text(
                                rect.center(),
                                egui::Align2::CENTER_CENTER,
                                label,
                                egui::FontId::proportional(11.5),
                                egui::Color32::WHITE,
                            );
                            if resp.clicked() {
                                jump_to = Some(i);
                            }
                        }
                    });
                });

            if let Some(idx) = jump_to {
                state.set_flipbook_frame(idx);
            }
        });
}
