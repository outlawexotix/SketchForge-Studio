use crate::types::{BrushBaseType, BrushPreset, BrushSetName};

/// Paints a bespoke, tool-accurate vector icon for every brush in the 18 brush sets
/// (plus a smart fallback for custom/DIY brushes), scaled cleanly to `size` (e.g. 25px or 32px).
pub fn paint_brush_icon(ui: &mut egui::Ui, brush: &BrushPreset, size: f32) {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    let painter = ui.painter_at(rect);

    let (bg, border) = set_tile_palette(brush);
    painter.rect_filled(rect, 5.0, bg);
    painter.rect_stroke(rect, 5.0, egui::Stroke::new(1.0_f32, border));

    let g = IconGeo::new(rect, size);
    if !draw_factory_brush_icon(&painter, &g, brush) {
        draw_custom_fallback_icon(&painter, &g, brush);
    }

    response.on_hover_text(format!(
        "{} · {} ({})",
        brush.name,
        brush.set.display_name(),
        brush.blend_mode.display_name()
    ));
}

struct IconGeo {
    rect: egui::Rect,
    size: f32,
    s: f32,
}

impl IconGeo {
    fn new(rect: egui::Rect, size: f32) -> Self {
        Self {
            rect,
            size,
            s: size / 32.0,
        }
    }

    #[inline]
    fn p(&self, nx: f32, ny: f32) -> egui::Pos2 {
        egui::pos2(
            self.rect.left() + nx * self.size,
            self.rect.top() + ny * self.size,
        )
    }

    #[inline]
    fn w(&self, base: f32) -> f32 {
        (base * self.s).max(0.8)
    }
}

fn set_tile_palette(brush: &BrushPreset) -> (egui::Color32, egui::Color32) {
    match brush.set {
        BrushSetName::Basic => (
            egui::Color32::from_rgb(28, 32, 40),
            egui::Color32::from_rgb(86, 100, 120),
        ),
        BrushSetName::Classic => (
            egui::Color32::from_rgb(30, 30, 36),
            egui::Color32::from_rgb(118, 108, 96),
        ),
        BrushSetName::TextureEssentials => (
            egui::Color32::from_rgb(31, 29, 36),
            egui::Color32::from_rgb(138, 118, 152),
        ),
        BrushSetName::SyntheticPaint => (
            egui::Color32::from_rgb(32, 27, 25),
            egui::Color32::from_rgb(184, 120, 82),
        ),
        BrushSetName::Traditional => (
            egui::Color32::from_rgb(28, 31, 28),
            egui::Color32::from_rgb(122, 152, 118),
        ),
        BrushSetName::Texture => (
            egui::Color32::from_rgb(27, 32, 30),
            egui::Color32::from_rgb(106, 162, 134),
        ),
        BrushSetName::Shape => (
            egui::Color32::from_rgb(28, 28, 38),
            egui::Color32::from_rgb(128, 140, 204),
        ),
        BrushSetName::Splatter => (
            egui::Color32::from_rgb(30, 26, 34),
            egui::Color32::from_rgb(174, 112, 168),
        ),
        BrushSetName::Glow => (
            egui::Color32::from_rgb(18, 24, 38),
            egui::Color32::from_rgb(80, 198, 238),
        ),
        BrushSetName::Smudge => (
            egui::Color32::from_rgb(26, 28, 38),
            egui::Color32::from_rgb(132, 146, 206),
        ),
        BrushSetName::Designer => (
            egui::Color32::from_rgb(24, 29, 36),
            egui::Color32::from_rgb(102, 158, 204),
        ),
        BrushSetName::Artist => (
            egui::Color32::from_rgb(32, 28, 26),
            egui::Color32::from_rgb(176, 142, 98),
        ),
        BrushSetName::Pastel => (
            egui::Color32::from_rgb(32, 28, 34),
            egui::Color32::from_rgb(198, 142, 166),
        ),
        BrushSetName::Colorless => (
            egui::Color32::from_rgb(24, 32, 36),
            egui::Color32::from_rgb(118, 182, 198),
        ),
        BrushSetName::FineArt => (
            egui::Color32::from_rgb(32, 29, 24),
            egui::Color32::from_rgb(184, 158, 102),
        ),
        BrushSetName::HalfTone => (
            egui::Color32::from_rgb(26, 28, 34),
            egui::Color32::from_rgb(148, 158, 178),
        ),
        BrushSetName::Markers => (
            egui::Color32::from_rgb(32, 29, 25),
            egui::Color32::from_rgb(206, 158, 86),
        ),
        BrushSetName::SpecialFx => match brush.id.as_str() {
            "sfx-neon-glow" => (
                egui::Color32::from_rgb(16, 26, 36),
                egui::Color32::from_rgb(45, 200, 235),
            ),
            "sfx-soft-aura" => (
                egui::Color32::from_rgb(20, 28, 38),
                egui::Color32::from_rgb(115, 205, 235),
            ),
            "sfx-sparkle-starlight" => (
                egui::Color32::from_rgb(24, 22, 38),
                egui::Color32::from_rgb(240, 205, 95),
            ),
            "sfx-darken" => (
                egui::Color32::from_rgb(24, 24, 30),
                egui::Color32::from_rgb(135, 115, 175),
            ),
            "sfx-shadow-multiply" => (
                egui::Color32::from_rgb(25, 22, 34),
                egui::Color32::from_rgb(170, 120, 220),
            ),
            "sfx-color-burn" => (
                egui::Color32::from_rgb(32, 20, 20),
                egui::Color32::from_rgb(235, 115, 65),
            ),
            "sfx-highlight-dodge" => (
                egui::Color32::from_rgb(30, 26, 18),
                egui::Color32::from_rgb(250, 215, 105),
            ),
            "sfx-lighten-mist" => (
                egui::Color32::from_rgb(24, 30, 36),
                egui::Color32::from_rgb(185, 220, 235),
            ),
            "sfx-overlay-contrast" => (
                egui::Color32::from_rgb(28, 25, 24),
                egui::Color32::from_rgb(240, 155, 85),
            ),
            "sfx-colorize-tint" => (
                egui::Color32::from_rgb(22, 26, 34),
                egui::Color32::from_rgb(120, 185, 250),
            ),
            _ => (
                egui::Color32::from_rgb(24, 28, 38),
                egui::Color32::from_rgb(110, 195, 235),
            ),
        },
    }
}

/// Standard angled paintbrush handle + metallic ferrule (top-right -> center).
fn draw_brush_handle(
    painter: &egui::Painter,
    g: &IconGeo,
    handle_col: egui::Color32,
    ferrule_col: egui::Color32,
) {
    painter.line_segment([g.p(0.85, 0.15), g.p(0.67, 0.33)], egui::Stroke::new(g.w(2.2), handle_col));
    painter.line_segment([g.p(0.67, 0.33), g.p(0.55, 0.45)], egui::Stroke::new(g.w(3.5), handle_col));
    painter.line_segment(
        [g.p(0.82, 0.14), g.p(0.57, 0.39)],
        egui::Stroke::new(g.w(0.9), egui::Color32::from_white_alpha(65)),
    );
    painter.line_segment([g.p(0.55, 0.45), g.p(0.45, 0.55)], egui::Stroke::new(g.w(4.5), ferrule_col));
    painter.line_segment(
        [g.p(0.53, 0.44), g.p(0.45, 0.52)],
        egui::Stroke::new(g.w(1.0), egui::Color32::from_white_alpha(175)),
    );
}

/// Pencil body with wood cone and graphite lead tip.
fn draw_pencil_body(
    painter: &egui::Painter,
    g: &IconGeo,
    body_col: egui::Color32,
    lead_col: egui::Color32,
    eraser_cap: Option<egui::Color32>,
) {
    if let Some(cap) = eraser_cap {
        painter.line_segment([g.p(0.84, 0.16), g.p(0.76, 0.24)], egui::Stroke::new(g.w(4.2), cap));
        painter.line_segment(
            [g.p(0.76, 0.24), g.p(0.71, 0.29)],
            egui::Stroke::new(g.w(4.3), egui::Color32::from_rgb(198, 204, 212)),
        );
        painter.line_segment([g.p(0.71, 0.29), g.p(0.39, 0.61)], egui::Stroke::new(g.w(4.2), body_col));
    } else {
        painter.line_segment([g.p(0.84, 0.16), g.p(0.39, 0.61)], egui::Stroke::new(g.w(4.2), body_col));
    }
    painter.line_segment(
        [g.p(0.70, 0.27), g.p(0.41, 0.56)],
        egui::Stroke::new(g.w(1.0), egui::Color32::from_white_alpha(75)),
    );
    // Shaved wood cone
    painter.line_segment(
        [g.p(0.39, 0.61), g.p(0.28, 0.72)],
        egui::Stroke::new(g.w(3.2), egui::Color32::from_rgb(228, 194, 150)),
    );
    // Graphite lead point
    painter.line_segment([g.p(0.29, 0.71), g.p(0.18, 0.82)], egui::Stroke::new(g.w(1.8), lead_col));
    painter.circle_filled(g.p(0.18, 0.82), g.w(0.9), lead_col);
}

/// Chunky marker barrel with cap band.
fn draw_marker_barrel(
    painter: &egui::Painter,
    g: &IconGeo,
    barrel_col: egui::Color32,
    band_col: egui::Color32,
) {
    painter.line_segment([g.p(0.83, 0.17), g.p(0.46, 0.54)], egui::Stroke::new(g.w(6.0), barrel_col));
    painter.line_segment([g.p(0.56, 0.44), g.p(0.48, 0.52)], egui::Stroke::new(g.w(6.2), band_col));
    painter.line_segment(
        [g.p(0.80, 0.15), g.p(0.50, 0.45)],
        egui::Stroke::new(g.w(1.2), egui::Color32::from_white_alpha(75)),
    );
    painter.line_segment(
        [g.p(0.46, 0.54), g.p(0.38, 0.62)],
        egui::Stroke::new(g.w(4.4), egui::Color32::from_rgb(66, 72, 82)),
    );
}

