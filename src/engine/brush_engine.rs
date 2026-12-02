use std::f32::consts::PI;

use serde::{Deserialize, Serialize};

use crate::engine::blend_modes::blend_pixel_rgb;
use crate::engine::textures::{generate_stamp_mask, sample_paper_texture};
use crate::types::{
    BlendMode, BrushBaseType, BrushPreset, ColorRgba, PixelBuffer, Point2D, SelectionMask,
    SymmetryConfig, SymmetryMode,
};

const MAX_STEPS_PER_SEGMENT: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StrokePoint {
    pub x: f32,
    pub y: f32,
    pub pressure: f32,
    pub tilt_x: f32,
    pub tilt_y: f32,
}

impl Default for StrokePoint {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            pressure: 1.0,
            tilt_x: 0.0,
            tilt_y: 0.0,
        }
    }
}

impl StrokePoint {
    pub const fn new(x: f32, y: f32, pressure: f32) -> Self {
        Self {
            x,
            y,
            pressure,
            tilt_x: 0.0,
            tilt_y: 0.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct StrokeOptions<'a> {
    pub preserve_alpha: bool,
    pub transparent_color: bool,
    pub selection_mask: Option<&'a SelectionMask>,
    pub symmetry: Option<&'a SymmetryConfig>,
    pub stylus_responsiveness: f32,
    pub steady_stroke: f32,
    pub seed: u64,
}

impl Default for StrokeOptions<'_> {
    fn default() -> Self {
        Self {
            preserve_alpha: false,
            transparent_color: false,
            selection_mask: None,
            symmetry: None,
            stylus_responsiveness: 0.5,
            steady_stroke: 0.0,
            seed: 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PredictedShape {
    None,
    Line,
    Ellipse,
    Triangle,
    Quad,
    Curve,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PredictedStrokeResult {
    pub shape: PredictedShape,
    pub points: Vec<StrokePoint>,
}

#[derive(Debug, Clone)]
pub struct StrokeSession {
    pub brush: BrushPreset,
    pub color: ColorRgba,
    pub active: bool,
    pub dab_count: usize,
    last_point: Option<StrokePoint>,
    smoothed_point: Option<StrokePoint>,
    residual_distance: f32,
    rng_state: u64,
    smudge_pickup: Option<[f32; 4]>,
    paint_remaining: f32,
}

#[inline]
fn next_rand_f32(state: &mut u64) -> f32 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    ((z >> 40) as f32) / ((1u32 << 24) as f32)
}

#[inline]
fn to_u8(v: f32) -> u8 {
    if !v.is_finite() {
        return 0;
    }
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

pub fn apply_pressure_curve(pressure: f32, responsiveness: f32) -> f32 {
    if !pressure.is_finite() {
        return 0.0;
    }
    let p = pressure.clamp(0.0, 1.0);
    let resp = if responsiveness.is_finite() {
        responsiveness.clamp(0.0, 1.0)
    } else {
        0.5
    };
    let gamma = 2.0_f32.powf((0.5 - resp) * 2.0);
    p.powf(gamma).clamp(0.0, 1.0)
}

pub fn smooth_stroke_points(points: &[StrokePoint], smoothness: f32) -> Vec<StrokePoint> {
    if points.len() <= 2 || !smoothness.is_finite() || smoothness <= 0.0 {
        return points.to_vec();
    }
    let s = smoothness.clamp(0.0, 1.0);
    let passes = (1.0 + s * 4.0).round() as usize;
    let weight = 0.2 + 0.55 * s;

    let mut cur = points.to_vec();
    let mut next = cur.clone();

    for _ in 0..passes {
        next[0] = cur[0];
        let last = cur.len() - 1;
        next[last] = cur[last];
        for i in 1..last {
            let p0 = cur[i - 1];
            let p1 = cur[i];
            let p2 = cur[i + 1];
            let avg_x = 0.25 * p0.x + 0.5 * p1.x + 0.25 * p2.x;
            let avg_y = 0.25 * p0.y + 0.5 * p1.y + 0.25 * p2.y;
            let avg_p = 0.25 * p0.pressure + 0.5 * p1.pressure + 0.25 * p2.pressure;
            let avg_tx = 0.25 * p0.tilt_x + 0.5 * p1.tilt_x + 0.25 * p2.tilt_x;
            let avg_ty = 0.25 * p0.tilt_y + 0.5 * p1.tilt_y + 0.25 * p2.tilt_y;

            next[i] = StrokePoint {
                x: p1.x + (avg_x - p1.x) * weight,
                y: p1.y + (avg_y - p1.y) * weight,
                pressure: p1.pressure + (avg_p - p1.pressure) * weight,
                tilt_x: p1.tilt_x + (avg_tx - p1.tilt_x) * weight,
                tilt_y: p1.tilt_y + (avg_ty - p1.tilt_y) * weight,
            };
        }
        std::mem::swap(&mut cur, &mut next);
    }

    cur
}

pub fn compute_radial_kaleidoscope_transforms(
    pt: Point2D,
    cx: f32,
    cy: f32,
    sectors: u32,
    kaleidoscope: bool,
) -> Vec<(f32, f32, f32)> {
    let n = sectors.clamp(2, 32);
    let dx = pt.x - cx;
    let dy = pt.y - cy;
    let mut out = Vec::with_capacity(if kaleidoscope { (n * 2) as usize } else { n as usize });

    for k in 0..n {
        let theta = 2.0 * PI * (k as f32) / (n as f32);
        let c = theta.cos();
        let s = theta.sin();
        let rx = dx * c - dy * s;
        let ry = dx * s + dy * c;
        out.push((cx + rx, cy + ry, theta));

        if kaleidoscope {
            // Reflect across the sector axis (mirror Y in local sector frame)
            let mx = dx * c + dy * s;
            let my = dx * s - dy * c;
            out.push((cx + mx, cy + my, -theta));
        }
    }
    out
}

pub fn compute_free_axis_symmetry(
    pt: Point2D,
    cx: f32,
    cy: f32,
    axis_angle_rad: f32,
) -> Vec<(f32, f32, f32)> {
    let dx = pt.x - cx;
    let dy = pt.y - cy;
    let c2 = (2.0 * axis_angle_rad).cos();
    let s2 = (2.0 * axis_angle_rad).sin();
    let rx = dx * c2 + dy * s2;
    let ry = dx * s2 - dy * c2;
    vec![(pt.x, pt.y, 0.0), (cx + rx, cy + ry, 2.0 * axis_angle_rad)]
}

pub fn compute_symmetry_transforms(
    pt: Point2D,
    canvas_w: u32,
    canvas_h: u32,
    symmetry: Option<&SymmetryConfig>,
) -> Vec<(f32, f32, f32)> {
    let Some(sym) = symmetry else {
        return vec![(pt.x, pt.y, 0.0)];
    };

    if sym.mode == SymmetryMode::Off {
        return vec![(pt.x, pt.y, 0.0)];
    }

    let cx = sym.center_x * canvas_w as f32;
    let cy = sym.center_y * canvas_h as f32;

    match sym.mode {
        SymmetryMode::Off => vec![(pt.x, pt.y, 0.0)],
        SymmetryMode::Vertical => vec![(pt.x, pt.y, 0.0), (2.0 * cx - pt.x, pt.y, 0.0)],
        SymmetryMode::Horizontal => vec![(pt.x, pt.y, 0.0), (pt.x, 2.0 * cy - pt.y, 0.0)],
        SymmetryMode::Quadrant => vec![
            (pt.x, pt.y, 0.0),
            (2.0 * cx - pt.x, pt.y, 0.0),
            (pt.x, 2.0 * cy - pt.y, 0.0),
            (2.0 * cx - pt.x, 2.0 * cy - pt.y, PI),
        ],
        SymmetryMode::Radial => {
            compute_radial_kaleidoscope_transforms(pt, cx, cy, sym.radial_sectors, false)
        }
    }
}

fn dist_pt_to_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let abx = bx - ax;
    let aby = by - ay;
    let len_sq = abx * abx + aby * aby;
    if len_sq < 1e-8 {
        return (px - ax).hypot(py - ay);
    }
    let t = (((px - ax) * abx + (py - ay) * aby) / len_sq).clamp(0.0, 1.0);
    let proj_x = ax + t * abx;
    let proj_y = ay + t * aby;
    (px - proj_x).hypot(py - proj_y)
}

fn rdp_simplify(pts: &[(f32, f32)], epsilon: f32) -> Vec<(f32, f32)> {
    if pts.len() <= 2 {
        return pts.to_vec();
    }
    let first = pts[0];
    let last = pts[pts.len() - 1];
    let mut max_dist = 0.0_f32;
    let mut max_idx = 0usize;

    for (i, &(x, y)) in pts.iter().enumerate().take(pts.len() - 1).skip(1) {
        let d = dist_pt_to_segment(x, y, first.0, first.1, last.0, last.1);
        if d > max_dist {
            max_dist = d;
            max_idx = i;
        }
    }

    if max_dist > epsilon && max_idx > 0 && max_idx < pts.len() - 1 {
        let mut left = rdp_simplify(&pts[..=max_idx], epsilon);
        let right = rdp_simplify(&pts[max_idx..], epsilon);
        left.pop();
        left.extend(right);
        left
    } else {
        vec![first, last]
    }
}

fn clean_polygon_corners(raw: &[(f32, f32)], merge_dist: f32) -> Vec<(f32, f32)> {
    let mut verts: Vec<(f32, f32)> = Vec::new();
    for &p in raw {
        if let Some(&last) = verts.last() {
            if (p.0 - last.0).hypot(p.1 - last.1) < merge_dist {
                continue;
            }
        }
        verts.push(p);
    }
    if verts.len() >= 2 {
        let first = verts[0];
        let last = verts[verts.len() - 1];
        if (first.0 - last.0).hypot(first.1 - last.1) < merge_dist {
            verts.pop();
        }
    }

    // Remove nearly collinear vertices
    let mut changed = true;
    while changed && verts.len() > 3 {
        changed = false;
        let n = verts.len();
        for i in 0..n {
            let prev = verts[(i + n - 1) % n];
            let curr = verts[i];
            let next = verts[(i + 1) % n];
            let v1 = (curr.0 - prev.0, curr.1 - prev.1);
            let v2 = (next.0 - curr.0, next.1 - curr.1);
            let l1 = v1.0.hypot(v1.1);
            let l2 = v2.0.hypot(v2.1);
            if l1 > 1e-4 && l2 > 1e-4 {
                let cos_ang = ((v1.0 * v2.0 + v1.1 * v2.1) / (l1 * l2)).clamp(-1.0, 1.0);
                // Turning angle < 22 degrees -> collinear
                if cos_ang > 0.927 {
                    verts.remove(i);
                    changed = true;
                    break;
                }
            }
        }
    }

    verts
}

fn mean_polygon_edge_error(points: &[StrokePoint], verts: &[(f32, f32)]) -> f32 {
    if points.is_empty() || verts.len() < 2 {
        return f32::INFINITY;
    }
    let n = verts.len();
    let mut sum = 0.0_f32;
    for p in points {
        let mut best = f32::INFINITY;
        for i in 0..n {
            let a = verts[i];
            let b = verts[(i + 1) % n];
            let d = dist_pt_to_segment(p.x, p.y, a.0, a.1, b.0, b.1);
            if d < best {
                best = d;
            }
        }
        sum += best;
    }
    sum / points.len() as f32
}

fn resample_closed_polygon(verts: &[(f32, f32)], avg_pressure: f32, seg_steps: usize) -> Vec<StrokePoint> {
    let mut out = Vec::new();
    let n = verts.len();
    let steps = seg_steps.max(2);
    for i in 0..n {
        let a = verts[i];
        let b = verts[(i + 1) % n];
        for s in 0..steps {
            let t = s as f32 / steps as f32;
            out.push(StrokePoint::new(
                a.0 + (b.0 - a.0) * t,
                a.1 + (b.1 - a.1) * t,
                avg_pressure,
            ));
        }
    }
    if let Some(&first) = verts.first() {
        out.push(StrokePoint::new(first.0, first.1, avg_pressure));
    }
    out
}

pub fn predict_stroke(points: &[StrokePoint], level: f32) -> PredictedStrokeResult {
    if points.len() < 3 || !level.is_finite() || level <= 0.0 {
        return PredictedStrokeResult {
            shape: PredictedShape::None,
            points: points.to_vec(),
        };
    }

    let norm_level = if level > 1.0 {
        (level / 5.0).clamp(0.0, 1.0)
    } else {
        level.clamp(0.0, 1.0)
    };

    let first = points[0];
    let last = points[points.len() - 1];
    let chord = (last.x - first.x).hypot(last.y - first.y);

    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    let mut arc_len = 0.0_f32;
    let mut pressure_sum = 0.0_f32;

    for (i, p) in points.iter().enumerate() {
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
        pressure_sum += p.pressure;
        if i > 0 {
            arc_len += (p.x - points[i - 1].x).hypot(p.y - points[i - 1].y);
        }
    }

    let avg_pressure = (pressure_sum / points.len() as f32).clamp(0.05, 1.0);
    let diag = (max_x - min_x).hypot(max_y - min_y);
    if diag < 2.0 {
        return PredictedStrokeResult {
            shape: PredictedShape::None,
            points: points.to_vec(),
        };
    }

    // 1. Line detection
    let mut max_line_dev = 0.0_f32;
    for p in points {
        let d = dist_pt_to_segment(p.x, p.y, first.x, first.y, last.x, last.y);
        if d > max_line_dev {
            max_line_dev = d;
        }
    }
    let line_thresh = 0.04 + 0.08 * norm_level;
    if chord > diag * 0.7 && max_line_dev / chord.max(1.0) <= line_thresh {
        let n = points.len().max(2);
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let t = i as f32 / (n - 1) as f32;
            let lx = first.x + (last.x - first.x) * t;
            let ly = first.y + (last.y - first.y) * t;
            let lp = first.pressure + (last.pressure - first.pressure) * t;
            out.push(StrokePoint::new(lx, ly, lp));
        }
        return PredictedStrokeResult {
            shape: PredictedShape::Line,
            points: out,
        };
    }

    // 2. Closed-shape detection (Triangle, Quad, Ellipse)
    let close_thresh = (diag * 0.28).max(16.0);
    if chord <= close_thresh && arc_len > diag * 1.4 {
        let raw_xy: Vec<(f32, f32)> = points.iter().map(|p| (p.x, p.y)).collect();

        // Compute ellipse fit error first for disambiguation
        let cx = 0.5 * (min_x + max_x);
        let cy = 0.5 * (min_y + max_y);
        let rx = 0.5 * (max_x - min_x);
        let ry = 0.5 * (max_y - min_y);
        let ellipse_err = if rx > 2.0 && ry > 2.0 {
            let mut err_sum = 0.0_f32;
            for p in points {
                let nx = (p.x - cx) / rx;
                let ny = (p.y - cy) / ry;
                err_sum += (nx * nx + ny * ny - 1.0).abs();
            }
            err_sum / points.len() as f32
        } else {
            f32::INFINITY
        };

        // RDP polygon simplification for Triangle / Quad
        let rdp = rdp_simplify(&raw_xy, diag * 0.045);
        let corners = clean_polygon_corners(&rdp, diag * 0.08);

        if corners.len() == 3 {
            let poly_err = mean_polygon_edge_error(points, &corners) / diag;
            if poly_err <= 0.10 + 0.06 * norm_level {
                return PredictedStrokeResult {
                    shape: PredictedShape::Triangle,
                    points: resample_closed_polygon(&corners, avg_pressure, 12),
                };
            }
        } else if corners.len() == 4 {
            let poly_err = mean_polygon_edge_error(points, &corners) / diag;
            if poly_err <= 0.08 + 0.05 * norm_level && poly_err * 2.0 < ellipse_err {
                return PredictedStrokeResult {
                    shape: PredictedShape::Quad,
                    points: resample_closed_polygon(&corners, avg_pressure, 10),
                };
            }
        }

        if ellipse_err <= 0.20 + 0.18 * norm_level && rx > 2.0 && ry > 2.0 {
            let steps = 48usize;
            let mut out = Vec::with_capacity(steps + 1);
            for i in 0..=steps {
                let theta = 2.0 * PI * (i as f32) / (steps as f32);
                out.push(StrokePoint::new(
                    cx + rx * theta.cos(),
                    cy + ry * theta.sin(),
                    avg_pressure,
                ));
            }
            return PredictedStrokeResult {
                shape: PredictedShape::Ellipse,
                points: out,
            };
        }
    }

    // 3. Smooth curve fallback
    let smoothed = smooth_stroke_points(points, (0.35 + 0.55 * norm_level).clamp(0.0, 1.0));
    PredictedStrokeResult {
        shape: PredictedShape::Curve,
        points: smoothed,
    }
}

fn sample_canvas_rgba(buffer: &PixelBuffer, cx: f32, cy: f32, radius: f32) -> Option<[f32; 4]> {
    let r = radius.max(1.0);
    let min_x = (cx - r).floor().max(0.0) as i32;
    let max_x = (cx + r).ceil().min(buffer.width as f32) as i32;
    let min_y = (cy - r).floor().max(0.0) as i32;
    let max_y = (cy + r).ceil().min(buffer.height as f32) as i32;
    if min_x >= max_x || min_y >= max_y {
        return None;
    }

    let step = ((r * 0.5).floor() as i32).max(1);
    let mut sum_r = 0.0_f32;
    let mut sum_g = 0.0_f32;
    let mut sum_b = 0.0_f32;
    let mut sum_a = 0.0_f32;
    let mut weight_sum = 0.0_f32;

    let mut y = min_y;
    while y < max_y {
        let mut x = min_x;
        while x < max_x {
            let px = buffer.get_pixel(x, y);
            let a = px.a as f32 / 255.0;
            sum_r += (px.r as f32 / 255.0) * a;
            sum_g += (px.g as f32 / 255.0) * a;
            sum_b += (px.b as f32 / 255.0) * a;
            sum_a += a;
            weight_sum += 1.0;
            x += step;
        }
        y += step;
    }

    if weight_sum <= 0.0 {
        return None;
    }

    let avg_a = (sum_a / weight_sum).clamp(0.0, 1.0);
    if avg_a > 1e-5 {
        Some([
            (sum_r / sum_a).clamp(0.0, 1.0),
            (sum_g / sum_a).clamp(0.0, 1.0),
            (sum_b / sum_a).clamp(0.0, 1.0),
            avg_a,
        ])
    } else {
        Some([0.0, 0.0, 0.0, 0.0])
    }
}

fn stamp_single_dab(
    session: &mut StrokeSession,
    buffer: &mut PixelBuffer,
    cx: f32,
    cy: f32,
    pressure: f32,
    angle_delta: f32,
    opts: &StrokeOptions<'_>,
) {
    if !cx.is_finite() || !cy.is_finite() || buffer.width == 0 || buffer.height == 0 {
        return;
    }

    let brush = &session.brush;
    let curved_p = apply_pressure_curve(pressure, opts.stylus_responsiveness);

    // Size dynamics + jitter
    let mut diam = brush.size.clamp(brush.min_size.max(1.0), brush.max_size.max(1.0));
    if brush.pressure_size {
        diam *= 0.2 + 0.8 * curved_p;
    }
    if brush.size_jitter > 0.0 {
        let r = next_rand_f32(&mut session.rng_state);
        diam *= (1.0 - brush.size_jitter.clamp(0.0, 1.0) * r).max(0.15);
    }
    diam = diam.max(1.0);
    let half = diam * 0.5;

    // Scatter offset
    let (scx, scy) = if brush.scatter > 0.0 {
        let ang = next_rand_f32(&mut session.rng_state) * 2.0 * PI;
        let dist = next_rand_f32(&mut session.rng_state) * brush.scatter * diam;
        (cx + ang.cos() * dist, cy + ang.sin() * dist)
    } else {
        (cx, cy)
    };

    // Strict OOB bounding check without clamping stamp center onto the canvas
    let min_x = (scx - half).floor() as i32;
    let max_x = (scx + half).ceil() as i32;
    let min_y = (scy - half).floor() as i32;
    let max_y = (scy + half).ceil() as i32;

    let clip_min_x = min_x.max(0);
    let clip_max_x = max_x.min(buffer.width as i32);
    let clip_min_y = min_y.max(0);
    let clip_max_y = max_y.min(buffer.height as i32);

    if clip_min_x >= clip_max_x || clip_min_y >= clip_max_y {
        return;
    }

    // Opacity dynamics + jitter
    let mut dab_alpha = (brush.opacity * brush.flow).clamp(0.0, 1.0);
    if brush.pressure_opacity {
        dab_alpha *= 0.1 + 0.9 * curved_p;
    }
    if brush.opacity_jitter > 0.0 {
        let r = next_rand_f32(&mut session.rng_state);
        dab_alpha *= (1.0 - brush.opacity_jitter.clamp(0.0, 1.0) * r).max(0.05);
    }
    if dab_alpha <= 1e-5 {
        return;
    }

    // Angle dynamics
    let mut angle = brush.angle + angle_delta;
    if brush.angle_jitter > 0.0 {
        let r = next_rand_f32(&mut session.rng_state);
        angle += (r - 0.5) * 2.0 * PI * brush.angle_jitter.clamp(0.0, 1.0);
    }

    let mask_size = (diam.ceil() as usize).clamp(1, 256);
    let mask = generate_stamp_mask(
        mask_size,
        brush.hardness,
        brush.roundness,
        angle,
        brush.nib_texture_id.as_deref(),
    );

    let is_eraser = opts.transparent_color || brush.base_type == BrushBaseType::Eraser;
    let brush_rgb = [
        session.color.r as f32 / 255.0,
        session.color.g as f32 / 255.0,
        session.color.b as f32 / 255.0,
    ];

    // Stateful pickup for Smudge, Colorless, NaturalBlend, SyntheticPaint
    let sampled_under = match brush.base_type {
        BrushBaseType::Smudge
        | BrushBaseType::Colorless
        | BrushBaseType::NaturalBlend
        | BrushBaseType::SyntheticPaint
            if !is_eraser =>
        {
            sample_canvas_rgba(buffer, scx, scy, half * 0.6)
        }
        _ => None,
    };

    let mut effective_color = brush_rgb;
    let mut effective_source_a = 1.0_f32;

    if !is_eraser {
        match brush.base_type {
            BrushBaseType::Smudge | BrushBaseType::Colorless => {
                let strength = brush.smudge_strength.clamp(0.1, 1.0);
                if let Some(prev) = session.smudge_pickup {
                    effective_color = [prev[0], prev[1], prev[2]];
                    effective_source_a = prev[3];
                    if let Some(under) = sampled_under {
                        let refresh = (1.0 - strength) * 0.6 + 0.12;
                        session.smudge_pickup = Some([
                            prev[0] + (under[0] - prev[0]) * refresh,
                            prev[1] + (under[1] - prev[1]) * refresh,
                            prev[2] + (under[2] - prev[2]) * refresh,
                            prev[3] + (under[3] - prev[3]) * refresh,
                        ]);
                    }
                } else if let Some(under) = sampled_under {
                    session.smudge_pickup = Some(under);
                    effective_color = [under[0], under[1], under[2]];
                    effective_source_a = under[3];
                } else {
                    return;
                }
                dab_alpha *= strength;
            }
            BrushBaseType::SyntheticPaint => {
                let mix = brush.color_mix.clamp(0.0, 1.0);
                let load = session.paint_remaining.clamp(0.05, 1.0);
                if let Some(under) = sampled_under {
                    if under[3] > 0.01 {
                        let prev = session.smudge_pickup.unwrap_or([
                            brush_rgb[0],
                            brush_rgb[1],
                            brush_rgb[2],
                            1.0,
                        ]);
                        let pickup_w = mix * 0.5;
                        let mixed = [
                            prev[0] * (1.0 - pickup_w) + under[0] * pickup_w,
                            prev[1] * (1.0 - pickup_w) + under[1] * pickup_w,
                            prev[2] * (1.0 - pickup_w) + under[2] * pickup_w,
                            1.0,
                        ];
                        session.smudge_pickup = Some(mixed);
                        effective_color = [
                            brush_rgb[0] * load * (1.0 - mix * 0.5)
                                + mixed[0] * (1.0 - load * (1.0 - mix * 0.5)),
                            brush_rgb[1] * load * (1.0 - mix * 0.5)
                                + mixed[1] * (1.0 - load * (1.0 - mix * 0.5)),
                            brush_rgb[2] * load * (1.0 - mix * 0.5)
                                + mixed[2] * (1.0 - load * (1.0 - mix * 0.5)),
                        ];
                    }
                } else if let Some(prev) = session.smudge_pickup {
                    effective_color = [prev[0], prev[1], prev[2]];
                }
                dab_alpha *= 0.35 + 0.65 * load;
                session.paint_remaining = (session.paint_remaining - 0.015 * (1.1 - brush.paint_load.clamp(0.0, 1.0))).max(0.1);
            }
            BrushBaseType::NaturalBlend => {
                let mix = brush.color_mix.clamp(0.0, 1.0);
                if let Some(under) = sampled_under {
                    if under[3] > 0.01 {
                        effective_color = [
                            brush_rgb[0] * (1.0 - mix * 0.5) + under[0] * (mix * 0.5),
                            brush_rgb[1] * (1.0 - mix * 0.5) + under[1] * (mix * 0.5),
                            brush_rgb[2] * (1.0 - mix * 0.5) + under[2] * (mix * 0.5),
                        ];
                    }
                }
            }
            BrushBaseType::Glow => {
                let boost = 1.0 + brush.glow_intensity.clamp(0.0, 2.0) * 0.45;
                effective_color = [
                    (brush_rgb[0] * boost).min(1.0),
                    (brush_rgb[1] * boost).min(1.0),
                    (brush_rgb[2] * boost).min(1.0),
                ];
            }
            _ => {}
        }
    }

    let src_u8 = [
        to_u8(effective_color[0]),
        to_u8(effective_color[1]),
        to_u8(effective_color[2]),
    ];

    let blend_mode = match brush.base_type {
        BrushBaseType::Glow if brush.blend_mode == BlendMode::Normal => BlendMode::Glow,
        BrushBaseType::Marker if brush.blend_mode == BlendMode::Normal => BlendMode::Multiply,
        _ => brush.blend_mode,
    };

    let grain_id = brush.grain_texture_id.as_deref();
    let grain_depth = if brush.base_type == BrushBaseType::Textured {
        brush.grain_depth.clamp(0.25, 1.0)
    } else {
        brush.grain_depth.clamp(0.0, 1.0)
    };
    let grain_scale = brush.grain_scale.max(0.05);

    let inv_diam = 1.0 / diam;
    let mask_f = mask_size as f32;

    for py in clip_min_y..clip_max_y {
        let my_f = ((py as f32 + 0.5) - (scy - half)) * inv_diam * mask_f;
        let my = my_f.floor() as i32;
        if my < 0 || my >= mask_size as i32 {
            continue;
        }
        let mask_row = (my as usize) * mask_size;

        for px in clip_min_x..clip_max_x {
            let mx_f = ((px as f32 + 0.5) - (scx - half)) * inv_diam * mask_f;
            let mx = mx_f.floor() as i32;
            if mx < 0 || mx >= mask_size as i32 {
                continue;
            }

            let mut m = mask[mask_row + mx as usize];
            if m <= 1e-5 {
                continue;
            }

            if let Some(sel) = opts.selection_mask {
                let s = sel.get(px, py) as f32 / 255.0;
                if s <= 1e-5 {
                    continue;
                }
                m *= s;
            }

            if let Some(gid) = grain_id {
                if grain_depth > 1e-4 {
                    let g = sample_paper_texture(gid, px as f32, py as f32, grain_scale, 0.0, 1.0, false);
                    m *= (1.0 - grain_depth) + grain_depth * g;
                }
            }

            let eff_a = (m * dab_alpha).clamp(0.0, 1.0);
            if eff_a <= 1e-5 {
                continue;
            }

            let dst = buffer.get_pixel(px, py);
            let dst_a = dst.a as f32 / 255.0;

            if is_eraser {
                if opts.preserve_alpha {
                    continue;
                }
                let out_a = (dst_a * (1.0 - eff_a)).clamp(0.0, 1.0);
                if out_a <= 1e-5 {
                    buffer.set_pixel(px, py, ColorRgba::TRANSPARENT);
                } else {
                    buffer.set_pixel(px, py, ColorRgba::new(dst.r, dst.g, dst.b, to_u8(out_a)));
                }
                continue;
            }

            if matches!(brush.base_type, BrushBaseType::Smudge | BrushBaseType::Colorless) {
                let src_a = (eff_a * effective_source_a).clamp(0.0, 1.0);
                if opts.preserve_alpha {
                    if dst.a == 0 {
                        continue;
                    }
                    let inv = 1.0 - eff_a;
                    let r = to_u8(inv * (dst.r as f32 / 255.0) + eff_a * effective_color[0]);
                    let g = to_u8(inv * (dst.g as f32 / 255.0) + eff_a * effective_color[1]);
                    let b = to_u8(inv * (dst.b as f32 / 255.0) + eff_a * effective_color[2]);
                    buffer.set_pixel(px, py, ColorRgba::new(r, g, b, dst.a));
                } else {
                    let out_a = (dst_a * (1.0 - eff_a) + src_a).clamp(0.0, 1.0);
                    if out_a <= 1e-5 {
                        buffer.set_pixel(px, py, ColorRgba::TRANSPARENT);
                    } else {
                        let d_w = dst_a * (1.0 - eff_a);
                        let r = to_u8((d_w * (dst.r as f32 / 255.0) + src_a * effective_color[0]) / out_a);
                        let g = to_u8((d_w * (dst.g as f32 / 255.0) + src_a * effective_color[1]) / out_a);
                        let b = to_u8((d_w * (dst.b as f32 / 255.0) + src_a * effective_color[2]) / out_a);
                        buffer.set_pixel(px, py, ColorRgba::new(r, g, b, to_u8(out_a)));
                    }
                }
                continue;
            }

            let mut px_color_f = effective_color;
            let mut px_src_u8 = src_u8;
            if brush.base_type == BrushBaseType::Glow || brush.glow_intensity > 0.15 {
                let gi = brush.glow_intensity.clamp(0.0, 2.5);
                // Hot luminous white-tinted core in center of dab, vibrant colored bloom on halo
                let core = ((m - 0.58) / 0.42).clamp(0.0, 1.0).powf(1.35) * (gi * 0.42).clamp(0.0, 0.85);
                if core > 1e-4 {
                    px_color_f = [
                        (px_color_f[0] + (1.0 - px_color_f[0]) * core).clamp(0.0, 1.0),
                        (px_color_f[1] + (1.0 - px_color_f[1]) * core).clamp(0.0, 1.0),
                        (px_color_f[2] + (1.0 - px_color_f[2]) * core).clamp(0.0, 1.0),
                    ];
                    px_src_u8 = [
                        to_u8(px_color_f[0]),
                        to_u8(px_color_f[1]),
                        to_u8(px_color_f[2]),
                    ];
                }
            }

            let blended = blend_pixel_rgb(blend_mode, [dst.r, dst.g, dst.b], px_src_u8);
            let sb = [
                blended[0] as f32 / 255.0,
                blended[1] as f32 / 255.0,
                blended[2] as f32 / 255.0,
            ];
            let d_raw = [
                dst.r as f32 / 255.0,
                dst.g as f32 / 255.0,
                dst.b as f32 / 255.0,
            ];

            if opts.preserve_alpha {
                if dst.a == 0 {
                    continue;
                }
                let inv = 1.0 - eff_a;
                let r = to_u8(inv * d_raw[0] + eff_a * sb[0]);
                let g = to_u8(inv * d_raw[1] + eff_a * sb[1]);
                let b = to_u8(inv * d_raw[2] + eff_a * sb[2]);
                buffer.set_pixel(px, py, ColorRgba::new(r, g, b, dst.a));
            } else {
                let out_a = (eff_a + dst_a * (1.0 - eff_a)).clamp(0.0, 1.0);
                if out_a <= 1e-6 {
                    buffer.set_pixel(px, py, ColorRgba::TRANSPARENT);
                    continue;
                }
                let cs_eff = [
                    (1.0 - dst_a) * px_color_f[0] + dst_a * sb[0],
                    (1.0 - dst_a) * px_color_f[1] + dst_a * sb[1],
                    (1.0 - dst_a) * px_color_f[2] + dst_a * sb[2],
                ];
                let d_w = dst_a * (1.0 - eff_a);
                let out_r = to_u8((eff_a * cs_eff[0] + d_w * d_raw[0]) / out_a);
                let out_g = to_u8((eff_a * cs_eff[1] + d_w * d_raw[1]) / out_a);
                let out_b = to_u8((eff_a * cs_eff[2] + d_w * d_raw[2]) / out_a);
                buffer.set_pixel(px, py, ColorRgba::new(out_r, out_g, out_b, to_u8(out_a)));
            }
        }
    }

    session.dab_count += 1;
}

fn stamp_with_symmetry(
    session: &mut StrokeSession,
    buffer: &mut PixelBuffer,
    pt: StrokePoint,
    opts: &StrokeOptions<'_>,
) {
    let transforms = compute_symmetry_transforms(
        Point2D::new(pt.x, pt.y),
        buffer.width,
        buffer.height,
        opts.symmetry,
    );
    for (tx, ty, angle_delta) in transforms {
        stamp_single_dab(session, buffer, tx, ty, pt.pressure, angle_delta, opts);
    }
}

pub fn begin_stroke(
    buffer: &mut PixelBuffer,
    brush: &BrushPreset,
    color: ColorRgba,
    start: StrokePoint,
    opts: &StrokeOptions<'_>,
) -> StrokeSession {
    let mut session = StrokeSession {
        brush: brush.clone(),
        color,
        active: true,
        dab_count: 0,
        last_point: Some(start),
        smoothed_point: Some(start),
        residual_distance: 0.0,
        rng_state: opts.seed.max(1),
        smudge_pickup: None,
        paint_remaining: brush.paint_load.clamp(0.1, 1.0),
    };

    if start.x.is_finite() && start.y.is_finite() {
        // Initialize pickup for Smudge / Colorless at starting location
        if matches!(
            brush.base_type,
            BrushBaseType::Smudge | BrushBaseType::Colorless
        ) && !opts.transparent_color
        {
            session.smudge_pickup = sample_canvas_rgba(
                buffer,
                start.x,
                start.y,
                (brush.size * 0.35).max(1.0),
            );
        }
        stamp_with_symmetry(&mut session, buffer, start, opts);
    }

    session
}

pub fn continue_stroke(
    session: &mut StrokeSession,
    buffer: &mut PixelBuffer,
    point: StrokePoint,
    opts: &StrokeOptions<'_>,
) {
    if !session.active || !point.x.is_finite() || !point.y.is_finite() {
        return;
    }

    let target = if opts.steady_stroke > 0.0 {
        let s = opts.steady_stroke.clamp(0.0, 0.95);
        let alpha = (1.0 - s).clamp(0.05, 1.0);
        if let Some(prev_s) = session.smoothed_point {
            StrokePoint {
                x: prev_s.x + (point.x - prev_s.x) * alpha,
                y: prev_s.y + (point.y - prev_s.y) * alpha,
                pressure: prev_s.pressure + (point.pressure - prev_s.pressure) * alpha,
                tilt_x: prev_s.tilt_x + (point.tilt_x - prev_s.tilt_x) * alpha,
                tilt_y: prev_s.tilt_y + (point.tilt_y - prev_s.tilt_y) * alpha,
            }
        } else {
            point
        }
    } else {
        point
    };
    session.smoothed_point = Some(target);

    let Some(prev) = session.last_point else {
        session.last_point = Some(target);
        stamp_with_symmetry(session, buffer, target, opts);
        return;
    };

    let dx = target.x - prev.x;
    let dy = target.y - prev.y;
    let seg_len = dx.hypot(dy);
    if !seg_len.is_finite() || seg_len < 1e-4 {
        session.last_point = Some(target);
        return;
    }

    let step = (session.brush.size.max(1.0) * session.brush.spacing.clamp(0.02, 2.0)).max(0.5);
    let mut d = (step - session.residual_distance).max(0.0);
    let mut steps = 0usize;

    while d <= seg_len && steps < MAX_STEPS_PER_SEGMENT {
        // Strictly interpolate within [0.0, 1.0] — never extrapolate backward or past target
        let t = (d / seg_len).clamp(0.0, 1.0);
        let interp = StrokePoint {
            x: prev.x + dx * t,
            y: prev.y + dy * t,
            pressure: prev.pressure + (target.pressure - prev.pressure) * t,
            tilt_x: prev.tilt_x + (target.tilt_x - prev.tilt_x) * t,
            tilt_y: prev.tilt_y + (target.tilt_y - prev.tilt_y) * t,
        };
        stamp_with_symmetry(session, buffer, interp, opts);
        d += step;
        steps += 1;
    }

    let last_stamped = (d - step).max(0.0);
    session.residual_distance = (seg_len - last_stamped).clamp(0.0, step);
    session.last_point = Some(target);
}

pub fn end_stroke(session: &mut StrokeSession) {
    session.active = false;
}

pub fn render_stroke_path(
    buffer: &mut PixelBuffer,
    brush: &BrushPreset,
    color: ColorRgba,
    points: &[StrokePoint],
    opts: &StrokeOptions<'_>,
) -> usize {
    if points.is_empty() {
        return 0;
    }
    let processed = if opts.steady_stroke > 0.0 && points.len() > 2 {
        smooth_stroke_points(points, opts.steady_stroke)
    } else {
        points.to_vec()
    };

    let mut path_opts = opts.clone();
    path_opts.steady_stroke = 0.0; // Already smoothed above if requested

    let mut session = begin_stroke(buffer, brush, color, processed[0], &path_opts);
    for &pt in &processed[1..] {
        continue_stroke(&mut session, buffer, pt, &path_opts);
    }
    end_stroke(&mut session);
    session.dab_count
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::brush_presets::create_diy_brush;

    fn solid_brush(size: f32) -> BrushPreset {
        BrushPreset {
            size,
            opacity: 1.0,
            flow: 1.0,
            hardness: 1.0,
            spacing: 0.15,
            pressure_size: false,
            pressure_opacity: false,
            ..Default::default()
        }
    }

    #[test]
    fn single_tap_dab_paints_at_center_only() {
        let mut buf = PixelBuffer::new(32, 32);
        let brush = solid_brush(8.0);
        let opts = StrokeOptions::default();

        let dabs = render_stroke_path(
            &mut buf,
            &brush,
            ColorRgba::rgb(255, 0, 0),
            &[StrokePoint::new(16.0, 16.0, 1.0)],
            &opts,
        );
        assert_eq!(dabs, 1);
        assert_eq!(buf.get_pixel(16, 16), ColorRgba::rgb(255, 0, 0));
        assert_eq!(buf.get_pixel(0, 0), ColorRgba::TRANSPARENT);
    }

    #[test]
    fn oob_graze_and_far_oob_are_safe_without_backward_extrapolation() {
        let mut buf = PixelBuffer::new(32, 32);
        let brush = solid_brush(10.0);
        let opts = StrokeOptions::default();

        // Completely out-of-bounds stroke must leave canvas completely untouched
        let pts_far = [
            StrokePoint::new(-50.0, -50.0, 1.0),
            StrokePoint::new(-20.0, -20.0, 1.0),
        ];
        render_stroke_path(&mut buf, &brush, ColorRgba::rgb(0, 255, 0), &pts_far, &opts);
        assert!(buf.data.iter().all(|&b| b == 0), "far OOB stroke should not paint");

        // Grazing stroke centered at x = -2.0 with radius 5.0 paints x in 0..3, not x >= 10
        let pts_graze = [
            StrokePoint::new(-2.0, 10.0, 1.0),
            StrokePoint::new(-2.0, 20.0, 1.0),
        ];
        render_stroke_path(&mut buf, &brush, ColorRgba::rgb(0, 255, 0), &pts_graze, &opts);
        assert!(buf.get_pixel(0, 15).a > 0, "edge graze should touch x=0");
        assert_eq!(buf.get_pixel(10, 15).a, 0, "graze must not bleed inward");

        // Stroke starting inside canvas going right must NOT extrapolate backward to the left
        let mut buf2 = PixelBuffer::new(64, 32);
        let pts_forward = [
            StrokePoint::new(20.0, 16.0, 1.0),
            StrokePoint::new(50.0, 16.0, 1.0),
        ];
        render_stroke_path(&mut buf2, &solid_brush(4.0), ColorRgba::rgb(255, 0, 0), &pts_forward, &opts);
        assert_eq!(buf2.get_pixel(10, 16).a, 0, "must not extrapolate backward");
        assert!(buf2.get_pixel(35, 16).a > 0);
    }

    #[test]
    fn eraser_and_transparent_color_erase_alpha() {
        let mut buf = PixelBuffer::new_filled(32, 32, ColorRgba::rgb(100, 150, 200));
        let eraser = create_diy_brush(BrushBaseType::Eraser, "Test Eraser", None);
        let opts = StrokeOptions::default();

        render_stroke_path(
            &mut buf,
            &BrushPreset {
                size: 12.0,
                hardness: 1.0,
                opacity: 1.0,
                flow: 1.0,
                pressure_size: false,
                pressure_opacity: false,
                ..eraser
            },
            ColorRgba::BLACK,
            &[StrokePoint::new(16.0, 16.0, 1.0)],
            &opts,
        );
        assert_eq!(buf.get_pixel(16, 16).a, 0);
        assert_eq!(buf.get_pixel(0, 0).a, 255);

        // Standard brush with transparent_color = true also erases
        let mut buf2 = PixelBuffer::new_filled(32, 32, ColorRgba::rgb(100, 150, 200));
        let trans_opts = StrokeOptions {
            transparent_color: true,
            ..Default::default()
        };
        render_stroke_path(
            &mut buf2,
            &solid_brush(10.0),
            ColorRgba::rgb(255, 0, 0),
            &[StrokePoint::new(16.0, 16.0, 1.0)],
            &trans_opts,
        );
        assert_eq!(buf2.get_pixel(16, 16).a, 0);
    }

    #[test]
    fn preserve_alpha_locks_existing_alpha_and_skips_transparent() {
        let mut buf = PixelBuffer::new(32, 32);
        // Paint left half only with alpha 128
        for y in 0..32 {
            for x in 0..16 {
                buf.set_pixel(x, y, ColorRgba::new(0, 0, 255, 128));
            }
        }

        let opts = StrokeOptions {
            preserve_alpha: true,
            ..Default::default()
        };
        render_stroke_path(
            &mut buf,
            &solid_brush(12.0),
            ColorRgba::rgb(255, 0, 0),
            &[
                StrokePoint::new(8.0, 16.0, 1.0),
                StrokePoint::new(24.0, 16.0, 1.0),
            ],
            &opts,
        );

        let left = buf.get_pixel(10, 16);
        assert_eq!(left.a, 128, "existing alpha must be preserved");
        assert!(left.r > 200, "RGB should be updated on opaque/translucent pixels");

        let right = buf.get_pixel(22, 16);
        assert_eq!(right, ColorRgba::TRANSPARENT, "transparent pixels must remain transparent");
    }

    #[test]
    fn smudge_drags_existing_color_across_canvas() {
        let mut buf = PixelBuffer::new(64, 32);
        // Red block on the left
        for y in 0..32 {
            for x in 0..24 {
                buf.set_pixel(x, y, ColorRgba::rgb(255, 0, 0));
            }
        }

        let smudge = BrushPreset {
            size: 14.0,
            opacity: 0.9,
            flow: 1.0,
            hardness: 0.7,
            spacing: 0.1,
            smudge_strength: 0.9,
            pressure_size: false,
            pressure_opacity: false,
            ..create_diy_brush(BrushBaseType::Smudge, "Smudge", None)
        };
        let opts = StrokeOptions::default();

        render_stroke_path(
            &mut buf,
            &smudge,
            ColorRgba::rgb(0, 0, 255), // should be ignored by smudge
            &[
                StrokePoint::new(16.0, 16.0, 1.0),
                StrokePoint::new(40.0, 16.0, 1.0),
            ],
            &opts,
        );

        let dragged = buf.get_pixel(30, 16);
        assert!(dragged.a > 20, "smudge should drag paint into transparent area");
        assert!(dragged.r > dragged.b, "smudge should carry red from canvas, not blue brush color");
    }

    #[test]
    fn synthetic_paint_mixes_underlying_canvas_color() {
        let mut buf = PixelBuffer::new_filled(64, 32, ColorRgba::rgb(0, 0, 255));
        let synth = BrushPreset {
            size: 14.0,
            opacity: 0.95,
            flow: 1.0,
            hardness: 0.85,
            spacing: 0.12,
            paint_load: 0.8,
            color_mix: 0.75,
            pressure_size: false,
            pressure_opacity: false,
            ..create_diy_brush(BrushBaseType::SyntheticPaint, "Synth", None)
        };

        render_stroke_path(
            &mut buf,
            &synth,
            ColorRgba::rgb(255, 0, 0),
            &[
                StrokePoint::new(10.0, 16.0, 1.0),
                StrokePoint::new(50.0, 16.0, 1.0),
            ],
            &StrokeOptions::default(),
        );

        let mixed = buf.get_pixel(40, 16);
        assert!(mixed.r > 40 && mixed.b > 40, "synthetic paint should blend red and blue: {mixed:?}");
    }

    #[test]
    fn symmetry_x_y_radial_kaleidoscope_and_free_axis() {
        let pt = Point2D::new(20.0, 30.0);

        // Vertical (mirror X across cx = 50)
        let sym_x = SymmetryConfig {
            mode: SymmetryMode::Vertical,
            center_x: 0.5,
            center_y: 0.5,
            ..Default::default()
        };
        let tx = compute_symmetry_transforms(pt, 100, 100, Some(&sym_x));
        assert_eq!(tx.len(), 2);
        assert!((tx[1].0 - 80.0).abs() < 1e-3 && (tx[1].1 - 30.0).abs() < 1e-3);

        // Horizontal (mirror Y across cy = 50)
        let sym_y = SymmetryConfig {
            mode: SymmetryMode::Horizontal,
            center_x: 0.5,
            center_y: 0.5,
            ..Default::default()
        };
        let ty = compute_symmetry_transforms(pt, 100, 100, Some(&sym_y));
        assert_eq!(ty.len(), 2);
        assert!((ty[1].0 - 20.0).abs() < 1e-3 && (ty[1].1 - 70.0).abs() < 1e-3);

        // Radial 6
        let sym_r6 = SymmetryConfig {
            mode: SymmetryMode::Radial,
            center_x: 0.5,
            center_y: 0.5,
            radial_sectors: 6,
            ..Default::default()
        };
        let tr = compute_symmetry_transforms(pt, 100, 100, Some(&sym_r6));
        assert_eq!(tr.len(), 6);

        // Radial 6 + Kaleidoscope => 12 transforms
        let tk = compute_radial_kaleidoscope_transforms(pt, 50.0, 50.0, 6, true);
        assert_eq!(tk.len(), 12);

        // Free Axis at 45 degrees through (50, 50): (70, 50) reflects to (50, 70)
        let tf = compute_free_axis_symmetry(Point2D::new(70.0, 50.0), 50.0, 50.0, PI / 4.0);
        assert_eq!(tf.len(), 2);
        assert!((tf[1].0 - 50.0).abs() < 1e-3 && (tf[1].1 - 70.0).abs() < 1e-3);
    }

    #[test]
    fn steady_stroke_reduces_jitter_and_pins_endpoints() {
        let mut noisy = Vec::new();
        for i in 0..21 {
            let x = i as f32 * 5.0;
            let jitter = if i == 0 || i == 20 {
                0.0
            } else if i % 2 == 0 {
                6.0
            } else {
                -6.0
            };
            noisy.push(StrokePoint::new(x, 50.0 + jitter, 1.0));
        }

        let smoothed = smooth_stroke_points(&noisy, 0.85);
        assert_eq!(smoothed.len(), noisy.len());
        assert_eq!(smoothed[0], noisy[0]);
        assert_eq!(smoothed[20], noisy[20]);

        let raw_dev: f32 = noisy.iter().map(|p| (p.y - 50.0).abs()).sum();
        let smooth_dev: f32 = smoothed.iter().map(|p| (p.y - 50.0).abs()).sum();
        assert!(
            smooth_dev < raw_dev * 0.4,
            "steady stroke should strongly reduce jitter: {smooth_dev} vs {raw_dev}"
        );
    }

    #[test]
    fn predictive_stroke_detects_line_ellipse_and_triangle() {
        // 1. Line with slight wobble
        let line_pts: Vec<StrokePoint> = (0..20)
            .map(|i| {
                let x = 10.0 + i as f32 * 8.0;
                let wobble = ((i as f32) * 1.3).sin() * 2.0;
                StrokePoint::new(x, 40.0 + wobble, 1.0)
            })
            .collect();
        let res_line = predict_stroke(&line_pts, 0.8);
        assert_eq!(res_line.shape, PredictedShape::Line);

        // 2. Ellipse
        let ellipse_pts: Vec<StrokePoint> = (0..=40)
            .map(|i| {
                let a = 2.0 * PI * (i as f32) / 40.0;
                let wobble = (a * 5.0).sin() * 1.5;
                StrokePoint::new(100.0 + (50.0 + wobble) * a.cos(), 100.0 + (32.0 + wobble) * a.sin(), 1.0)
            })
            .collect();
        let res_ellipse = predict_stroke(&ellipse_pts, 0.8);
        assert_eq!(res_ellipse.shape, PredictedShape::Ellipse);

        // 3. Triangle
        let v = [(100.0_f32, 20.0_f32), (180.0, 160.0), (20.0, 160.0)];
        let mut tri_pts = Vec::new();
        for edge in 0..3 {
            let a = v[edge];
            let b = v[(edge + 1) % 3];
            for s in 0..12 {
                let t = s as f32 / 12.0;
                tri_pts.push(StrokePoint::new(
                    a.0 + (b.0 - a.0) * t,
                    a.1 + (b.1 - a.1) * t,
                    1.0,
                ));
            }
        }
        tri_pts.push(StrokePoint::new(v[0].0, v[0].1, 1.0));
        let res_tri = predict_stroke(&tri_pts, 0.8);
        assert_eq!(res_tri.shape, PredictedShape::Triangle);
    }

    #[test]
    fn pressure_curve_monotonic_and_responsive() {
        let soft = apply_pressure_curve(0.5, 0.9);
        let linear = apply_pressure_curve(0.5, 0.5);
        let firm = apply_pressure_curve(0.5, 0.1);
        assert!((linear - 0.5).abs() < 1e-5);
        assert!(soft > linear);
        assert!(firm < linear);
    }

    #[test]
    fn all_brush_types_selection_mask_and_symmetry_render_cleanly() {
        let types = [
            BrushBaseType::Standard,
            BrushBaseType::Marker,
            BrushBaseType::Eraser,
            BrushBaseType::Colorless,
            BrushBaseType::NaturalBlend,
            BrushBaseType::Smudge,
            BrushBaseType::SyntheticPaint,
            BrushBaseType::Glow,
            BrushBaseType::Textured,
        ];
        let pts = [
            StrokePoint::new(10.0, 16.0, 0.8),
            StrokePoint::new(22.0, 16.0, 0.9),
        ];

        for bt in types {
            let mut buf = PixelBuffer::new_filled(32, 32, ColorRgba::new(40, 80, 120, 200));
            let brush = create_diy_brush(bt, "Type Check", None);
            let dabs = render_stroke_path(
                &mut buf,
                &brush,
                ColorRgba::rgb(240, 100, 40),
                &pts,
                &StrokeOptions::default(),
            );
            assert!(dabs >= 1, "expected dabs for {bt:?}");
        }

        // Selection mask restricts painting to selected pixels
        let mut buf = PixelBuffer::new(32, 32);
        let mut mask = SelectionMask::new(32, 32);
        for y in 0..32 {
            for x in 0..16 {
                mask.set(x, y, 255);
            }
        }
        let sel_opts = StrokeOptions {
            selection_mask: Some(&mask),
            ..Default::default()
        };
        render_stroke_path(
            &mut buf,
            &solid_brush(10.0),
            ColorRgba::rgb(255, 0, 0),
            &[StrokePoint::new(16.0, 16.0, 1.0)],
            &sel_opts,
        );
        assert!(buf.get_pixel(14, 16).a > 0);
        assert_eq!(buf.get_pixel(18, 16).a, 0);

        // Symmetry paints mirrored pixels on buffer
        let mut sym_buf = PixelBuffer::new(64, 32);
        let sym_cfg = SymmetryConfig {
            mode: SymmetryMode::Vertical,
            center_x: 0.5,
            center_y: 0.5,
            ..Default::default()
        };
        let sym_opts = StrokeOptions {
            symmetry: Some(&sym_cfg),
            ..Default::default()
        };
        render_stroke_path(
            &mut sym_buf,
            &solid_brush(6.0),
            ColorRgba::rgb(0, 200, 255),
            &[StrokePoint::new(10.0, 16.0, 1.0)],
            &sym_opts,
        );
        assert!(sym_buf.get_pixel(10, 16).a > 0);
        assert!(sym_buf.get_pixel(54, 16).a > 0);
    }
}
