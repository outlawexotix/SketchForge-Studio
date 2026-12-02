use std::f32::consts::{PI, TAU};

use crate::engine::color_engine::{hsl_to_rgb, rgb_to_hsl};
use crate::state::{ActiveDialog, StudioState};
use crate::types::{ColorRgba, LagoonSide, ToolId};

/// Renders the Corner Lagoon (8-wedge radial Marking Menu) + Draggable Brush Puck + Draggable Color Puck.
pub fn show_lagoon_and_pucks(ctx: &egui::Context, state: &mut StudioState) {
    if state.ui_hidden || state.presentation_mode || state.auto_hiding_now {
        return;
    }

    if state.panels.lagoon && state.preferences.lagoon_enabled {
        show_corner_lagoon(ctx, state);
    }
    if state.panels.brush_puck {
        show_brush_puck(ctx, state);
    }
    if state.panels.color_puck {
        show_color_puck(ctx, state);
    }
}

fn show_corner_lagoon(ctx: &egui::Context, state: &mut StudioState) {
    let screen = ctx.screen_rect();
    let radius = 78.0_f32;
    let margin = 12.0_f32;

    let (center, start_angle, sweep) = match state.preferences.lagoon_side {
        LagoonSide::BottomLeft => (
            egui::pos2(screen.left() + margin + radius, screen.bottom() - margin - radius),
            0.0,
            TAU,
        ),
        LagoonSide::BottomRight => (
            egui::pos2(screen.right() - margin - radius, screen.bottom() - margin - radius),
            0.0,
            TAU,
        ),
        LagoonSide::TopLeft => (
            egui::pos2(screen.left() + margin + radius, screen.top() + 92.0 + radius),
            0.0,
            TAU,
        ),
        LagoonSide::TopRight => (
            egui::pos2(screen.right() - margin - radius, screen.top() + 92.0 + radius),
            0.0,
            TAU,
        ),
    };

    let area_rect = egui::Rect::from_center_size(center, egui::vec2(radius * 2.0, radius * 2.0));

    egui::Area::new(egui::Id::new("sketchforge_corner_lagoon"))
        .fixed_pos(area_rect.min)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let (rect, response) =
                ui.allocate_exact_size(area_rect.size(), egui::Sense::click());
            let painter = ui.painter();
            let c = rect.center();

            // Outer translucent disc
            painter.circle_filled(
                c,
                radius,
                egui::Color32::from_rgba_unmultiplied(24, 27, 34, 220),
            );
            painter.circle_stroke(
                c,
                radius,
                egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(78, 86, 102)),
            );

            // 8 radial Marking Menu wedges
            let wedges: [(&str, u8); 8] = [
                ("Undo", 0),
                ("Redo", 1),
                ("Brush", 2),
                ("Erase", 3),
                ("Pick", 4),
                ("Fit", 5),
                ("FlipH", 6),
                ("Hide", 7),
            ];

            let hover_wedge = response.hover_pos().and_then(|hp| {
                let v = hp - c;
                let dist = v.length();
                if dist < 20.0 || dist > radius {
                    return None;
                }
                let mut ang = v.y.atan2(v.x) - start_angle;
                if ang < 0.0 {
                    ang += TAU;
                }
                let idx = ((ang / sweep) * 8.0).floor() as usize % 8;
                Some(idx)
            });

            let step = sweep / 8.0;
            for (i, &(label, _)) in wedges.iter().enumerate() {
                let a0 = start_angle + i as f32 * step;
                let a1 = a0 + step;
                let am = (a0 + a1) * 0.5;

                // Divider spoke
                let p_in = c + egui::vec2(a0.cos(), a0.sin()) * 22.0;
                let p_out = c + egui::vec2(a0.cos(), a0.sin()) * radius;
                painter.line_segment(
                    [p_in, p_out],
                    egui::Stroke::new(1.0_f32, egui::Color32::from_rgba_unmultiplied(120, 130, 150, 120)),
                );

                // Highlight hovered wedge
                let is_hot = hover_wedge == Some(i);
                if is_hot {
                    let mut poly = Vec::with_capacity(10);
                    poly.push(c + egui::vec2(a0.cos(), a0.sin()) * 22.0);
                    for s in 0..=4 {
                        let a = a0 + (a1 - a0) * (s as f32 / 4.0);
                        poly.push(c + egui::vec2(a.cos(), a.sin()) * (radius - 2.0));
                    }
                    poly.push(c + egui::vec2(a1.cos(), a1.sin()) * 22.0);
                    painter.add(egui::Shape::convex_polygon(
                        poly,
                        egui::Color32::from_rgba_unmultiplied(70, 145, 255, 110),
                        egui::Stroke::NONE,
                    ));
                }

                let text_pos = c + egui::vec2(am.cos(), am.sin()) * (radius * 0.64);
                painter.text(
                    text_pos,
                    egui::Align2::CENTER_CENTER,
                    label,
                    egui::FontId::proportional(10.5),
                    if is_hot {
                        egui::Color32::WHITE
                    } else {
                        egui::Color32::from_gray(205)
                    },
                );
            }

            // Center hub (click -> Preferences / Lagoon side toggle)
            painter.circle_filled(c, 21.0, egui::Color32::from_rgb(38, 44, 56));
            painter.circle_stroke(
                c,
                21.0,
                egui::Stroke::new(1.2_f32, egui::Color32::from_rgb(100, 165, 255)),
            );
            painter.text(
                c,
                egui::Align2::CENTER_CENTER,
                "SF",
                egui::FontId::proportional(11.0),
                egui::Color32::WHITE,
            );

            if response.clicked() {
                if let Some(hp) = response.interact_pointer_pos() {
                    let dist = (hp - c).length();
                    if dist < 21.0 {
                        state.active_dialog = ActiveDialog::Preferences;
                    } else if let Some(idx) = hover_wedge {
                        match idx {
                            0 => {
                                state.undo();
                            }
                            1 => {
                                state.redo();
                            }
                            2 => state.active_tool = ToolId::Brush,
                            3 => state.active_tool = ToolId::Eraser,
                            4 => state.active_tool = ToolId::Eyedropper,
                            5 => state.needs_initial_fit = true,
                            6 => state.flip_document(true),
                            7 => state.ui_hidden = true,
                            _ => {}
                        }
                    }
                }
            }
        });
}