/// Studio airbrush chrome nozzle + paint cup + soft spray cone.
fn draw_airbrush_gun(
    painter: &egui::Painter,
    g: &IconGeo,
    spray_col: egui::Color32,
    wide: bool,
) {
    // Chrome body
    painter.line_segment(
        [g.p(0.84, 0.22), g.p(0.44, 0.60)],
        egui::Stroke::new(g.w(3.6), egui::Color32::from_rgb(190, 200, 212)),
    );
    painter.line_segment(
        [g.p(0.82, 0.20), g.p(0.48, 0.53)],
        egui::Stroke::new(g.w(1.0), egui::Color32::WHITE),
    );
    // Gravity paint cup on top
    painter.circle_filled(g.p(0.56, 0.34), g.w(3.0), egui::Color32::from_rgb(148, 160, 174));
    painter.circle_filled(g.p(0.56, 0.32), g.w(2.0), spray_col);
    // Tapered nozzle
    painter.line_segment(
        [g.p(0.44, 0.60), g.p(0.35, 0.68)],
        egui::Stroke::new(g.w(1.9), egui::Color32::from_rgb(220, 228, 236)),
    );
    // Mist spray cone
    let r_scale = if wide { 1.25 } else { 1.0 };
    for (nx, ny, r, a) in [
        (0.27, 0.74, 3.0 * r_scale, 150u8),
        (0.20, 0.80, 4.6 * r_scale, 95u8),
        (0.16, 0.83, 6.2 * r_scale, 48u8),
    ] {
        painter.circle_filled(
            g.p(nx, ny),
            g.w(r),
            egui::Color32::from_rgba_unmultiplied(spray_col.r(), spray_col.g(), spray_col.b(), a),
        );
    }
}

/// 4-point star helper.
fn draw_star4(painter: &egui::Painter, g: &IconGeo, c: egui::Pos2, r: f32, col: egui::Color32) {
    painter.line_segment(
        [c - egui::vec2(r, 0.0), c + egui::vec2(r, 0.0)],
        egui::Stroke::new(g.w(1.2), col),
    );
    painter.line_segment(
        [c - egui::vec2(0.0, r), c + egui::vec2(0.0, r)],
        egui::Stroke::new(g.w(1.2), col),
    );
    painter.circle_filled(c, g.w(1.1), egui::Color32::WHITE);
}

/// Hexagon outline helper.
fn draw_hex(painter: &egui::Painter, c: egui::Pos2, r: f32, stroke: egui::Stroke) {
    let mut pts = Vec::with_capacity(6);
    for i in 0..6 {
        let a = (i as f32) * std::f32::consts::FRAC_PI_3;
        pts.push(c + egui::vec2(a.cos() * r, a.sin() * r));
    }
    for i in 0..6 {
        painter.line_segment([pts[i], pts[(i + 1) % 6]], stroke);
    }
}

