use std::f32::consts::TAU;
use std::fs;

use crate::engine::color_engine::{
    compute_color_harmony, extract_palette_from_buffer, hex_to_rgb, hsl_to_rgb, hsv_to_rgb,
    parse_color_palette, randomize_color, rgb_to_cmyk, rgb_to_hex, rgb_to_hsl, rgb_to_hsv,
    serialize_color_palette,
};
use crate::state::StudioState;
use crate::types::{ColorHarmonyMode, ColorPalette, ColorRgba, PaletteRole, GradientStop, ToolId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColorEditorTab {
    #[default]
    Wheel,
    Sliders,
    Harmonies,
    Gradients,
    Reference,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColorSliderSpace {
    #[default]
    Hsl,
    Hsv,
    Rgb,
    Cmyk,
}

pub struct ColorPanelState {
    pub tab: ColorEditorTab,
    pub slider_space: ColorSliderSpace,
    pub harmony_mode: ColorHarmonyMode,
    pub randomizer_amount: f32,
    pub randomizer_seed: u64,
    pub hex_input: String,
    pub last_synced_color: Option<ColorRgba>,
    pub selected_palette_idx: usize,
    pub new_palette_name: String,
    pub wheel_tex: Option<egui::TextureHandle>,
    pub sl_tex: Option<egui::TextureHandle>,
    pub sl_cached_hue: f32,
    pub ref_tex: Option<egui::TextureHandle>,
    pub ref_tex_sig: (u32, u32, usize),
}

impl Default for ColorPanelState {
    fn default() -> Self {
        Self {
            tab: ColorEditorTab::Wheel,
            slider_space: ColorSliderSpace::Hsl,
            harmony_mode: ColorHarmonyMode::Complementary,
            randomizer_amount: 0.35,
            randomizer_seed: 1,
            hex_input: "#1C1E24".to_string(),
            last_synced_color: None,
            selected_palette_idx: 0,
            new_palette_name: "My Palette".to_string(),
            wheel_tex: None,
            sl_tex: None,
            sl_cached_hue: -1.0,
            ref_tex: None,
            ref_tex_sig: (0, 0, 0),
        }
    }
}

/// Renders the floating Color Editor and Color Palettes windows.
pub fn show_color_panels(
    ctx: &egui::Context,
    state: &mut StudioState,
    ui_state: &mut ColorPanelState,
) {
    if state.ui_hidden || state.presentation_mode || state.auto_hiding_now {
        return;
    }

    if state.panels.color_editor {
        show_color_editor(ctx, state, ui_state);
    }
    if state.panels.custom_colors {
        show_custom_palettes_window(ctx, state, ui_state);
    }
}

fn show_color_editor(
    ctx: &egui::Context,
    state: &mut StudioState,
    ui_state: &mut ColorPanelState,
) {
    if ui_state.last_synced_color != Some(state.active_color) {
        ui_state.hex_input = rgb_to_hex(state.active_color);
        ui_state.last_synced_color = Some(state.active_color);
    }

    let mut open = state.panels.color_editor;
    egui::Window::new("Color Editor")
        .id(egui::Id::new(("sf_color_editor", state.workspace_layout_rev)))
        .open(&mut open)
        .default_pos(egui::pos2(12.0, 440.0))
        .default_width(276.0)
        .constrain(true)
        .resizable(true)
        .show(ctx, |ui| {
            // Active color header + hex + transparent + randomizer
            ui.horizontal(|ui| {
                let c = state.active_color;
                let (swatch_rect, _) =
                    ui.allocate_exact_size(egui::vec2(34.0, 24.0), egui::Sense::hover());
                ui.painter().rect_filled(
                    swatch_rect,
                    4.0,
                    egui::Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a),
                );
                ui.painter().rect_stroke(
                    swatch_rect,
                    4.0,
                    egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(160, 168, 182)),
                );

                let resp = ui.add(
                    egui::TextEdit::singleline(&mut ui_state.hex_input).desired_width(78.0),
                );
                if resp.lost_focus() || (resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                {
                    let parsed = hex_to_rgb(&ui_state.hex_input);
                    state.set_active_color(parsed);
                    ui_state.last_synced_color = Some(parsed);
                    ui_state.hex_input = rgb_to_hex(parsed);
                }

                if ui
                    .selectable_label(state.transparent_color, "Transp")
                    .on_hover_text("Toggle Transparent Color / Clear Paint (X)")
                    .clicked()
                {
                    state.transparent_color = !state.transparent_color;
                }

                if ui
                    .button("Palettes")
                    .on_hover_text("Open Color Palettes (.skcolors)")
                    .clicked()
                {
                    state.panels.custom_colors = !state.panels.custom_colors;
                }
            });

            // Tab bar
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                ui.selectable_value(&mut ui_state.tab, ColorEditorTab::Wheel, "Wheel");
                ui.selectable_value(&mut ui_state.tab, ColorEditorTab::Sliders, "Sliders");
                ui.selectable_value(&mut ui_state.tab, ColorEditorTab::Harmonies, "Harmony");
                ui.selectable_value(&mut ui_state.tab, ColorEditorTab::Gradients, "Gradients");
                ui.selectable_value(&mut ui_state.tab, ColorEditorTab::Reference, "Ref Img");
            });

            ui.separator();

            match ui_state.tab {
                ColorEditorTab::Wheel => show_wheel_tab(ctx, ui, state, ui_state),
                ColorEditorTab::Sliders => show_sliders_tab(ui, state, ui_state),
                ColorEditorTab::Harmonies => show_harmonies_tab(ui, state, ui_state),
                ColorEditorTab::Gradients => show_gradients_tab(ui, state),
                ColorEditorTab::Reference => show_reference_tab(ctx, ui, state, ui_state),
            }

            ui.separator();

            // Color Randomizer
            ui.horizontal(|ui| {
                if ui.button("Randomize").clicked() {
                    ui_state.randomizer_seed = ui_state.randomizer_seed.wrapping_add(1);
                    let next = randomize_color(
                        state.active_color,
                        ui_state.randomizer_amount,
                        ui_state.randomizer_seed,
                    );
                    state.set_active_color(next);
                }
                ui.add(
                    egui::Slider::new(&mut ui_state.randomizer_amount, 0.05..=1.0)
                        .show_value(false),
                )
                .on_hover_text("Randomizer strength");
            });

            // Color History Strip
            ui.label(egui::RichText::new("Recent Colors").small().weak());
            let mut picked_hist = None;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
                for &hc in state.color_history.iter().take(16) {
                    if color_swatch_button(ui, hc, 16.0).clicked() {
                        picked_hist = Some(hc);
                    }
                }
            });
            if let Some(c) = picked_hist {
                state.set_active_color(c);
            }
        });
    state.panels.color_editor = open;
}

