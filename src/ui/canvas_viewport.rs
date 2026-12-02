use std::f32::consts::TAU;
use std::time::Instant;

use crate::engine::brush_engine::{
    begin_stroke, continue_stroke, end_stroke, predict_stroke, render_stroke_path, PredictedShape,
    StrokeOptions, StrokePoint, StrokeSession,
};
use crate::engine::fill_engine::{apply_lasso_fill, flood_fill};
use crate::engine::guides::{
    evaluate_bspline, generate_draw_style_points, get_french_curve_points,
    project_point_with_active_guide,
};
use crate::engine::liquify::apply_liquify_dab;
use crate::engine::selection_warp::{
    apply_magic_wand_selection, apply_polygon_selection, apply_rect_selection,
    extract_marching_ants_edges, has_selection, RectI,
};
use crate::platform::{install_pen_hook_for_active_window, poll_live_pen_state};
use crate::state::{ActiveDialog, GradientToolSession, StudioState};
use crate::types::{
    BrushBaseType, CursorMode, DrawStyle, GuideType, PerspectiveMode, PixelBuffer, Point2D,
    SymmetryMode, ToolId,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransformHandle {
    Move,
    CornerTL,
    CornerTR,
    CornerBR,
    CornerBL,
    EdgeTop,
    EdgeRight,
    EdgeBottom,
    EdgeLeft,
    Rotate,
}

/// Transient per-frame interaction state owned by the canvas viewport.
pub struct CanvasViewport {
    pub stroke_session: Option<StrokeSession>,
    pub stroke_raw_points: Vec<StrokePoint>,
    pub stroke_start_canvas: Option<Point2D>,
    pub stroke_pre_buffer: Option<PixelBuffer>,
    pub shape_preview_end: Option<Point2D>,
    pub lasso_points: Vec<Point2D>,
    pub rect_select_start: Option<Point2D>,
    pub rect_select_end: Option<Point2D>,
    pub last_pointer_screen: Option<egui::Pos2>,
    pub last_pointer_time: Instant,
    pub cursor_canvas_pos: Option<Point2D>,
    pub pen_hook_installed: bool,
    pub transform_drag_handle: Option<TransformHandle>,
    pub transform_drag_start_canvas: Option<Point2D>,
    pub transform_start_params: Option<(f32, f32, f32, f32, f32)>,
    pub lazy_rope_pos: Option<Point2D>,
    pub quick_shape_last_move: Instant,
    pub quick_shape_snapped: bool,
    pub liquify_last_canvas: Option<Point2D>,
}

impl Default for CanvasViewport {
    fn default() -> Self {
        Self::new()
    }
}

impl CanvasViewport {
    pub fn new() -> Self {
        Self {
            stroke_session: None,
            stroke_raw_points: Vec::new(),
            stroke_start_canvas: None,
            stroke_pre_buffer: None,
            shape_preview_end: None,
            lasso_points: Vec::new(),
            rect_select_start: None,
            rect_select_end: None,
            last_pointer_screen: None,
            last_pointer_time: Instant::now(),
            cursor_canvas_pos: None,
            pen_hook_installed: false,
            transform_drag_handle: None,
            transform_drag_start_canvas: None,
            transform_start_params: None,
            lazy_rope_pos: None,
            quick_shape_last_move: Instant::now(),
            quick_shape_snapped: false,
            liquify_last_canvas: None,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, state: &mut StudioState) {
        if !self.pen_hook_installed {
            self.pen_hook_installed = install_pen_hook_for_active_window();
        }
        state.live_pen = poll_live_pen_state();

        // Handle OS drag-and-drop onto the native window
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        for file in dropped {
            if let Some(path) = file.path {
                let ext = path
                    .extension()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let fname = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if fname.ends_with(".sfb.json")
                    || fname.ends_with(".skba.json")
                    || matches!(ext.as_str(), "sfb" | "skba" | "psd" | "json")
                {
                    state.open_file_path(&path);
                } else if matches!(
                    ext.as_str(),
                    "png" | "jpg" | "jpeg" | "bmp" | "gif" | "tiff" | "tif"
                ) {
                    state.import_image_as_layer_from_path(&path);
                }
            }
        }

        state.ensure_composite_and_texture(ctx);

        let tokens = crate::ui::glass_theme::GlassTokens::for_mode(
            state.preferences.theme_dark,
            state.preferences.glass_opacity,
        );
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(tokens.canvas_surround))
            .show(ctx, |ui| {
                let rect = ui.available_rect_before_wrap();
                if state.needs_initial_fit && rect.width() > 32.0 && rect.height() > 32.0 {
                    state
                        .viewport
                        .fit_to_rect(rect, state.doc.width, state.doc.height);
                    state.needs_initial_fit = false;
                }

                let response = ui.allocate_rect(rect, egui::Sense::click_and_drag());
                let painter = ui.painter_at(rect);
                let center = rect.center();

                // Subtle atmospheric studio radial glow behind the floating artboard
                if tokens.dark {
                    painter.circle_filled(
                        center,
                        rect.width().min(rect.height()) * 0.48,
                        egui::Color32::from_rgba_unmultiplied(32, 96, 130, 14),
                    );
                    painter.circle_filled(
                        center,
                        rect.width().min(rect.height()) * 0.30,
                        egui::Color32::from_rgba_unmultiplied(45, 212, 191, 10),
                    );
                }

                // 1. Draw canvas backdrop & GPU texture (supports rotation via Mesh)
                self.paint_canvas_mesh(&painter, center, state);

                // 2. Process pointer / stylus / scroll / pan / tool interactions
                self.handle_input(ctx, &response, center, state);

                // 2b. Immersive Glass Right-Click Context Menu on Canvas
                response.context_menu(|ui| {
                    ui.set_min_width(196.0);
                    ui.label(
                        egui::RichText::new("✦ Quick Studio Menu")
                            .strong()
                            .small()
                            .color(tokens.accent_cyan),
                    );
                    ui.separator();
                    ui.menu_button("Tools", |ui| {
                        for (lbl, tool) in [
                            ("Brush  (B)", ToolId::Brush),
                            ("Eraser  (E)", ToolId::Eraser),
                            ("Smudge", ToolId::Smudge),
                            ("Fill  (G)", ToolId::Fill),
                            ("Gradient", ToolId::Gradient),
                            ("Liquify  (Q)", ToolId::Liquify),
                            ("Eyedropper  (I)", ToolId::Eyedropper),
                        ] {
                            if ui.selectable_label(state.active_tool == tool, lbl).clicked() {
                                state.active_tool = tool;
                                ui.close_menu();
                            }
                        }
                        ui.separator();
                        if ui.button("Free Transform  (Ctrl+T)").clicked() {
                            state.begin_transform_session();
                            ui.close_menu();
                        }
                        if ui.button("Interactive Crop  (C)").clicked() {
                            state.begin_crop_session();
                            ui.close_menu();
                        }
                    });
                    ui.menu_button("Layer & Blending", |ui| {
                        if ui.button("+ New Raster Layer").clicked() {
                            state.add_raster_layer(None);
                            ui.close_menu();
                        }
                        if ui.button("+ Multiply Shadow Layer").clicked() {
                            state.add_blending_layer(
                                Some("Multiply (Shadow)"),
                                crate::types::BlendMode::Multiply,
                                0.85,
                                false,
                            );
                            ui.close_menu();
                        }
                        if ui.button("+ Glow Light Layer").clicked() {
                            state.add_blending_layer(
                                Some("Glow (Luminous)"),
                                crate::types::BlendMode::Glow,
                                0.90,
                                false,
                            );
                            ui.close_menu();
                        }
                        if ui.button("+ Overlay Contrast Layer").clicked() {
                            state.add_blending_layer(
                                Some("Overlay (Contrast)"),
                                crate::types::BlendMode::Overlay,
                                0.75,
                                false,
                            );
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("✂ Remove Background...").clicked() {
                            state.active_dialog = ActiveDialog::RemoveBackground;
                            ui.close_menu();
                        }
                        if ui.button("Comic Bubble / Speed Lines...").clicked() {
                            state.active_dialog = ActiveDialog::ComicTools;
                            ui.close_menu();
                        }
                    });
                    ui.menu_button("Workspace Layout", |ui| {
                        use crate::ui::glass_theme::WorkspaceLayoutPreset;
                        if ui.button("Default Studio").clicked() {
                            state.apply_workspace_layout(WorkspaceLayoutPreset::DefaultStudio);
                            ui.close_menu();
                        }
                        if ui.button("Minimalist Focus").clicked() {
                            state.apply_workspace_layout(WorkspaceLayoutPreset::MinimalistFocus);
                            ui.close_menu();
                        }
                        if ui.button("Illustration Pro").clicked() {
                            state.apply_workspace_layout(WorkspaceLayoutPreset::IllustrationPro);
                            ui.close_menu();
                        }
                        if ui.button("Animation Suite").clicked() {
                            state.apply_workspace_layout(WorkspaceLayoutPreset::AnimationSuite);
                            ui.close_menu();
                        }
                    });
                    ui.separator();
                    if ui.button("Fit Canvas  (Ctrl+0)").clicked() {
                        state.needs_initial_fit = true;
                        ui.close_menu();
                    }
                    if ui
                        .selectable_label(state.grayscale_proof, "Grayscale Value Check  (V)")
                        .clicked()
                    {
                        state.grayscale_proof = !state.grayscale_proof;
                        state.composite_dirty = true;
                        ui.close_menu();
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.add_enabled(!state.undo_stack.is_empty(), egui::Button::new("Undo")).clicked() {
                            state.undo();
                            ui.close_menu();
                        }
                        if ui.add_enabled(!state.redo_stack.is_empty(), egui::Button::new("Redo")).clicked() {
                            state.redo();
                            ui.close_menu();
                        }
                    });
                });

                // 3. Draw overlays: pixel grid, symmetry, guides, marching ants, interactive handles, cursor
                self.paint_overlays(ctx, &painter, rect, center, state);

                // 4. Bottom-right Floating Glass Studio HUD + Live Pen Telemetry
                self.paint_hud(&painter, rect, state);
            });
    }

    fn paint_canvas_mesh(
        &self,
        painter: &egui::Painter,
        center: egui::Pos2,
        state: &StudioState,
    ) {
        let w = state.doc.width as f32;
        let h = state.doc.height as f32;
        let tl = state
            .viewport
            .canvas_to_screen(Point2D::new(0.0, 0.0), center, state.doc.width, state.doc.height);
        let tr = state
            .viewport
            .canvas_to_screen(Point2D::new(w, 0.0), center, state.doc.width, state.doc.height);
        let br = state
            .viewport
            .canvas_to_screen(Point2D::new(w, h), center, state.doc.width, state.doc.height);
        let bl = state
            .viewport
            .canvas_to_screen(Point2D::new(0.0, h), center, state.doc.width, state.doc.height);

        // Subtle drop shadow / border polygon
        painter.add(egui::Shape::convex_polygon(
            vec![tl, tr, br, bl],
            egui::Color32::from_rgb(46, 48, 54),
            egui::Stroke::new(1.0_f32, egui::Color32::from_gray(75)),
        ));

        // Draw GPU texture as a rotated quad mesh
        if let Some(ref tex) = state.texture {
            let mut mesh = egui::Mesh::with_texture(tex.id());
            mesh.vertices.push(egui::epaint::Vertex {
                pos: tl,
                uv: egui::pos2(0.0, 0.0),
                color: egui::Color32::WHITE,
            });
            mesh.vertices.push(egui::epaint::Vertex {
                pos: tr,
                uv: egui::pos2(1.0, 0.0),
                color: egui::Color32::WHITE,
            });
            mesh.vertices.push(egui::epaint::Vertex {
                pos: br,
                uv: egui::pos2(1.0, 1.0),
                color: egui::Color32::WHITE,
            });
            mesh.vertices.push(egui::epaint::Vertex {
                pos: bl,
                uv: egui::pos2(0.0, 1.0),
                color: egui::Color32::WHITE,
            });
            mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
            painter.add(egui::Shape::mesh(mesh));
        }
    }

    fn handle_input(
        &mut self,
        ctx: &egui::Context,
        response: &egui::Response,
        center: egui::Pos2,
        state: &mut StudioState,
    ) {
        let hover_pos = response.hover_pos().or_else(|| response.interact_pointer_pos());
        if let Some(sp) = hover_pos {
            self.cursor_canvas_pos = Some(state.viewport.screen_to_canvas(
                sp,
                center,
                state.doc.width,
                state.doc.height,
            ));
        }

        // Scroll zoom / Alt+Scroll rotate
        if response.hovered() {
            let (scroll_y, alt_down) = ctx.input(|i| (i.smooth_scroll_delta.y, i.modifiers.alt));
            if scroll_y.abs() > 0.01 {
                if alt_down {
                    state.viewport.rotation_rad += scroll_y * 0.004;
                } else {
                    let factor = (1.0 + scroll_y * 0.0025).clamp(0.75, 1.35);
                    let old_zoom = state.viewport.zoom;
                    let new_zoom = (old_zoom * factor).clamp(0.05, 32.0);
                    if let Some(sp) = hover_pos {
                        let ratio = new_zoom / old_zoom.max(1e-4);
                        state.viewport.pan_x =
                            (sp.x - center.x) - ((sp.x - center.x) - state.viewport.pan_x) * ratio;
                        state.viewport.pan_y =
                            (sp.y - center.y) - ((sp.y - center.y) - state.viewport.pan_y) * ratio;
                    }
                    state.viewport.zoom = new_zoom;
                }
            }
        }

        let space_down = ctx.input(|i| i.key_down(egui::Key::Space));
        let middle_drag = response.dragged_by(egui::PointerButton::Middle);
        if middle_drag || (space_down && response.dragged_by(egui::PointerButton::Primary)) {
            let delta = response.drag_delta();
            state.viewport.pan_x += delta.x;
            state.viewport.pan_y += delta.y;
            state.auto_hiding_now = false;
            return;
        }

        // Interactive Crop / Transform / Warp handles take precedence when active
        if state.crop_tool.is_some() {
            self.handle_crop_interaction(response, center, state);
            return;
        }
        if state.warp_tool.is_some() {
            self.handle_warp_interaction(response, center, state);
            return;
        }
        if state.transform_tool.is_some() {
            self.handle_transform_interaction(ctx, response, center, state);
            return;
        }
        // Interactive Keep (1) / Remove (2) brush painting when Remove Background dialog is open
        if state.active_dialog == ActiveDialog::RemoveBackground && state.remove_bg_brush_mode != 0
        {
            if response.clicked() || response.dragged_by(egui::PointerButton::Primary) {
                if let Some(sp) = response.interact_pointer_pos() {
                    let cp = state.viewport.screen_to_canvas(
                        sp,
                        center,
                        state.doc.width,
                        state.doc.height,
                    );
                    let w = state.doc.width as usize;
                    let h = state.doc.height as usize;
                    let r = state.remove_bg_brush_radius.clamp(2.0, 120.0);
                    let r_i = r.ceil() as i32;
                    let r2 = r * r;
                    let cx = cp.x.round() as i32;
                    let cy = cp.y.round() as i32;
                    let mode_val = state.remove_bg_brush_mode;
                    if let Some(ref mut rbg) = state.preview_remove_bg_params {
                        if rbg.guide_strokes.len() != w * h {
                            rbg.guide_strokes = vec![0u8; w * h];
                        }
                        for dy in -r_i..=r_i {
                            for dx in -r_i..=r_i {
                                if (dx * dx + dy * dy) as f32 <= r2 {
                                    let gx = cx + dx;
                                    let gy = cy + dy;
                                    if gx >= 0 && gy >= 0 && gx < w as i32 && gy < h as i32 {
                                        rbg.guide_strokes[(gy as usize) * w + (gx as usize)] =
                                            mode_val;
                                    }
                                }
                            }
                        }
                        state.composite_dirty = true;
                    }
                }
            }
            return;
        }

        match state.active_tool {
            ToolId::Pan => {
                if response.dragged_by(egui::PointerButton::Primary) {
                    let d = response.drag_delta();
                    state.viewport.pan_x += d.x;
                    state.viewport.pan_y += d.y;
                }
            }
            ToolId::Zoom => {
                if response.dragged_by(egui::PointerButton::Primary) {
                    let d = response.drag_delta();
                    let factor = (1.0 + d.x * 0.008).clamp(0.8, 1.25);
                    state.viewport.zoom = (state.viewport.zoom * factor).clamp(0.05, 32.0);
                }
            }
            ToolId::Eyedropper => {
                if response.clicked() || response.dragged_by(egui::PointerButton::Primary) {
                    if let Some(sp) = response.interact_pointer_pos() {
                        let cp = state.viewport.screen_to_canvas(
                            sp,
                            center,
                            state.doc.width,
                            state.doc.height,
                        );
                        state.pick_color_at(cp.x.floor() as i32, cp.y.floor() as i32);
                    }
                }
            }
            ToolId::Fill => {
                self.handle_fill_tool(response, center, state);
            }
            ToolId::Gradient => {
                self.handle_gradient_tool(response, center, state);
            }
            ToolId::SelectRect => {
                self.handle_select_rect(response, center, state);
            }
            ToolId::SelectLasso => {
                self.handle_select_lasso(response, center, state);
            }
            ToolId::SelectMagicWand => {
                if response.clicked() {
                    if let Some(sp) = response.interact_pointer_pos() {
                        let cp = state.viewport.screen_to_canvas(
                            sp,
                            center,
                            state.doc.width,
                            state.doc.height,
                        );
                        state.rebuild_composite();
                        let mask = apply_magic_wand_selection(
                            state.selection_mask.as_ref(),
                            &state.composite,
                            cp.x.floor() as i32,
                            cp.y.floor() as i32,
                            state.magic_wand_tolerance,
                            state.selection_mode,
                        );
                        state.selection_mask = Some(mask);
                    }
                }
            }
            ToolId::Text => {
                if response.clicked() {
                    state.active_dialog = ActiveDialog::TextEditor;
                }
            }
            ToolId::Brush | ToolId::Eraser | ToolId::Smudge => {
                self.handle_brush_stroke(response, center, state);
            }
            ToolId::Liquify => {
                self.handle_liquify_tool(response, center, state);
            }
            ToolId::Transform | ToolId::Crop => {}
        }
    }

    fn compute_stroke_point(
        &mut self,
        screen_pos: egui::Pos2,
        canvas_pos: Point2D,
        state: &StudioState,
    ) -> StrokePoint {
        let now = Instant::now();
        let dt = now.duration_since(self.last_pointer_time).as_secs_f32();
        let dist = self
            .last_pointer_screen
            .map(|prev| prev.distance(screen_pos))
            .unwrap_or(0.0);
        self.last_pointer_screen = Some(screen_pos);
        self.last_pointer_time = now;

        let pen = state.live_pen;
        let cal = &state.stylus_calibration;

        let (pressure, tilt_x, tilt_y) = if pen.is_pen {
            (
                cal.map_pressure(pen.pressure),
                cal.scale_tilt(pen.tilt_x),
                cal.scale_tilt(pen.tilt_y),
            )
        } else {
            (cal.mouse_velocity_pressure(dist, dt), 0.0, 0.0)
        };

        StrokePoint {
            x: canvas_pos.x,
            y: canvas_pos.y,
            pressure,
            tilt_x,
            tilt_y,
        }
    }

    fn handle_brush_stroke(
        &mut self,
        response: &egui::Response,
        center: egui::Pos2,
        state: &mut StudioState,
    ) {
        let primary_started = response.drag_started_by(egui::PointerButton::Primary);
        let primary_down = response.dragged_by(egui::PointerButton::Primary);
        let primary_stopped = response.drag_stopped_by(egui::PointerButton::Primary);
        let clicked = response.clicked();

        let is_drawing = primary_started || primary_down || self.stroke_session.is_some();
        state.auto_hiding_now = state.auto_hide_ui && is_drawing;

        if primary_started || clicked {
            if let Some(sp) = response.interact_pointer_pos() {
                if state.active_layer_locked() {
                    state.show_toast("Active layer is locked or non-raster");
                    return;
                }
                let raw_cp = state.viewport.screen_to_canvas(
                    sp,
                    center,
                    state.doc.width,
                    state.doc.height,
                );
                let cp = if state.guides.active != GuideType::None && state.guides.visible {
                    project_point_with_active_guide(raw_cp, raw_cp, &state.guides)
                } else {
                    raw_cp
                };

                state.push_undo();
                let mut brush = state.active_brush();
                let inverted_eraser = state.live_pen.is_pen
                    && state.live_pen.is_inverted_eraser
                    && state.stylus_calibration.auto_eraser_on_invert;
                if state.active_tool == ToolId::Eraser || inverted_eraser {
                    brush.base_type = BrushBaseType::Eraser;
                } else if state.active_tool == ToolId::Smudge {
                    brush.base_type = BrushBaseType::Smudge;
                    if brush.smudge_strength < 0.2 {
                        brush.smudge_strength = 0.65;
                    }
                }
                if state.live_pen.is_pen && state.live_pen.rotation.abs() > 0.01 {
                    brush.angle = (brush.angle + state.live_pen.rotation).rem_euclid(360.0);
                }

                let pt = self.compute_stroke_point(sp, cp, state);
                self.stroke_start_canvas = Some(cp);
                self.stroke_raw_points.clear();
                self.stroke_raw_points.push(pt);
                self.shape_preview_end = Some(cp);

                // Snapshot active buffer before stroke if Predictive Stroke or geometric DrawStyle is active
                if state.predictive_level > 0.01
                    || state.quick_shape_enabled
                    || state.draw_style != DrawStyle::Freehand
                {
                    self.stroke_pre_buffer =
                        state.active_drawable_buffer_mut().map(|b| b.clone());
                } else {
                    self.stroke_pre_buffer = None;
                }
                self.lazy_rope_pos = Some(cp);
                self.quick_shape_last_move = Instant::now();
                self.quick_shape_snapped = false;

                if state.draw_style == DrawStyle::Freehand {
                    let color = state.active_color;
                    let preserve_alpha = state.active_layer_preserve_alpha();
                    let transparent_color = state.transparent_color;
                    let sel = state.selection_mask.clone();
                    let sym = if state.symmetry.mode != SymmetryMode::Off {
                        Some(state.symmetry.clone())
                    } else {
                        None
                    };
                    let steady = state.steady_stroke;
                    let resp = (state.stylus_calibration.stylus_responsiveness + 1.0) * 0.5;

                    if let Some(buf) = state.active_drawable_buffer_mut() {
                        let opts = StrokeOptions {
                            preserve_alpha,
                            transparent_color,
                            selection_mask: sel.as_ref(),
                            symmetry: sym.as_ref(),
                            stylus_responsiveness: resp,
                            steady_stroke: steady,
                            seed: 1,
                        };
                        let sess = begin_stroke(buf, &brush, color, pt, &opts);
                        if clicked && !primary_down {
                            let mut s = sess;
                            end_stroke(&mut s);
                        } else {
                            self.stroke_session = Some(sess);
                        }
                        state.composite_dirty = true;
                    }
                }
            }
        } else if primary_down {
            if let Some(sp) = response.interact_pointer_pos() {
                let raw_cp = state.viewport.screen_to_canvas(
                    sp,
                    center,
                    state.doc.width,
                    state.doc.height,
                );
                let start_ref = self.stroke_start_canvas.unwrap_or(raw_cp);
                let guided_cp = if state.guides.active != GuideType::None && state.guides.visible {
                    project_point_with_active_guide(start_ref, raw_cp, &state.guides)
                } else {
                    raw_cp
                };

                // Lazy Rope stabilization (Lazy Nezumi style taut string)
                let cp = if state.lazy_rope_radius > 1.0 && state.draw_style == DrawStyle::Freehand
                {
                    let anchor = self.lazy_rope_pos.unwrap_or(guided_cp);
                    let dx = guided_cp.x - anchor.x;
                    let dy = guided_cp.y - anchor.y;
                    let d = dx.hypot(dy);
                    if d > state.lazy_rope_radius {
                        let pull = d - state.lazy_rope_radius;
                        let next = Point2D::new(
                            anchor.x + (dx / d) * pull,
                            anchor.y + (dy / d) * pull,
                        );
                        self.lazy_rope_pos = Some(next);
                        next
                    } else {
                        anchor
                    }
                } else {
                    self.lazy_rope_pos = Some(guided_cp);
                    guided_cp
                };
                self.shape_preview_end = Some(cp);

                let moved_dist = self
                    .stroke_raw_points
                    .last()
                    .map(|last| (cp.x - last.x).hypot(cp.y - last.y))
                    .unwrap_or(99.0);
                if moved_dist > 1.5 {
                    self.quick_shape_last_move = Instant::now();
                }

                // QuickShape: hold stylus still for 350ms after drawing >= 12 points to snap to clean geometry
                if state.quick_shape_enabled
                    && !self.quick_shape_snapped
                    && state.draw_style == DrawStyle::Freehand
                    && self.stroke_raw_points.len() >= 12
                    && self.quick_shape_last_move.elapsed().as_millis() >= 350
                {
                    let pred = predict_stroke(&self.stroke_raw_points, 0.85);
                    if pred.shape != PredictedShape::None && !pred.points.is_empty() {
                        if let Some(pre) = self.stroke_pre_buffer.clone() {
                            let preserve_alpha = state.active_layer_preserve_alpha();
                            let transparent_color = state.transparent_color;
                            let sel = state.selection_mask.clone();
                            let sym = if state.symmetry.mode != SymmetryMode::Off {
                                Some(state.symmetry.clone())
                            } else {
                                None
                            };
                            let brush = state.active_brush().clone();
                            let active_color = state.active_color;
                            let resp =
                                (state.stylus_calibration.stylus_responsiveness + 1.0) * 0.5;
                            if let Some(buf) = state.active_drawable_buffer_mut() {
                                *buf = pre;
                                let opts = StrokeOptions {
                                    preserve_alpha,
                                    transparent_color,
                                    selection_mask: sel.as_ref(),
                                    symmetry: sym.as_ref(),
                                    stylus_responsiveness: resp,
                                    steady_stroke: 0.0,
                                    seed: 1,
                                };
                                render_stroke_path(buf, &brush, active_color, &pred.points, &opts);
                                state.composite_dirty = true;
                                self.quick_shape_snapped = true;
                                self.stroke_session = None;
                                state.show_toast(format!("QuickShape snapped: {:?}", pred.shape));
                            }
                        }
                    }
                }

                let pt = self.compute_stroke_point(sp, cp, state);
                self.stroke_raw_points.push(pt);

                if state.draw_style == DrawStyle::Freehand {
                    if let Some(mut sess) = self.stroke_session.take() {
                        let preserve_alpha = state.active_layer_preserve_alpha();
                        let transparent_color = state.transparent_color;
                        let sel = state.selection_mask.clone();
                        let sym = if state.symmetry.mode != SymmetryMode::Off {
                            Some(state.symmetry.clone())
                        } else {
                            None
                        };
                        let steady = state.steady_stroke;
                        let resp = (state.stylus_calibration.stylus_responsiveness + 1.0) * 0.5;
                        if let Some(buf) = state.active_drawable_buffer_mut() {
                            let opts = StrokeOptions {
                                preserve_alpha,
                                transparent_color,
                                selection_mask: sel.as_ref(),
                                symmetry: sym.as_ref(),
                                stylus_responsiveness: resp,
                                steady_stroke: steady,
                                seed: 1,
                            };
                            continue_stroke(&mut sess, buf, pt, &opts);
                            state.composite_dirty = true;
                        }
                        self.stroke_session = Some(sess);
                    }
                }
            }
        }

        if primary_stopped {
            if let Some(mut sess) = self.stroke_session.take() {
                end_stroke(&mut sess);

                // Predictive Stroke refinement on freehand release
                if state.draw_style == DrawStyle::Freehand && state.predictive_level > 0.01 {
                    let pred = predict_stroke(&self.stroke_raw_points, state.predictive_level);
                    if pred.shape != PredictedShape::None && !pred.points.is_empty() {
                        if let Some(pre) = self.stroke_pre_buffer.take() {
                            let preserve_alpha = state.active_layer_preserve_alpha();
                            let transparent_color = state.transparent_color;
                            let sel = state.selection_mask.clone();
                            let sym = if state.symmetry.mode != SymmetryMode::Off {
                                Some(state.symmetry.clone())
                            } else {
                                None
                            };
                            let resp =
                                (state.stylus_calibration.stylus_responsiveness + 1.0) * 0.5;
                            if let Some(buf) = state.active_drawable_buffer_mut() {
                                *buf = pre;
                                let opts = StrokeOptions {
                                    preserve_alpha,
                                    transparent_color,
                                    selection_mask: sel.as_ref(),
                                    symmetry: sym.as_ref(),
                                    stylus_responsiveness: resp,
                                    steady_stroke: 0.0,
                                    seed: 1,
                                };
                                render_stroke_path(buf, &sess.brush, sess.color, &pred.points, &opts);
                                state.composite_dirty = true;
                            }
                        }
                    }
                }
            } else if state.draw_style != DrawStyle::Freehand {
                // Commit geometric DrawStyle (Line / Rectangle / Oval / Polyline)
                if let (Some(start), Some(end)) = (self.stroke_start_canvas, self.shape_preview_end)
                {
                    let pts2d = generate_draw_style_points(state.draw_style, start, end, &[]);
                    let stroke_pts: Vec<StrokePoint> = pts2d
                        .into_iter()
                        .map(|p| StrokePoint::new(p.x, p.y, 1.0))
                        .collect();
                    let mut brush = state.active_brush();
                    if state.active_tool == ToolId::Eraser {
                        brush.base_type = BrushBaseType::Eraser;
                    }
                    let color = state.active_color;
                    let preserve_alpha = state.active_layer_preserve_alpha();
                    let transparent_color = state.transparent_color;
                    let sel = state.selection_mask.clone();
                    let sym = if state.symmetry.mode != SymmetryMode::Off {
                        Some(state.symmetry.clone())
                    } else {
                        None
                    };
                    if let Some(buf) = state.active_drawable_buffer_mut() {
                        let opts = StrokeOptions {
                            preserve_alpha,
                            transparent_color,
                            selection_mask: sel.as_ref(),
                            symmetry: sym.as_ref(),
                            stylus_responsiveness: 0.5,
                            steady_stroke: 0.0,
                            seed: 1,
                        };
                        render_stroke_path(buf, &brush, color, &stroke_pts, &opts);
                        state.composite_dirty = true;
                    }
                }
            }

            self.stroke_start_canvas = None;
            self.shape_preview_end = None;
            self.stroke_pre_buffer = None;
            self.stroke_raw_points.clear();
            state.auto_hiding_now = false;
        }
    }

    fn handle_liquify_tool(
        &mut self,
        response: &egui::Response,
        center: egui::Pos2,
        state: &mut StudioState,
    ) {
        if response.drag_started_by(egui::PointerButton::Primary) {
            state.push_undo();
            if let Some(sp) = response.interact_pointer_pos() {
                self.liquify_last_canvas = Some(state.viewport.screen_to_canvas(
                    sp,
                    center,
                    state.doc.width,
                    state.doc.height,
                ));
            }
        }
        if response.dragged_by(egui::PointerButton::Primary)
            || response.clicked()
        {
            if let Some(sp) = response.interact_pointer_pos() {
                let cp = state.viewport.screen_to_canvas(
                    sp,
                    center,
                    state.doc.width,
                    state.doc.height,
                );
                let prev = self.liquify_last_canvas.unwrap_or(cp);
                let dx = cp.x - prev.x;
                let dy = cp.y - prev.y;
                self.liquify_last_canvas = Some(cp);
                let radius = state.liquify_radius;
                let strength = state.liquify_strength;
                let mode = state.liquify_mode;
                if let Some(buf) = state.active_drawable_buffer_mut() {
                    apply_liquify_dab(buf, cp.x, cp.y, dx, dy, radius, strength, mode);
                    state.composite_dirty = true;
                }
            }
        }
        if response.drag_stopped_by(egui::PointerButton::Primary) {
            self.liquify_last_canvas = None;
        }
    }

    fn handle_fill_tool(
        &mut self,
        response: &egui::Response,
        center: egui::Pos2,
        state: &mut StudioState,
    ) {
        if state.lasso_fill_mode {
            if response.drag_started_by(egui::PointerButton::Primary) {
                self.lasso_points.clear();
            }
            if response.dragged_by(egui::PointerButton::Primary) {
                if let Some(sp) = response.interact_pointer_pos() {
                    let cp = state.viewport.screen_to_canvas(
                        sp,
                        center,
                        state.doc.width,
                        state.doc.height,
                    );
                    self.lasso_points.push(cp);
                }
            }
            if response.drag_stopped_by(egui::PointerButton::Primary) {
                if self.lasso_points.len() >= 3 {
                    state.push_undo();
                    let color = state.active_color;
                    let pa = state.active_layer_preserve_alpha();
                    let sel = state.selection_mask.clone();
                    let poly = self.lasso_points.clone();
                    if let Some(buf) = state.active_drawable_buffer_mut() {
                        apply_lasso_fill(buf, &poly, color, 1.0, pa, sel.as_ref());
                        state.composite_dirty = true;
                    }
                }
                self.lasso_points.clear();
            }
        } else if response.clicked() {
            if let Some(sp) = response.interact_pointer_pos() {
                let cp = state.viewport.screen_to_canvas(
                    sp,
                    center,
                    state.doc.width,
                    state.doc.height,
                );
                let sample_src = if let Some(ref_comp) = state.reference_layers_composite() {
                    Some(ref_comp)
                } else if state.flood_sample_all {
                    state.rebuild_composite();
                    Some(state.composite.clone())
                } else {
                    None
                };
                state.push_undo();
                let color = state.active_color;
                let tol = state.flood_tolerance;
                let pa = state.active_layer_preserve_alpha();
                let sel = state.selection_mask.clone();
                if let Some(buf) = state.active_drawable_buffer_mut() {
                    let src = sample_src.unwrap_or_else(|| buf.clone());
                    flood_fill(
                        buf,
                        &src,
                        cp.x.floor() as i32,
                        cp.y.floor() as i32,
                        color,
                        tol,
                        1.0,
                        pa,
                        sel.as_ref(),
                    );
                    state.composite_dirty = true;
                }
            }
        }
    }

    fn handle_gradient_tool(
        &mut self,
        response: &egui::Response,
        center: egui::Pos2,
        state: &mut StudioState,
    ) {
        if response.drag_started_by(egui::PointerButton::Primary) {
            if let Some(sp) = response.interact_pointer_pos() {
                let cp = state.viewport.screen_to_canvas(
                    sp,
                    center,
                    state.doc.width,
                    state.doc.height,
                );
                state.gradient_tool = Some(GradientToolSession {
                    radial: state.gradient_radial,
                    start: cp,
                    end: cp,
                    dragging_end: true,
                });
            }
        } else if response.dragged_by(egui::PointerButton::Primary) {
            if let (Some(sp), Some(ref mut g)) =
                (response.interact_pointer_pos(), state.gradient_tool.as_mut())
            {
                g.end = state.viewport.screen_to_canvas(
                    sp,
                    center,
                    state.doc.width,
                    state.doc.height,
                );
                g.radial = state.gradient_radial;
            }
        } else if response.drag_stopped_by(egui::PointerButton::Primary) {
            if state.gradient_tool.is_some() {
                state.commit_gradient_session();
            }
        }
    }

    fn handle_select_rect(
        &mut self,
        response: &egui::Response,
        center: egui::Pos2,
        state: &mut StudioState,
    ) {
        if response.drag_started_by(egui::PointerButton::Primary) {
            if let Some(sp) = response.interact_pointer_pos() {
                let cp = state.viewport.screen_to_canvas(
                    sp,
                    center,
                    state.doc.width,
                    state.doc.height,
                );
                self.rect_select_start = Some(cp);
                self.rect_select_end = Some(cp);
            }
        } else if response.dragged_by(egui::PointerButton::Primary) {
            if let Some(sp) = response.interact_pointer_pos() {
                self.rect_select_end = Some(state.viewport.screen_to_canvas(
                    sp,
                    center,
                    state.doc.width,
                    state.doc.height,
                ));
            }
        } else if response.drag_stopped_by(egui::PointerButton::Primary) {
            if let (Some(a), Some(b)) = (self.rect_select_start.take(), self.rect_select_end.take())
            {
                let rect = RectI {
                    x: a.x.floor() as i32,
                    y: a.y.floor() as i32,
                    width: (b.x - a.x).round() as i32,
                    height: (b.y - a.y).round() as i32,
                };
                state.selection_mask = Some(apply_rect_selection(
                    state.selection_mask.as_ref(),
                    state.doc.width,
                    state.doc.height,
                    rect,
                    state.selection_mode,
                ));
            }
        }
    }

    fn handle_select_lasso(
        &mut self,
        response: &egui::Response,
        center: egui::Pos2,
        state: &mut StudioState,
    ) {
        if response.drag_started_by(egui::PointerButton::Primary) {
            self.lasso_points.clear();
        }
        if response.dragged_by(egui::PointerButton::Primary) {
            if let Some(sp) = response.interact_pointer_pos() {
                let cp = state.viewport.screen_to_canvas(
                    sp,
                    center,
                    state.doc.width,
                    state.doc.height,
                );
                self.lasso_points.push(cp);
            }
        }
        if response.drag_stopped_by(egui::PointerButton::Primary) {
            if self.lasso_points.len() >= 3 {
                state.selection_mask = Some(apply_polygon_selection(
                    state.selection_mask.as_ref(),
                    state.doc.width,
                    state.doc.height,
                    &self.lasso_points,
                    state.selection_mode,
                ));
            }
            self.lasso_points.clear();
        }
    }

    fn transform_box_points(
        state: &StudioState,
        dx: f32,
        dy: f32,
        scale_x: f32,
        scale_y: f32,
        rotation_rad: f32,
    ) -> ([Point2D; 4], [Point2D; 4], Point2D, Point2D) {
        let w = state.doc.width as f32;
        let h = state.doc.height as f32;
        let cx = w * 0.5 + dx;
        let cy = h * 0.5 + dy;
        let hw = w * 0.5 * scale_x.abs().max(0.05);
        let hh = h * 0.5 * scale_y.abs().max(0.05);
        let (sin_r, cos_r) = rotation_rad.sin_cos();
        let xform = |lx: f32, ly: f32| -> Point2D {
            Point2D::new(cx + lx * cos_r - ly * sin_r, cy + lx * sin_r + ly * cos_r)
        };
        let corners = [
            xform(-hw, -hh), // TL
            xform(hw, -hh),  // TR
            xform(hw, hh),   // BR
            xform(-hw, hh),  // BL
        ];
        let edges = [
            xform(0.0, -hh), // Top
            xform(hw, 0.0),  // Right
            xform(0.0, hh),  // Bottom
            xform(-hw, 0.0), // Left
        ];
        let rot_stem_canvas = (28.0 / state.viewport.zoom.max(0.05)).max(16.0);
        let rot_knob = xform(0.0, -hh - rot_stem_canvas);
        (corners, edges, rot_knob, Point2D::new(cx, cy))
    }

    fn handle_transform_interaction(
        &mut self,
        ctx: &egui::Context,
        response: &egui::Response,
        center: egui::Pos2,
        state: &mut StudioState,
    ) {
        let Some((dx0, dy0, sx0, sy0, rot0)) = state
            .transform_tool
            .as_ref()
            .map(|tr| (tr.dx, tr.dy, tr.scale_x, tr.scale_y, tr.rotation_rad))
        else {
            return;
        };

        let w = state.doc.width;
        let h = state.doc.height;
        let to_s = |p: Point2D| state.viewport.canvas_to_screen(p, center, w, h);

        if response.drag_started_by(egui::PointerButton::Primary) {
            if let Some(sp) = response.interact_pointer_pos() {
                let (corners, edges, rot_knob, _) =
                    Self::transform_box_points(state, dx0, dy0, sx0, sy0, rot0);
                let hit_r = 15.0_f32;
                let candidates: &[(TransformHandle, egui::Pos2)] = &[
                    (TransformHandle::Rotate, to_s(rot_knob)),
                    (TransformHandle::CornerTL, to_s(corners[0])),
                    (TransformHandle::CornerTR, to_s(corners[1])),
                    (TransformHandle::CornerBR, to_s(corners[2])),
                    (TransformHandle::CornerBL, to_s(corners[3])),
                    (TransformHandle::EdgeTop, to_s(edges[0])),
                    (TransformHandle::EdgeRight, to_s(edges[1])),
                    (TransformHandle::EdgeBottom, to_s(edges[2])),
                    (TransformHandle::EdgeLeft, to_s(edges[3])),
                ];
                let mut picked = TransformHandle::Move;
                let mut best_d = hit_r;
                for &(handle, pos) in candidates {
                    let d = (pos - sp).length();
                    if d <= best_d {
                        best_d = d;
                        picked = handle;
                    }
                }
                self.transform_drag_handle = Some(picked);
                self.transform_drag_start_canvas =
                    Some(state.viewport.screen_to_canvas(sp, center, w, h));
                self.transform_start_params = Some((dx0, dy0, sx0, sy0, rot0));
            }
        }

        if response.dragged_by(egui::PointerButton::Primary) {
            if let (Some(handle), Some(start_c), Some((bdx, bdy, bsx, bsy, brot)), Some(sp)) = (
                self.transform_drag_handle,
                self.transform_drag_start_canvas,
                self.transform_start_params,
                response.interact_pointer_pos(),
            ) {
                let curr_c = state.viewport.screen_to_canvas(sp, center, w, h);
                let shift = ctx.input(|i| i.modifiers.shift);
                let cx = w as f32 * 0.5 + bdx;
                let cy = h as f32 * 0.5 + bdy;
                let (sin_r, cos_r) = (-brot).sin_cos();
                let to_local = |p: Point2D| -> (f32, f32) {
                    let vx = p.x - cx;
                    let vy = p.y - cy;
                    (vx * cos_r - vy * sin_r, vx * sin_r + vy * cos_r)
                };

                if let Some(ref mut tr) = state.transform_tool {
                    match handle {
                        TransformHandle::Move => {
                            tr.dx = bdx + (curr_c.x - start_c.x);
                            tr.dy = bdy + (curr_c.y - start_c.y);
                        }
                        TransformHandle::CornerTL
                        | TransformHandle::CornerTR
                        | TransformHandle::CornerBR
                        | TransformHandle::CornerBL => {
                            if shift {
                                // Free non-uniform shrink/expand when holding Shift
                                let (sx_a, sy_a) = to_local(start_c);
                                let (sx_b, sy_b) = to_local(curr_c);
                                if sx_a.abs() > 2.0 {
                                    tr.scale_x = (bsx * (sx_b.abs() / sx_a.abs())).clamp(0.05, 8.0);
                                }
                                if sy_a.abs() > 2.0 {
                                    tr.scale_y = (bsy * (sy_b.abs() / sy_a.abs())).clamp(0.05, 8.0);
                                }
                            } else {
                                // Proportional uniform shrink/expand by default
                                let d0 = ((start_c.x - cx).powi(2) + (start_c.y - cy).powi(2))
                                    .sqrt()
                                    .max(4.0);
                                let d1 = ((curr_c.x - cx).powi(2) + (curr_c.y - cy).powi(2))
                                    .sqrt()
                                    .max(1.0);
                                let ratio = d1 / d0;
                                tr.scale_x = (bsx * ratio).clamp(0.05, 8.0);
                                tr.scale_y = (bsy * ratio).clamp(0.05, 8.0);
                            }
                        }
                        TransformHandle::EdgeLeft | TransformHandle::EdgeRight => {
                            let (lx0, _) = to_local(start_c);
                            let (lx1, _) = to_local(curr_c);
                            if lx0.abs() > 2.0 {
                                tr.scale_x = (bsx * (lx1.abs() / lx0.abs())).clamp(0.05, 8.0);
                            }
                        }
                        TransformHandle::EdgeTop | TransformHandle::EdgeBottom => {
                            let (_, ly0) = to_local(start_c);
                            let (_, ly1) = to_local(curr_c);
                            if ly0.abs() > 2.0 {
                                tr.scale_y = (bsy * (ly1.abs() / ly0.abs())).clamp(0.05, 8.0);
                            }
                        }
                        TransformHandle::Rotate => {
                            let a0 = (start_c.y - cy).atan2(start_c.x - cx);
                            let a1 = (curr_c.y - cy).atan2(curr_c.x - cx);
                            tr.rotation_rad = brot + (a1 - a0);
                        }
                    }
                    state.composite_dirty = true;
                }
            }
        }

        if response.drag_stopped_by(egui::PointerButton::Primary) {
            self.transform_drag_handle = None;
            self.transform_drag_start_canvas = None;
            self.transform_start_params = None;
        }
    }

    fn handle_warp_interaction(
        &mut self,
        response: &egui::Response,
        center: egui::Pos2,
        state: &mut StudioState,
    ) {
        let Some(ref mut wp) = state.warp_tool else {
            return;
        };
        if response.drag_started_by(egui::PointerButton::Primary) {
            if let Some(sp) = response.interact_pointer_pos() {
                let mut best: Option<(usize, f32)> = None;
                for (i, &c) in wp.quad.iter().enumerate() {
                    let sc = state
                        .viewport
                        .canvas_to_screen(c, center, state.doc.width, state.doc.height);
                    let dist = sc.distance(sp);
                    if dist < 24.0 && best.map(|(_, d)| dist < d).unwrap_or(true) {
                        best = Some((i, dist));
                    }
                }
                wp.active_corner = best.map(|(i, _)| i);
            }
        } else if response.dragged_by(egui::PointerButton::Primary) {
            if let (Some(idx), Some(sp)) = (wp.active_corner, response.interact_pointer_pos()) {
                wp.quad[idx] = state.viewport.screen_to_canvas(
                    sp,
                    center,
                    state.doc.width,
                    state.doc.height,
                );
                state.composite_dirty = true;
            }
        } else if response.drag_stopped_by(egui::PointerButton::Primary) {
            wp.active_corner = None;
        }
    }

    fn handle_crop_interaction(
        &mut self,
        response: &egui::Response,
        center: egui::Pos2,
        state: &mut StudioState,
    ) {
        let Some(ref mut cr) = state.crop_tool else {
            return;
        };
        if response.drag_started_by(egui::PointerButton::Primary) {
            if let Some(sp) = response.interact_pointer_pos() {
                let corners = [
                    Point2D::new(cr.x as f32, cr.y as f32),
                    Point2D::new((cr.x + cr.width) as f32, (cr.y + cr.height) as f32),
                ];
                let d0 = state
                    .viewport
                    .canvas_to_screen(corners[0], center, state.doc.width, state.doc.height)
                    .distance(sp);
                let d1 = state
                    .viewport
                    .canvas_to_screen(corners[1], center, state.doc.width, state.doc.height)
                    .distance(sp);
                if d0 < 22.0 {
                    cr.active_handle = Some(0);
                } else if d1 < 22.0 {
                    cr.active_handle = Some(1);
                } else {
                    cr.active_handle = Some(2); // move box
                }
            }
        } else if response.dragged_by(egui::PointerButton::Primary) {
            if let Some(sp) = response.interact_pointer_pos() {
                let cp = state.viewport.screen_to_canvas(
                    sp,
                    center,
                    state.doc.width,
                    state.doc.height,
                );
                match cr.active_handle {
                    Some(0) => {
                        let right = cr.x + cr.width;
                        let bottom = cr.y + cr.height;
                        let nx = (cp.x.round() as i32).min(right - 8);
                        let ny = (cp.y.round() as i32).min(bottom - 8);
                        cr.x = nx;
                        cr.y = ny;
                        cr.width = (right - nx).max(8);
                        cr.height = (bottom - ny).max(8);
                    }
                    Some(1) => {
                        cr.width = ((cp.x.round() as i32) - cr.x).max(8);
                        cr.height = ((cp.y.round() as i32) - cr.y).max(8);
                    }
                    Some(2) => {
                        let d = response.drag_delta();
                        let z = state.viewport.zoom.max(0.05);
                        cr.x += (d.x / z).round() as i32;
                        cr.y += (d.y / z).round() as i32;
                    }
                    _ => {}
                }
            }
        } else if response.drag_stopped_by(egui::PointerButton::Primary) {
            cr.active_handle = None;
        }
    }

    fn paint_overlays(
        &self,
        ctx: &egui::Context,
        painter: &egui::Painter,
        _rect: egui::Rect,
        center: egui::Pos2,
        state: &StudioState,
    ) {
        let w = state.doc.width;
        let h = state.doc.height;
        let to_s = |p: Point2D| state.viewport.canvas_to_screen(p, center, w, h);

        // Pixel Grid
        if state.preferences.show_grid && state.viewport.zoom >= 4.0 {
            let stroke = egui::Stroke::new(0.5_f32, egui::Color32::from_rgba_unmultiplied(180, 190, 210, 50));
            for x in 0..=w {
                painter.line_segment(
                    [to_s(Point2D::new(x as f32, 0.0)), to_s(Point2D::new(x as f32, h as f32))],
                    stroke,
                );
            }
            for y in 0..=h {
                painter.line_segment(
                    [to_s(Point2D::new(0.0, y as f32)), to_s(Point2D::new(w as f32, y as f32))],
                    stroke,
                );
            }
        }

        // Symmetry Axes
        if state.symmetry.mode != SymmetryMode::Off && state.symmetry.visible {
            let cx = state.symmetry.center_x * w as f32;
            let cy = state.symmetry.center_y * h as f32;
            let sym_stroke = egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(72, 209, 255));
            match state.symmetry.mode {
                SymmetryMode::Vertical => {
                    painter.line_segment(
                        [to_s(Point2D::new(cx, 0.0)), to_s(Point2D::new(cx, h as f32))],
                        sym_stroke,
                    );
                }
                SymmetryMode::Horizontal => {
                    painter.line_segment(
                        [to_s(Point2D::new(0.0, cy)), to_s(Point2D::new(w as f32, cy))],
                        sym_stroke,
                    );
                }
                SymmetryMode::Quadrant => {
                    painter.line_segment(
                        [to_s(Point2D::new(cx, 0.0)), to_s(Point2D::new(cx, h as f32))],
                        sym_stroke,
                    );
                    painter.line_segment(
                        [to_s(Point2D::new(0.0, cy)), to_s(Point2D::new(w as f32, cy))],
                        sym_stroke,
                    );
                }
                SymmetryMode::Radial => {
                    let sectors = state.symmetry.radial_sectors.max(2);
                    let r = (w as f32).hypot(h as f32);
                    for i in 0..sectors {
                        let a = TAU * (i as f32 / sectors as f32);
                        painter.line_segment(
                            [
                                to_s(Point2D::new(cx, cy)),
                                to_s(Point2D::new(cx + r * a.cos(), cy + r * a.sin())),
                            ],
                            sym_stroke,
                        );
                    }
                }
                SymmetryMode::Off => {}
            }
            painter.circle_filled(
                to_s(Point2D::new(cx, cy)),
                4.5,
                egui::Color32::from_rgb(72, 209, 255),
            );
        }

        // Active Guide Overlays
        if state.guides.active != GuideType::None && state.guides.visible {
            let g_stroke = egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(255, 196, 61));
            match state.guides.active {
                GuideType::Ruler => {
                    let r = &state.guides.ruler;
                    let rad = r.angle_deg.to_radians();
                    let len = (w as f32).hypot(h as f32);
                    let p0 = Point2D::new(r.x - rad.cos() * len, r.y - rad.sin() * len);
                    let p1 = Point2D::new(r.x + rad.cos() * len, r.y + rad.sin() * len);
                    painter.line_segment([to_s(p0), to_s(p1)], g_stroke);
                    painter.circle_filled(to_s(Point2D::new(r.x, r.y)), 5.0, g_stroke.color);
                }
                GuideType::Ellipse => {
                    let e = &state.guides.ellipse;
                    let rot = e.rotation_deg.to_radians();
                    let (cr, sr) = (rot.cos(), rot.sin());
                    let segs = 64usize;
                    let pts: Vec<egui::Pos2> = (0..=segs)
                        .map(|i| {
                            let a = TAU * (i as f32 / segs as f32);
                            let lx = e.rx * a.cos();
                            let ly = e.ry * a.sin();
                            to_s(Point2D::new(
                                e.cx + lx * cr - ly * sr,
                                e.cy + lx * sr + ly * cr,
                            ))
                        })
                        .collect();
                    painter.add(egui::Shape::line(pts, g_stroke));
                }
                GuideType::Curve => {
                    let curve_pts = evaluate_bspline(&state.guides.curve.points, 64);
                    if curve_pts.len() >= 2 {
                        let spts: Vec<egui::Pos2> = curve_pts.into_iter().map(to_s).collect();
                        painter.add(egui::Shape::line(spts, g_stroke));
                    }
                    for &cp in &state.guides.curve.points {
                        painter.circle_filled(to_s(cp), 4.0, egui::Color32::from_rgb(255, 120, 60));
                    }
                }
                GuideType::FrenchCurve => {
                    let variant = (state.guides.french_curve.preset_index as u8).saturating_add(1);
                    let fpts = get_french_curve_points(variant, &state.guides.french_curve, 64);
                    if fpts.len() >= 2 {
                        let spts: Vec<egui::Pos2> = fpts.into_iter().map(to_s).collect();
                        painter.add(egui::Shape::line(spts, g_stroke));
                    }
                }
                GuideType::Perspective => {
                    let p = &state.guides.perspective;
                    // Horizon line
                    painter.line_segment(
                        [
                            to_s(Point2D::new(0.0, p.horizon_y)),
                            to_s(Point2D::new(w as f32, p.horizon_y)),
                        ],
                        egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(90, 210, 255)),
                    );
                    let rays = p.grid_density.clamp(4, 36);
                    let diag = (w as f32).hypot(h as f32) * 1.25;
                    let ray_stroke = egui::Stroke::new(
                        1.0_f32,
                        egui::Color32::from_rgba_unmultiplied(120, 210, 255, 110),
                    );
                    for &vp in &p.vanishing_points {
                        for i in 0..rays {
                            let a = TAU * (i as f32 / rays as f32);
                            painter.line_segment(
                                [
                                    to_s(vp),
                                    to_s(Point2D::new(vp.x + diag * a.cos(), vp.y + diag * a.sin())),
                                ],
                                ray_stroke,
                            );
                        }
                        painter.circle_filled(to_s(vp), 5.5, egui::Color32::from_rgb(255, 95, 95));
                    }
                    if p.mode == PerspectiveMode::Fisheye {
                        if let Some(&vp) = p.vanishing_points.first() {
                            let radius = (w.min(h) as f32 * 0.45) * state.viewport.zoom;
                            painter.circle_stroke(to_s(vp), radius, g_stroke);
                        }
                    }
                }
                GuideType::None => {}
            }
        }

        // Animated Marching Ants for Selection Mask
        if let Some(ref mask) = state.selection_mask {
            if has_selection(Some(mask)) {
                let edges = extract_marching_ants_edges(mask);
                let phase = (ctx.input(|i| i.time) * 8.0) as i32;
                let step = (edges.len() / 2500).max(1);
                for (idx, e) in edges.iter().enumerate().step_by(step) {
                    let col = if ((idx as i32 + phase) & 2) == 0 {
                        egui::Color32::WHITE
                    } else {
                        egui::Color32::BLACK
                    };
                    painter.line_segment(
                        [
                            to_s(Point2D::new(e.x1 as f32, e.y1 as f32)),
                            to_s(Point2D::new(e.x2 as f32, e.y2 as f32)),
                        ],
                        egui::Stroke::new(1.2_f32, col),
                    );
                }
                ctx.request_repaint();
            }
        }

        // Shape / Rect / Lasso / Gradient / Crop / Warp Previews
        if let (Some(a), Some(b)) = (self.rect_select_start, self.rect_select_end) {
            let pts = vec![
                to_s(a),
                to_s(Point2D::new(b.x, a.y)),
                to_s(b),
                to_s(Point2D::new(a.x, b.y)),
                to_s(a),
            ];
            painter.add(egui::Shape::line(
                pts,
                egui::Stroke::new(1.5_f32, egui::Color32::WHITE),
            ));
        }
        if self.lasso_points.len() >= 2 {
            let pts: Vec<egui::Pos2> = self.lasso_points.iter().copied().map(to_s).collect();
            painter.add(egui::Shape::line(
                pts,
                egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(120, 220, 255)),
            ));
        }
        if state.draw_style != DrawStyle::Freehand {
            if let (Some(a), Some(b)) = (self.stroke_start_canvas, self.shape_preview_end) {
                let pts: Vec<egui::Pos2> = generate_draw_style_points(state.draw_style, a, b, &[])
                    .into_iter()
                    .map(to_s)
                    .collect();
                painter.add(egui::Shape::line(
                    pts,
                    egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(255, 220, 110)),
                ));
            }
        }
        if let Some(ref g) = state.gradient_tool {
            let s0 = to_s(g.start);
            let s1 = to_s(g.end);
            painter.line_segment([s0, s1], egui::Stroke::new(2.0_f32, egui::Color32::WHITE));
            painter.circle_filled(s0, 5.0, egui::Color32::from_rgb(80, 200, 255));
            painter.circle_filled(s1, 5.0, egui::Color32::from_rgb(255, 190, 60));
        }
        if let Some(ref tr) = state.transform_tool {
            let (corners, edges, rot_knob, box_center) = Self::transform_box_points(
                state,
                tr.dx,
                tr.dy,
                tr.scale_x,
                tr.scale_y,
                tr.rotation_rad,
            );
            let mut box_s: Vec<egui::Pos2> = corners.iter().copied().map(to_s).collect();
            box_s.push(box_s[0]);
            painter.add(egui::Shape::line(
                box_s,
                egui::Stroke::new(1.8_f32, egui::Color32::from_rgb(70, 215, 240)),
            ));
            // Rotation stem & knob
            let top_mid_s = to_s(edges[0]);
            let rot_s = to_s(rot_knob);
            painter.line_segment(
                [top_mid_s, rot_s],
                egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(70, 215, 240)),
            );
            painter.circle_filled(rot_s, 6.0, egui::Color32::from_rgb(45, 212, 191));
            painter.circle_stroke(rot_s, 6.0, egui::Stroke::new(1.5_f32, egui::Color32::WHITE));
            // Center pivot crosshair
            let c_s = to_s(box_center);
            painter.circle_stroke(
                c_s,
                4.0,
                egui::Stroke::new(1.2_f32, egui::Color32::from_rgb(255, 220, 100)),
            );
            // 4 Corner scale handles (shrink / expand)
            for &c in &corners {
                let p = to_s(c);
                let h_rect = egui::Rect::from_center_size(p, egui::vec2(11.0, 11.0));
                painter.rect_filled(h_rect, 2.0, egui::Color32::WHITE);
                painter.rect_stroke(
                    h_rect,
                    2.0,
                    egui::Stroke::new(1.8_f32, egui::Color32::from_rgb(25, 165, 195)),
                );
            }
            // 4 Edge midpoint stretch handles
            for &e in &edges {
                let p = to_s(e);
                let h_rect = egui::Rect::from_center_size(p, egui::vec2(8.0, 8.0));
                painter.rect_filled(h_rect, 1.5, egui::Color32::from_rgb(70, 215, 240));
                painter.rect_stroke(h_rect, 1.5, egui::Stroke::new(1.2_f32, egui::Color32::WHITE));
            }
        }
        if let Some(ref wp) = state.warp_tool {
            let mut quad_s: Vec<egui::Pos2> = wp.quad.iter().copied().map(to_s).collect();
            quad_s.push(quad_s[0]);
            painter.add(egui::Shape::line(
                quad_s,
                egui::Stroke::new(1.8_f32, egui::Color32::from_rgb(80, 210, 255)),
            ));
            for &c in &wp.quad {
                painter.circle_filled(to_s(c), 6.5, egui::Color32::from_rgb(255, 180, 40));
            }
        }
        if let Some(ref cr) = state.crop_tool {
            let p0 = to_s(Point2D::new(cr.x as f32, cr.y as f32));
            let p1 = to_s(Point2D::new((cr.x + cr.width) as f32, cr.y as f32));
            let p2 = to_s(Point2D::new(
                (cr.x + cr.width) as f32,
                (cr.y + cr.height) as f32,
            ));
            let p3 = to_s(Point2D::new(cr.x as f32, (cr.y + cr.height) as f32));
            painter.add(egui::Shape::line(
                vec![p0, p1, p2, p3, p0],
                egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(255, 210, 60)),
            ));
            painter.circle_filled(p0, 6.0, egui::Color32::WHITE);
            painter.circle_filled(p2, 6.0, egui::Color32::WHITE);
        }

        // Lazy Rope taut string visualization while drawing
        if self.stroke_session.is_some() && state.lazy_rope_radius > 1.0 {
            if let (Some(anchor), Some(cursor)) = (self.lazy_rope_pos, self.cursor_canvas_pos) {
                let a_s = to_s(anchor);
                let c_s = to_s(cursor);
                painter.line_segment(
                    [a_s, c_s],
                    egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(70, 225, 245)),
                );
                painter.circle_stroke(
                    a_s,
                    state.lazy_rope_radius * state.viewport.zoom,
                    egui::Stroke::new(1.0_f32, egui::Color32::from_rgba_unmultiplied(70, 225, 245, 95)),
                );
            }
        }

        // Liquify or Guided Remove-BG Brush Radius Cursor Overlay
        if state.active_dialog == ActiveDialog::RemoveBackground && state.remove_bg_brush_mode != 0
        {
            if let Some(cp) = self.cursor_canvas_pos {
                let col = if state.remove_bg_brush_mode == 1 {
                    egui::Color32::from_rgb(80, 235, 130)
                } else {
                    egui::Color32::from_rgb(245, 95, 95)
                };
                painter.circle_stroke(
                    to_s(cp),
                    (state.remove_bg_brush_radius * state.viewport.zoom).max(3.0),
                    egui::Stroke::new(1.8_f32, col),
                );
            }
        } else if state.active_tool == ToolId::Liquify {
            if let Some(cp) = self.cursor_canvas_pos {
                painter.circle_stroke(
                    to_s(cp),
                    (state.liquify_radius * state.viewport.zoom).max(4.0),
                    egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(95, 210, 255)),
                );
            }
        }

        // Brush Cursor Overlay
        if matches!(
            state.active_tool,
            ToolId::Brush | ToolId::Eraser | ToolId::Smudge
        ) {
            if let Some(cp) = self.cursor_canvas_pos {
                let sp = to_s(cp);
                let radius = (state.active_brush().size * 0.5 * state.viewport.zoom).max(2.0);
                match state.preferences.cursor_mode {
                    CursorMode::BrushOutline => {
                        painter.circle_stroke(
                            sp,
                            radius,
                            egui::Stroke::new(1.0_f32, egui::Color32::from_rgba_unmultiplied(255, 255, 255, 190)),
                        );
                        painter.circle_stroke(
                            sp,
                            (radius - 1.0).max(1.0),
                            egui::Stroke::new(1.0_f32, egui::Color32::from_rgba_unmultiplied(0, 0, 0, 150)),
                        );
                    }
                    CursorMode::Crosshair => {
                        let s = egui::Stroke::new(1.0_f32, egui::Color32::WHITE);
                        painter.line_segment(
                            [egui::pos2(sp.x - 8.0, sp.y), egui::pos2(sp.x + 8.0, sp.y)],
                            s,
                        );
                        painter.line_segment(
                            [egui::pos2(sp.x, sp.y - 8.0), egui::pos2(sp.x, sp.y + 8.0)],
                            s,
                        );
                    }
                    CursorMode::Dot => {
                        painter.circle_filled(sp, 2.5, egui::Color32::WHITE);
                    }
                    CursorMode::SystemDefault => {}
                }
            }
        }
    }

    fn paint_hud(&self, painter: &egui::Painter, rect: egui::Rect, state: &StudioState) {
        let zoom_pct = (state.viewport.zoom * 100.0).round() as i32;
        let xy = self
            .cursor_canvas_pos
            .map(|p| format!("{:.0}, {:.0}", p.x, p.y))
            .unwrap_or_else(|| "-, -".to_string());

        let mut hud_text = format!(
            "{}x{}  |  {}%  |  ({})  |  {:?}",
            state.doc.width, state.doc.height, zoom_pct, xy, state.active_tool
        );

        // Live Stylus / Pen Telemetry when a hardware pen is active
        if state.live_pen.is_pen {
            let mapped_p = state.stylus_calibration.map_pressure(state.live_pen.pressure);
            let p_pct = (mapped_p * 100.0).round() as i32;
            let tx = state
                .stylus_calibration
                .scale_tilt(state.live_pen.tilt_x)
                .round() as i32;
            let ty = state
                .stylus_calibration
                .scale_tilt(state.live_pen.tilt_y)
                .round() as i32;
            let eraser_tag = if state.live_pen.is_inverted_eraser
                && state.stylus_calibration.auto_eraser_on_invert
            {
                " [ERASER]"
            } else {
                ""
            };
            hud_text.push_str(&format!(
                "  |  Pen: P {}% Tilt {:+}°,{:+}°{}",
                p_pct, tx, ty, eraser_tag
            ));
        }

        let tokens = crate::ui::glass_theme::GlassTokens::for_mode(
            state.preferences.theme_dark,
            state.preferences.glass_opacity,
        );
        let font = egui::FontId::monospace(11.5);
        let galley = painter.layout_no_wrap(hud_text, font, tokens.text_primary);
        let pad = egui::vec2(12.0, 6.0);
        let box_size = galley.size() + pad * 2.0;
        let box_pos = egui::pos2(
            rect.right() - box_size.x - 14.0,
            rect.bottom() - box_size.y - 12.0,
        );
        let box_rect = egui::Rect::from_min_size(box_pos, box_size);
        // Subtle weightless ambient shadow under the HUD pill
        painter.rect_filled(
            box_rect.translate(egui::vec2(0.0, 3.0)).expand(2.0),
            10.0,
            egui::Color32::from_rgba_unmultiplied(
                0,
                0,
                0,
                if state.preferences.theme_dark { 85 } else { 32 },
            ),
        );
        painter.rect_filled(box_rect, 9.0, tokens.popup_fill);
        painter.rect_stroke(
            box_rect,
            9.0,
            egui::Stroke::new(1.0_f32, tokens.border_specular),
        );
        // Left-edge Arctic Cyan telemetry accent bar
        let accent_bar = egui::Rect::from_min_size(
            egui::pos2(box_rect.left() + 3.0, box_rect.top() + 5.0),
            egui::vec2(2.5, (box_rect.height() - 10.0).max(4.0)),
        );
        painter.rect_filled(accent_bar, 1.5, tokens.accent_cyan);
        painter.galley(box_pos + pad, galley, tokens.text_primary);
    }
}