fn draw_factory_brush_icon(painter: &egui::Painter, g: &IconGeo, brush: &BrushPreset) -> bool {
    let silver = egui::Color32::from_rgb(190, 200, 212);
    let gold = egui::Color32::from_rgb(218, 184, 108);
    let copper = egui::Color32::from_rgb(206, 136, 92);

    match brush.id.as_str() {
        // =====================================================================
        // 1. BASIC (6)
        // =====================================================================
        "basic-pencil" => {
            draw_pencil_body(
                painter,
                g,
                egui::Color32::from_rgb(235, 192, 68),
                egui::Color32::from_rgb(48, 52, 60),
                Some(egui::Color32::from_rgb(232, 136, 148)),
            );
        }
        "basic-airbrush" => {
            draw_airbrush_gun(painter, g, egui::Color32::from_rgb(130, 205, 245), false);
        }
        "basic-ink-pen" => {
            // Matte black technical ink pen + sharp steel needle + black ink drop
            painter.line_segment([g.p(0.84, 0.16), g.p(0.42, 0.58)], egui::Stroke::new(g.w(4.2), egui::Color32::from_rgb(46, 52, 62)));
            painter.line_segment([g.p(0.62, 0.38), g.p(0.55, 0.45)], egui::Stroke::new(g.w(4.4), silver));
            painter.line_segment([g.p(0.42, 0.58), g.p(0.28, 0.72)], egui::Stroke::new(g.w(2.6), silver));
            painter.line_segment([g.p(0.28, 0.72), g.p(0.18, 0.82)], egui::Stroke::new(g.w(1.2), egui::Color32::from_rgb(15, 18, 22)));
            painter.circle_filled(g.p(0.18, 0.82), g.w(2.1), egui::Color32::from_rgb(18, 22, 28));
            painter.circle_stroke(g.p(0.18, 0.82), g.w(2.1), egui::Stroke::new(g.w(0.8), egui::Color32::from_rgb(140, 170, 210)));
        }
        "basic-felt-pen" => {
            draw_marker_barrel(painter, g, egui::Color32::from_rgb(76, 86, 102), egui::Color32::from_rgb(230, 130, 72));
            painter.line_segment([g.p(0.38, 0.62), g.p(0.24, 0.76)], egui::Stroke::new(g.w(4.6), egui::Color32::from_rgb(235, 145, 82)));
            painter.circle_filled(g.p(0.23, 0.77), g.w(2.4), egui::Color32::from_rgb(245, 168, 105));
        }
        "basic-hard-eraser" => {
            // Classic two-tone pink/blue block eraser
            painter.line_segment([g.p(0.72, 0.28), g.p(0.45, 0.55)], egui::Stroke::new(g.w(9.5), egui::Color32::from_rgb(96, 148, 214)));
            painter.line_segment([g.p(0.48, 0.52), g.p(0.26, 0.74)], egui::Stroke::new(g.w(9.5), egui::Color32::from_rgb(236, 142, 156)));
            painter.line_segment([g.p(0.68, 0.24), g.p(0.24, 0.68)], egui::Stroke::new(g.w(1.2), egui::Color32::from_white_alpha(110)));
        }
        "basic-soft-eraser" => {
            // Rounded soft cloud eraser with gentle erase halo
            painter.circle_filled(g.p(0.30, 0.70), g.w(6.4), egui::Color32::from_rgba_unmultiplied(240, 180, 195, 65));
            painter.line_segment([g.p(0.70, 0.30), g.p(0.34, 0.66)], egui::Stroke::new(g.w(8.2), egui::Color32::from_rgb(238, 226, 232)));
            painter.circle_filled(g.p(0.32, 0.68), g.w(4.2), egui::Color32::from_rgb(244, 172, 186));
        }

        // =====================================================================
        // 2. CLASSIC (5)
        // =====================================================================
        "classic-graphite" => {
            draw_pencil_body(
                painter,
                g,
                egui::Color32::from_rgb(72, 76, 86),
                egui::Color32::from_rgb(165, 170, 182),
                None,
            );
            // Soft graphite shade smudge beside tip
            painter.line_segment([g.p(0.16, 0.84), g.p(0.36, 0.84)], egui::Stroke::new(g.w(2.2), egui::Color32::from_rgba_unmultiplied(175, 180, 192, 130)));
        }
        "classic-ballpoint" => {
            // Slim royal blue click-pen + silver nose cone + crisp blue ink dot
            painter.line_segment([g.p(0.84, 0.16), g.p(0.40, 0.60)], egui::Stroke::new(g.w(3.4), egui::Color32::from_rgb(66, 122, 212)));
            painter.line_segment([g.p(0.84, 0.16), g.p(0.78, 0.22)], egui::Stroke::new(g.w(3.6), silver));
            painter.line_segment([g.p(0.40, 0.60), g.p(0.25, 0.75)], egui::Stroke::new(g.w(2.4), silver));
            painter.circle_filled(g.p(0.20, 0.80), g.w(1.5), egui::Color32::from_rgb(95, 165, 255));
        }
        "classic-fountain" => {
            // Burgundy/black barrel + golden diamond calligraphy nib with ink slit
            painter.line_segment([g.p(0.85, 0.15), g.p(0.48, 0.52)], egui::Stroke::new(g.w(4.8), egui::Color32::from_rgb(98, 44, 58)));
            painter.line_segment([g.p(0.50, 0.50), g.p(0.45, 0.55)], egui::Stroke::new(g.w(5.0), gold));
            let nib_pts = vec![g.p(0.45, 0.55), g.p(0.34, 0.58), g.p(0.17, 0.83), g.p(0.42, 0.66)];
            painter.add(egui::Shape::convex_polygon(nib_pts, gold, egui::Stroke::NONE));
            painter.line_segment([g.p(0.33, 0.67), g.p(0.18, 0.82)], egui::Stroke::new(g.w(1.0), egui::Color32::from_rgb(28, 22, 20)));
            painter.circle_filled(g.p(0.33, 0.67), g.w(1.1), egui::Color32::from_rgb(28, 22, 20));
        }
        "classic-chisel-marker" => {
            draw_marker_barrel(painter, g, egui::Color32::from_rgb(68, 72, 80), egui::Color32::from_rgb(220, 174, 96));
            // Broad angled chisel felt tip
            let chisel = vec![g.p(0.41, 0.59), g.p(0.33, 0.57), g.p(0.17, 0.77), g.p(0.29, 0.83)];
            painter.add(egui::Shape::convex_polygon(chisel, egui::Color32::from_rgb(232, 186, 108), egui::Stroke::NONE));
        }
        "classic-kneaded-eraser" => {
            // Molded organic gray putty lump
            for (nx, ny, r, c) in [
                (0.46, 0.54, 7.6, egui::Color32::from_rgb(142, 146, 156)),
                (0.58, 0.42, 5.6, egui::Color32::from_rgb(164, 168, 178)),
                (0.35, 0.64, 5.2, egui::Color32::from_rgb(122, 126, 136)),
                (0.54, 0.58, 4.4, egui::Color32::from_rgb(152, 156, 166)),
            ] {
                painter.circle_filled(g.p(nx, ny), g.w(r), c);
            }
            // Pinched highlight ridge
            painter.line_segment([g.p(0.44, 0.44), g.p(0.58, 0.38)], egui::Stroke::new(g.w(1.4), egui::Color32::from_white_alpha(110)));
        }

        // =====================================================================
        // 3. TEXTURE ESSENTIALS (5)
        // =====================================================================
        "texess-paper-tooth" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(112, 98, 126), silver);
            painter.circle_filled(g.p(0.30, 0.70), g.w(5.4), egui::Color32::from_rgb(218, 212, 198));
            for (nx, ny) in [(0.24, 0.66), (0.32, 0.68), (0.28, 0.75), (0.22, 0.74), (0.36, 0.73)] {
                painter.circle_filled(g.p(nx, ny), g.w(1.0), egui::Color32::from_rgb(108, 96, 86));
            }
        }
        "texess-canvas-grain" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(126, 102, 86), copper);
            painter.rect_filled(egui::Rect::from_center_size(g.p(0.28, 0.72), egui::vec2(g.w(10.0), g.w(9.0))), 2.0, egui::Color32::from_rgb(208, 192, 166));
            // Woven canvas crosshatch on head
            let weave = egui::Stroke::new(g.w(1.0), egui::Color32::from_rgb(118, 96, 72));
            for off in [-2.6, 0.0, 2.6] {
                painter.line_segment([g.p(0.28, 0.72) + egui::vec2(-4.2 * g.s, off * g.s), g.p(0.28, 0.72) + egui::vec2(4.2 * g.s, off * g.s)], weave);
                painter.line_segment([g.p(0.28, 0.72) + egui::vec2(off * g.s, -3.6 * g.s), g.p(0.28, 0.72) + egui::vec2(off * g.s, 3.6 * g.s)], weave);
            }
        }
        "texess-charcoal-tooth" => {
            // Raw charcoal stick + broken gritty tip
            painter.line_segment([g.p(0.80, 0.20), g.p(0.32, 0.68)], egui::Stroke::new(g.w(5.4), egui::Color32::from_rgb(56, 56, 62)));
            painter.line_segment([g.p(0.68, 0.32), g.p(0.52, 0.48)], egui::Stroke::new(g.w(5.6), egui::Color32::from_rgb(198, 186, 162)));
            for (nx, ny, r) in [(0.24, 0.76, 2.0), (0.19, 0.82, 1.3), (0.31, 0.80, 1.2), (0.20, 0.70, 1.1)] {
                painter.circle_filled(g.p(nx, ny), g.w(r), egui::Color32::from_rgb(180, 182, 192));
            }
        }
        "texess-stipple-grain" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(98, 92, 118), silver);
            for (nx, ny) in [
                (0.34, 0.64), (0.28, 0.65), (0.22, 0.68), (0.34, 0.72),
                (0.28, 0.73), (0.21, 0.75), (0.31, 0.80), (0.24, 0.81), (0.17, 0.81),
            ] {
                painter.circle_filled(g.p(nx, ny), g.w(1.2), egui::Color32::from_rgb(206, 186, 232));
            }
        }
        "texess-grunge-roller" => {
            // Paint roller wire + textured grunge roller cylinder
            painter.line_segment([g.p(0.80, 0.22), g.p(0.60, 0.42)], egui::Stroke::new(g.w(3.6), egui::Color32::from_rgb(186, 98, 72)));
            painter.line_segment([g.p(0.60, 0.42), g.p(0.48, 0.54)], egui::Stroke::new(g.w(1.6), silver));
            painter.line_segment([g.p(0.48, 0.54), g.p(0.32, 0.54)], egui::Stroke::new(g.w(1.6), silver));
            painter.line_segment([g.p(0.20, 0.62), g.p(0.44, 0.84)], egui::Stroke::new(g.w(7.2), egui::Color32::from_rgb(168, 152, 182)));
            for (nx, ny) in [(0.24, 0.65), (0.32, 0.72), (0.38, 0.79), (0.28, 0.74)] {
                painter.circle_filled(g.p(nx, ny), g.w(1.3), egui::Color32::from_rgb(76, 64, 88));
            }
        }

        // =====================================================================
        // 4. SYNTHETIC PAINT (5)
        // =====================================================================
        "synth-flat-bristle" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(142, 72, 52), copper);
            // Wide flat square bristle head with visible combed hairs
            let head = vec![g.p(0.46, 0.54), g.p(0.36, 0.48), g.p(0.18, 0.68), g.p(0.32, 0.82), g.p(0.46, 0.66)];
            painter.add(egui::Shape::convex_polygon(head, egui::Color32::from_rgb(232, 168, 102), egui::Stroke::NONE));
            for (a, b) in [(g.p(0.40, 0.54), g.p(0.22, 0.72)), (g.p(0.44, 0.58), g.p(0.26, 0.76)), (g.p(0.46, 0.63), g.p(0.31, 0.79))] {
                painter.line_segment([a, b], egui::Stroke::new(g.w(0.9), egui::Color32::from_rgb(138, 82, 42)));
            }
        }
        "synth-round-bristle" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(148, 78, 56), copper);
            painter.circle_filled(g.p(0.32, 0.68), g.w(5.2), egui::Color32::from_rgb(236, 154, 88));
            painter.circle_filled(g.p(0.22, 0.78), g.w(2.6), egui::Color32::from_rgb(248, 192, 126));
            painter.circle_filled(g.p(0.26, 0.70), g.w(1.4), egui::Color32::from_white_alpha(140));
        }
        "synth-coarse-oil" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(112, 66, 44), gold);
            // Splayed rugged coarse hog bristles
            for (tx, ty, col) in [
                (0.16, 0.68, egui::Color32::from_rgb(222, 178, 120)),
                (0.18, 0.76, egui::Color32::from_rgb(240, 148, 86)),
                (0.24, 0.84, egui::Color32::from_rgb(212, 168, 110)),
                (0.32, 0.85, egui::Color32::from_rgb(232, 132, 74)),
            ] {
                painter.line_segment([g.p(0.42, 0.58), g.p(tx, ty)], egui::Stroke::new(g.w(2.1), col));
            }
        }
        "synth-fan-blender" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(136, 86, 62), copper);
            // Wide splayed semi-circular fan-brush bristles
            for i in 0..7 {
                let angle = 1.65 + (i as f32) * 0.24;
                let dir = egui::vec2(angle.cos(), angle.sin());
                let tip = g.p(0.42, 0.58) + dir * (9.5 * g.s);
                let col = if i % 2 == 0 {
                    egui::Color32::from_rgb(234, 188, 128)
                } else {
                    egui::Color32::from_rgb(208, 148, 92)
                };
                painter.line_segment([g.p(0.42, 0.58), tip], egui::Stroke::new(g.w(1.3), col));
            }
        }
        "synth-palette-knife" => {
            // Wooden handle + cranked steel diamond trowel blade with thick paint smear
            painter.line_segment([g.p(0.84, 0.18), g.p(0.58, 0.44)], egui::Stroke::new(g.w(4.2), egui::Color32::from_rgb(142, 86, 52)));
            painter.line_segment([g.p(0.58, 0.44), g.p(0.50, 0.50)], egui::Stroke::new(g.w(2.0), silver));
            let blade = vec![g.p(0.50, 0.50), g.p(0.32, 0.54), g.p(0.14, 0.84), g.p(0.46, 0.68)];
            painter.add(egui::Shape::convex_polygon(blade, egui::Color32::from_rgb(206, 214, 224), egui::Stroke::NONE));
            painter.line_segment([g.p(0.18, 0.80), g.p(0.36, 0.64)], egui::Stroke::new(g.w(2.6), egui::Color32::from_rgb(240, 122, 74)));
        }

        // =====================================================================
        // 5. TRADITIONAL (5)
        // =====================================================================
        "trad-2b-pencil" => {
            draw_pencil_body(
                painter,
                g,
                egui::Color32::from_rgb(66, 138, 96),
                egui::Color32::from_rgb(38, 42, 48),
                None,
            );
            painter.line_segment([g.p(0.17, 0.83), g.p(0.34, 0.86)], egui::Stroke::new(g.w(1.6), egui::Color32::from_rgb(168, 178, 172)));
        }
        "trad-vine-charcoal" => {
            // Slender organic willow vine twig + smoky soft charcoal tip
            painter.line_segment([g.p(0.84, 0.18), g.p(0.56, 0.44)], egui::Stroke::new(g.w(2.6), egui::Color32::from_rgb(68, 66, 72)));
            painter.line_segment([g.p(0.56, 0.44), g.p(0.24, 0.76)], egui::Stroke::new(g.w(3.0), egui::Color32::from_rgb(44, 44, 50)));
            painter.circle_filled(g.p(0.23, 0.77), g.w(4.6), egui::Color32::from_rgba_unmultiplied(150, 152, 162, 85));
            painter.circle_filled(g.p(0.22, 0.78), g.w(2.2), egui::Color32::from_rgb(28, 28, 32));
        }
        "trad-watercolor-wash" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(156, 132, 92), silver);
            // Wet watery translucent cyan-blue bloom around plump wash belly
            painter.circle_filled(g.p(0.28, 0.72), g.w(7.2), egui::Color32::from_rgba_unmultiplied(84, 186, 232, 75));
            painter.circle_filled(g.p(0.32, 0.68), g.w(4.8), egui::Color32::from_rgb(96, 192, 236));
            painter.circle_filled(g.p(0.22, 0.78), g.w(2.6), egui::Color32::from_rgb(142, 218, 248));
        }
        "trad-gouache-flat" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(64, 136, 134), gold);
            let head = vec![g.p(0.45, 0.55), g.p(0.35, 0.50), g.p(0.19, 0.69), g.p(0.31, 0.81), g.p(0.45, 0.65)];
            painter.add(egui::Shape::convex_polygon(head, egui::Color32::from_rgb(112, 212, 186), egui::Stroke::NONE));
            painter.line_segment([g.p(0.21, 0.69), g.p(0.31, 0.79)], egui::Stroke::new(g.w(2.0), egui::Color32::from_rgb(220, 248, 238)));
        }
        "trad-sumi-ink" => {
            // Bamboo shaft with nodes + white-to-ink tapered calligraphy brush head
            painter.line_segment([g.p(0.84, 0.16), g.p(0.48, 0.52)], egui::Stroke::new(g.w(3.8), egui::Color32::from_rgb(196, 168, 112)));
            painter.line_segment([g.p(0.71, 0.25), g.p(0.75, 0.29)], egui::Stroke::new(g.w(1.4), egui::Color32::from_rgb(122, 98, 56)));
            painter.line_segment([g.p(0.57, 0.39), g.p(0.61, 0.43)], egui::Stroke::new(g.w(1.4), egui::Color32::from_rgb(122, 98, 56)));
            // White hair base tapering to deep sumi black ink point
            painter.circle_filled(g.p(0.39, 0.61), g.w(4.2), egui::Color32::from_rgb(235, 232, 224));
            painter.line_segment([g.p(0.35, 0.65), g.p(0.18, 0.82)], egui::Stroke::new(g.w(3.4), egui::Color32::from_rgb(22, 24, 28)));
            painter.circle_filled(g.p(0.18, 0.82), g.w(1.2), egui::Color32::from_rgb(22, 24, 28));
        }

        // =====================================================================
        // 6. TEXTURE (5)
        // =====================================================================
        "tex-fur-tuft" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(128, 96, 72), silver);
            for (tx, ty, c) in [
                (0.16, 0.66, egui::Color32::from_rgb(218, 188, 146)),
                (0.16, 0.76, egui::Color32::from_rgb(242, 218, 182)),
                (0.24, 0.84, egui::Color32::from_rgb(198, 162, 118)),
                (0.34, 0.84, egui::Color32::from_rgb(230, 198, 156)),
            ] {
                painter.line_segment([g.p(0.41, 0.59), g.p(tx, ty)], egui::Stroke::new(g.w(1.8), c));
            }
        }
        "tex-foliage-leaf" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(92, 118, 78), copper);
            // Leaf cluster foliage head
            for (nx, ny, r, c) in [
                (0.34, 0.64, 3.6, egui::Color32::from_rgb(82, 178, 98)),
                (0.23, 0.72, 4.0, egui::Color32::from_rgb(112, 206, 118)),
                (0.32, 0.78, 3.4, egui::Color32::from_rgb(66, 152, 84)),
                (0.20, 0.81, 2.5, egui::Color32::from_rgb(142, 224, 134)),
            ] {
                painter.circle_filled(g.p(nx, ny), g.w(r), c);
            }
        }
        "tex-cloud-wisp" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(94, 116, 138), silver);
            for (nx, ny, r, a) in [
                (0.34, 0.68, 3.6, 195u8),
                (0.26, 0.72, 4.4, 225u8),
                (0.19, 0.78, 3.4, 185u8),
                (0.33, 0.78, 3.4, 190u8),
            ] {
                painter.circle_filled(g.p(nx, ny), g.w(r), egui::Color32::from_rgba_unmultiplied(228, 240, 252, a));
            }
        }
        "tex-stone-grit" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(96, 100, 106), silver);
            let rock = vec![g.p(0.38, 0.58), g.p(0.22, 0.64), g.p(0.16, 0.78), g.p(0.30, 0.84), g.p(0.42, 0.72)];
            painter.add(egui::Shape::convex_polygon(rock, egui::Color32::from_rgb(154, 158, 166), egui::Stroke::NONE));
            painter.line_segment([g.p(0.24, 0.68), g.p(0.35, 0.74)], egui::Stroke::new(g.w(1.2), egui::Color32::from_rgb(76, 80, 88)));
            painter.circle_filled(g.p(0.24, 0.76), g.w(1.2), egui::Color32::from_rgb(208, 212, 218));
        }
        "tex-hex-mesh" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(86, 118, 126), silver);
            let st = egui::Stroke::new(g.w(1.2), egui::Color32::from_rgb(122, 218, 210));
            draw_hex(painter, g.p(0.28, 0.72), g.w(4.2), st);
            draw_hex(painter, g.p(0.21, 0.80), g.w(2.6), st);
        }

        // =====================================================================
        // 7. SHAPE (5)
        // =====================================================================
        "shape-star-stamp" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(96, 104, 156), gold);
            draw_star4(painter, g, g.p(0.27, 0.73), g.w(6.2), egui::Color32::from_rgb(248, 218, 110));
        }
        "shape-cross-stamp" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(96, 104, 156), silver);
            let c = g.p(0.27, 0.73);
            let col = egui::Color32::from_rgb(154, 198, 250);
            painter.line_segment([c - egui::vec2(5.2 * g.s, 0.0), c + egui::vec2(5.2 * g.s, 0.0)], egui::Stroke::new(g.w(2.6), col));
            painter.line_segment([c - egui::vec2(0.0, 5.2 * g.s), c + egui::vec2(0.0, 5.2 * g.s)], egui::Stroke::new(g.w(2.6), col));
        }
        "shape-leaf-ribbon" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(84, 122, 98), gold);
            let leaf = vec![g.p(0.40, 0.60), g.p(0.24, 0.62), g.p(0.16, 0.82), g.p(0.36, 0.76)];
            painter.add(egui::Shape::convex_polygon(leaf, egui::Color32::from_rgb(112, 212, 146), egui::Stroke::NONE));
            painter.line_segment([g.p(0.38, 0.62), g.p(0.18, 0.80)], egui::Stroke::new(g.w(1.0), egui::Color32::from_rgb(46, 108, 66)));
        }
        "shape-hex-tile" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(94, 102, 146), silver);
            let st = egui::Stroke::new(g.w(1.5), egui::Color32::from_rgb(168, 182, 248));
            draw_hex(painter, g.p(0.28, 0.72), g.w(5.4), st);
            painter.circle_filled(g.p(0.28, 0.72), g.w(1.8), egui::Color32::from_rgb(168, 182, 248));
        }
        "shape-cloud-stamp" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(92, 114, 148), silver);
            for (nx, ny, r) in [(0.22, 0.76, 3.2), (0.30, 0.72, 4.0), (0.37, 0.76, 3.0)] {
                painter.circle_filled(g.p(nx, ny), g.w(r), egui::Color32::from_rgb(208, 228, 250));
            }
        }

        // =====================================================================
        // 8. SPLATTER (5)
        // =====================================================================
        "splat-fine-mist" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(114, 88, 128), silver);
            for (nx, ny, r) in [(0.34, 0.66, 1.3), (0.26, 0.66, 1.0), (0.30, 0.74, 1.2), (0.20, 0.73, 1.1), (0.24, 0.82, 1.0), (0.16, 0.82, 0.9), (0.35, 0.80, 0.9)] {
                painter.circle_filled(g.p(nx, ny), g.w(r), egui::Color32::from_rgb(218, 168, 232));
            }
        }
        "splat-ink-drops" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(76, 72, 88), silver);
            painter.circle_filled(g.p(0.28, 0.72), g.w(4.0), egui::Color32::from_rgb(22, 24, 34));
            painter.circle_stroke(g.p(0.28, 0.72), g.w(4.0), egui::Stroke::new(g.w(0.9), egui::Color32::from_rgb(172, 154, 212)));
            for (nx, ny, r) in [(0.16, 0.68, 1.5), (0.18, 0.83, 1.8), (0.38, 0.82, 1.4)] {
                painter.circle_filled(g.p(nx, ny), g.w(r), egui::Color32::from_rgb(192, 174, 232));
            }
        }
        "splat-paint-flick" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(138, 76, 112), copper);
            painter.line_segment([g.p(0.38, 0.62), g.p(0.18, 0.74)], egui::Stroke::new(g.w(2.2), egui::Color32::from_rgb(242, 112, 168)));
            painter.line_segment([g.p(0.36, 0.68), g.p(0.22, 0.84)], egui::Stroke::new(g.w(1.8), egui::Color32::from_rgb(248, 162, 198)));
            painter.circle_filled(g.p(0.15, 0.76), g.w(1.5), egui::Color32::from_rgb(248, 162, 198));
            painter.circle_filled(g.p(0.20, 0.86), g.w(1.3), egui::Color32::from_rgb(242, 112, 168));
        }
        "splat-stipple-spray" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(104, 96, 128), silver);
            for i in 0..10 {
                let a = (i as f32) * 0.63;
                let rad = (2.2 + (i % 3) as f32 * 2.0) * g.s;
                painter.circle_filled(
                    g.p(0.27, 0.73) + egui::vec2(a.cos() * rad, a.sin() * rad),
                    g.w(1.0),
                    egui::Color32::from_rgb(198, 212, 236),
                );
            }
        }
        "splat-grunge-spatter" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(112, 92, 86), copper);
            for (nx, ny, r) in [(0.31, 0.69, 2.8), (0.21, 0.75, 2.2), (0.34, 0.80, 1.7), (0.18, 0.66, 1.3), (0.26, 0.84, 1.4)] {
                painter.circle_filled(g.p(nx, ny), g.w(r), egui::Color32::from_rgb(206, 146, 124));
            }
        }

        // =====================================================================
        // 9. GLOW (5)
        // =====================================================================
        "glow-neon-beam" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(56, 86, 118), silver);
            painter.line_segment([g.p(0.41, 0.59), g.p(0.17, 0.83)], egui::Stroke::new(g.w(6.8), egui::Color32::from_rgba_unmultiplied(40, 210, 255, 80)));
            painter.line_segment([g.p(0.41, 0.59), g.p(0.17, 0.83)], egui::Stroke::new(g.w(3.4), egui::Color32::from_rgb(70, 225, 255)));
            painter.line_segment([g.p(0.40, 0.60), g.p(0.18, 0.82)], egui::Stroke::new(g.w(1.3), egui::Color32::WHITE));
        }
        "glow-soft-aura" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(104, 92, 68), gold);
            painter.circle_filled(g.p(0.28, 0.72), g.w(7.2), egui::Color32::from_rgba_unmultiplied(255, 220, 115, 55));
            painter.circle_filled(g.p(0.28, 0.72), g.w(4.4), egui::Color32::from_rgba_unmultiplied(255, 234, 155, 140));
            painter.circle_filled(g.p(0.28, 0.72), g.w(2.2), egui::Color32::WHITE);
        }
        "glow-spark-dust" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(86, 74, 118), gold);
            draw_star4(painter, g, g.p(0.24, 0.76), g.w(4.2), egui::Color32::from_rgb(255, 216, 95));
            draw_star4(painter, g, g.p(0.36, 0.82), g.w(2.4), egui::Color32::from_rgb(255, 240, 175));
            draw_star4(painter, g, g.p(0.18, 0.60), g.w(2.2), egui::Color32::from_rgb(165, 232, 255));
        }
        "glow-plasma-ribbon" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(98, 62, 118), silver);
            painter.line_segment([g.p(0.41, 0.59), g.p(0.26, 0.69)], egui::Stroke::new(g.w(5.2), egui::Color32::from_rgba_unmultiplied(235, 78, 225, 120)));
            painter.line_segment([g.p(0.26, 0.69), g.p(0.18, 0.83)], egui::Stroke::new(g.w(5.2), egui::Color32::from_rgba_unmultiplied(68, 220, 255, 130)));
            painter.line_segment([g.p(0.41, 0.59), g.p(0.26, 0.69)], egui::Stroke::new(g.w(2.0), egui::Color32::WHITE));
            painter.line_segment([g.p(0.26, 0.69), g.p(0.18, 0.83)], egui::Stroke::new(g.w(2.0), egui::Color32::WHITE));
        }
        "glow-bokeh-flare" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(72, 88, 116), silver);
            for (nx, ny, r, col) in [
                (0.32, 0.68, 4.2, egui::Color32::from_rgba_unmultiplied(115, 218, 255, 130)),
                (0.21, 0.78, 3.8, egui::Color32::from_rgba_unmultiplied(255, 196, 128, 145)),
                (0.34, 0.82, 2.6, egui::Color32::from_rgba_unmultiplied(210, 155, 255, 140)),
            ] {
                painter.circle_filled(g.p(nx, ny), g.w(r), col);
                painter.circle_stroke(g.p(nx, ny), g.w(r), egui::Stroke::new(g.w(0.8), egui::Color32::from_white_alpha(150)));
            }
        }

        // =====================================================================
        // 10. SMUDGE (5)
        // =====================================================================
        "smudge-soft-finger" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(86, 98, 136), silver);
            // Soft rounded smudge dome + fading motion trail
            painter.circle_filled(g.p(0.22, 0.78), g.w(4.6), egui::Color32::from_rgba_unmultiplied(156, 178, 232, 85));
            painter.circle_filled(g.p(0.31, 0.69), g.w(4.8), egui::Color32::from_rgb(176, 194, 240));
        }
        "smudge-hard-push" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(78, 86, 118), silver);
            // Firm rubber wedge colour-shaper tip
            let wedge = vec![g.p(0.45, 0.55), g.p(0.35, 0.54), g.p(0.18, 0.80), g.p(0.36, 0.74)];
            painter.add(egui::Shape::convex_polygon(wedge, egui::Color32::from_rgb(138, 162, 224), egui::Stroke::NONE));
            painter.line_segment([g.p(0.17, 0.81), g.p(0.34, 0.84)], egui::Stroke::new(g.w(1.6), egui::Color32::from_white_alpha(140)));
        }
        "smudge-bristle-rake" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(94, 102, 138), silver);
            // Distinct parallel rake tines
            for off in [-3.0, 0.0, 3.0] {
                let dv = egui::vec2(off * 0.7 * g.s, off * 0.7 * g.s);
                painter.line_segment([g.p(0.42, 0.58) + dv, g.p(0.20, 0.80) + dv], egui::Stroke::new(g.w(1.5), egui::Color32::from_rgb(174, 188, 236)));
            }
        }
        "smudge-charcoal-rub" => {
            // Rolled paper tortillon blending stump (white paper body + smudged dark tip)
            painter.line_segment([g.p(0.82, 0.18), g.p(0.34, 0.66)], egui::Stroke::new(g.w(4.6), egui::Color32::from_rgb(226, 224, 218)));
            painter.line_segment([g.p(0.68, 0.30), g.p(0.56, 0.44)], egui::Stroke::new(g.w(0.9), egui::Color32::from_rgb(156, 154, 148)));
            painter.line_segment([g.p(0.34, 0.66), g.p(0.18, 0.82)], egui::Stroke::new(g.w(3.0), egui::Color32::from_rgb(86, 88, 96)));
            painter.circle_filled(g.p(0.19, 0.81), g.w(2.2), egui::Color32::from_rgb(46, 48, 56));
        }
        "smudge-oil-drag" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(112, 92, 126), copper);
            painter.circle_filled(g.p(0.32, 0.68), g.w(4.6), egui::Color32::from_rgb(186, 168, 224));
            painter.line_segment([g.p(0.32, 0.68), g.p(0.18, 0.80)], egui::Stroke::new(g.w(3.8), egui::Color32::from_rgb(142, 128, 198)));
            painter.line_segment([g.p(0.28, 0.72), g.p(0.19, 0.79)], egui::Stroke::new(g.w(1.2), egui::Color32::from_white_alpha(150)));
        }

        // =====================================================================
        // 11. DESIGNER (5)
        // =====================================================================
        "design-tech-liner" => {
            // Precision chrome technical drafting pen + ultra-fine needle nib
            painter.line_segment([g.p(0.84, 0.16), g.p(0.44, 0.56)], egui::Stroke::new(g.w(4.0), egui::Color32::from_rgb(48, 56, 68)));
            painter.line_segment([g.p(0.44, 0.56), g.p(0.32, 0.68)], egui::Stroke::new(g.w(3.0), silver));
            painter.line_segment([g.p(0.32, 0.68), g.p(0.18, 0.82)], egui::Stroke::new(g.w(1.0), egui::Color32::from_rgb(122, 202, 250)));
            painter.circle_filled(g.p(0.18, 0.82), g.w(1.1), egui::Color32::from_rgb(122, 202, 250));
        }
        "design-draft-pencil" => {
            // Silver mechanical drafting pencil with knurled grip & clutch lead
            painter.line_segment([g.p(0.84, 0.16), g.p(0.44, 0.56)], egui::Stroke::new(g.w(3.6), egui::Color32::from_rgb(154, 170, 188)));
            painter.line_segment([g.p(0.56, 0.44), g.p(0.42, 0.58)], egui::Stroke::new(g.w(4.2), egui::Color32::from_rgb(104, 118, 134)));
            painter.line_segment([g.p(0.42, 0.58), g.p(0.28, 0.72)], egui::Stroke::new(g.w(2.2), silver));
            painter.line_segment([g.p(0.28, 0.72), g.p(0.18, 0.82)], egui::Stroke::new(g.w(1.1), egui::Color32::from_rgb(42, 48, 56)));
        }
        "design-render-marker" => {
            draw_marker_barrel(painter, g, egui::Color32::from_rgb(186, 192, 200), egui::Color32::from_rgb(84, 152, 214));
            let chisel = vec![g.p(0.41, 0.59), g.p(0.33, 0.57), g.p(0.18, 0.77), g.p(0.29, 0.82)];
            painter.add(egui::Shape::convex_polygon(chisel, egui::Color32::from_rgb(112, 178, 232), egui::Stroke::NONE));
        }
        "design-highlight-pen" => {
            // Sleek white gel pen + glowing pure-white highlight tip
            painter.line_segment([g.p(0.84, 0.16), g.p(0.40, 0.60)], egui::Stroke::new(g.w(3.8), egui::Color32::from_rgb(228, 234, 242)));
            painter.line_segment([g.p(0.40, 0.60), g.p(0.26, 0.74)], egui::Stroke::new(g.w(2.4), silver));
            painter.circle_filled(g.p(0.20, 0.80), g.w(3.2), egui::Color32::from_rgba_unmultiplied(255, 255, 255, 90));
            painter.circle_filled(g.p(0.20, 0.80), g.w(1.8), egui::Color32::WHITE);
        }
        "design-air-shader" => {
            draw_airbrush_gun(painter, g, egui::Color32::from_rgb(170, 214, 248), true);
        }

        // =====================================================================
        // 12. ARTIST (5)
        // =====================================================================
        "artist-filbert" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(124, 62, 48), gold);
            // Classic oval-rounded filbert head
            painter.line_segment([g.p(0.42, 0.58), g.p(0.25, 0.75)], egui::Stroke::new(g.w(6.4), egui::Color32::from_rgb(224, 178, 118)));
            painter.circle_filled(g.p(0.24, 0.76), g.w(3.2), egui::Color32::from_rgb(238, 198, 142));
        }
        "artist-impasto" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(138, 76, 46), copper);
            // Sculpted thick 3D paint dollop at brush head
            painter.circle_filled(g.p(0.30, 0.70), g.w(5.6), egui::Color32::from_rgb(228, 114, 72));
            painter.circle_filled(g.p(0.25, 0.74), g.w(4.2), egui::Color32::from_rgb(246, 152, 92));
            painter.line_segment([g.p(0.23, 0.70), g.p(0.31, 0.66)], egui::Stroke::new(g.w(1.4), egui::Color32::from_rgb(255, 224, 185)));
        }
        "artist-glaze" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(112, 86, 68), gold);
            // Wide soft glazing veil
            painter.circle_filled(g.p(0.28, 0.72), g.w(6.8), egui::Color32::from_rgba_unmultiplied(240, 198, 118, 95));
            painter.circle_stroke(g.p(0.28, 0.72), g.w(5.6), egui::Stroke::new(g.w(1.0), egui::Color32::from_rgba_unmultiplied(250, 222, 160, 175)));
            painter.circle_filled(g.p(0.33, 0.67), g.w(3.2), egui::Color32::from_rgba_unmultiplied(245, 206, 132, 180));
        }
        "artist-dry-brush" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(118, 88, 62), silver);
            // Dry broken scratchy bristles
            for (sx, sy, tx, ty) in [
                (0.40, 0.56, 0.16, 0.70),
                (0.42, 0.60, 0.19, 0.77),
                (0.45, 0.64, 0.25, 0.84),
            ] {
                painter.line_segment([g.p(sx, sy), g.p(tx, ty)], egui::Stroke::new(g.w(1.6), egui::Color32::from_rgb(218, 196, 158)));
                painter.circle_filled(g.p(tx, ty), g.w(0.9), egui::Color32::from_rgb(132, 114, 88));
            }
        }
        "artist-detail-round" => {
            // Ultra-slim miniature detail brush with pinpoint tip
            painter.line_segment([g.p(0.85, 0.15), g.p(0.46, 0.54)], egui::Stroke::new(g.w(2.2), egui::Color32::from_rgb(154, 72, 62)));
            painter.line_segment([g.p(0.46, 0.54), g.p(0.38, 0.62)], egui::Stroke::new(g.w(2.8), gold));
            painter.line_segment([g.p(0.38, 0.62), g.p(0.18, 0.82)], egui::Stroke::new(g.w(1.6), egui::Color32::from_rgb(232, 188, 128)));
            painter.circle_filled(g.p(0.18, 0.82), g.w(1.0), egui::Color32::WHITE);
        }

        // =====================================================================
        // 13. PASTEL (5)
        // =====================================================================
        "pastel-soft-stick" => {
            // Cylindrical pastel chalk stick + powdery tip
            painter.line_segment([g.p(0.76, 0.24), g.p(0.28, 0.72)], egui::Stroke::new(g.w(7.2), egui::Color32::from_rgb(238, 158, 188)));
            painter.circle_filled(g.p(0.26, 0.74), g.w(3.8), egui::Color32::from_rgb(248, 192, 212));
            painter.circle_filled(g.p(0.19, 0.81), g.w(1.4), egui::Color32::from_rgba_unmultiplied(248, 192, 212, 145));
        }
        "pastel-chalk-edge" => {
            // Angled square chalk bar + dusty white-blue edge
            painter.line_segment([g.p(0.76, 0.24), g.p(0.30, 0.70)], egui::Stroke::new(g.w(6.8), egui::Color32::from_rgb(186, 214, 236)));
            painter.line_segment([g.p(0.72, 0.20), g.p(0.26, 0.66)], egui::Stroke::new(g.w(1.6), egui::Color32::WHITE));
            painter.line_segment([g.p(0.20, 0.80), g.p(0.38, 0.82)], egui::Stroke::new(g.w(2.0), egui::Color32::from_rgba_unmultiplied(210, 232, 248, 160)));
        }
        "pastel-oil-crayon" => {
            // Paper-wrapped rich oil pastel crayon
            painter.line_segment([g.p(0.78, 0.22), g.p(0.24, 0.76)], egui::Stroke::new(g.w(6.2), egui::Color32::from_rgb(242, 134, 88)));
            painter.line_segment([g.p(0.68, 0.32), g.p(0.42, 0.58)], egui::Stroke::new(g.w(6.4), egui::Color32::from_rgb(236, 224, 198)));
            painter.line_segment([g.p(0.62, 0.38), g.p(0.58, 0.42)], egui::Stroke::new(g.w(6.4), egui::Color32::from_rgb(48, 42, 40)));
        }
        "pastel-dust-blend" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(122, 92, 114), silver);
            for (nx, ny, r, a) in [(0.32, 0.68, 4.4, 165u8), (0.22, 0.76, 5.2, 110u8), (0.34, 0.80, 3.0, 95u8)] {
                painter.circle_filled(g.p(nx, ny), g.w(r), egui::Color32::from_rgba_unmultiplied(242, 178, 212, a));
            }
        }
        "pastel-conte" => {
            // Terracotta sanguine Conté crayon stick
            painter.line_segment([g.p(0.76, 0.24), g.p(0.28, 0.72)], egui::Stroke::new(g.w(6.4), egui::Color32::from_rgb(196, 94, 68)));
            painter.line_segment([g.p(0.72, 0.21), g.p(0.28, 0.65)], egui::Stroke::new(g.w(1.3), egui::Color32::from_rgb(236, 150, 122)));
            painter.circle_filled(g.p(0.23, 0.77), g.w(2.4), egui::Color32::from_rgb(168, 72, 48));
        }

        // =====================================================================
        // 14. COLORLESS (5)
        // =====================================================================
        "colorless-soft-blend" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(142, 186, 198), silver);
            painter.circle_stroke(g.p(0.28, 0.72), g.w(5.4), egui::Stroke::new(g.w(1.4), egui::Color32::from_rgb(186, 232, 242)));
            painter.circle_filled(g.p(0.28, 0.72), g.w(3.8), egui::Color32::from_rgba_unmultiplied(186, 232, 242, 65));
        }
        "colorless-bristle-blend" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(132, 176, 190), silver);
            for (tx, ty) in [(0.17, 0.68), (0.20, 0.76), (0.27, 0.83)] {
                painter.line_segment([g.p(0.41, 0.59), g.p(tx, ty)], egui::Stroke::new(g.w(1.7), egui::Color32::from_rgba_unmultiplied(198, 238, 248, 190)));
            }
        }
        "colorless-water-dilute" => {
            // Aqua water-brush barrel + glistening clear water droplet tip
            draw_brush_handle(painter, g, egui::Color32::from_rgb(82, 174, 206), silver);
            painter.circle_filled(g.p(0.27, 0.73), g.w(5.2), egui::Color32::from_rgba_unmultiplied(105, 214, 248, 175));
            painter.circle_stroke(g.p(0.27, 0.73), g.w(5.2), egui::Stroke::new(g.w(1.0), egui::Color32::from_rgb(195, 244, 255)));
            painter.circle_filled(g.p(0.24, 0.69), g.w(1.5), egui::Color32::WHITE);
        }
        "colorless-paper-burnish" => {
            draw_pencil_body(
                painter,
                g,
                egui::Color32::from_rgb(208, 218, 224),
                egui::Color32::WHITE,
                None,
            );
            painter.circle_filled(g.p(0.20, 0.80), g.w(2.6), egui::Color32::from_rgba_unmultiplied(255, 255, 255, 130));
        }
        "colorless-sharpen-smudge" => {
            painter.line_segment([g.p(0.84, 0.16), g.p(0.44, 0.56)], egui::Stroke::new(g.w(2.6), egui::Color32::from_rgb(150, 196, 210)));
            painter.line_segment([g.p(0.44, 0.56), g.p(0.20, 0.80)], egui::Stroke::new(g.w(1.6), egui::Color32::from_rgb(210, 244, 252)));
            painter.circle_stroke(g.p(0.20, 0.80), g.w(2.4), egui::Stroke::new(g.w(1.0), egui::Color32::WHITE));
        }

        // =====================================================================
        // 15. FINE ART (5)
        // =====================================================================
        "fine-oil-linen" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(118, 82, 54), gold);
            painter.line_segment([g.p(0.41, 0.59), g.p(0.24, 0.76)], egui::Stroke::new(g.w(6.0), egui::Color32::from_rgb(232, 206, 148)));
            painter.line_segment([g.p(0.36, 0.64), g.p(0.21, 0.79)], egui::Stroke::new(g.w(1.5), egui::Color32::from_rgb(172, 134, 76)));
        }
        "fine-tempera" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(136, 102, 58), gold);
            painter.circle_filled(g.p(0.30, 0.70), g.w(4.6), egui::Color32::from_rgb(245, 198, 76));
            painter.circle_filled(g.p(0.23, 0.77), g.w(2.4), egui::Color32::from_rgb(252, 224, 132));
        }
        "fine-watercolor-mop" => {
            // French gold-wired quill + huge plush teardrop sable mop head
            draw_brush_handle(painter, g, egui::Color32::from_rgb(76, 56, 46), gold);
            painter.circle_filled(g.p(0.32, 0.68), g.w(6.4), egui::Color32::from_rgb(156, 98, 62));
            painter.circle_filled(g.p(0.22, 0.78), g.w(3.4), egui::Color32::from_rgb(186, 126, 82));
            painter.circle_filled(g.p(0.28, 0.66), g.w(1.8), egui::Color32::from_white_alpha(110));
        }
        "fine-silverpoint" => {
            // Sleek sterling-silver metal stylus + needle point
            painter.line_segment([g.p(0.85, 0.15), g.p(0.24, 0.76)], egui::Stroke::new(g.w(2.6), egui::Color32::from_rgb(212, 220, 230)));
            painter.line_segment([g.p(0.84, 0.14), g.p(0.30, 0.68)], egui::Stroke::new(g.w(0.9), egui::Color32::WHITE));
            painter.line_segment([g.p(0.24, 0.76), g.p(0.16, 0.84)], egui::Stroke::new(g.w(1.0), egui::Color32::from_rgb(164, 174, 186)));
        }
        "fine-dry-scumble" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(108, 86, 62), copper);
            for (nx, ny, r, a) in [(0.34, 0.66, 3.2, 185u8), (0.24, 0.70, 3.0, 155u8), (0.28, 0.78, 3.2, 170u8), (0.19, 0.80, 2.2, 130u8)] {
                painter.circle_filled(g.p(nx, ny), g.w(r), egui::Color32::from_rgba_unmultiplied(226, 202, 156, a));
            }
        }

        // =====================================================================
        // 16. HALFTONE (5)
        // =====================================================================
        "half-dot-screen" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(84, 92, 108), silver);
            for (nx, ny, r) in [(0.34, 0.64, 2.0), (0.24, 0.66, 1.8), (0.32, 0.74, 2.0), (0.22, 0.76, 1.8), (0.28, 0.83, 1.4)] {
                painter.circle_filled(g.p(nx, ny), g.w(r), egui::Color32::from_rgb(220, 228, 240));
            }
        }
        "half-fine-dots" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(84, 92, 108), silver);
            for iy in 0..3 {
                for ix in 0..3 {
                    painter.circle_filled(
                        g.p(0.19 + ix as f32 * 0.08, 0.65 + iy as f32 * 0.08),
                        g.w(1.1),
                        egui::Color32::from_rgb(206, 218, 235),
                    );
                }
            }
        }
        "half-grid-screen" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(84, 92, 108), silver);
            let st = egui::Stroke::new(g.w(1.1), egui::Color32::from_rgb(204, 214, 232));
            for i in 0..3 {
                let o = i as f32 * 0.08;
                painter.line_segment([g.p(0.18, 0.64 + o), g.p(0.38, 0.64 + o)], st);
                painter.line_segment([g.p(0.20 + o, 0.62), g.p(0.20 + o, 0.82)], st);
            }
        }
        "half-hex-screen" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(84, 92, 108), silver);
            let st = egui::Stroke::new(g.w(1.1), egui::Color32::from_rgb(208, 220, 242));
            draw_hex(painter, g.p(0.30, 0.68), g.w(3.0), st);
            draw_hex(painter, g.p(0.22, 0.77), g.w(3.0), st);
        }
        "half-stipple-tone" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(84, 92, 108), silver);
            for (nx, ny) in [(0.36, 0.64), (0.29, 0.63), (0.23, 0.67), (0.35, 0.72), (0.28, 0.73), (0.20, 0.75), (0.31, 0.80), (0.23, 0.82)] {
                painter.circle_filled(g.p(nx, ny), g.w(1.0), egui::Color32::from_rgb(214, 222, 238));
            }
        }

        // =====================================================================
        // 17. MARKERS (5)
        // =====================================================================
        "marker-chisel-broad" => {
            draw_marker_barrel(painter, g, egui::Color32::from_rgb(56, 60, 68), egui::Color32::from_rgb(236, 162, 68));
            let chisel = vec![g.p(0.42, 0.58), g.p(0.32, 0.56), g.p(0.16, 0.78), g.p(0.28, 0.84)];
            painter.add(egui::Shape::convex_polygon(chisel, egui::Color32::from_rgb(242, 178, 84), egui::Stroke::NONE));
        }
        "marker-brush-nib" => {
            draw_marker_barrel(painter, g, egui::Color32::from_rgb(58, 62, 72), egui::Color32::from_rgb(228, 108, 126));
            // Flexible tapered brush nib
            painter.line_segment([g.p(0.38, 0.62), g.p(0.18, 0.82)], egui::Stroke::new(g.w(3.8), egui::Color32::from_rgb(236, 122, 140)));
            painter.circle_filled(g.p(0.18, 0.82), g.w(1.4), egui::Color32::from_rgb(248, 168, 182));
        }
        "marker-bullet-tip" => {
            draw_marker_barrel(painter, g, egui::Color32::from_rgb(58, 62, 72), egui::Color32::from_rgb(86, 186, 152));
            painter.line_segment([g.p(0.38, 0.62), g.p(0.24, 0.76)], egui::Stroke::new(g.w(4.2), egui::Color32::from_rgb(98, 204, 168)));
            painter.circle_filled(g.p(0.23, 0.77), g.w(2.2), egui::Color32::from_rgb(142, 228, 198));
        }
        "marker-highlighter" => {
            draw_marker_barrel(painter, g, egui::Color32::from_rgb(66, 72, 60), egui::Color32::from_rgb(236, 246, 72));
            let tip = vec![g.p(0.41, 0.59), g.p(0.33, 0.57), g.p(0.17, 0.77), g.p(0.28, 0.83)];
            painter.add(egui::Shape::convex_polygon(tip, egui::Color32::from_rgb(238, 250, 82), egui::Stroke::NONE));
            painter.line_segment([g.p(0.18, 0.82), g.p(0.38, 0.84)], egui::Stroke::new(g.w(2.6), egui::Color32::from_rgba_unmultiplied(238, 250, 82, 115)));
        }
        "marker-alcohol-blender" => {
            draw_marker_barrel(painter, g, egui::Color32::from_rgb(210, 218, 226), egui::Color32::from_rgb(138, 196, 216));
            painter.circle_filled(g.p(0.28, 0.72), g.w(4.2), egui::Color32::from_rgba_unmultiplied(186, 232, 248, 155));
            painter.circle_stroke(g.p(0.28, 0.72), g.w(4.2), egui::Stroke::new(g.w(1.0), egui::Color32::WHITE));
        }

        // =====================================================================
        // 18. SPECIAL FX (10)
        // =====================================================================
        "sfx-neon-glow" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(56, 84, 104), silver);
            let tip = g.p(0.22, 0.78);
            painter.circle_filled(tip, g.w(7.2), egui::Color32::from_rgba_unmultiplied(0, 225, 255, 42));
            painter.circle_filled(tip, g.w(4.8), egui::Color32::from_rgba_unmultiplied(40, 240, 255, 110));
            painter.line_segment([g.p(0.41, 0.59), tip], egui::Stroke::new(g.w(4.6), egui::Color32::from_rgb(25, 225, 255)));
            painter.circle_filled(tip, g.w(2.7), egui::Color32::WHITE);
        }
        "sfx-soft-aura" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(76, 98, 120), silver);
            painter.circle_stroke(g.p(0.28, 0.72), g.w(7.6), egui::Stroke::new(g.w(1.1), egui::Color32::from_rgba_unmultiplied(120, 225, 255, 115)));
            painter.circle_stroke(g.p(0.28, 0.72), g.w(5.0), egui::Stroke::new(g.w(1.3), egui::Color32::from_rgba_unmultiplied(170, 240, 255, 185)));
            painter.circle_filled(g.p(0.32, 0.68), g.w(3.6), egui::Color32::from_rgba_unmultiplied(190, 242, 255, 210));
            painter.circle_filled(g.p(0.30, 0.70), g.w(1.8), egui::Color32::WHITE);
        }
        "sfx-sparkle-starlight" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(86, 78, 118), gold);
            painter.line_segment([g.p(0.41, 0.59), g.p(0.28, 0.72)], egui::Stroke::new(g.w(3.0), egui::Color32::from_rgb(245, 210, 110)));
            draw_star4(painter, g, g.p(0.22, 0.77), g.w(4.6), egui::Color32::from_rgb(255, 232, 130));
            draw_star4(painter, g, g.p(0.18, 0.56), g.w(2.5), egui::Color32::from_rgb(200, 235, 255));
            draw_star4(painter, g, g.p(0.42, 0.83), g.w(2.3), egui::Color32::from_rgb(255, 220, 145));
        }
        "sfx-darken" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(74, 70, 86), silver);
            painter.circle_filled(g.p(0.28, 0.72), g.w(5.8), egui::Color32::from_rgb(12, 11, 18));
            painter.circle_stroke(g.p(0.28, 0.72), g.w(5.8), egui::Stroke::new(g.w(1.2), egui::Color32::from_rgb(155, 130, 205)));
            painter.circle_filled(g.p(0.23, 0.67), g.w(2.0), egui::Color32::from_rgba_unmultiplied(150, 130, 195, 120));
            painter.circle_filled(g.p(0.29, 0.73), g.w(3.4), egui::Color32::from_rgb(8, 8, 12));
        }
        "sfx-shadow-multiply" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(92, 74, 118), silver);
            painter.circle_filled(g.p(0.34, 0.66), g.w(4.4), egui::Color32::from_rgba_unmultiplied(175, 115, 235, 185));
            painter.circle_filled(g.p(0.23, 0.76), g.w(4.4), egui::Color32::from_rgba_unmultiplied(95, 55, 165, 210));
            painter.circle_filled(g.p(0.285, 0.71), g.w(2.5), egui::Color32::from_rgb(38, 18, 72));
        }
        "sfx-color-burn" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(108, 66, 56), copper);
            painter.circle_filled(g.p(0.32, 0.68), g.w(4.8), egui::Color32::from_rgb(195, 48, 28));
            painter.line_segment([g.p(0.36, 0.64), g.p(0.18, 0.80)], egui::Stroke::new(g.w(4.0), egui::Color32::from_rgb(245, 110, 35)));
            painter.line_segment([g.p(0.34, 0.70), g.p(0.24, 0.85)], egui::Stroke::new(g.w(2.2), egui::Color32::from_rgb(255, 175, 55)));
            painter.circle_filled(g.p(0.27, 0.73), g.w(2.1), egui::Color32::from_rgb(255, 230, 120));
        }
        "sfx-highlight-dodge" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(115, 96, 62), gold);
            painter.line_segment([g.p(0.41, 0.59), g.p(0.22, 0.78)], egui::Stroke::new(g.w(3.4), egui::Color32::from_rgb(255, 215, 95)));
            let burst_c = g.p(0.23, 0.77);
            for i in 0..6 {
                let a = (i as f32) * std::f32::consts::FRAC_PI_3;
                let dir = egui::vec2(a.cos(), a.sin());
                painter.line_segment(
                    [burst_c + dir * (1.8 * g.s), burst_c + dir * (6.2 * g.s)],
                    egui::Stroke::new(g.w(1.1), egui::Color32::from_rgb(255, 232, 130)),
                );
            }
            painter.circle_filled(burst_c, g.w(2.6), egui::Color32::WHITE);
        }
        "sfx-lighten-mist" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(96, 112, 124), silver);
            for (nx, ny, r, a) in [(0.35, 0.65, 3.8, 175u8), (0.26, 0.71, 4.4, 200u8), (0.20, 0.79, 3.6, 145u8), (0.34, 0.80, 3.0, 110u8)] {
                painter.circle_filled(g.p(nx, ny), g.w(r), egui::Color32::from_rgba_unmultiplied(220, 240, 250, a));
            }
            painter.circle_filled(g.p(0.28, 0.70), g.w(2.0), egui::Color32::WHITE);
        }
        "sfx-overlay-contrast" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(104, 86, 74), silver);
            painter.line_segment([g.p(0.39, 0.56), g.p(0.19, 0.76)], egui::Stroke::new(g.w(3.4), egui::Color32::from_rgb(245, 246, 250)));
            painter.line_segment([g.p(0.44, 0.61), g.p(0.24, 0.81)], egui::Stroke::new(g.w(3.4), egui::Color32::from_rgb(22, 24, 30)));
            painter.line_segment([g.p(0.415, 0.585), g.p(0.215, 0.785)], egui::Stroke::new(g.w(1.3), egui::Color32::from_rgb(250, 155, 65)));
        }
        "sfx-colorize-tint" => {
            draw_brush_handle(painter, g, egui::Color32::from_rgb(82, 92, 110), silver);
            painter.line_segment([g.p(0.38, 0.56), g.p(0.18, 0.74)], egui::Stroke::new(g.w(2.6), egui::Color32::from_rgb(245, 78, 92)));
            painter.line_segment([g.p(0.41, 0.59), g.p(0.22, 0.78)], egui::Stroke::new(g.w(2.6), egui::Color32::from_rgb(78, 225, 130)));
            painter.line_segment([g.p(0.44, 0.62), g.p(0.26, 0.82)], egui::Stroke::new(g.w(2.6), egui::Color32::from_rgb(72, 165, 255)));
            painter.circle_filled(g.p(0.19, 0.81), g.w(2.1), egui::Color32::from_rgb(250, 215, 95));
        }

        _ => return false,
    }
    true
}