fn show_wheel_tab(
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    state: &mut StudioState,
    ui_state: &mut ColorPanelState,
) {
    let (mut h, mut s, mut l) = rgb_to_hsl(
        state.active_color.r,
        state.active_color.g,
        state.active_color.b,
    );

    // Ensure cached Hue ring texture
    let wheel_tex = ui_state.wheel_tex.get_or_insert_with(|| {
        let size = 160usize;
        let mut pixels = vec![egui::Color32::TRANSPARENT; size * size];
        let half = size as f32 * 0.5;
        let outer_r = half - 2.0;
        let inner_r = half * 0.72;
        for y in 0..size {
            for x in 0..size {
                let dx = x as f32 + 0.5 - half;
                let dy = y as f32 + 0.5 - half;
                let dist = dx.hypot(dy);
                if dist >= inner_r && dist <= outer_r {
                    let deg = dy.atan2(dx).rem_euclid(TAU).to_degrees();
                    let (r, g, b) = hsl_to_rgb(deg, 1.0, 0.5);
                    pixels[y * size + x] = egui::Color32::from_rgb(r, g, b);
                }
            }
        }
        ctx.load_texture(
            "sf_color_wheel_ring",
            egui::ColorImage {
                size: [size, size],
                pixels,
            },
            egui::TextureOptions::LINEAR,
        )
    });

    // Ensure SL square texture for current hue
    if ui_state.sl_tex.is_none() || (ui_state.sl_cached_hue - h).abs() > 0.5 {
        let sq = 96usize;
        let mut pixels = vec![egui::Color32::BLACK; sq * sq];
        for y in 0..sq {
            let lv = 1.0 - (y as f32 / (sq - 1) as f32);
            for x in 0..sq {
                let sv = x as f32 / (sq - 1) as f32;
                let (r, g, b) = hsl_to_rgb(h, sv, lv);
                pixels[y * sq + x] = egui::Color32::from_rgb(r, g, b);
            }
        }
        let img = egui::ColorImage {
            size: [sq, sq],
            pixels,
        };
        if let Some(ref mut tex) = ui_state.sl_tex {
            tex.set(img, egui::TextureOptions::LINEAR);
        } else {
            ui_state.sl_tex = Some(ctx.load_texture(
                "sf_color_sl_square",
                img,
                egui::TextureOptions::LINEAR,
            ));
        }
        ui_state.sl_cached_hue = h;
    }

    let wheel_size = 176.0_f32;
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(wheel_size, wheel_size), egui::Sense::click_and_drag());
    let painter = ui.painter();
    let center = rect.center();
    let outer_r = wheel_size * 0.5 - 2.0;
    let inner_r = wheel_size * 0.36;
    let sq_half = inner_r * 0.66;
    let sl_rect = egui::Rect::from_center_size(center, egui::vec2(sq_half * 2.0, sq_half * 2.0));

    // Paint hue ring
    painter.image(
        wheel_tex.id(),
        rect,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        egui::Color32::WHITE,
    );

    // Paint inner SL square
    if let Some(ref sl_tex) = ui_state.sl_tex {
        painter.image(
            sl_tex.id(),
            sl_rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
        painter.rect_stroke(
            sl_rect,
            1.0,
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(180, 186, 198)),
        );
    }

    // Handle pointer interaction
    let mut changed = false;
    if (resp.clicked() || resp.dragged()) && resp.interact_pointer_pos().is_some() {
        let pos = resp.interact_pointer_pos().unwrap();
        let v = pos - center;
        let dist = v.length();
        if sl_rect.contains(pos) || dist < inner_r {
            s = ((pos.x - sl_rect.left()) / sl_rect.width()).clamp(0.0, 1.0);
            l = (1.0 - (pos.y - sl_rect.top()) / sl_rect.height()).clamp(0.0, 1.0);
            changed = true;
        } else if dist <= outer_r + 12.0 {
            h = v.y.atan2(v.x).rem_euclid(TAU).to_degrees();
            changed = true;
        }
    }

    // Hue ring indicator
    let h_rad = h.to_radians();
    let mid_r = (inner_r + outer_r) * 0.5;
    let h_pos = center + egui::vec2(h_rad.cos(), h_rad.sin()) * mid_r;
    painter.circle_stroke(h_pos, 5.5, egui::Stroke::new(2.0_f32, egui::Color32::WHITE));
    painter.circle_stroke(h_pos, 3.8, egui::Stroke::new(1.0_f32, egui::Color32::BLACK));

    // SL indicator
    let sl_pos = egui::pos2(
        sl_rect.left() + s * sl_rect.width(),
        sl_rect.top() + (1.0 - l) * sl_rect.height(),
    );
    painter.circle_stroke(sl_pos, 5.0, egui::Stroke::new(2.0_f32, egui::Color32::WHITE));
    painter.circle_stroke(sl_pos, 3.5, egui::Stroke::new(1.0_f32, egui::Color32::BLACK));

    // Quick H / S / L sliders below wheel
    changed |= ui.add(egui::Slider::new(&mut h, 0.0..=359.9).text("H°")).changed();
    changed |= ui.add(egui::Slider::new(&mut s, 0.0..=1.0).text("S")).changed();
    changed |= ui.add(egui::Slider::new(&mut l, 0.0..=1.0).text("L")).changed();

    if changed {
        let (r, g, b) = hsl_to_rgb(h, s, l);
        state.set_active_color(ColorRgba::new(r, g, b, state.active_color.a));
    }
}

