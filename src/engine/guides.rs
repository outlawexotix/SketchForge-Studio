use std::f32::consts::TAU;

use crate::types::{
    CurveGuide, DrawStyle, EllipseGuide, FrenchCurveGuide, GuideConfig, GuideType,
    PerspectiveGuide, PerspectiveMode, Point2D, RulerGuide,
};

pub fn create_default_guide_config(canvas_w: u32, canvas_h: u32) -> GuideConfig {
    let w = canvas_w.max(1) as f32;
    let h = canvas_h.max(1) as f32;
    let cx = w * 0.5;
    let cy = h * 0.5;
    let min_dim = w.min(h);

    GuideConfig {
        active: GuideType::None,
        visible: false,
        ruler: RulerGuide {
            x: cx,
            y: cy,
            angle_deg: 0.0,
            locked: false,
        },
        ellipse: EllipseGuide {
            cx,
            cy,
            rx: w * 0.25,
            ry: h * 0.2,
            rotation_deg: 0.0,
            locked: false,
        },
        curve: CurveGuide {
            points: vec![
                Point2D::new(w * 0.2, cy),
                Point2D::new(w * 0.4, cy - h * 0.15),
                Point2D::new(w * 0.6, cy + h * 0.15),
                Point2D::new(w * 0.8, cy),
            ],
            locked: false,
        },
        french_curve: FrenchCurveGuide {
            preset_index: 0,
            cx,
            cy,
            scale: (min_dim * 0.25).max(1.0),
            rotation_deg: 0.0,
            flipped: false,
            locked: false,
        },
        perspective: PerspectiveGuide {
            mode: PerspectiveMode::OnePoint,
            horizon_y: cy,
            vanishing_points: vec![Point2D::new(cx, cy)],
            grid_density: 12,
            snap_enabled: true,
            locked: false,
        },
    }
}

pub fn snap_angle(radians: f32, step_deg: f32) -> f32 {
    if !radians.is_finite() || !step_deg.is_finite() || step_deg <= 0.0 {
        return radians;
    }
    let step_rad = step_deg.to_radians();
    (radians / step_rad).round() * step_rad
}

pub fn project_point_to_ruler(pt: Point2D, guide: &RulerGuide) -> Point2D {
    let theta = guide.angle_deg.to_radians();
    let cos_t = theta.cos();
    let sin_t = theta.sin();
    let dx = pt.x - guide.x;
    let dy = pt.y - guide.y;
    let t = dx * cos_t + dy * sin_t;
    Point2D::new(guide.x + t * cos_t, guide.y + t * sin_t)
}

pub fn project_point_to_ellipse(pt: Point2D, guide: &EllipseGuide) -> Point2D {
    let rx = guide.rx.abs();
    let ry = guide.ry.abs();
    if rx <= 1e-6 && ry <= 1e-6 {
        return Point2D::new(guide.cx, guide.cy);
    }

    let rot = guide.rotation_deg.to_radians();
    let cos_r = rot.cos();
    let sin_r = rot.sin();

    // Transform point into ellipse-local coordinates
    let dx = pt.x - guide.cx;
    let dy = pt.y - guide.cy;
    let lx = dx * cos_r + dy * sin_r;
    let ly = -dx * sin_r + dy * cos_r;

    let (ex, ey) = if rx <= 1e-6 {
        (0.0, ly.clamp(-ry, ry))
    } else if ry <= 1e-6 {
        (lx.clamp(-rx, rx), 0.0)
    } else {
        // Initial angle estimate via scaled atan2, refined via damped Newton-Raphson
        let mut theta = (ly / ry).atan2(lx / rx);
        let dist_sq = |t: f32| -> f32 {
            let px = rx * t.cos() - lx;
            let py = ry * t.sin() - ly;
            px * px + py * py
        };

        let mut best_d2 = dist_sq(theta);
        for _ in 0..8 {
            let ct = theta.cos();
            let st = theta.sin();
            let px = rx * ct - lx;
            let py = ry * st - ly;
            // First and second derivatives of 0.5 * dist_sq(theta)
            let f1 = -px * rx * st + py * ry * ct;
            let f2 = (ry * ry - rx * rx) * (ct * ct - st * st) + lx * rx * ct + ly * ry * st;
            if f2.abs() < 1e-8 {
                break;
            }
            let step = (f1 / f2).clamp(-0.5, 0.5);
            let candidate = theta - step;
            let cand_d2 = dist_sq(candidate);
            if cand_d2 < best_d2 {
                theta = candidate;
                best_d2 = cand_d2;
            }
            if step.abs() < 1e-6 {
                break;
            }
        }
        (rx * theta.cos(), ry * theta.sin())
    };

    // Transform back to world coordinates
    Point2D::new(
        guide.cx + ex * cos_r - ey * sin_r,
        guide.cy + ex * sin_r + ey * cos_r,
    )
}

