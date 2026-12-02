use crate::state::{ActiveDialog, StudioState};
use crate::types::{
    AlphaMaskMode, BlendMode, BlurMode, ColorRgba, FxLayerData, HalftonePattern, LayerColorLabel,
    LayerKind, LayerNode, ParticlePreset, ALL_BLEND_MODES,
};

pub struct LayerPanelState {
    pub renaming_layer_id: Option<String>,
    pub rename_buffer: String,
    pub dragging_layer_idx: Option<usize>,
    pub clip_new_blending_layer: bool,
}

impl Default for LayerPanelState {
    fn default() -> Self {
        Self {
            renaming_layer_id: None,
            rename_buffer: String::new(),
            dragging_layer_idx: None,
            clip_new_blending_layer: false,
        }
    }
}

/// Renders the floating Layers window with Raster/Group/Text/Special FX layers,
/// Add Image as Layer, Live Special FX Inspector for all 9 FX types + Rasterize FX,
/// 25 blend modes, Opacity, Lock, Lock Alpha, Clipping Mask, Alpha Mask, 8 Color Labels,
/// Merge Down, Flatten, Duplicate, Delete, Rename, Reorder, and Background controls.
pub fn show_layer_panel(
    ctx: &egui::Context,
    state: &mut StudioState,
    ui_state: &mut LayerPanelState,
) {
    if !state.panels.layer_editor || state.ui_hidden || state.presentation_mode || state.auto_hiding_now
    {
        return;
    }

    let mut open = state.panels.layer_editor;
    egui::Window::new("Layers")
        .id(egui::Id::new(("sf_layer_panel", state.workspace_layout_rev)))
        .open(&mut open)
        .constrain(true)
        .default_pos(egui::pos2(1130.0, 96.0))
        .default_size(egui::vec2(304.0, 560.0))
        .resizable(true)
        .show(ctx, |ui| {
            // ---- Top Add Buttons ----
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                if ui.button("+ Layer").on_hover_text("Add Raster Layer").clicked() {
                    state.add_raster_layer(None);
                }
                if ui.button("+ Group").on_hover_text("Add Layer Group").clicked() {
                    state.add_layer_group(None);
                }
                if ui.button("+ Text").on_hover_text("Add Text Layer").clicked() {
                    state.active_dialog = ActiveDialog::TextEditor;
                }
                if ui
                    .button(egui::RichText::new("+ FX").color(egui::Color32::from_rgb(130, 210, 255)))
                    .on_hover_text("Add Non-Destructive Special FX Layer")
                    .clicked()
                {
                    state.active_dialog = ActiveDialog::AddFxLayer;
                }
                ui.menu_button(
                    egui::RichText::new("+ Blend ▾").color(egui::Color32::from_rgb(245, 200, 110)),
                    |ui| {
                        ui.checkbox(
                            &mut ui_state.clip_new_blending_layer,
                            "Clip to layer below",
                        );
                        ui.separator();
                        let presets: &[(&str, BlendMode, f32)] = &[
                            ("Multiply (Shadow)", BlendMode::Multiply, 0.85),
                            ("Darken", BlendMode::Darken, 0.85),
                            ("Color Burn (Deep Shadow)", BlendMode::ColorBurn, 0.75),
                            ("Glow (Luminous)", BlendMode::Glow, 0.90),
                            ("Add (Linear Dodge)", BlendMode::Add, 0.85),
                            ("Screen (Highlight)", BlendMode::Screen, 0.85),
                            ("Color Dodge (Specular)", BlendMode::ColorDodge, 0.75),
                            ("Lighten", BlendMode::Lighten, 0.85),
                            ("Overlay (Contrast)", BlendMode::Overlay, 0.75),
                            ("Soft Light (Subtle)", BlendMode::SoftLight, 0.80),
                            ("Color (Tint / Recolor)", BlendMode::Color, 0.85),
                            ("Hue", BlendMode::Hue, 0.85),
                            ("Luminosity", BlendMode::Luminosity, 0.85),
                        ];
                        for &(label, mode, opacity) in presets {
                            if ui.button(label).clicked() {
                                state.add_blending_layer(
                                    Some(label),
                                    mode,
                                    opacity,
                                    ui_state.clip_new_blending_layer,
                                );
                                ui.close_menu();
                            }
                        }
                    },
                );
                if ui
                    .button("+ Image")
                    .on_hover_text("Add Image as Layer (PNG/JPEG/BMP/GIF/TIFF)")
                    .clicked()
                {
                    state.import_image_as_layer_dialog();
                }
                if ui
                    .button(egui::RichText::new("✂ Remove BG").color(egui::Color32::from_rgb(130, 235, 195)))
                    .on_hover_text("Remove Background from Active Image/Raster Layer (Live Preview)")
                    .clicked()
                {
                    state.active_dialog = ActiveDialog::RemoveBackground;
                }
            });

            ui.separator();

            // ---- Active Layer Controls ----
            if let Some(active_idx) = state.active_layer_index() {
                let mut blend_changed = None;
                let mut dirty_composite = false;

                if let Some(layer) = state.doc.layers.get_mut(active_idx) {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Blend:").small().weak());
                        let mut mode = layer.blend_mode;
                        egui::ComboBox::from_id_salt("sf_layer_blend_mode")
                            .width(178.0)
                            .selected_text(mode.display_name())
                            .show_ui(ui, |ui| {
                                for m in ALL_BLEND_MODES {
                                    if ui.selectable_value(&mut mode, m, m.display_name()).changed() {
                                        blend_changed = Some(m);
                                    }
                                }
                            });
                    });

                    // Dedicated full-width Opacity slider bound directly to layer.opacity (no rounding fight)
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Opacity:").small().weak());
                        let slider = egui::Slider::new(&mut layer.opacity, 0.0..=1.0)
                            .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                            .custom_parser(|s| {
                                s.trim()
                                    .trim_end_matches('%')
                                    .trim()
                                    .parse::<f64>()
                                    .ok()
                                    .map(|p| (p / 100.0).clamp(0.0, 1.0))
                            });
                        if ui.add(slider).changed() {
                            layer.opacity = layer.opacity.clamp(0.0, 1.0);
                            dirty_composite = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(3.0, 2.0);
                        for (lbl, val) in [("0%", 0.0_f32), ("25%", 0.25), ("50%", 0.5), ("75%", 0.75), ("100%", 1.0)] {
                            let is_near = (layer.opacity - val).abs() < 0.015;
                            if ui.selectable_label(is_near, egui::RichText::new(lbl).small()).clicked() {
                                layer.opacity = val;
                                dirty_composite = true;
                            }
                        }
                    });

                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                        if ui
                            .selectable_label(layer.locked, "Lock")
                            .on_hover_text("Lock Layer Editing")
                            .clicked()
                        {
                            layer.locked = !layer.locked;
                        }
                        if ui
                            .selectable_label(layer.preserve_alpha, "Lock Alpha")
                            .on_hover_text("Lock Transparency (Preserve Alpha)")
                            .clicked()
                        {
                            layer.preserve_alpha = !layer.preserve_alpha;
                        }
                        if ui
                            .selectable_label(layer.clipping_mask, "Clip")
                            .on_hover_text("Clipping Mask to Layer Below")
                            .clicked()
                        {
                            layer.clipping_mask = !layer.clipping_mask;
                            dirty_composite = true;
                        }
                        if ui
                            .selectable_label(layer.is_reference, "Ref")
                            .on_hover_text("Mark as Reference Layer for Auto-Fill boundaries")
                            .clicked()
                        {
                            layer.is_reference = !layer.is_reference;
                        }
                        if ui
                            .selectable_label(state.editing_layer_mask, "Edit Mask")
                            .on_hover_text("Paint directly on this layer's Alpha Mask (White=Show, Eraser=Hide)")
                            .clicked()
                        {
                            state.editing_layer_mask = !state.editing_layer_mask;
                            if state.editing_layer_mask && layer.mask.is_none() {
                                layer.mask = Some(crate::types::PixelBuffer::new_filled(
                                    state.doc.width,
                                    state.doc.height,
                                    ColorRgba::WHITE,
                                ));
                                dirty_composite = true;
                            }
                        }
                        if layer.mask.is_some()
                            && ui
                                .small_button("×Mask")
                                .on_hover_text("Remove layer alpha mask")
                                .clicked()
                        {
                            layer.mask = None;
                            state.editing_layer_mask = false;
                            dirty_composite = true;
                        }

                        egui::ComboBox::from_id_salt("sf_layer_alpha_mask")
                            .width(86.0)
                            .selected_text(match layer.alpha_mask_mode {
                                AlphaMaskMode::None => "Mask: Off",
                                AlphaMaskMode::Mask => "Mask: Alpha",
                                AlphaMaskMode::InverseMask => "Mask: Inv",
                            })
                            .show_ui(ui, |ui| {
                                if ui
                                    .selectable_value(
                                        &mut layer.alpha_mask_mode,
                                        AlphaMaskMode::None,
                                        "Off",
                                    )
                                    .changed()
                                {
                                    dirty_composite = true;
                                }
                                if ui
                                    .selectable_value(
                                        &mut layer.alpha_mask_mode,
                                        AlphaMaskMode::Mask,
                                        "Alpha Mask",
                                    )
                                    .changed()
                                {
                                    dirty_composite = true;
                                }
                                if ui
                                    .selectable_value(
                                        &mut layer.alpha_mask_mode,
                                        AlphaMaskMode::InverseMask,
                                        "Inverse Alpha",
                                    )
                                    .changed()
                                {
                                    dirty_composite = true;
                                }
                            });
                    });

                    // 8 Color Labels
                    ui.horizontal(|ui| {
                        ui.label("Tag:");
                        for lbl in ALL_COLOR_LABELS {
                            let c = label_color32(lbl);
                            let selected = layer.color_label == lbl;
                            let (rect, resp) =
                                ui.allocate_exact_size(egui::vec2(16.0, 14.0), egui::Sense::click());
                            ui.painter().rect_filled(rect, 3.0, c);
                            if selected {
                                ui.painter().rect_stroke(
                                    rect,
                                    3.0,
                                    egui::Stroke::new(2.0_f32, egui::Color32::WHITE),
                                );
                            }
                            if resp.on_hover_text(format!("{lbl:?}")).clicked() {
                                layer.color_label = lbl;
                            }
                        }
                    });
                }

                if let Some(m) = blend_changed {
                    state.set_active_layer_blend_mode(m);
                }
                if dirty_composite {
                    state.composite_dirty = true;
                }

                // Layer Operations Bar
                let layer_count = state.doc.layers.len();
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                    if ui
                        .add_enabled(active_idx + 1 < layer_count, egui::Button::new("⤒").small())
                        .on_hover_text("Move Layer to Top")
                        .clicked()
                    {
                        state.reorder_layer(active_idx, layer_count - 1);
                    }
                    if ui
                        .add_enabled(active_idx + 1 < layer_count, egui::Button::new("↑").small())
                        .on_hover_text("Move Layer Up")
                        .clicked()
                    {
                        state.reorder_layer(active_idx, active_idx + 1);
                    }
                    if ui
                        .add_enabled(active_idx > 0, egui::Button::new("↓").small())
                        .on_hover_text("Move Layer Down")
                        .clicked()
                    {
                        state.reorder_layer(active_idx, active_idx - 1);
                    }
                    if ui
                        .add_enabled(active_idx > 0, egui::Button::new("⤓").small())
                        .on_hover_text("Move Layer to Bottom")
                        .clicked()
                    {
                        state.reorder_layer(active_idx, 0);
                    }
                    if ui
                        .small_button("Move")
                        .on_hover_text("Move / Scale / Rotate Active Layer on Canvas (Free Transform)")
                        .clicked()
                    {
                        state.begin_transform_session();
                    }
                    if ui.small_button("Dup").on_hover_text("Duplicate Layer").clicked() {
                        state.duplicate_layer(active_idx);
                    }
                    if ui
                        .add_enabled(active_idx > 0, egui::Button::new("Merge").small())
                        .on_hover_text("Merge Down")
                        .clicked()
                    {
                        state.merge_down();
                    }
                    if ui.small_button("Flatten").on_hover_text("Flatten All Layers").clicked() {
                        state.flatten_all();
                    }
                    if ui.small_button("Clear").on_hover_text("Clear Active Layer").clicked() {
                        state.clear_active_layer();
                    }
                    if ui
                        .add_enabled(layer_count > 1, egui::Button::new("Del").small())
                        .on_hover_text("Delete Active Layer")
                        .clicked()
                    {
                        state.delete_layer(active_idx);
                    }
                });
            }

            ui.separator();

            // ---- Layer Stack (Top-to-Bottom, with Drag-and-Drop & Per-Row ▲/▼) ----
            let mut select_layer_id: Option<String> = None;
            let mut toggle_vis_idx: Option<usize> = None;
            let mut commit_rename: Option<(usize, String)> = None;
            let mut reorder_op: Option<(usize, usize)> = None;
            let active_id = state.doc.active_layer_id.clone();
            let total_layers = state.doc.layers.len();
            let pointer_pos = ui.input(|i| i.pointer.hover_pos());
            let pointer_released = ui.input(|i| i.pointer.any_released());
            let mut hovered_drop_idx: Option<usize> = None;

            egui::ScrollArea::vertical()
                .id_salt("sf_layers_scroll")
                .max_height(260.0)
                .show(ui, |ui| {
                    for rev_i in (0..total_layers).rev() {
                        let layer = &state.doc.layers[rev_i];
                        let is_active = active_id.as_deref() == Some(layer.id.as_str());
                        let is_dragging_this = ui_state.dragging_layer_idx == Some(rev_i);
                        let is_renaming =
                            ui_state.renaming_layer_id.as_deref() == Some(layer.id.as_str());

                        let frame_fill = if is_dragging_this {
                            egui::Color32::from_rgb(64, 96, 148)
                        } else if is_active {
                            egui::Color32::from_rgb(48, 66, 94)
                        } else {
                            egui::Color32::from_rgb(32, 35, 42)
                        };

                        let row_resp = egui::Frame::none()
                            .fill(frame_fill)
                            .rounding(4.0)
                            .inner_margin(egui::Margin::symmetric(6.0, 4.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    // Drag handle (drag vertically to reorder in stack)
                                    let drag_resp = ui
                                        .add(
                                            egui::Label::new(
                                                egui::RichText::new("☰")
                                                    .color(egui::Color32::from_gray(145)),
                                            )
                                            .sense(egui::Sense::click_and_drag()),
                                        )
                                        .on_hover_text("Drag to reorder layer in stack");
                                    if drag_resp.drag_started() {
                                        ui_state.dragging_layer_idx = Some(rev_i);
                                        select_layer_id = Some(layer.id.clone());
                                    }

                                    // Color tag bar
                                    let (bar_rect, _) = ui.allocate_exact_size(
                                        egui::vec2(4.0, 20.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().rect_filled(
                                        bar_rect,
                                        2.0,
                                        label_color32(layer.color_label),
                                    );

                                    paint_layer_icon(ui, layer);

                                    // Visibility toggle
                                    let eye = if layer.visible { "👁" } else { "—" };
                                    if ui.small_button(eye).clicked() {
                                        toggle_vis_idx = Some(rev_i);
                                    }

                                    // Kind badge
                                    let (badge_text, badge_color) = match layer.kind {
                                        LayerKind::Raster => {
                                            ("IMG", egui::Color32::from_rgb(150, 170, 200))
                                        }
                                        LayerKind::Group => {
                                            ("GRP", egui::Color32::from_rgb(230, 190, 110))
                                        }
                                        LayerKind::Text => {
                                            ("TXT", egui::Color32::from_rgb(160, 220, 160))
                                        }
                                        LayerKind::Effect => {
                                            ("FX", egui::Color32::from_rgb(110, 210, 255))
                                        }
                                        LayerKind::Background => {
                                            ("BG", egui::Color32::from_rgb(180, 180, 180))
                                        }
                                    };
                                    ui.label(
                                        egui::RichText::new(format!("[{badge_text}]"))
                                            .color(badge_color)
                                            .small()
                                            .strong(),
                                    );
                                    if layer.blend_mode != BlendMode::Normal {
                                        let (bm_tag, bm_col) = blend_mode_badge(layer.blend_mode);
                                        ui.label(
                                            egui::RichText::new(format!("[{bm_tag}]"))
                                                .color(bm_col)
                                                .small()
                                                .strong(),
                                        )
                                        .on_hover_text(format!(
                                            "Blending Layer: {}",
                                            layer.blend_mode.display_name()
                                        ));
                                    }
                                    if layer.is_reference {
                                        ui.label(
                                            egui::RichText::new("[REF]")
                                                .color(egui::Color32::from_rgb(100, 235, 195))
                                                .small()
                                                .strong(),
                                        )
                                        .on_hover_text("Reference Layer (Paint Bucket fills inside these lines)");
                                    }
                                    if layer.mask.is_some() {
                                        ui.label(
                                            egui::RichText::new("[MSK]")
                                                .color(egui::Color32::from_rgb(235, 175, 110))
                                                .small()
                                                .strong(),
                                        )
                                        .on_hover_text("Layer has an Alpha Mask");
                                    }

                                    // Layer name / inline rename
                                    if is_renaming {
                                        let resp = ui.add(
                                            egui::TextEdit::singleline(&mut ui_state.rename_buffer)
                                                .desired_width(100.0),
                                        );
                                        if resp.lost_focus()
                                            || ui.input(|i| i.key_pressed(egui::Key::Enter))
                                        {
                                            commit_rename =
                                                Some((rev_i, ui_state.rename_buffer.clone()));
                                            ui_state.renaming_layer_id = None;
                                        }
                                    } else {
                                        let mut title = layer.name.clone();
                                        if layer.clipping_mask {
                                            title = format!("↳ {title}");
                                        }
                                        if layer.locked {
                                            title.push_str(" 🔒");
                                        }
                                        let resp = ui.selectable_label(is_active, title);
                                        if resp.clicked() {
                                            select_layer_id = Some(layer.id.clone());
                                        }
                                        if resp.double_clicked() {
                                            ui_state.renaming_layer_id = Some(layer.id.clone());
                                            ui_state.rename_buffer = layer.name.clone();
                                        }
                                    }

                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .add_enabled(
                                                    rev_i > 0,
                                                    egui::Button::new("▼").small(),
                                                )
                                                .on_hover_text("Move Down")
                                                .clicked()
                                            {
                                                reorder_op = Some((rev_i, rev_i - 1));
                                            }
                                            if ui
                                                .add_enabled(
                                                    rev_i + 1 < total_layers,
                                                    egui::Button::new("▲").small(),
                                                )
                                                .on_hover_text("Move Up")
                                                .clicked()
                                            {
                                                reorder_op = Some((rev_i, rev_i + 1));
                                            }
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "{:.0}%",
                                                    layer.opacity * 100.0
                                                ))
                                                .small()
                                                .weak(),
                                            );
                                        },
                                    );
                                });
                            });

                        if let (Some(drag_from), Some(ppos)) =
                            (ui_state.dragging_layer_idx, pointer_pos)
                        {
                            if row_resp.response.rect.contains(ppos) && drag_from != rev_i {
                                hovered_drop_idx = Some(rev_i);
                                let y = if drag_from < rev_i {
                                    row_resp.response.rect.top()
                                } else {
                                    row_resp.response.rect.bottom()
                                };
                                ui.painter().line_segment(
                                    [
                                        egui::pos2(row_resp.response.rect.left(), y),
                                        egui::pos2(row_resp.response.rect.right(), y),
                                    ],
                                    egui::Stroke::new(2.5_f32, egui::Color32::from_rgb(90, 175, 255)),
                                );
                            }
                        }
                    }
                });

            if let Some(drag_from) = ui_state.dragging_layer_idx {
                if pointer_released {
                    if let Some(drop_to) = hovered_drop_idx {
                        if drag_from != drop_to {
                            reorder_op = Some((drag_from, drop_to));
                        }
                    }
                    ui_state.dragging_layer_idx = None;
                }
            }

            if let Some(id) = select_layer_id {
                state.select_layer(&id);
            }
            if let Some((from, to)) = reorder_op {
                state.reorder_layer(from, to);
            }
            if let Some(idx) = toggle_vis_idx {
                if let Some(l) = state.doc.layers.get_mut(idx) {
                    l.visible = !l.visible;
                    state.composite_dirty = true;
                }
            }
            if let Some((idx, new_name)) = commit_rename {
                if !new_name.trim().is_empty() {
                    if let Some(l) = state.doc.layers.get_mut(idx) {
                        l.name = new_name.trim().to_string();
                    }
                }
            }

            // ---- Live Special FX Inspector ----
            if let Some(active_idx) = state.active_layer_index() {
                let is_fx = state
                    .doc
                    .layers
                    .get(active_idx)
                    .map(|l| l.kind == LayerKind::Effect)
                    .unwrap_or(false);
                if is_fx {
                    ui.separator();
                    let mut fx_changed = false;
                    let mut do_rasterize = false;

                    egui::CollapsingHeader::new(
                        egui::RichText::new("✦ Live Special FX Inspector")
                            .color(egui::Color32::from_rgb(110, 210, 255))
                            .strong(),
                    )
                    .default_open(true)
                    .show(ui, |ui| {
                        if let Some(layer) = state.doc.layers.get_mut(active_idx) {
                            if let Some(ref mut fx) = layer.fx_data {
                                fx_changed |= show_fx_inspector_controls(ui, fx);
                            }
                        }
                        ui.add_space(4.0);
                        if ui
                            .button("Rasterize FX Layer")
                            .on_hover_text("Bake this Special FX layer into a Raster pixel layer")
                            .clicked()
                        {
                            do_rasterize = true;
                        }
                    });

                    if fx_changed {
                        state.composite_dirty = true;
                    }
                    if do_rasterize {
                        state.rasterize_active_fx_layer();
                    }
                }
            }

            ui.separator();

            // ---- Background Row ----
            ui.horizontal(|ui| {
                let eye = if state.doc.background_visible {
                    "👁"
                } else {
                    "—"
                };
                if ui.small_button(eye).clicked() {
                    state.doc.background_visible = !state.doc.background_visible;
                    state.composite_dirty = true;
                }
                ui.label(egui::RichText::new("Background").strong());
                let mut bg = [
                    state.doc.background_color.r,
                    state.doc.background_color.g,
                    state.doc.background_color.b,
                ];
                if ui.color_edit_button_srgb(&mut bg).changed() {
                    state.doc.background_color = ColorRgba::rgb(bg[0], bg[1], bg[2]);
                    state.composite_dirty = true;
                }
            });
        });
    state.panels.layer_editor = open;
}

