use crate::state::StudioState;
use crate::types::{
    DrawStyle, GuideType, PerspectiveMode, Point2D, SelectionMode, SymmetryMode, ToolId,
};

/// Renders the dark-studio top toolbar with tools, draw styles, symmetry, guides,
/// perspective modes, Steady/Predictive Stroke, Transparent Color, FlipBook toggle,
/// Auto-Hide UI, and contextual tool option controls.
pub fn show_top_toolbar(ctx: &egui::Context, state: &mut StudioState) {
    if !state.panels.toolbar || state.ui_hidden || state.presentation_mode || state.auto_hiding_now
    {
        return;
    }

    egui::TopBottomPanel::top("sketchforge_top_toolbar")
        .resizable(false)
        .frame(crate::ui::glass_theme::glass_bar_frame(
            state.preferences.theme_dark,
            state.preferences.glass_opacity,
        ))
        .show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);

                // ---- Primary Tools ----
                let tools: &[(ToolId, &str, &str)] = &[
                    (ToolId::Brush, "Brush", "Brush (B)"),
                    (ToolId::Eraser, "Erase", "Eraser (E)"),
                    (ToolId::Smudge, "Smudge", "Smudge / Blend"),
                    (ToolId::Fill, "Fill", "Flood / Lasso Fill (G)"),
                    (ToolId::Gradient, "Grad", "Linear / Radial Gradient"),
                    (ToolId::Eyedropper, "Pick", "Eyedropper (I)"),
                    (ToolId::SelectRect, "Rect", "Rectangular Marquee (M)"),
                    (ToolId::SelectLasso, "Lasso", "Freehand Lasso (L)"),
                    (ToolId::SelectMagicWand, "Wand", "Magic Wand (W)"),
                    (ToolId::Transform, "Xform", "Free Transform (Ctrl+T)"),
                    (ToolId::Crop, "Crop", "Interactive Crop (C)"),
                    (ToolId::Text, "Text", "Text Tool (T)"),
                    (ToolId::Liquify, "Liquify", "Liquify Push / Bloat / Pinch / Twirl (Q)"),
                    (ToolId::Pan, "Pan", "Pan View (H / Space)"),
                    (ToolId::Zoom, "Zoom", "Zoom View (Z)"),
                ];

                for &(tool, label, tip) in tools {
                    let selected = state.active_tool == tool;
                    let resp = ui
                        .selectable_label(selected, label)
                        .on_hover_text(tip);
                    if resp.clicked() {
                        if tool == ToolId::Transform && state.transform_tool.is_none() {
                            state.begin_transform_session();
                        } else if tool == ToolId::Crop && state.crop_tool.is_none() {
                            state.begin_crop_session();
                        } else {
                            if tool != ToolId::Transform {
                                state.transform_tool = None;
                                state.warp_tool = None;
                            }
                            if tool != ToolId::Crop {
                                state.crop_tool = None;
                            }
                            state.active_tool = tool;
                        }
                    }
                }

                ui.separator();

                if ui
                    .button("+ Image")
                    .on_hover_text("Add Image as Layer (PNG/JPEG/BMP/GIF/TIFF/PSD)")
                    .clicked()
                {
                    state.import_image_as_layer_dialog();
                }

                ui.separator();

                // ---- Draw Styles ----
                egui::ComboBox::from_id_salt("toolbar_draw_style")
                    .width(84.0)
                    .selected_text(match state.draw_style {
                        DrawStyle::Freehand => "Freehand",
                        DrawStyle::Line => "Line",
                        DrawStyle::Rectangle => "Rect",
                        DrawStyle::Oval => "Oval",
                        DrawStyle::Polyline => "Polyline",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut state.draw_style, DrawStyle::Freehand, "Freehand");
                        ui.selectable_value(&mut state.draw_style, DrawStyle::Line, "Line");
                        ui.selectable_value(&mut state.draw_style, DrawStyle::Rectangle, "Rectangle");
                        ui.selectable_value(&mut state.draw_style, DrawStyle::Oval, "Oval");
                        ui.selectable_value(&mut state.draw_style, DrawStyle::Polyline, "Polyline");
                    });

                // ---- Symmetry ----
                egui::ComboBox::from_id_salt("toolbar_symmetry")
                    .width(86.0)
                    .selected_text(match state.symmetry.mode {
                        SymmetryMode::Off => "Sym: Off",
                        SymmetryMode::Vertical => "Sym: Vert",
                        SymmetryMode::Horizontal => "Sym: Horiz",
                        SymmetryMode::Quadrant => "Sym: Quad",
                        SymmetryMode::Radial => "Sym: Radial",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut state.symmetry.mode, SymmetryMode::Off, "Off");
                        ui.selectable_value(
                            &mut state.symmetry.mode,
                            SymmetryMode::Vertical,
                            "Vertical (X)",
                        );
                        ui.selectable_value(
                            &mut state.symmetry.mode,
                            SymmetryMode::Horizontal,
                            "Horizontal (Y)",
                        );
                        ui.selectable_value(
                            &mut state.symmetry.mode,
                            SymmetryMode::Quadrant,
                            "Quadrant (X+Y)",
                        );
                        ui.selectable_value(
                            &mut state.symmetry.mode,
                            SymmetryMode::Radial,
                            "Radial Kaleidoscope",
                        );
                    });

                if state.symmetry.mode == SymmetryMode::Radial {
                    ui.add(
                        egui::DragValue::new(&mut state.symmetry.radial_sectors)
                            .range(3..=16)
                            .prefix("Sectors: "),
                    );
                }

                // ---- Guides & Perspective ----
                egui::ComboBox::from_id_salt("toolbar_guides")
                    .width(96.0)
                    .selected_text(match state.guides.active {
                        GuideType::None => "Guide: Off",
                        GuideType::Ruler => "Ruler",
                        GuideType::Ellipse => "Ellipse",
                        GuideType::Curve => "B-Spline",
                        GuideType::FrenchCurve => "French",
                        GuideType::Perspective => "Persp",
                    })
                    .show_ui(ui, |ui| {
                        let prev = state.guides.active;
                        ui.selectable_value(&mut state.guides.active, GuideType::None, "Off");
                        ui.selectable_value(
                            &mut state.guides.active,
                            GuideType::Ruler,
                            "Straight Ruler",
                        );
                        ui.selectable_value(
                            &mut state.guides.active,
                            GuideType::Ellipse,
                            "Ellipse Guide",
                        );
                        ui.selectable_value(
                            &mut state.guides.active,
                            GuideType::Curve,
                            "B-Spline Curve",
                        );
                        ui.selectable_value(
                            &mut state.guides.active,
                            GuideType::FrenchCurve,
                            "French Curve",
                        );
                        ui.selectable_value(
                            &mut state.guides.active,
                            GuideType::Perspective,
                            "Perspective Grid",
                        );
                        if state.guides.active != prev {
                            state.guides.visible = state.guides.active != GuideType::None;
                        }
                    });

                if state.guides.active == GuideType::Perspective {
                    let prev_mode = state.guides.perspective.mode;
                    egui::ComboBox::from_id_salt("toolbar_persp_mode")
                        .width(80.0)
                        .selected_text(match state.guides.perspective.mode {
                            PerspectiveMode::OnePoint => "1-Point",
                            PerspectiveMode::TwoPoint => "2-Point",
                            PerspectiveMode::ThreePoint => "3-Point",
                            PerspectiveMode::Fisheye => "Fisheye",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut state.guides.perspective.mode,
                                PerspectiveMode::OnePoint,
                                "1-Point",
                            );
                            ui.selectable_value(
                                &mut state.guides.perspective.mode,
                                PerspectiveMode::TwoPoint,
                                "2-Point",
                            );
                            ui.selectable_value(
                                &mut state.guides.perspective.mode,
                                PerspectiveMode::ThreePoint,
                                "3-Point",
                            );
                            ui.selectable_value(
                                &mut state.guides.perspective.mode,
                                PerspectiveMode::Fisheye,
                                "Fisheye",
                            );
                        });
                    if state.guides.perspective.mode != prev_mode {
                        let w = state.doc.width as f32;
                        let h = state.doc.height as f32;
                        let hy = state.guides.perspective.horizon_y;
                        state.guides.perspective.vanishing_points =
                            match state.guides.perspective.mode {
                                PerspectiveMode::OnePoint | PerspectiveMode::Fisheye => {
                                    vec![Point2D::new(w * 0.5, hy)]
                                }
                                PerspectiveMode::TwoPoint => vec![
                                    Point2D::new(w * 0.15, hy),
                                    Point2D::new(w * 0.85, hy),
                                ],
                                PerspectiveMode::ThreePoint => vec![
                                    Point2D::new(w * 0.15, hy),
                                    Point2D::new(w * 0.85, hy),
                                    Point2D::new(w * 0.5, h * 0.92),
                                ],
                            };
                    }
                }

                ui.separator();

                // ---- Steady Stroke & Predictive Stroke ----
                ui.add(
                    egui::Slider::new(&mut state.steady_stroke, 0.0..=0.95)
                        .fixed_decimals(2)
                        .text("Steady"),
                )
                .on_hover_text("Steady Stroke smoothing factor");

                ui.add(
                    egui::Slider::new(&mut state.predictive_level, 0.0..=1.0)
                        .fixed_decimals(2)
                        .text("Predict"),
                )
                .on_hover_text("Predictive Stroke shape recognition level");

                ui.separator();

                // ---- Quick Toggles ----
                if ui
                    .selectable_label(state.transparent_color, "Transp (X)")
                    .on_hover_text("Turn active brush into Transparent Color eraser (X)")
                    .clicked()
                {
                    state.transparent_color = !state.transparent_color;
                }

                if ui
                    .selectable_label(state.flipbook.enabled, "FlipBook")
                    .on_hover_text("Toggle 2D FlipBook Animation Mode")
                    .clicked()
                {
                    state.toggle_flipbook();
                }

                ui.checkbox(&mut state.auto_hide_ui, "Auto-Hide")
                    .on_hover_text("Automatically hide surrounding panels while drawing");
                if ui
                    .selectable_label(state.grayscale_proof, "Value")
                    .on_hover_text("Grayscale Value Check (V)")
                    .clicked()
                {
                    state.grayscale_proof = !state.grayscale_proof;
                    state.composite_dirty = true;
                }
                if ui
                    .selectable_label(state.panels.ai_assistant, "AI/MCP")
                    .on_hover_text("Toggle AI & MCP Studio Assistant")
                    .clicked()
                {
                    state.panels.ai_assistant = !state.panels.ai_assistant;
                }
            });

            // ---- Contextual Tool Options Strip ----
            let show_context_row = matches!(
                state.active_tool,
                ToolId::Brush
                    | ToolId::Eraser
                    | ToolId::Liquify
                    | ToolId::Fill
                    | ToolId::Gradient
                    | ToolId::SelectRect
                    | ToolId::SelectLasso
                    | ToolId::SelectMagicWand
            ) || state.transform_tool.is_some()
                || state.warp_tool.is_some()
                || state.crop_tool.is_some();

            if show_context_row {
                ui.separator();
                ui.horizontal(|ui| {
                    match state.active_tool {
                        ToolId::Brush | ToolId::Eraser => {
                            ui.label(egui::RichText::new("Stabilizer:").small().weak());
                            ui.add(
                                egui::Slider::new(&mut state.lazy_rope_radius, 0.0..=80.0)
                                    .text("Lazy Rope (px)"),
                            )
                            .on_hover_text("Pull a taut Lazy Nezumi-style string behind the stylus for smooth inking");
                            ui.checkbox(&mut state.quick_shape_enabled, "QuickShape (Hold)")
                                .on_hover_text("Hold stylus still for 0.35s to snap rough lines/circles/triangles");
                        }
                        ToolId::Liquify => {
                            ui.label("Liquify:");
                            egui::ComboBox::from_id_salt("toolbar_liquify_mode")
                                .selected_text(state.liquify_mode.display_name())
                                .show_ui(ui, |ui| {
                                    for m in crate::engine::liquify::LiquifyMode::ALL {
                                        ui.selectable_value(&mut state.liquify_mode, m, m.display_name());
                                    }
                                });
                            ui.add(
                                egui::Slider::new(&mut state.liquify_radius, 10.0..=260.0)
                                    .text("Radius"),
                            );
                            ui.add(
                                egui::Slider::new(&mut state.liquify_strength, 0.05..=1.0)
                                    .text("Strength"),
                            );
                        }
                        ToolId::Fill => {
                            ui.label("Fill:");
                            ui.add(
                                egui::Slider::new(&mut state.flood_tolerance, 0..=255)
                                    .text("Tolerance"),
                            );
                            ui.checkbox(&mut state.flood_sample_all, "Sample All Layers");
                            ui.checkbox(&mut state.lasso_fill_mode, "Lasso Fill Mode");
                        }
                        ToolId::Gradient => {
                            ui.label("Gradient:");
                            ui.selectable_value(&mut state.gradient_radial, false, "Linear");
                            ui.selectable_value(&mut state.gradient_radial, true, "Radial");
                            if state.gradient_tool.is_some() {
                                if ui.button("Apply Gradient (Enter)").clicked() {
                                    state.commit_gradient_session();
                                }
                                if ui.button("Cancel (Esc)").clicked() {
                                    state.gradient_tool = None;
                                }
                            }
                        }
                        ToolId::SelectRect | ToolId::SelectLasso | ToolId::SelectMagicWand => {
                            ui.label("Selection:");
                            ui.selectable_value(
                                &mut state.selection_mode,
                                SelectionMode::Replace,
                                "Replace",
                            );
                            ui.selectable_value(
                                &mut state.selection_mode,
                                SelectionMode::Add,
                                "Add (+)",
                            );
                            ui.selectable_value(
                                &mut state.selection_mode,
                                SelectionMode::Subtract,
                                "Subtract (-)",
                            );
                            ui.selectable_value(
                                &mut state.selection_mode,
                                SelectionMode::Intersect,
                                "Intersect",
                            );
                            if state.active_tool == ToolId::SelectMagicWand {
                                ui.add(
                                    egui::Slider::new(&mut state.magic_wand_tolerance, 0..=255)
                                        .text("Wand Tol"),
                                );
                            }
                            if state.selection_mask.is_some() && ui.button("Deselect").clicked() {
                                state.selection_mask = None;
                            }
                        }
                        _ => {}
                    }

                    if let Some(ref mut tr) = state.transform_tool {
                        ui.label("Free Transform:");
                        if ui.small_button("-10%").on_hover_text("Shrink layer 10%").clicked() {
                            tr.scale_x = (tr.scale_x * 0.9).clamp(0.05, 8.0);
                            tr.scale_y = (tr.scale_y * 0.9).clamp(0.05, 8.0);
                        }
                        let mut uniform_pct = ((tr.scale_x + tr.scale_y) * 50.0).clamp(5.0, 400.0);
                        if ui
                            .add(
                                egui::Slider::new(&mut uniform_pct, 5.0..=400.0)
                                    .suffix("%")
                                    .fixed_decimals(0),
                            )
                            .on_hover_text("Uniform Shrink / Expand")
                            .changed()
                        {
                            let s = (uniform_pct / 100.0).clamp(0.05, 8.0);
                            tr.scale_x = s;
                            tr.scale_y = s;
                        }
                        if ui.small_button("+10%").on_hover_text("Expand layer 10%").clicked() {
                            tr.scale_x = (tr.scale_x * 1.1).clamp(0.05, 8.0);
                            tr.scale_y = (tr.scale_y * 1.1).clamp(0.05, 8.0);
                        }
                        ui.add(
                            egui::DragValue::new(&mut tr.scale_x)
                                .range(0.05..=8.0)
                                .speed(0.02)
                                .prefix("SX: "),
                        );
                        ui.add(
                            egui::DragValue::new(&mut tr.scale_y)
                                .range(0.05..=8.0)
                                .speed(0.02)
                                .prefix("SY: "),
                        );
                        let mut deg = tr.rotation_rad.to_degrees();
                        if ui
                            .add(egui::DragValue::new(&mut deg).speed(1.0).suffix("°"))
                            .changed()
                        {
                            tr.rotation_rad = deg.to_radians();
                        }
                        ui.checkbox(&mut tr.flip_x, "Flip X");
                        ui.checkbox(&mut tr.flip_y, "Flip Y");
                        if ui.small_button("Reset").clicked() {
                            tr.dx = 0.0;
                            tr.dy = 0.0;
                            tr.scale_x = 1.0;
                            tr.scale_y = 1.0;
                            tr.rotation_rad = 0.0;
                            tr.flip_x = false;
                            tr.flip_y = false;
                        }
                        state.composite_dirty = true;
                        if ui.button("Switch to Warp").clicked() {
                            state.begin_warp_session();
                        } else if ui.button("Apply (Enter)").clicked() {
                            state.commit_transform_session();
                        } else if ui.button("Cancel (Esc)").clicked() {
                            state.transform_tool = None;
                            state.composite_dirty = true;
                        }
                    } else if state.warp_tool.is_some() {
                        ui.label("Perspective Warp (drag 4 corners):");
                        if ui.button("Apply Warp (Enter)").clicked() {
                            state.commit_warp_session();
                        }
                        if ui.button("Cancel (Esc)").clicked() {
                            state.warp_tool = None;
                            state.composite_dirty = true;
                        }
                    } else if let Some(ref mut cr) = state.crop_tool {
                        ui.label("Crop Box:");
                        ui.add(egui::DragValue::new(&mut cr.x).prefix("X: "));
                        ui.add(egui::DragValue::new(&mut cr.y).prefix("Y: "));
                        ui.add(egui::DragValue::new(&mut cr.width).range(1..=8192).prefix("W: "));
                        ui.add(egui::DragValue::new(&mut cr.height).range(1..=8192).prefix("H: "));
                        if ui.button("Apply Crop (Enter)").clicked() {
                            state.commit_crop_session();
                        }
                        if ui.button("Cancel (Esc)").clicked() {
                            state.crop_tool = None;
                        }
                    }
                });
            }
        });
}