pub fn evaluate_bspline(control_pts: &[Point2D], samples: usize) -> Vec<Point2D> {
    let n = control_pts.len();
    if n == 0 || samples == 0 {
        return Vec::new();
    }
    if n == 1 || samples == 1 {
        return vec![control_pts[0]];
    }

    let degree = 3.min(n - 1);
    let knot_count = n + degree + 1;
    let mut knots = vec![0.0_f32; knot_count];
    let interior = knot_count - 2 * (degree + 1);
    for (i, knot) in knots.iter_mut().enumerate() {
        if i <= degree {
            *knot = 0.0;
        } else if i >= n {
            *knot = 1.0;
        } else {
            *knot = (i - degree) as f32 / (interior + 1) as f32;
        }
    }

    let mut out = Vec::with_capacity(samples);
    for s in 0..samples {
        if s == 0 {
            out.push(control_pts[0]);
            continue;
        }
        if s == samples - 1 {
            out.push(control_pts[n - 1]);
            continue;
        }
        let u = s as f32 / (samples - 1) as f32;
        let mut x = 0.0_f32;
        let mut y = 0.0_f32;
        let mut w_sum = 0.0_f32;
        for (i, cp) in control_pts.iter().enumerate() {
            let b = bspline_basis(i, degree, u, &knots);
            x += cp.x * b;
            y += cp.y * b;
            w_sum += b;
        }
        if w_sum > 1e-6 {
            out.push(Point2D::new(x / w_sum, y / w_sum));
        } else {
            out.push(control_pts[n - 1]);
        }
    }
    out
}

fn bspline_basis(i: usize, p: usize, u: f32, knots: &[f32]) -> f32 {
    if p == 0 {
        let low = knots[i];
        let high = knots[i + 1];
        if (u >= low && u < high) || (u == 1.0 && high == 1.0 && low < high) {
            return 1.0;
        }
        return 0.0;
    }

    let denom1 = knots[i + p] - knots[i];
    let term1 = if denom1.abs() > 1e-8 {
        ((u - knots[i]) / denom1) * bspline_basis(i, p - 1, u, knots)
    } else {
        0.0
    };

    let denom2 = knots[i + p + 1] - knots[i + 1];
    let term2 = if denom2.abs() > 1e-8 {
        ((knots[i + p + 1] - u) / denom2) * bspline_basis(i + 1, p - 1, u, knots)
    } else {
        0.0
    };

    term1 + term2
}

fn project_point_to_polyline(pt: Point2D, poly: &[Point2D]) -> Point2D {
    if poly.is_empty() {
        return pt;
    }
    if poly.len() == 1 {
        return poly[0];
    }

    let mut best = poly[0];
    let mut best_d2 = f32::INFINITY;

    for pair in poly.windows(2) {
        let a = pair[0];
        let b = pair[1];
        let abx = b.x - a.x;
        let aby = b.y - a.y;
        let ab_len2 = abx * abx + aby * aby;
        let proj = if ab_len2 <= 1e-8 {
            a
        } else {
            let t = (((pt.x - a.x) * abx + (pt.y - a.y) * aby) / ab_len2).clamp(0.0, 1.0);
            Point2D::new(a.x + abx * t, a.y + aby * t)
        };
        let dx = pt.x - proj.x;
        let dy = pt.y - proj.y;
        let d2 = dx * dx + dy * dy;
        if d2 < best_d2 {
            best_d2 = d2;
            best = proj;
        }
    }

    best
}

