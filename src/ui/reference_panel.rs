use std::fs;

use crate::engine::file_io::decode_image_bytes;
use crate::state::StudioState;
use crate::types::{ColorRgba, PixelBuffer};

pub struct ReferencePanelState {
    pub image: Option<PixelBuffer>,
    pub texture: Option<egui::TextureHandle>,
    pub tex_dirty: bool,
    pub flip_h: bool,
    pub grayscale: bool,
    pub zoom: f32,
}

impl Default for ReferencePanelState {
    fn default() -> Self {
        Self {
            image: None,
            texture: None,
            tex_dirty: false,
            flip_h: false,
            grayscale: false,
            zoom: 1.0,
        }
    }
}

/// Renders the Floating Reference Pinboard (`Window → Reference Pinboard`) and
/// the Navigator Minimap (`Window → Navigator Minimap`).
pub fn show_reference_and_navigator(
    ctx: &egui::Context,
    state: &mut StudioState,
    ref_ui: &mut ReferencePanelState,
) {
    if state.ui_hidden || state.presentation_mode || state.auto_hiding_now {
        return;
    }

    // ---- Floating Reference Pinboard ----
    if state.panels.reference_window {
        let mut open = state.panels.reference_window;
        egui::Window::new("Reference Pinboard")
            .id(egui::Id::new(("sf_reference_pinboard", state.workspace_layout_rev)))
            .open(&mut open)
            .constrain(true)
            .default_pos(egui::pos2(24.0, 380.0))
            .default_size(egui::vec2(280.0, 310.0))
            .resizable(true)
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Load Image...").clicked() {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("Images", &["png", "jpg", "jpeg", "bmp", "tiff", "tif", "gif"])
                            .pick_file()
                        {
                            match fs::read(&path).and_then(|b| {
                                decode_image_bytes(&b).map_err(std::io::Error::other)
                            }) {
                                Ok(buf) => {
                                    ref_ui.image = Some(buf);
                                    ref_ui.tex_dirty = true;
                                    ref_ui.zoom = 1.0;
                                    state.show_toast("Loaded reference image");
                                }
                                Err(e) => state.show_toast(format!("Load reference failed: {e}")),
                            }
                        }
                    }
                    if ui
                        .selectable_label(ref_ui.flip_h, "Flip H")
                        .on_hover_text("Mirror reference horizontally")
                        .clicked()
                    {
                        ref_ui.flip_h = !ref_ui.flip_h;
                        ref_ui.tex_dirty = true;
                    }
                    if ui
                        .selectable_label(ref_ui.grayscale, "Gray")
                        .on_hover_text("Check reference tonal values in grayscale")
                        .clicked()
                    {
                        ref_ui.grayscale = !ref_ui.grayscale;
                        ref_ui.tex_dirty = true;
                    }
                    if ref_ui.image.is_some() && ui.small_button("Clear").clicked() {
                        ref_ui.image = None;
                        ref_ui.texture = None;
                    }
                });

                if ref_ui.tex_dirty {
                    if let Some(ref img) = ref_ui.image {
                        let mut rgba = Vec::with_capacity(img.data.len());
                        for y in 0..img.height as i32 {
                            for x in 0..img.width as i32 {
                                let sx = if ref_ui.flip_h {
                                    img.width as i32 - 1 - x
                                } else {
                                    x
                                };
                                let px = img.get_pixel(sx, y);
                                if ref_ui.grayscale {
                                    let g = (0.299 * px.r as f32
                                        + 0.587 * px.g as f32
                                        + 0.114 * px.b as f32)
                                        .round()
                                        .clamp(0.0, 255.0)
                                        as u8;
                                    rgba.extend_from_slice(&[g, g, g, px.a]);
                                } else {
                                    rgba.extend_from_slice(&[px.r, px.g, px.b, px.a]);
                                }
                            }
                        }
                        let color_img = egui::ColorImage::from_rgba_unmultiplied(
                            [img.width as usize, img.height as usize],
                            &rgba,
                        );
                        ref_ui.texture = Some(ctx.load_texture(
                            "sf_reference_pinboard_tex",
                            color_img,
                            egui::TextureOptions::LINEAR,
                        ));
                    }
                    ref_ui.tex_dirty = false;
                }

                if let (Some(ref tex), Some(ref img)) = (&ref_ui.texture, &ref_ui.image) {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Zoom:").small().weak());
                        ui.add(egui::Slider::new(&mut ref_ui.zoom, 0.25..=3.0).show_value(false));
                        ui.label(
                            egui::RichText::new("Click image to pick color")
                                .small()
                                .weak(),
                        );
                    });

                    egui::ScrollArea::both().show(ui, |ui| {
                        let avail = ui.available_width().max(120.0);
                        let aspect = img.height.max(1) as f32 / img.width.max(1) as f32;
                        let draw_w = (avail * ref_ui.zoom).max(64.0);
                        let draw_h = (draw_w * aspect).max(48.0);
                        let (rect, resp) = ui.allocate_exact_size(
                            egui::vec2(draw_w, draw_h),
                            egui::Sense::click_and_drag(),
                        );
                        ui.painter().image(
                            tex.id(),
                            rect,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            egui::Color32::WHITE,
                        );
                        if resp.clicked() || resp.dragged() {
                            if let Some(pos) = resp.interact_pointer_pos() {
                                let u = ((pos.x - rect.left()) / rect.width().max(1.0))
                                    .clamp(0.0, 0.9999);
                                let v = ((pos.y - rect.top()) / rect.height().max(1.0))
                                    .clamp(0.0, 0.9999);
                                let mut px_x = (u * img.width as f32) as i32;
                                if ref_ui.flip_h {
                                    px_x = img.width as i32 - 1 - px_x;
                                }
                                let px_y = (v * img.height as f32) as i32;
                                let picked = img.get_pixel(px_x, px_y);
                                if picked.a > 0 {
                                    state.set_active_color(ColorRgba::rgb(
                                        picked.r, picked.g, picked.b,
                                    ));
                                }
                            }
                        }
                    });
                } else {
                    ui.add_space(28.0);
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            egui::RichText::new(
                                "Load a reference photo or sheet.\nClick anywhere on it to sample colors.",
                            )
                            .weak(),
                        );
                    });
                }
            });
        state.panels.reference_window = open;
    }

    // ---- Navigator Minimap ----
    if state.panels.navigator {
        let mut open = state.panels.navigator;
        egui::Window::new("Navigator")
            .id(egui::Id::new(("sf_navigator_minimap", state.workspace_layout_rev)))
            .open(&mut open)
            .constrain(true)
            .default_pos(egui::pos2(1130.0, 665.0))
            .default_size(egui::vec2(236.0, 198.0))
            .resizable(false)
            .show(ctx, |ui| {
                let aspect = state.doc.height.max(1) as f32 / state.doc.width.max(1) as f32;
                let max_w = 216.0_f32;
                let max_h = 122.0_f32;
                let (thumb_w, thumb_h) = if max_w * aspect <= max_h {
                    (max_w, (max_w * aspect).max(40.0))
                } else {
                    ((max_h / aspect).max(60.0), max_h)
                };

                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(thumb_w, thumb_h), egui::Sense::click_and_drag());
                ui.painter().rect_filled(rect, 3.0, egui::Color32::from_gray(36));
                if let Some(ref tex) = state.texture {
                    ui.painter().image(
                        tex.id(),
                        rect,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        egui::Color32::WHITE,
                    );
                }
                ui.painter().rect_stroke(
                    rect,
                    3.0,
                    egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(80, 90, 108)),
                );

                // Click/drag inside minimap pans the main viewport
                if resp.clicked() || resp.dragged() {
                    if let Some(pos) = resp.interact_pointer_pos() {
                        let nx = ((pos.x - rect.left()) / rect.width().max(1.0) - 0.5) * 2.0;
                        let ny = ((pos.y - rect.top()) / rect.height().max(1.0) - 0.5) * 2.0;
                        state.viewport.pan_x = -nx * state.doc.width as f32 * state.viewport.zoom * 0.5;
                        state.viewport.pan_y = -ny * state.doc.height as f32 * state.viewport.zoom * 0.5;
                    }
                }

                // Draw approximate viewport rectangle indicator
                let screen = ctx.screen_rect();
                let vis_w_frac = (screen.width() / (state.doc.width as f32 * state.viewport.zoom).max(1.0)).clamp(0.08, 1.0);
                let vis_h_frac = (screen.height() / (state.doc.height as f32 * state.viewport.zoom).max(1.0)).clamp(0.08, 1.0);
                let cx_frac = (0.5 - state.viewport.pan_x / (state.doc.width as f32 * state.viewport.zoom).max(1.0)).clamp(0.0, 1.0);
                let cy_frac = (0.5 - state.viewport.pan_y / (state.doc.height as f32 * state.viewport.zoom).max(1.0)).clamp(0.0, 1.0);
                let box_rect = egui::Rect::from_center_size(
                    egui::pos2(
                        rect.left() + cx_frac * rect.width(),
                        rect.top() + cy_frac * rect.height(),
                    ),
                    egui::vec2(vis_w_frac * rect.width(), vis_h_frac * rect.height()),
                )
                .intersect(rect);
                ui.painter().rect_stroke(
                    box_rect,
                    1.0,
                    egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(70, 215, 240)),
                );

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(format!("{:.0}%", state.viewport.zoom * 100.0)).small());
                    ui.add(egui::Slider::new(&mut state.viewport.zoom, 0.1..=8.0).show_value(false));
                    if ui.small_button("Fit").clicked() {
                        state.needs_initial_fit = true;
                    }
                    if ui
                        .selectable_label(state.grayscale_proof, "Val")
                        .on_hover_text("Toggle Grayscale Value Check (V)")
                        .clicked()
                    {
                        state.grayscale_proof = !state.grayscale_proof;
                        state.composite_dirty = true;
                    }
                });
            });
        state.panels.navigator = open;
    }
}