fn show_sliders_tab(
    ui: &mut egui::Ui,
    state: &mut StudioState,
    ui_state: &mut ColorPanelState,
) {
    ui.horizontal(|ui| {
        ui.selectable_value(&mut ui_state.slider_space, ColorSliderSpace::Hsl, "HSL");
        ui.selectable_value(&mut ui_state.slider_space, ColorSliderSpace::Hsv, "HSV");
        ui.selectable_value(&mut ui_state.slider_space, ColorSliderSpace::Rgb, "RGB");
        ui.selectable_value(&mut ui_state.slider_space, ColorSliderSpace::Cmyk, "CMYK");
    });
    ui.add_space(4.0);

    let c = state.active_color;
    match ui_state.slider_space {
        ColorSliderSpace::Hsl => {
            let (mut h, mut s, mut l) = rgb_to_hsl(c.r, c.g, c.b);
            let mut ch = false;
            ch |= ui.add(egui::Slider::new(&mut h, 0.0..=359.9).text("Hue")).changed();
            ch |= ui.add(egui::Slider::new(&mut s, 0.0..=1.0).text("Sat")).changed();
            ch |= ui.add(egui::Slider::new(&mut l, 0.0..=1.0).text("Light")).changed();
            if ch {
                let (r, g, b) = hsl_to_rgb(h, s, l);
                state.set_active_color(ColorRgba::new(r, g, b, c.a));
            }
        }
        ColorSliderSpace::Hsv => {
            let (mut h, mut s, mut v) = rgb_to_hsv(c.r, c.g, c.b);
            let mut ch = false;
            ch |= ui.add(egui::Slider::new(&mut h, 0.0..=359.9).text("Hue")).changed();
            ch |= ui.add(egui::Slider::new(&mut s, 0.0..=1.0).text("Sat")).changed();
            ch |= ui.add(egui::Slider::new(&mut v, 0.0..=1.0).text("Val")).changed();
            if ch {
                let (r, g, b) = hsv_to_rgb(h, s, v);
                state.set_active_color(ColorRgba::new(r, g, b, c.a));
            }
        }
        ColorSliderSpace::Rgb => {
            let mut r = c.r;
            let mut g = c.g;
            let mut b = c.b;
            let mut a = c.a;
            let mut ch = false;
            ch |= ui.add(egui::Slider::new(&mut r, 0..=255).text("R")).changed();
            ch |= ui.add(egui::Slider::new(&mut g, 0..=255).text("G")).changed();
            ch |= ui.add(egui::Slider::new(&mut b, 0..=255).text("B")).changed();
            ch |= ui.add(egui::Slider::new(&mut a, 0..=255).text("A")).changed();
            if ch {
                state.set_active_color(ColorRgba::new(r, g, b, a));
            }
        }
        ColorSliderSpace::Cmyk => {
            let (mut cy, mut m, mut y, mut k) = rgb_to_cmyk(c.r, c.g, c.b);
            let mut ch = false;
            ch |= ui.add(egui::Slider::new(&mut cy, 0.0..=1.0).text("C")).changed();
            ch |= ui.add(egui::Slider::new(&mut m, 0.0..=1.0).text("M")).changed();
            ch |= ui.add(egui::Slider::new(&mut y, 0.0..=1.0).text("Y")).changed();
            ch |= ui.add(egui::Slider::new(&mut k, 0.0..=1.0).text("K")).changed();
            if ch {
                let r = ((1.0 - cy) * (1.0 - k) * 255.0).clamp(0.0, 255.0).round() as u8;
                let g = ((1.0 - m) * (1.0 - k) * 255.0).clamp(0.0, 255.0).round() as u8;
                let b = ((1.0 - y) * (1.0 - k) * 255.0).clamp(0.0, 255.0).round() as u8;
                state.set_active_color(ColorRgba::new(r, g, b, c.a));
            }
        }
    }
}