fn paint_layer_icon(ui: &mut egui::Ui, layer: &LayerNode) {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let inner = rect.shrink(3.0);
    let seed = layer.id.bytes().fold(0x811c9dc5_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x01000193)
    });
    let (ink, tip) = match layer.kind {
        LayerKind::Raster => (egui::Color32::from_rgb(154, 185, 221), "Raster image layer"),
        LayerKind::Group => (egui::Color32::from_rgb(226, 185, 105), "Layer group"),
        LayerKind::Text => (egui::Color32::from_rgb(139, 211, 164), "Text layer"),
        LayerKind::Background => (egui::Color32::from_rgb(178, 188, 201), "Background layer"),
        LayerKind::Effect => (egui::Color32::from_rgb(106, 206, 239), "Live effect layer"),
    };
    painter.rect_filled(rect, 4.0, egui::Color32::from_rgb(27, 31, 38));
    painter.rect_stroke(
        rect,
        4.0,
        egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(66, 74, 85)),
    );

    match layer.kind {
        LayerKind::Raster => {
            let cell = inner.width() / 3.0;
            for y in 0..3 {
                for x in 0..3 {
                    if (seed.rotate_left((x + y * 3) * 3) >> 28) & 1 == 1 || x == y {
                        let tile = egui::Rect::from_min_size(
                            inner.min + egui::vec2(x as f32 * cell, y as f32 * cell),
                            egui::vec2(cell - 0.7, cell - 0.7),
                        );
                        painter.rect_filled(tile, 0.6, ink);
                    }
                }
            }
        }
        LayerKind::Group => {
            let folder = egui::Rect::from_min_max(
                egui::pos2(inner.left(), inner.top() + 3.0),
                inner.right_bottom(),
            );
            painter.rect_filled(
                egui::Rect::from_min_size(inner.min, egui::vec2(inner.width() * 0.44, 4.0)),
                1.0,
                ink,
            );
            painter.rect_filled(folder, 2.0, ink);
        }
        LayerKind::Text => {
            painter.text(
                inner.center() + egui::vec2(0.0, -0.5),
                egui::Align2::CENTER_CENTER,
                "T",
                egui::FontId::proportional(15.0),
                ink,
            );
            painter.line_segment(
                [
                    egui::pos2(inner.left() + 1.0, inner.bottom() - 0.5),
                    egui::pos2(inner.right() - 1.0, inner.bottom() - 0.5),
                ],
                egui::Stroke::new(1.0_f32, ink),
            );
        }
        LayerKind::Background => {
            let cell = inner.width() / 3.0;
            for y in 0..3 {
                for x in 0..3 {
                    let color = if (x + y) % 2 == 0 { ink } else { egui::Color32::from_gray(72) };
                    let tile = egui::Rect::from_min_size(
                        inner.min + egui::vec2(x as f32 * cell, y as f32 * cell),
                        egui::vec2(cell - 0.4, cell - 0.4),
                    );
                    painter.rect_filled(tile, 0.0, color);
                }
            }
        }
        LayerKind::Effect => {
            let effect = layer.fx_data.as_ref().map(FxLayerData::kind);
            if matches!(effect, Some(crate::types::FxKind::Halftone | crate::types::FxKind::Pixelate)) {
                for y in 0..3 {
                    for x in 0..3 {
                        painter.circle_filled(
                            egui::pos2(inner.left() + 3.0 + x as f32 * 4.0, inner.top() + 3.0 + y as f32 * 4.0),
                            1.0 + ((seed >> ((x + y * 3) % 16)) & 1) as f32 * 0.4,
                            ink,
                        );
                    }
                }
            } else if matches!(effect, Some(crate::types::FxKind::Blur | crate::types::FxKind::DropShadow)) {
                for y in 0..3 {
                    let row_y = inner.top() + 4.0 + y as f32 * 4.0;
                    painter.line_segment(
                        [egui::pos2(inner.left() + 1.0, row_y), egui::pos2(inner.right() - y as f32, row_y)],
                        egui::Stroke::new(1.0_f32 + (2 - y) as f32 * 0.35, ink),
                    );
                }
            } else {
                let center = inner.center();
                painter.circle_filled(center, 2.2, ink);
                for ray in 0..4 {
                    let theta = ray as f32 * std::f32::consts::FRAC_PI_2;
                    let direction = egui::vec2(theta.cos(), theta.sin());
                    painter.line_segment(
                        [center + direction * 3.3, center + direction * 7.0],
                        egui::Stroke::new(1.0_f32, ink),
                    );
                }
            }
        }
    }

    let tooltip = layer
        .fx_data
        .as_ref()
        .filter(|_| layer.kind == LayerKind::Effect)
        .map(|fx| format!("Live effect · {}", fx.kind().display_name()))
        .unwrap_or_else(|| tip.to_string());
    response.on_hover_text(tooltip);
}