pub fn project_point_to_bspline(pt: Point2D, guide: &CurveGuide, samples: usize) -> Point2D {
    if guide.points.is_empty() {
        return pt;
    }
    let poly = evaluate_bspline(&guide.points, samples.max(2));
    project_point_to_polyline(pt, &poly)
}

pub fn get_french_curve_points(
    variant: u8,
    guide: &FrenchCurveGuide,
    samples: usize,
) -> Vec<Point2D> {
    let sample_count = samples.max(48);
    let template_id = match variant {
        1..=3 => variant,
        0 => 1,
        v => ((v - 1) % 3) + 1,
    };

    // Three distinct normalized Burmester-inspired French curve templates
    let local_ctrl: &[Point2D] = match template_id {
        // Template 1: Classic sweeping teardrop spiral
        1 => &[
            Point2D::new(-1.00, 0.40),
            Point2D::new(-0.75, -0.35),
            Point2D::new(-0.15, -0.90),
            Point2D::new(0.55, -0.75),
            Point2D::new(0.95, -0.20),
            Point2D::new(0.75, 0.45),
            Point2D::new(0.20, 0.55),
            Point2D::new(-0.05, 0.20),
        ],
        // Template 2: Tight hyperbolic crescent
        2 => &[
            Point2D::new(-0.95, -0.60),
            Point2D::new(-0.45, -0.15),
            Point2D::new(0.05, 0.35),
            Point2D::new(0.65, 0.70),
            Point2D::new(1.00, 0.25),
            Point2D::new(0.60, -0.25),
            Point2D::new(0.15, -0.55),
        ],
        // Template 3: Double-inflection S-curve hook
        _ => &[
            Point2D::new(-1.00, -0.20),
            Point2D::new(-0.65, -0.75),
            Point2D::new(-0.10, -0.55),
            Point2D::new(0.15, 0.10),
            Point2D::new(0.50, 0.75),
            Point2D::new(0.95, 0.55),
            Point2D::new(0.85, -0.05),
            Point2D::new(0.45, -0.15),
        ],
    };

    let raw = evaluate_bspline(local_ctrl, sample_count);
    let rot = guide.rotation_deg.to_radians();
    let cos_r = rot.cos();
    let sin_r = rot.sin();
    let flip_sign = if guide.flipped { -1.0 } else { 1.0 };

    raw.into_iter()
        .map(|p| {
            let sx = p.x * flip_sign * guide.scale;
            let sy = p.y * guide.scale;
            Point2D::new(
                guide.cx + sx * cos_r - sy * sin_r,
                guide.cy + sx * sin_r + sy * cos_r,
            )
        })
        .collect()
}

pub fn project_point_to_french_curve(pt: Point2D, guide: &FrenchCurveGuide) -> Point2D {
    let variant = ((guide.preset_index % 3) + 1) as u8;
    let poly = get_french_curve_points(variant, guide, 96);
    project_point_to_polyline(pt, &poly)
}

fn project_to_line_through(origin: Point2D, dir: Point2D, target: Point2D) -> Option<Point2D> {
    let len = dir.x.hypot(dir.y);
    if len <= 1e-6 {
        return None;
    }
    let ux = dir.x / len;
    let uy = dir.y / len;
    let t = (target.x - origin.x) * ux + (target.y - origin.y) * uy;
    Some(Point2D::new(origin.x + t * ux, origin.y + t * uy))
}

fn project_to_circle_through_three_points(
    p1: Point2D,
    p2: Point2D,
    p3: Point2D,
    target: Point2D,
) -> Point2D {
    // Compute circumcenter of (p1, p2, p3); if collinear, fall back to line (p1 -> p3)
    let ax = p1.x as f64;
    let ay = p1.y as f64;
    let bx = p2.x as f64;
    let by = p2.y as f64;
    let cx = p3.x as f64;
    let cy = p3.y as f64;

    let d = 2.0 * (ax * (by - cy) + bx * (cy - ay) + cx * (ay - by));
    if d.abs() < 1e-6 {
        return project_to_line_through(
            p2,
            Point2D::new(p3.x - p1.x, p3.y - p1.y),
            target,
        )
        .unwrap_or(target);
    }

    let a2 = ax * ax + ay * ay;
    let b2 = bx * bx + by * by;
    let c2 = cx * cx + cy * cy;

    let ux = (a2 * (by - cy) + b2 * (cy - ay) + c2 * (ay - by)) / d;
    let uy = (a2 * (cx - bx) + b2 * (ax - cx) + c2 * (bx - ax)) / d;
    let radius = ((ax - ux).powi(2) + (ay - uy).powi(2)).sqrt();

    let dx = target.x as f64 - ux;
    let dy = target.y as f64 - uy;
    let dist = dx.hypot(dy);
    if dist < 1e-8 {
        return p2;
    }
    Point2D::new((ux + dx / dist * radius) as f32, (uy + dy / dist * radius) as f32)
}