fn show_harmonies_tab(
    ui: &mut egui::Ui,
    state: &mut StudioState,
    ui_state: &mut ColorPanelState,
) {
    egui::ComboBox::from_label("Harmony")
        .selected_text(format!("{:?}", ui_state.harmony_mode))
        .show_ui(ui, |ui| {
            for mode in [
                ColorHarmonyMode::Complementary,
                ColorHarmonyMode::Analogous,
                ColorHarmonyMode::Triadic,
                ColorHarmonyMode::SplitComplementary,
                ColorHarmonyMode::Tetradic,
                ColorHarmonyMode::Monochromatic,
            ] {
                ui.selectable_value(&mut ui_state.harmony_mode, mode, format!("{mode:?}"));
            }
        });

    let swatches = compute_color_harmony(state.active_color, ui_state.harmony_mode);
    ui.add_space(6.0);
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        for &c in &swatches {
            if color_swatch_button(ui, c, 34.0).clicked() {
                picked = Some(c);
            }
        }
    });
    if let Some(c) = picked {
        state.set_active_color(c);
    }

    ui.add_space(6.0);
    if ui.button("Save Harmony as Palette").clicked() {
        let idx = state.custom_palettes.len() + 1;
        state.custom_palettes.push(ColorPalette {
            id: format!("harmony-{idx}"),
            name: format!("{:?} #{idx}", ui_state.harmony_mode),
            roles: vec![PaletteRole::Unassigned; swatches.len()],
            swatches,
        });
        state.panels.custom_colors = true;
        state.show_toast("Saved harmony palette");
    }
}