fn clamp_puck_pos(ctx: &egui::Context, pos: egui::Pos2, size: egui::Vec2) -> egui::Pos2 {
    let sr = ctx.screen_rect();
    egui::pos2(
        pos.x.clamp(sr.left() + 4.0, (sr.right() - size.x - 4.0).max(sr.left() + 4.0)),
        pos.y.clamp(sr.top() + 28.0, (sr.bottom() - size.y - 4.0).max(sr.top() + 28.0)),
    )
}

fn show_brush_puck(ctx: &egui::Context, state: &mut StudioState) {
    let total_size = egui::vec2(64.0, 82.0);
    state.brush_puck_pos = clamp_puck_pos(ctx, state.brush_puck_pos, total_size);
    egui::Area::new(egui::Id::new("sketchforge_brush_puck"))
        .fixed_pos(state.brush_puck_pos)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 2.0);
            // Left-click-and-drag Move grip bar above the puck
            let (grip_rect, grip_resp) =
                ui.allocate_exact_size(egui::vec2(64.0, 16.0), egui::Sense::click_and_drag());
            if grip_resp.dragged_by(egui::PointerButton::Primary)
                || grip_resp.dragged_by(egui::PointerButton::Secondary)
                || grip_resp.dragged_by(egui::PointerButton::Middle)
            {
                state.brush_puck_pos =
                    clamp_puck_pos(ctx, state.brush_puck_pos + grip_resp.drag_delta(), total_size);
            }
            let gp = ui.painter();
            gp.rect_filled(
                grip_rect,
                6.0,
                if grip_resp.hovered() || grip_resp.dragged() {
                    egui::Color32::from_rgba_unmultiplied(45, 130, 165, 230)
                } else {
                    egui::Color32::from_rgba_unmultiplied(32, 38, 48, 215)
                },
            );
            gp.text(
                grip_rect.center(),
                egui::Align2::CENTER_CENTER,
                "⠿ MOVE",
                egui::FontId::proportional(9.0),
                egui::Color32::from_gray(225),
            );
            grip_resp.on_hover_text("Click & drag to move Brush Puck anywhere");

            let (rect, response) =
                ui.allocate_exact_size(egui::vec2(64.0, 64.0), egui::Sense::click_and_drag());
            let painter = ui.painter();
            let c = rect.center();
            let r = 28.0_f32;

            // Right/Middle/Alt-drag repositions the puck; Left-drag scrubs radius (horiz) & opacity (vert); Click toggles Last Brush
            let alt_down = ctx.input(|i| i.modifiers.alt);
            if response.dragged_by(egui::PointerButton::Secondary)
                || response.dragged_by(egui::PointerButton::Middle)
                || (alt_down && response.dragged_by(egui::PointerButton::Primary))
            {
                state.brush_puck_pos =
                    clamp_puck_pos(ctx, state.brush_puck_pos + response.drag_delta(), total_size);
            } else if response.dragged_by(egui::PointerButton::Primary) {
                let d = response.drag_delta();
                if let Some(b) = state.active_brush_mut() {
                    if d.x.abs() >= d.y.abs() {
                        b.size = (b.size + d.x * 0.5).clamp(b.min_size.max(1.0), b.max_size.max(500.0));
                    } else {
                        b.opacity = (b.opacity - d.y * 0.005).clamp(0.05, 1.0);
                    }
                }
            } else if response.clicked() {
                state.toggle_last_brush();
            }

            let brush = state.active_brush();
            painter.circle_filled(
                c,
                r,
                egui::Color32::from_rgba_unmultiplied(30, 34, 42, 230),
            );
            painter.circle_stroke(
                c,
                r,
                egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(95, 170, 255)),
            );
            painter.text(
                c + egui::vec2(0.0, -7.0),
                egui::Align2::CENTER_CENTER,
                format!("{:.0}px", brush.size),
                egui::FontId::proportional(11.0),
                egui::Color32::WHITE,
            );
            painter.text(
                c + egui::vec2(0.0, 8.0),
                egui::Align2::CENTER_CENTER,
                format!("{}%", (brush.opacity * 100.0).round() as i32),
                egui::FontId::proportional(10.0),
                egui::Color32::from_gray(190),
            );

            response.on_hover_text(
                "Brush Puck:\n• Drag top '⠿ MOVE' bar (or Alt/Right-drag): Move Puck\n• Left-drag Horiz: Size\n• Left-drag Vert: Opacity\n• Click: Toggle Last Brush",
            );
        });
}