fn pick_closest_projection(target: Point2D, candidates: &[Point2D]) -> Point2D {
    let mut best = target;
    let mut best_d2 = f32::INFINITY;
    for &c in candidates {
        let dx = target.x - c.x;
        let dy = target.y - c.y;
        let d2 = dx * dx + dy * dy;
        if d2 < best_d2 {
            best_d2 = d2;
            best = c;
        }
    }
    best
}

pub fn project_stroke_to_perspective(
    start_pt: Point2D,
    current_pt: Point2D,
    guide: &PerspectiveGuide,
) -> Point2D {
    if !guide.snap_enabled {
        return current_pt;
    }
    let stroke_len = (current_pt.x - start_pt.x).hypot(current_pt.y - start_pt.y);
    if stroke_len <= 1e-6 {
        return current_pt;
    }

    let mut candidates: Vec<Point2D> = Vec::with_capacity(4);

    match guide.mode {
        PerspectiveMode::OnePoint => {
            if let Some(p) = project_to_line_through(start_pt, Point2D::new(1.0, 0.0), current_pt) {
                candidates.push(p);
            }
            if let Some(p) = project_to_line_through(start_pt, Point2D::new(0.0, 1.0), current_pt) {
                candidates.push(p);
            }
            let vp = guide
                .vanishing_points
                .first()
                .copied()
                .unwrap_or(Point2D::new(start_pt.x, guide.horizon_y));
            if let Some(p) = project_to_line_through(
                start_pt,
                Point2D::new(vp.x - start_pt.x, vp.y - start_pt.y),
                current_pt,
            ) {
                candidates.push(p);
            }
        }
        PerspectiveMode::TwoPoint => {
            if let Some(p) = project_to_line_through(start_pt, Point2D::new(0.0, 1.0), current_pt) {
                candidates.push(p);
            }
            for vp in guide.vanishing_points.iter().take(2) {
                if let Some(p) = project_to_line_through(
                    start_pt,
                    Point2D::new(vp.x - start_pt.x, vp.y - start_pt.y),
                    current_pt,
                ) {
                    candidates.push(p);
                }
            }
        }
        PerspectiveMode::ThreePoint => {
            for vp in guide.vanishing_points.iter().take(3) {
                if let Some(p) = project_to_line_through(
                    start_pt,
                    Point2D::new(vp.x - start_pt.x, vp.y - start_pt.y),
                    current_pt,
                ) {
                    candidates.push(p);
                }
            }
            if candidates.is_empty() {
                if let Some(p) =
                    project_to_line_through(start_pt, Point2D::new(1.0, 0.0), current_pt)
                {
                    candidates.push(p);
                }
                if let Some(p) =
                    project_to_line_through(start_pt, Point2D::new(0.0, 1.0), current_pt)
                {
                    candidates.push(p);
                }
            }
        }
        PerspectiveMode::Fisheye => {
            // 5-point curvilinear perspective: radial line to center + curved horizontal & vertical arcs
            let center = guide
                .vanishing_points
                .first()
                .copied()
                .unwrap_or(Point2D::new(0.0, guide.horizon_y));
            let radius = if guide.vanishing_points.len() >= 2 {
                let p1 = guide.vanishing_points[1];
                (p1.x - center.x).hypot(p1.y - center.y).max(50.0)
            } else {
                300.0
            };

            let left_pole = guide
                .vanishing_points
                .get(1)
                .copied()
                .unwrap_or(Point2D::new(center.x - radius, center.y));
            let right_pole = guide
                .vanishing_points
                .get(2)
                .copied()
                .unwrap_or(Point2D::new(center.x + radius, center.y));
            let top_pole = guide
                .vanishing_points
                .get(3)
                .copied()
                .unwrap_or(Point2D::new(center.x, center.y - radius));
            let bottom_pole = guide
                .vanishing_points
                .get(4)
                .copied()
                .unwrap_or(Point2D::new(center.x, center.y + radius));

            // 1. Radial line toward center vanishing point
            if let Some(p) = project_to_line_through(
                start_pt,
                Point2D::new(center.x - start_pt.x, center.y - start_pt.y),
                current_pt,
            ) {
                candidates.push(p);
            }
            // 2. Curved horizontal arc passing through left_pole, start_pt, right_pole
            candidates.push(project_to_circle_through_three_points(
                left_pole,
                start_pt,
                right_pole,
                current_pt,
            ));
            // 3. Curved vertical arc passing through top_pole, start_pt, bottom_pole
            candidates.push(project_to_circle_through_three_points(
                top_pole,
                start_pt,
                bottom_pole,
                current_pt,
            ));
        }
    }

    if candidates.is_empty() {
        current_pt
    } else {
        pick_closest_projection(current_pt, &candidates)
    }
}