/// Smart paintbrush fallback for user-created DIY / imported custom brushes.
fn draw_custom_fallback_icon(painter: &egui::Painter, g: &IconGeo, brush: &BrushPreset) {
    let silver = egui::Color32::from_rgb(190, 200, 212);
    let head_col = match brush.base_type {
        BrushBaseType::Standard => egui::Color32::from_rgb(202, 214, 228),
        BrushBaseType::Marker => egui::Color32::from_rgb(236, 178, 96),
        BrushBaseType::Eraser => egui::Color32::from_rgb(236, 138, 152),
        BrushBaseType::Colorless => egui::Color32::from_rgb(156, 204, 218),
        BrushBaseType::NaturalBlend => egui::Color32::from_rgb(124, 202, 164),
        BrushBaseType::Smudge => egui::Color32::from_rgb(162, 176, 232),
        BrushBaseType::SyntheticPaint => egui::Color32::from_rgb(232, 148, 92),
        BrushBaseType::Glow => egui::Color32::from_rgb(248, 218, 112),
        BrushBaseType::Textured => egui::Color32::from_rgb(198, 162, 226),
    };
    draw_brush_handle(painter, g, egui::Color32::from_rgb(86, 94, 110), silver);
    painter.line_segment([g.p(0.41, 0.59), g.p(0.22, 0.78)], egui::Stroke::new(g.w(4.6), head_col));
    painter.circle_filled(g.p(0.22, 0.78), g.w(2.4), head_col);
    if brush.is_custom {
        // Tiny gold star badge in top-left corner indicating custom/DIY brush
        draw_star4(painter, g, g.p(0.20, 0.20), g.w(2.8), egui::Color32::from_rgb(250, 215, 95));
    }
}