fn show_gradients_tab(ui: &mut egui::Ui, state: &mut StudioState) {
    ui.horizontal(|ui| {
        ui.checkbox(&mut state.gradient_radial, "Radial");
        if ui.button("Use Gradient Tool").clicked() {
            state.active_tool = ToolId::Gradient;
        }
    });

    // Preset selector
    let mut chosen_preset = None;
    egui::ComboBox::from_label("Preset")
        .selected_text("Choose Gradient Preset")
        .show_ui(ui, |ui| {
            for (i, gp) in state.gradient_presets.iter().enumerate() {
                if ui.selectable_label(false, &gp.name).clicked() {
                    chosen_preset = Some(i);
                }
            }
        });
    if let Some(i) = chosen_preset {
        state.active_gradient_stops = state.gradient_presets[i].stops.clone();
    }

    // Live gradient preview bar
    let (bar_rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width().max(120.0), 22.0), egui::Sense::hover());
    let steps = 32usize;
    let step_w = bar_rect.width() / steps as f32;
    for i in 0..steps {
        let t = i as f32 / (steps - 1) as f32;
        let col = sample_gradient_stops(&state.active_gradient_stops, t);
        let r = egui::Rect::from_min_size(
            egui::pos2(bar_rect.left() + i as f32 * step_w, bar_rect.top()),
            egui::vec2(step_w + 0.5, bar_rect.height()),
        );
        ui.painter().rect_filled(
            r,
            0.0,
            egui::Color32::from_rgba_unmultiplied(col.r, col.g, col.b, col.a),
        );
    }
    ui.painter().rect_stroke(
        bar_rect,
        2.0,
        egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(130, 138, 152)),
    );

    // Multi-stop editor
    let mut remove_idx = None;
    for (idx, stop) in state.active_gradient_stops.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            let mut arr = [stop.color.r, stop.color.g, stop.color.b, stop.color.a];
            if ui.color_edit_button_srgba_unmultiplied(&mut arr).changed() {
                stop.color = ColorRgba::new(arr[0], arr[1], arr[2], arr[3]);
            }
            ui.add(egui::Slider::new(&mut stop.position, 0.0..=1.0).show_value(true));
            if ui.small_button("✕").clicked() {
                remove_idx = Some(idx);
            }
        });
    }
    if let Some(idx) = remove_idx {
        if state.active_gradient_stops.len() > 2 {
            state.active_gradient_stops.remove(idx);
        }
    }

    ui.horizontal(|ui| {
        if ui.button("+ Add Stop").clicked() {
            state.active_gradient_stops.push(GradientStop {
                position: 0.5,
                color: state.active_color,
            });
            state
                .active_gradient_stops
                .sort_by(|a, b| a.position.total_cmp(&b.position));
        }
        if ui.button("Sort Stops").clicked() {
            state
                .active_gradient_stops
                .sort_by(|a, b| a.position.total_cmp(&b.position));
        }
    });
}