pub fn project_point_with_active_guide(
    start_pt: Point2D,
    current_pt: Point2D,
    guide: &GuideConfig,
) -> Point2D {
    match guide.active {
        GuideType::None => current_pt,
        GuideType::Ruler => project_point_to_ruler(current_pt, &guide.ruler),
        GuideType::Ellipse => project_point_to_ellipse(current_pt, &guide.ellipse),
        GuideType::Curve => project_point_to_bspline(current_pt, &guide.curve, 64),
        GuideType::FrenchCurve => project_point_to_french_curve(current_pt, &guide.french_curve),
        GuideType::Perspective => {
            project_stroke_to_perspective(start_pt, current_pt, &guide.perspective)
        }
    }
}

pub fn generate_draw_style_points(
    style: DrawStyle,
    start: Point2D,
    end: Point2D,
    extra: &[Point2D],
) -> Vec<Point2D> {
    match style {
        DrawStyle::Freehand | DrawStyle::Polyline => {
            let mut pts = Vec::with_capacity(extra.len() + 2);
            pts.push(start);
            pts.extend_from_slice(extra);
            pts.push(end);
            pts
        }
        DrawStyle::Line => vec![start, end],
        DrawStyle::Rectangle => vec![
            start,
            Point2D::new(end.x, start.y),
            end,
            Point2D::new(start.x, end.y),
            start,
        ],
        DrawStyle::Oval => {
            let cx = (start.x + end.x) * 0.5;
            let cy = (start.y + end.y) * 0.5;
            let rx = (end.x - start.x).abs() * 0.5;
            let ry = (end.y - start.y).abs() * 0.5;
            let segments = 64usize;
            let mut pts = Vec::with_capacity(segments + 1);
            for i in 0..=segments {
                let angle = TAU * (i as f32 / segments as f32);
                pts.push(Point2D::new(cx + rx * angle.cos(), cy + ry * angle.sin()));
            }
            pts
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_guide_config_centers_on_canvas() {
        let cfg = create_default_guide_config(800, 600);
        assert_eq!(cfg.active, GuideType::None);
        assert!((cfg.ruler.x - 400.0).abs() < 1e-4);
        assert!((cfg.ruler.y - 300.0).abs() < 1e-4);
        assert!((cfg.ellipse.cx - 400.0).abs() < 1e-4);
        assert!((cfg.ellipse.cy - 300.0).abs() < 1e-4);
        assert_eq!(cfg.curve.points.len(), 4);
        assert_eq!(cfg.perspective.vanishing_points.len(), 1);
    }

    #[test]
    fn snap_angle_snaps_to_15_degree_increments() {
        let snapped = snap_angle(14.0_f32.to_radians(), 15.0);
        assert!((snapped.to_degrees() - 15.0).abs() < 1e-4);

        let snapped_neg = snap_angle((-38.0_f32).to_radians(), 15.0);
        assert!((snapped_neg.to_degrees() - (-45.0)).abs() < 1e-4);

        let snapped_zero = snap_angle(6.0_f32.to_radians(), 15.0);
        assert!(snapped_zero.abs() < 1e-5);
    }

    #[test]
    fn ruler_projection_projects_orthogonally() {
        let ruler = RulerGuide {
            x: 100.0,
            y: 50.0,
            angle_deg: 0.0,
            locked: false,
        };
        let p = project_point_to_ruler(Point2D::new(142.0, 99.0), &ruler);
        assert!((p.x - 142.0).abs() < 1e-4);
        assert!((p.y - 50.0).abs() < 1e-4);

        // 45-degree ruler through origin
        let diag = RulerGuide {
            x: 0.0,
            y: 0.0,
            angle_deg: 45.0,
            locked: false,
        };
        let p2 = project_point_to_ruler(Point2D::new(10.0, 0.0), &diag);
        assert!((p2.x - 5.0).abs() < 1e-4);
        assert!((p2.y - 5.0).abs() < 1e-4);
    }

    #[test]
    fn ellipse_projection_lands_on_perimeter() {
        let ellipse = EllipseGuide {
            cx: 200.0,
            cy: 150.0,
            rx: 100.0,
            ry: 50.0,
            rotation_deg: 30.0,
            locked: false,
        };
        let p = project_point_to_ellipse(Point2D::new(320.0, 190.0), &ellipse);
        // Transform back to local space and verify (x/rx)^2 + (y/ry)^2 == 1
        let rot = ellipse.rotation_deg.to_radians();
        let dx = p.x - ellipse.cx;
        let dy = p.y - ellipse.cy;
        let lx = dx * rot.cos() + dy * rot.sin();
        let ly = -dx * rot.sin() + dy * rot.cos();
        let norm = (lx / ellipse.rx).powi(2) + (ly / ellipse.ry).powi(2);
        assert!((norm - 1.0).abs() < 1e-4, "expected 1.0, got {norm}");
    }

    #[test]
    fn bspline_interpolates_endpoints_and_projects_points() {
        let ctrl = vec![
            Point2D::new(0.0, 0.0),
            Point2D::new(50.0, 100.0),
            Point2D::new(150.0, -50.0),
            Point2D::new(200.0, 0.0),
        ];
        let pts = evaluate_bspline(&ctrl, 40);
        assert_eq!(pts.len(), 40);
        assert!((pts[0].x - 0.0).abs() < 1e-4 && (pts[0].y - 0.0).abs() < 1e-4);
        assert!((pts[39].x - 200.0).abs() < 1e-4 && (pts[39].y - 0.0).abs() < 1e-4);

        let guide = CurveGuide {
            points: ctrl,
            locked: false,
        };
        let proj = project_point_to_bspline(Point2D::new(100.0, 100.0), &guide, 64);
        // Projected point must be closer to the curve than the original far-off query
        assert!(proj.y < 100.0 && proj.x > 0.0 && proj.x < 200.0);
    }

    #[test]
    fn french_curve_has_three_distinct_templates_with_at_least_48_points() {
        let guide = FrenchCurveGuide {
            preset_index: 0,
            cx: 400.0,
            cy: 300.0,
            scale: 120.0,
            rotation_deg: 0.0,
            flipped: false,
            locked: false,
        };
        let t1 = get_french_curve_points(1, &guide, 10);
        let t2 = get_french_curve_points(2, &guide, 64);
        let t3 = get_french_curve_points(3, &guide, 64);

        assert!(t1.len() >= 48);
        assert_eq!(t2.len(), 64);
        assert_eq!(t3.len(), 64);

        // Verify all 3 templates are genuinely distinct
        assert_ne!(t1[10], t2[10]);
        assert_ne!(t2[10], t3[10]);
        assert_ne!(t1[10], t3[10]);

        let proj = project_point_to_french_curve(Point2D::new(400.0, 300.0), &guide);
        assert!(proj.x.is_finite() && proj.y.is_finite());
    }

    #[test]
    fn perspective_1pt_2pt_3pt_and_fisheye_projections() {
        // 1-point: stroke toward VP snaps onto ray to VP
        let p1 = PerspectiveGuide {
            mode: PerspectiveMode::OnePoint,
            horizon_y: 200.0,
            vanishing_points: vec![Point2D::new(400.0, 200.0)],
            grid_density: 12,
            snap_enabled: true,
            locked: false,
        };
        let start = Point2D::new(200.0, 400.0);
        // Direction toward VP (400, 200) is (+200, -200) -> 45 deg up-right
        let out1 = project_stroke_to_perspective(start, Point2D::new(300.0, 290.0), &p1);
        // Must lie on line from (200, 400) to (400, 200): x + y == 600
        assert!((out1.x + out1.y - 600.0).abs() < 1e-3);

        // 2-point: vertical line snaps to vertical
        let p2 = PerspectiveGuide {
            mode: PerspectiveMode::TwoPoint,
            horizon_y: 200.0,
            vanishing_points: vec![Point2D::new(50.0, 200.0), Point2D::new(750.0, 200.0)],
            grid_density: 12,
            snap_enabled: true,
            locked: false,
        };
        let out2 = project_stroke_to_perspective(
            Point2D::new(400.0, 300.0),
            Point2D::new(402.0, 450.0),
            &p2,
        );
        assert!((out2.x - 400.0).abs() < 1e-3);
        assert!((out2.y - 450.0).abs() < 1e-3);

        // 3-point: snaps toward 3rd vertical VP
        let p3 = PerspectiveGuide {
            mode: PerspectiveMode::ThreePoint,
            horizon_y: 200.0,
            vanishing_points: vec![
                Point2D::new(50.0, 200.0),
                Point2D::new(750.0, 200.0),
                Point2D::new(400.0, 900.0),
            ],
            grid_density: 12,
            snap_enabled: true,
            locked: false,
        };
        let out3 = project_stroke_to_perspective(
            Point2D::new(400.0, 300.0),
            Point2D::new(403.0, 450.0),
            &p3,
        );
        assert!((out3.x - 400.0).abs() < 1e-3);

        // Fisheye: horizontal stroke above horizon bows along curved arc through left/right poles
        let pf = PerspectiveGuide {
            mode: PerspectiveMode::Fisheye,
            horizon_y: 300.0,
            vanishing_points: vec![
                Point2D::new(400.0, 300.0),
                Point2D::new(100.0, 300.0),
                Point2D::new(700.0, 300.0),
                Point2D::new(400.0, 0.0),
                Point2D::new(400.0, 600.0),
            ],
            grid_density: 12,
            snap_enabled: true,
            locked: false,
        };
        let out_fe = project_stroke_to_perspective(
            Point2D::new(400.0, 150.0),
            Point2D::new(520.0, 165.0),
            &pf,
        );
        // Curved arc bends downward toward right pole (700, 300), so y > 150
        assert!(out_fe.y > 150.0 && out_fe.x > 400.0);
    }

    #[test]
    fn active_guide_dispatch_and_draw_styles() {
        let mut cfg = create_default_guide_config(400, 400);
        let s = Point2D::new(10.0, 20.0);
        let e = Point2D::new(110.0, 80.0);

        assert_eq!(project_point_with_active_guide(s, e, &cfg), e);

        cfg.active = GuideType::Ruler;
        let on_ruler = project_point_with_active_guide(s, e, &cfg);
        assert!((on_ruler.y - 200.0).abs() < 1e-4);

        let line = generate_draw_style_points(DrawStyle::Line, s, e, &[]);
        assert_eq!(line.len(), 2);

        let rect = generate_draw_style_points(DrawStyle::Rectangle, s, e, &[]);
        assert_eq!(rect.len(), 5);
        assert_eq!(rect[0], rect[4]);

        let oval = generate_draw_style_points(DrawStyle::Oval, s, e, &[]);
        assert!(oval.len() >= 65);
        assert!((oval[0].x - oval.last().unwrap().x).abs() < 1e-3);

        let poly = generate_draw_style_points(
            DrawStyle::Polyline,
            s,
            e,
            &[Point2D::new(50.0, 40.0), Point2D::new(70.0, 90.0)],
        );
        assert_eq!(poly.len(), 4);
    }
}