/// Returns `true` when `brush_id` has a dedicated handcrafted icon in `brush_icons`.
pub fn has_bespoke_factory_icon(brush_id: &str) -> bool {
    matches!(
        brush_id,
        "basic-pencil"
            | "basic-airbrush"
            | "basic-ink-pen"
            | "basic-felt-pen"
            | "basic-hard-eraser"
            | "basic-soft-eraser"
            | "classic-graphite"
            | "classic-ballpoint"
            | "classic-fountain"
            | "classic-chisel-marker"
            | "classic-kneaded-eraser"
            | "texess-paper-tooth"
            | "texess-canvas-grain"
            | "texess-charcoal-tooth"
            | "texess-stipple-grain"
            | "texess-grunge-roller"
            | "synth-flat-bristle"
            | "synth-round-bristle"
            | "synth-coarse-oil"
            | "synth-fan-blender"
            | "synth-palette-knife"
            | "trad-2b-pencil"
            | "trad-vine-charcoal"
            | "trad-watercolor-wash"
            | "trad-gouache-flat"
            | "trad-sumi-ink"
            | "tex-fur-tuft"
            | "tex-foliage-leaf"
            | "tex-cloud-wisp"
            | "tex-stone-grit"
            | "tex-hex-mesh"
            | "shape-star-stamp"
            | "shape-cross-stamp"
            | "shape-leaf-ribbon"
            | "shape-hex-tile"
            | "shape-cloud-stamp"
            | "splat-fine-mist"
            | "splat-ink-drops"
            | "splat-paint-flick"
            | "splat-stipple-spray"
            | "splat-grunge-spatter"
            | "glow-neon-beam"
            | "glow-soft-aura"
            | "glow-spark-dust"
            | "glow-plasma-ribbon"
            | "glow-bokeh-flare"
            | "smudge-soft-finger"
            | "smudge-hard-push"
            | "smudge-bristle-rake"
            | "smudge-charcoal-rub"
            | "smudge-oil-drag"
            | "design-tech-liner"
            | "design-draft-pencil"
            | "design-render-marker"
            | "design-highlight-pen"
            | "design-air-shader"
            | "artist-filbert"
            | "artist-impasto"
            | "artist-glaze"
            | "artist-dry-brush"
            | "artist-detail-round"
            | "pastel-soft-stick"
            | "pastel-chalk-edge"
            | "pastel-oil-crayon"
            | "pastel-dust-blend"
            | "pastel-conte"
            | "colorless-soft-blend"
            | "colorless-bristle-blend"
            | "colorless-water-dilute"
            | "colorless-paper-burnish"
            | "colorless-sharpen-smudge"
            | "fine-oil-linen"
            | "fine-tempera"
            | "fine-watercolor-mop"
            | "fine-silverpoint"
            | "fine-dry-scumble"
            | "half-dot-screen"
            | "half-fine-dots"
            | "half-grid-screen"
            | "half-hex-screen"
            | "half-stipple-tone"
            | "marker-chisel-broad"
            | "marker-brush-nib"
            | "marker-bullet-tip"
            | "marker-highlighter"
            | "marker-alcohol-blender"
            | "sfx-neon-glow"
            | "sfx-soft-aura"
            | "sfx-sparkle-starlight"
            | "sfx-darken"
            | "sfx-shadow-multiply"
            | "sfx-color-burn"
            | "sfx-highlight-dodge"
            | "sfx-lighten-mist"
            | "sfx-overlay-contrast"
            | "sfx-colorize-tint"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::brush_presets::factory_brushes;

    #[test]
    fn every_factory_brush_has_a_dedicated_bespoke_icon() {
        let brushes = factory_brushes();
        assert!(brushes.len() >= 96);
        for b in &brushes {
            assert!(
                has_bespoke_factory_icon(&b.id),
                "Factory brush '{}' ({}) is missing a bespoke icon",
                b.id,
                b.name
            );
        }
    }
}