fn show_color_puck(ctx: &egui::Context, state: &mut StudioState) {
    let total_size = egui::vec2(64.0, 82.0);
    state.color_puck_pos = clamp_puck_pos(ctx, state.color_puck_pos, total_size);
    egui::Area::new(egui::Id::new("sketchforge_color_puck"))
        .fixed_pos(state.color_puck_pos)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 2.0);
            // Left-click-and-drag Move grip bar above the puck
            let (grip_rect, grip_resp) =
                ui.allocate_exact_size(egui::vec2(64.0, 16.0), egui::Sense::click_and_drag());
            if grip_resp.dragged_by(egui::PointerButton::Primary)
                || grip_resp.dragged_by(egui::PointerButton::Secondary)
                || grip_resp.dragged_by(egui::PointerButton::Middle)
            {
                state.color_puck_pos =
                    clamp_puck_pos(ctx, state.color_puck_pos + grip_resp.drag_delta(), total_size);
            }
            let gp = ui.painter();
            gp.rect_filled(
                grip_rect,
                6.0,
                if grip_resp.hovered() || grip_resp.dragged() {
                    egui::Color32::from_rgba_unmultiplied(45, 130, 165, 230)
                } else {
                    egui::Color32::from_rgba_unmultiplied(32, 38, 48, 215)
                },
            );
            gp.text(
                grip_rect.center(),
                egui::Align2::CENTER_CENTER,
                "⠿ MOVE",
                egui::FontId::proportional(9.0),
                egui::Color32::from_gray(225),
            );
            grip_resp.on_hover_text("Click & drag to move Color Puck anywhere");

            let (rect, response) =
                ui.allocate_exact_size(egui::vec2(64.0, 64.0), egui::Sense::click_and_drag());
            let painter = ui.painter();
            let c = rect.center();
            let r = 28.0_f32;

            // Right/Middle/Alt-drag repositions the puck; Left-drag scrubs saturation (horiz) & lightness (vert); Click toggles Transparent Color
            let alt_down = ctx.input(|i| i.modifiers.alt);
            if response.dragged_by(egui::PointerButton::Secondary)
                || response.dragged_by(egui::PointerButton::Middle)
                || (alt_down && response.dragged_by(egui::PointerButton::Primary))
            {
                state.color_puck_pos =
                    clamp_puck_pos(ctx, state.color_puck_pos + response.drag_delta(), total_size);
            } else if response.dragged_by(egui::PointerButton::Primary) {
                let d = response.drag_delta();
                let (h, s, l) =
                    rgb_to_hsl(state.active_color.r, state.active_color.g, state.active_color.b);
                let ns = (s + d.x * 0.005).clamp(0.0, 1.0);
                let nl = (l - d.y * 0.005).clamp(0.0, 1.0);
                let (nr, ng, nb) = hsl_to_rgb(h, ns, nl);
                state.set_active_color(ColorRgba::new(nr, ng, nb, 255));
            } else if response.clicked() {
                state.transparent_color = !state.transparent_color;
                state.show_toast(if state.transparent_color {
                    "Transparent Color ON"
                } else {
                    "Transparent Color OFF"
                });
            }

            let col = egui::Color32::from_rgba_unmultiplied(
                state.active_color.r,
                state.active_color.g,
                state.active_color.b,
                255,
            );

            // Outer ring + active color fill
            painter.circle_filled(c, r, col);
            painter.circle_stroke(
                c,
                r,
                egui::Stroke::new(
                    2.5_f32,
                    if state.transparent_color {
                        egui::Color32::from_rgb(245, 90, 90)
                    } else {
                        egui::Color32::WHITE
                    },
                ),
            );
            if state.transparent_color {
                let off = r * 0.68 * (PI * 0.25).cos();
                painter.line_segment(
                    [c - egui::vec2(off, off), c + egui::vec2(off, off)],
                    egui::Stroke::new(2.5_f32, egui::Color32::from_rgb(245, 70, 70)),
                );
            }

            response.on_hover_text(
                "Color Puck:\n• Drag top '⠿ MOVE' bar (or Alt/Right-drag): Move Puck\n• Left-drag Horiz: Saturation\n• Left-drag Vert: Lightness\n• Click: Toggle Transparent Color",
            );
        });
}