const ALL_COLOR_LABELS: [LayerColorLabel; 8] = [
    LayerColorLabel::None,
    LayerColorLabel::Red,
    LayerColorLabel::Orange,
    LayerColorLabel::Yellow,
    LayerColorLabel::Green,
    LayerColorLabel::Blue,
    LayerColorLabel::Purple,
    LayerColorLabel::Gray,
];

fn blend_mode_badge(mode: BlendMode) -> (&'static str, egui::Color32) {
    match mode {
        BlendMode::Multiply => ("MUL", egui::Color32::from_rgb(195, 140, 250)),
        BlendMode::Darken => ("DRK", egui::Color32::from_rgb(175, 130, 235)),
        BlendMode::ColorBurn => ("BRN", egui::Color32::from_rgb(220, 120, 190)),
        BlendMode::LinearBurn => ("LBN", egui::Color32::from_rgb(210, 115, 180)),
        BlendMode::Glow => ("GLW", egui::Color32::from_rgb(255, 225, 105)),
        BlendMode::SoftGlow => ("SGL", egui::Color32::from_rgb(250, 215, 130)),
        BlendMode::Add => ("ADD", egui::Color32::from_rgb(255, 235, 135)),
        BlendMode::Screen => ("SCR", egui::Color32::from_rgb(245, 220, 145)),
        BlendMode::ColorDodge => ("DDG", egui::Color32::from_rgb(255, 200, 95)),
        BlendMode::Lighten => ("LGT", egui::Color32::from_rgb(230, 220, 165)),
        BlendMode::Overlay => ("OVR", egui::Color32::from_rgb(245, 165, 95)),
        BlendMode::SoftLight => ("SFT", egui::Color32::from_rgb(240, 175, 115)),
        BlendMode::HardLight => ("HRD", egui::Color32::from_rgb(245, 145, 85)),
        BlendMode::VividLight => ("VVD", egui::Color32::from_rgb(250, 130, 90)),
        BlendMode::LinearLight => ("LNL", egui::Color32::from_rgb(245, 140, 100)),
        BlendMode::PinLight => ("PIN", egui::Color32::from_rgb(235, 155, 110)),
        BlendMode::HardMix => ("MIX", egui::Color32::from_rgb(250, 120, 120)),
        BlendMode::Difference => ("DIF", egui::Color32::from_rgb(130, 230, 195)),
        BlendMode::Exclusion => ("EXC", egui::Color32::from_rgb(120, 215, 190)),
        BlendMode::Hue => ("HUE", egui::Color32::from_rgb(115, 195, 250)),
        BlendMode::Saturation => ("SAT", egui::Color32::from_rgb(115, 205, 245)),
        BlendMode::Color => ("CLR", egui::Color32::from_rgb(125, 185, 255)),
        BlendMode::Luminosity => ("LUM", egui::Color32::from_rgb(175, 210, 245)),
        BlendMode::Replace => ("RPL", egui::Color32::from_rgb(200, 200, 200)),
        BlendMode::Normal => ("NRM", egui::Color32::from_gray(160)),
    }
}