fn show_reference_tab(
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    state: &mut StudioState,
    ui_state: &mut ColorPanelState,
) {
    ui.horizontal(|ui| {
        if ui.button("Load Reference Image...").clicked() {
            state.load_reference_image_dialog();
        }
        if state.reference_image.is_some() && ui.button("Re-Extract").clicked() {
            if let Some(ref img) = state.reference_image {
                state.extracted_colors = extract_palette_from_buffer(img, 8);
            }
        }
    });

    if let Some(ref img) = state.reference_image {
        let sig = (img.width, img.height, img.data.len());
        if ui_state.ref_tex.is_none() || ui_state.ref_tex_sig != sig {
            let color_img = egui::ColorImage::from_rgba_unmultiplied(
                [img.width as usize, img.height as usize],
                &img.data,
            );
            ui_state.ref_tex = Some(ctx.load_texture(
                "sf_reference_image",
                color_img,
                egui::TextureOptions::LINEAR,
            ));
            ui_state.ref_tex_sig = sig;
        }

        if let Some(ref tex) = ui_state.ref_tex {
            let avail_w = ui.available_width().clamp(140.0, 260.0);
            let aspect = img.height.max(1) as f32 / img.width.max(1) as f32;
            let disp_h = (avail_w * aspect).clamp(60.0, 180.0);
            let (rect, resp) =
                ui.allocate_exact_size(egui::vec2(avail_w, disp_h), egui::Sense::click_and_drag());
            ui.painter().image(
                tex.id(),
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
            ui.painter().rect_stroke(
                rect,
                2.0,
                egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(100, 110, 126)),
            );

            // Direct Eyedropper on Reference Image
            if (resp.clicked() || resp.dragged()) && resp.interact_pointer_pos().is_some() {
                let p = resp.interact_pointer_pos().unwrap();
                let u = ((p.x - rect.left()) / rect.width()).clamp(0.0, 0.9999);
                let v = ((p.y - rect.top()) / rect.height()).clamp(0.0, 0.9999);
                let px = (u * img.width as f32) as i32;
                let py = (v * img.height as f32) as i32;
                let sampled = img.get_pixel(px, py);
                state.set_active_color(sampled);
            }
            ui.label(egui::RichText::new("Click/drag image to eyedropper color").small().weak());
        }

        if !state.extracted_colors.is_empty() {
            ui.add_space(4.0);
            ui.label(egui::RichText::new("k-means Extracted Palette").strong().small());
            let mut picked = None;
            ui.horizontal_wrapped(|ui| {
                for &ec in &state.extracted_colors {
                    if color_swatch_button(ui, ec, 22.0).clicked() {
                        picked = Some(ec);
                    }
                }
            });
            if let Some(c) = picked {
                state.set_active_color(c);
            }
            if ui.small_button("Save Extracted as Palette").clicked() {
                let idx = state.custom_palettes.len() + 1;
                state.custom_palettes.push(ColorPalette {
                    id: format!("ref-extracted-{idx}"),
                    name: format!("Reference Palette #{idx}"),
                    roles: vec![PaletteRole::Unassigned; state.extracted_colors.len()],
                    swatches: state.extracted_colors.clone(),
                });
                state.panels.custom_colors = true;
                state.show_toast("Saved extracted reference palette");
            }
        }
    } else {
        ui.label(
            egui::RichText::new(
                "Load any PNG/JPEG/BMP/TIFF reference image to extract a k-means palette and sample colors directly.",
            )
            .weak()
            .small(),
        );
    }
}