fn label_color32(lbl: LayerColorLabel) -> egui::Color32 {
    match lbl {
        LayerColorLabel::None => egui::Color32::from_rgb(65, 70, 80),
        LayerColorLabel::Red => egui::Color32::from_rgb(228, 76, 76),
        LayerColorLabel::Orange => egui::Color32::from_rgb(240, 148, 58),
        LayerColorLabel::Yellow => egui::Color32::from_rgb(240, 212, 68),
        LayerColorLabel::Green => egui::Color32::from_rgb(82, 198, 118),
        LayerColorLabel::Blue => egui::Color32::from_rgb(76, 152, 240),
        LayerColorLabel::Purple => egui::Color32::from_rgb(168, 108, 240),
        LayerColorLabel::Gray => egui::Color32::from_rgb(150, 155, 165),
    }
}

fn edit_color_rgba(ui: &mut egui::Ui, label: &str, c: &mut ColorRgba) -> bool {
    let mut arr = [c.r, c.g, c.b, c.a];
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(label);
        if ui.color_edit_button_srgba_unmultiplied(&mut arr).changed() {
            *c = ColorRgba::new(arr[0], arr[1], arr[2], arr[3]);
            changed = true;
        }
    });
    changed
}

/// Renders live controls for all 9 `FxLayerData` variants. Returns true if any parameter changed.
pub fn show_fx_inspector_controls(ui: &mut egui::Ui, fx: &mut FxLayerData) -> bool {
    let mut changed = false;
    match fx {
        FxLayerData::ExtractOutline {
            threshold,
            thickness,
            color,
            overlay_original,
            mode,
            detail,
            smoothing,
            black_point,
            black_softness,
            contrast,
            invert_tones,
        } => {
            ui.label(
                egui::RichText::new("Extract Line Drawing")
                    .strong()
                    .small()
                    .color(egui::Color32::from_rgb(135, 215, 245)),
            );

            // One-click artist presets
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new("Presets:").small().weak());
                if ui.small_button("Clean Ink").clicked() {
                    *mode = crate::types::OutlineMode::HybridInk;
                    *threshold = 0.12;
                    *thickness = 1.4;
                    *detail = 1.25;
                    *smoothing = 0.75;
                    *black_point = 0.22;
                    *black_softness = 0.14;
                    *contrast = 1.85;
                    *invert_tones = false;
                    changed = true;
                }
                if ui.small_button("Comic / Manga").clicked() {
                    *mode = crate::types::OutlineMode::HybridInk;
                    *threshold = 0.10;
                    *thickness = 1.7;
                    *detail = 1.5;
                    *smoothing = 0.85;
                    *black_point = 0.36;
                    *black_softness = 0.10;
                    *contrast = 2.6;
                    *invert_tones = false;
                    changed = true;
                }
                if ui.small_button("Pencil").clicked() {
                    *mode = crate::types::OutlineMode::DifferenceOfGaussians;
                    *threshold = 0.08;
                    *thickness = 1.0;
                    *detail = 1.4;
                    *smoothing = 0.6;
                    *black_point = 0.28;
                    *black_softness = 0.34;
                    *contrast = 1.15;
                    *invert_tones = false;
                    changed = true;
                }
                if ui.small_button("Technical").clicked() {
                    *mode = crate::types::OutlineMode::SobelEdges;
                    *threshold = 0.14;
                    *thickness = 1.0;
                    *detail = 1.3;
                    *smoothing = 0.35;
                    *black_point = 0.0;
                    *black_softness = 0.12;
                    *contrast = 2.2;
                    *invert_tones = false;
                    changed = true;
                }
            });

            egui::ComboBox::from_id_salt("sf_outline_mode")
                .selected_text(mode.display_name())
                .show_ui(ui, |ui| {
                    for m in crate::types::OutlineMode::ALL {
                        changed |= ui
                            .selectable_value(mode, m, m.display_name())
                            .changed();
                    }
                });

            ui.add_space(2.0);
            changed |= ui
                .add(egui::Slider::new(threshold, 0.01..=0.95).text("Edge Threshold"))
                .on_hover_text("Lower values pick up finer edges; higher values keep only major contours")
                .changed();
            changed |= ui
                .add(egui::Slider::new(detail, 0.0..=2.5).text("Line Definition"))
                .on_hover_text("Boosts fine ridge & crease definition (eyes, hair, folds, internal details)")
                .changed();
            changed |= ui
                .add(egui::Slider::new(contrast, 0.4..=4.0).text("Line Crispness"))
                .on_hover_text("Sharpens ink density so lines read crisp and solid instead of faint gray")
                .changed();
            changed |= ui
                .add(egui::Slider::new(thickness, 0.5..=12.0).text("Line Weight"))
                .on_hover_text("Thins (<1.0) or thickens (>1.0) extracted line strokes")
                .changed();
            changed |= ui
                .add(egui::Slider::new(smoothing, 0.0..=4.0).text("Pre-Denoise"))
                .on_hover_text("Smooths photo grain/JPEG noise before line extraction")
                .changed();

            ui.separator();
            ui.label(egui::RichText::new("Mid-Range Blacks & Shadows").small().weak());
            changed |= ui
                .add(egui::Slider::new(black_point, 0.0..=0.85).text("Mid-Range Blacks"))
                .on_hover_text("Fills dark and mid-range shadow regions with solid ink instead of hollow outlines (0 = edges only)")
                .changed();
            changed |= ui
                .add(egui::Slider::new(black_softness, 0.02..=0.60).text("Black Roll-Off"))
                .on_hover_text("Low = graphic hard comic blacks; high = soft graphite/charcoal mid-tone shading")
                .changed();

            ui.separator();
            changed |= edit_color_rgba(ui, "Ink Color:", color);
            ui.horizontal(|ui| {
                changed |= ui.checkbox(overlay_original, "Overlay Original").changed();
                changed |= ui
                    .checkbox(invert_tones, "Invert Tones")
                    .on_hover_text("Enable for white-on-black sketches or inverted artwork")
                    .changed();
            });
        }
        FxLayerData::Glow {
            radius,
            intensity,
            threshold,
            color_tint,
            inner,
        } => {
            ui.label(egui::RichText::new("Glow / Bloom").weak().small());
            changed |= ui.add(egui::Slider::new(radius, 0.5..=48.0).text("Radius")).changed();
            changed |= ui.add(egui::Slider::new(intensity, 0.1..=4.0).text("Intensity")).changed();
            changed |= ui.add(egui::Slider::new(threshold, 0.0..=0.98).text("Threshold")).changed();
            changed |= ui.checkbox(inner, "Inner Glow").changed();

            let mut use_tint = color_tint.is_some();
            if ui.checkbox(&mut use_tint, "Custom Color Tint").changed() {
                *color_tint = if use_tint {
                    Some(ColorRgba::rgb(120, 210, 255))
                } else {
                    None
                };
                changed = true;
            }
            if let Some(ref mut tint) = color_tint {
                changed |= edit_color_rgba(ui, "Tint:", tint);
            }
        }
        FxLayerData::Particles {
            preset,
            count,
            size,
            angle_deg,
            speed,
            color,
            seed,
        } => {
            ui.label(egui::RichText::new("Procedural Particles").weak().small());
            egui::ComboBox::from_label("Preset")
                .selected_text(format!("{preset:?}"))
                .show_ui(ui, |ui| {
                    for p in [
                        ParticlePreset::Sparks,
                        ParticlePreset::Embers,
                        ParticlePreset::Snowflakes,
                        ParticlePreset::Starlight,
                        ParticlePreset::Rain,
                        ParticlePreset::DustMotes,
                    ] {
                        if ui.selectable_value(preset, p, format!("{p:?}")).changed() {
                            changed = true;
                        }
                    }
                });
            changed |= ui.add(egui::Slider::new(count, 1..=1000).text("Count")).changed();
            changed |= ui.add(egui::Slider::new(size, 0.5..=24.0).text("Size")).changed();
            changed |= ui.add(egui::Slider::new(angle_deg, -180.0..=180.0).text("Angle (°)")).changed();
            changed |= ui.add(egui::Slider::new(speed, 0.0..=40.0).text("Speed")).changed();
            changed |= edit_color_rgba(ui, "Particle Color:", color);
            ui.horizontal(|ui| {
                ui.label(format!("Seed: {seed}"));
                if ui.small_button("Randomize Seed").clicked() {
                    *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    changed = true;
                }
            });
        }
        FxLayerData::DropShadow {
            offset_x,
            offset_y,
            blur_radius,
            color,
            opacity,
        } => {
            ui.label(egui::RichText::new("Drop Shadow").weak().small());
            changed |= ui.add(egui::Slider::new(offset_x, -64.0..=64.0).text("Offset X")).changed();
            changed |= ui.add(egui::Slider::new(offset_y, -64.0..=64.0).text("Offset Y")).changed();
            changed |= ui.add(egui::Slider::new(blur_radius, 0.0..=32.0).text("Blur")).changed();
            changed |= ui.add(egui::Slider::new(opacity, 0.0..=1.0).text("Opacity")).changed();
            changed |= edit_color_rgba(ui, "Shadow Color:", color);
        }
        FxLayerData::ChromaticAberration {
            shift_x,
            shift_y,
            glitch_scanlines,
            seed,
        } => {
            ui.label(egui::RichText::new("Chromatic Aberration / Glitch").weak().small());
            changed |= ui.add(egui::Slider::new(shift_x, -32.0..=32.0).text("Shift X")).changed();
            changed |= ui.add(egui::Slider::new(shift_y, -32.0..=32.0).text("Shift Y")).changed();
            changed |= ui
                .add(egui::Slider::new(glitch_scanlines, 0.0..=1.0).text("Glitch"))
                .changed();
            ui.horizontal(|ui| {
                ui.label(format!("Seed: {seed}"));
                if ui.small_button("Randomize").clicked() {
                    *seed = seed.wrapping_add(9973);
                    changed = true;
                }
            });
        }
        FxLayerData::Halftone {
            cell_size,
            angle_deg,
            ink_color,
            pattern,
        } => {
            ui.label(egui::RichText::new("Halftone Screen").weak().small());
            egui::ComboBox::from_label("Pattern")
                .selected_text(format!("{pattern:?}"))
                .show_ui(ui, |ui| {
                    for p in [HalftonePattern::Dot, HalftonePattern::Line, HalftonePattern::Cross] {
                        if ui.selectable_value(pattern, p, format!("{p:?}")).changed() {
                            changed = true;
                        }
                    }
                });
            changed |= ui.add(egui::Slider::new(cell_size, 2.0..=32.0).text("Cell Size")).changed();
            changed |= ui.add(egui::Slider::new(angle_deg, 0.0..=180.0).text("Angle (°)")).changed();
            changed |= edit_color_rgba(ui, "Ink Color:", ink_color);
        }
        FxLayerData::Blur {
            radius,
            angle_deg,
            mode,
        } => {
            ui.label(egui::RichText::new("Live Blur").weak().small());
            egui::ComboBox::from_label("Blur Mode")
                .selected_text(format!("{mode:?}"))
                .show_ui(ui, |ui| {
                    for m in [BlurMode::Gaussian, BlurMode::Motion, BlurMode::Radial] {
                        if ui.selectable_value(mode, m, format!("{m:?}")).changed() {
                            changed = true;
                        }
                    }
                });
            changed |= ui.add(egui::Slider::new(radius, 0.0..=48.0).text("Radius")).changed();
            if matches!(mode, BlurMode::Motion) {
                changed |= ui.add(egui::Slider::new(angle_deg, -180.0..=180.0).text("Angle (°)")).changed();
            }
        }
        FxLayerData::Pixelate { block_size } => {
            ui.label(egui::RichText::new("Pixelate / Mosaic").weak().small());
            changed |= ui.add(egui::Slider::new(block_size, 1..=64).text("Block Size")).changed();
        }
        FxLayerData::Emboss {
            angle_deg,
            strength,
            height,
        } => {
            ui.label(egui::RichText::new("Emboss / Relief").weak().small());
            changed |= ui.add(egui::Slider::new(angle_deg, 0.0..=360.0).text("Light Angle (°)")).changed();
            changed |= ui.add(egui::Slider::new(strength, 0.1..=5.0).text("Strength")).changed();
            changed |= ui.add(egui::Slider::new(height, 0.5..=8.0).text("Height")).changed();
        }
        FxLayerData::GradientMap {
            shadow,
            midtone,
            highlight,
            intensity,
        } => {
            ui.label(egui::RichText::new("Gradient Map (Luminance Recolor)").weak().small());
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("Sunset").clicked() {
                    *shadow = ColorRgba::rgb(22, 18, 56);
                    *midtone = ColorRgba::rgb(215, 72, 108);
                    *highlight = ColorRgba::rgb(255, 232, 148);
                    changed = true;
                }
                if ui.small_button("Cyber").clicked() {
                    *shadow = ColorRgba::rgb(10, 12, 34);
                    *midtone = ColorRgba::rgb(160, 35, 195);
                    *highlight = ColorRgba::rgb(70, 240, 255);
                    changed = true;
                }
                if ui.small_button("Sepia").clicked() {
                    *shadow = ColorRgba::rgb(32, 20, 14);
                    *midtone = ColorRgba::rgb(148, 104, 68);
                    *highlight = ColorRgba::rgb(246, 232, 202);
                    changed = true;
                }
            });
            changed |= edit_color_rgba(ui, "Shadows:", shadow);
            changed |= edit_color_rgba(ui, "Midtones:", midtone);
            changed |= edit_color_rgba(ui, "Highlights:", highlight);
            changed |= ui.add(egui::Slider::new(intensity, 0.0..=1.0).text("Intensity")).changed();
        }
        FxLayerData::Levels {
            black_in,
            gamma,
            white_in,
            black_out,
            white_out,
        } => {
            ui.label(egui::RichText::new("Levels / Tone Curve").weak().small());
            changed |= ui.add(egui::Slider::new(black_in, 0.0..=0.95).text("Black Input")).changed();
            changed |= ui.add(egui::Slider::new(gamma, 0.2..=3.5).text("Midtone Gamma")).changed();
            changed |= ui.add(egui::Slider::new(white_in, 0.05..=1.0).text("White Input")).changed();
            if *white_in <= *black_in + 0.02 {
                *white_in = (*black_in + 0.02).min(1.0);
            }
            changed |= ui.add(egui::Slider::new(black_out, 0.0..=1.0).text("Black Output")).changed();
            changed |= ui.add(egui::Slider::new(white_out, 0.0..=1.0).text("White Output")).changed();
        }
    }
    changed
}