fn show_custom_palettes_window(
    ctx: &egui::Context,
    state: &mut StudioState,
    ui_state: &mut ColorPanelState,
) {
    let mut open = state.panels.custom_colors;
    egui::Window::new("Color Palettes (.skcolors)")
        .id(egui::Id::new(("sf_custom_palettes", state.workspace_layout_rev)))
        .open(&mut open)
        .default_pos(egui::pos2(300.0, 440.0))
        .default_width(270.0)
        .constrain(true)
        .resizable(true)
        .show(ctx, |ui| {
            if state.custom_palettes.is_empty() {
                ui.label("No palettes loaded.");
                return;
            }
            ui_state.selected_palette_idx =
                ui_state.selected_palette_idx.min(state.custom_palettes.len() - 1);

            ui.horizontal(|ui| {
                let cur_name = state.custom_palettes[ui_state.selected_palette_idx].name.clone();
                egui::ComboBox::from_id_salt("sf_palette_selector")
                    .selected_text(cur_name)
                    .show_ui(ui, |ui| {
                        for (i, p) in state.custom_palettes.iter().enumerate() {
                            ui.selectable_value(&mut ui_state.selected_palette_idx, i, &p.name);
                        }
                    });
            });

            let mut picked = None;
            let mut role_change = None;
            let palette = &mut state.custom_palettes[ui_state.selected_palette_idx];
            palette
                .roles
                .resize(palette.swatches.len(), PaletteRole::Unassigned);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                for (index, &color) in palette.swatches.iter().enumerate() {
                    let role = palette.roles[index];
                    let response = color_swatch_button(ui, color, 24.0)
                        .on_hover_text(format!("{} · right-click to assign a role", role.display_name()));
                    if response.clicked() {
                        picked = Some(color);
                    }
                    response.context_menu(|ui| {
                        ui.label("Palette role");
                        for candidate in PaletteRole::ALL {
                            if ui
                                .selectable_label(candidate == role, candidate.display_name())
                                .clicked()
                            {
                                role_change = Some((index, candidate));
                                ui.close_menu();
                            }
                        }
                    });
                }
            });
            if let Some((index, role)) = role_change {
                palette.roles[index] = role;
            }
            if let Some(c) = picked {
                state.set_active_color(c);
            }

            ui.separator();

            ui.horizontal(|ui| {
                if ui.button("+ Add Active Color").clicked() {
                    let c = state.active_color;
                    state.custom_palettes[ui_state.selected_palette_idx]
                        .swatches
                        .push(c);
                }
                if ui.button("Import .skcolors").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("SketchForge Palette", &["skcolors", "json"])
                        .pick_file()
                    {
                        match fs::read_to_string(&path)
                            .map_err(|e| e.to_string())
                            .and_then(|s| parse_color_palette(&s))
                        {
                            Ok(pal) => {
                                state.custom_palettes.push(pal);
                                ui_state.selected_palette_idx = state.custom_palettes.len() - 1;
                                state.show_toast("Imported .skcolors palette");
                            }
                            Err(e) => state.show_toast(format!("Import failed: {e}")),
                        }
                    }
                }
                if ui.button("Export").clicked() {
                    let pal = &state.custom_palettes[ui_state.selected_palette_idx];
                    let fname = format!("{}.skcolors.json", pal.name.to_lowercase().replace(' ', "_"));
                    if let Some(path) = rfd::FileDialog::new()
                        .set_file_name(&fname)
                        .add_filter("SketchForge Palette", &["json", "skcolors"])
                        .save_file()
                    {
                        match serialize_color_palette(pal)
                            .and_then(|s| fs::write(&path, s).map_err(|e| e.to_string()))
                        {
                            Ok(()) => state.show_toast("Exported .skcolors palette"),
                            Err(e) => state.show_toast(format!("Export failed: {e}")),
                        }
                    }
                }
            });

            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut ui_state.new_palette_name).desired_width(130.0),
                );
                if ui.button("+ New Palette").clicked() {
                    let name = if ui_state.new_palette_name.trim().is_empty() {
                        format!("Palette {}", state.custom_palettes.len() + 1)
                    } else {
                        ui_state.new_palette_name.trim().to_string()
                    };
                    let idx = state.custom_palettes.len() + 1;
                    state.custom_palettes.push(ColorPalette {
                        id: format!("custom-palette-{idx}"),
                        name,
                        swatches: vec![state.active_color],
                        roles: vec![PaletteRole::Unassigned],
                    });
                    ui_state.selected_palette_idx = state.custom_palettes.len() - 1;
                }
            });
        });
    state.panels.custom_colors = open;
}

fn color_swatch_button(ui: &mut egui::Ui, c: ColorRgba, size: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
    ui.painter().rect_filled(
        rect,
        3.0,
        egui::Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a),
    );
    ui.painter().rect_stroke(
        rect,
        3.0,
        egui::Stroke::new(
            if resp.hovered() { 1.8_f32 } else { 1.0_f32 },
            if resp.hovered() {
                egui::Color32::WHITE
            } else {
                egui::Color32::from_rgb(90, 96, 110)
            },
        ),
    );
    resp.on_hover_text(c.to_hex())
}

fn sample_gradient_stops(stops: &[GradientStop], t: f32) -> ColorRgba {
    if stops.is_empty() {
        return ColorRgba::BLACK;
    }
    if stops.len() == 1 || t <= stops[0].position {
        return stops[0].color;
    }
    for pair in stops.windows(2) {
        let a = &pair[0];
        let b = &pair[1];
        if t <= b.position {
            let span = (b.position - a.position).max(1e-5);
            let f = ((t - a.position) / span).clamp(0.0, 1.0);
            let lerp = |u: u8, v: u8| (u as f32 + (v as f32 - u as f32) * f).round() as u8;
            return ColorRgba::new(
                lerp(a.color.r, b.color.r),
                lerp(a.color.g, b.color.g),
                lerp(a.color.b, b.color.b),
                lerp(a.color.a, b.color.a),
            );
        }
    }
    stops.last().unwrap().color
}
