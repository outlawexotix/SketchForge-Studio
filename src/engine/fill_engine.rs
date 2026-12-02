use crate::types::{ColorRgba, GradientPreset, GradientStop, PixelBuffer, Point2D, SelectionMask};

pub fn default_gradient_presets() -> Vec<GradientPreset> {
    vec![
        GradientPreset {
            id: "black-white".to_string(),
            name: "Black to White".to_string(),
            stops: vec![
                GradientStop {
                    position: 0.0,
                    color: ColorRgba::BLACK,
                },
                GradientStop {
                    position: 1.0,
                    color: ColorRgba::WHITE,
                },
            ],
        },
        GradientPreset {
            id: "sunset".to_string(),
            name: "Sunset".to_string(),
            stops: vec![
                GradientStop {
                    position: 0.0,
                    color: ColorRgba::rgb(255, 94, 98),
                },
                GradientStop {
                    position: 0.5,
                    color: ColorRgba::rgb(255, 153, 102),
                },
                GradientStop {
                    position: 1.0,
                    color: ColorRgba::rgb(96, 56, 130),
                },
            ],
        },
        GradientPreset {
            id: "ocean".to_string(),
            name: "Ocean".to_string(),
            stops: vec![
                GradientStop {
                    position: 0.0,
                    color: ColorRgba::rgb(12, 52, 131),
                },
                GradientStop {
                    position: 0.5,
                    color: ColorRgba::rgb(42, 138, 189),
                },
                GradientStop {
                    position: 1.0,
                    color: ColorRgba::rgb(162, 232, 221),
                },
            ],
        },
        GradientPreset {
            id: "forest".to_string(),
            name: "Forest".to_string(),
            stops: vec![
                GradientStop {
                    position: 0.0,
                    color: ColorRgba::rgb(19, 78, 52),
                },
                GradientStop {
                    position: 0.55,
                    color: ColorRgba::rgb(63, 148, 86),
                },
                GradientStop {
                    position: 1.0,
                    color: ColorRgba::rgb(186, 224, 138),
                },
            ],
        },
        GradientPreset {
            id: "neon-cyber".to_string(),
            name: "Neon Cyber".to_string(),
            stops: vec![
                GradientStop {
                    position: 0.0,
                    color: ColorRgba::rgb(255, 0, 153),
                },
                GradientStop {
                    position: 0.5,
                    color: ColorRgba::rgb(73, 50, 240),
                },
                GradientStop {
                    position: 1.0,
                    color: ColorRgba::rgb(0, 242, 254),
                },
            ],
        },
        GradientPreset {
            id: "warm-gold".to_string(),
            name: "Warm Gold".to_string(),
            stops: vec![
                GradientStop {
                    position: 0.0,
                    color: ColorRgba::rgb(122, 74, 15),
                },
                GradientStop {
                    position: 0.5,
                    color: ColorRgba::rgb(232, 178, 56),
                },
                GradientStop {
                    position: 1.0,
                    color: ColorRgba::rgb(255, 243, 196),
                },
            ],
        },
        GradientPreset {
            id: "pastel-dream".to_string(),
            name: "Pastel Dream".to_string(),
            stops: vec![
                GradientStop {
                    position: 0.0,
                    color: ColorRgba::rgb(255, 195, 220),
                },
                GradientStop {
                    position: 0.5,
                    color: ColorRgba::rgb(206, 200, 255),
                },
                GradientStop {
                    position: 1.0,
                    color: ColorRgba::rgb(184, 242, 230),
                },
            ],
        },
        GradientPreset {
            id: "fire".to_string(),
            name: "Fire".to_string(),
            stops: vec![
                GradientStop {
                    position: 0.0,
                    color: ColorRgba::rgb(90, 8, 8),
                },
                GradientStop {
                    position: 0.45,
                    color: ColorRgba::rgb(230, 62, 18),
                },
                GradientStop {
                    position: 0.8,
                    color: ColorRgba::rgb(255, 190, 24),
                },
                GradientStop {
                    position: 1.0,
                    color: ColorRgba::rgb(255, 252, 224),
                },
            ],
        },
        GradientPreset {
            id: "rainbow".to_string(),
            name: "Rainbow Spectrum".to_string(),
            stops: vec![
                GradientStop {
                    position: 0.0,
                    color: ColorRgba::rgb(255, 0, 0),
                },
                GradientStop {
                    position: 0.2,
                    color: ColorRgba::rgb(255, 165, 0),
                },
                GradientStop {
                    position: 0.4,
                    color: ColorRgba::rgb(255, 255, 0),
                },
                GradientStop {
                    position: 0.6,
                    color: ColorRgba::rgb(0, 200, 80),
                },
                GradientStop {
                    position: 0.8,
                    color: ColorRgba::rgb(0, 120, 255),
                },
                GradientStop {
                    position: 1.0,
                    color: ColorRgba::rgb(150, 0, 255),
                },
            ],
        },
        GradientPreset {
            id: "alpha-fade".to_string(),
            name: "Alpha Fade".to_string(),
            stops: vec![
                GradientStop {
                    position: 0.0,
                    color: ColorRgba::new(0, 0, 0, 255),
                },
                GradientStop {
                    position: 1.0,
                    color: ColorRgba::new(0, 0, 0, 0),
                },
            ],
        },
    ]
}

pub fn sample_gradient(stops: &[GradientStop], t: f32) -> ColorRgba {
    if stops.is_empty() {
        return ColorRgba::TRANSPARENT;
    }
    if stops.len() == 1 {
        return stops[0].color;
    }

    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        0.0
    };

    let mut sorted: Vec<&GradientStop> = stops.iter().collect();
    sorted.sort_by(|a, b| a.position.total_cmp(&b.position));

    if t <= sorted[0].position {
        return sorted[0].color;
    }
    let last = sorted[sorted.len() - 1];
    if t >= last.position {
        return last.color;
    }

    for pair in sorted.windows(2) {
        let a = pair[0];
        let b = pair[1];
        if t >= a.position && t <= b.position {
            let span = b.position - a.position;
            let f = if span.abs() < 1e-6 {
                0.0
            } else {
                ((t - a.position) / span).clamp(0.0, 1.0)
            };
            let lerp = |c0: u8, c1: u8| -> u8 {
                (c0 as f32 + (c1 as f32 - c0 as f32) * f)
                    .round()
                    .clamp(0.0, 255.0) as u8
            };
            return ColorRgba::new(
                lerp(a.color.r, b.color.r),
                lerp(a.color.g, b.color.g),
                lerp(a.color.b, b.color.b),
                lerp(a.color.a, b.color.a),
            );
        }
    }

    last.color
}

pub fn reverse_gradient_stops(stops: &[GradientStop]) -> Vec<GradientStop> {
    let mut out: Vec<GradientStop> = stops
        .iter()
        .map(|s| GradientStop {
            position: 1.0 - s.position.clamp(0.0, 1.0),
            color: s.color,
        })
        .collect();
    out.sort_by(|a, b| a.position.total_cmp(&b.position));
    out
}

#[inline]
fn color_within_tolerance(a: ColorRgba, b: ColorRgba, tolerance: u8) -> bool {
    let tol = tolerance as i32;
    (a.r as i32 - b.r as i32).abs() <= tol
        && (a.g as i32 - b.g as i32).abs() <= tol
        && (a.b as i32 - b.b as i32).abs() <= tol
        && (a.a as i32 - b.a as i32).abs() <= tol
}

#[inline]
fn compute_fill_pixel(
    dst: ColorRgba,
    src: ColorRgba,
    opacity: f32,
    preserve_alpha: bool,
    sel_factor: f32,
) -> Option<ColorRgba> {
    if sel_factor <= 0.0 {
        return None;
    }
    let eff_a = (src.a as f32 / 255.0) * opacity.clamp(0.0, 1.0) * sel_factor;
    if eff_a <= 0.0 {
        return None;
    }

    if preserve_alpha {
        if dst.a == 0 {
            return None;
        }
        let inv = 1.0 - eff_a;
        let r = (dst.r as f32 * inv + src.r as f32 * eff_a)
            .round()
            .clamp(0.0, 255.0) as u8;
        let g = (dst.g as f32 * inv + src.g as f32 * eff_a)
            .round()
            .clamp(0.0, 255.0) as u8;
        let b = (dst.b as f32 * inv + src.b as f32 * eff_a)
            .round()
            .clamp(0.0, 255.0) as u8;
        return Some(ColorRgba::new(r, g, b, dst.a));
    }

    let da = dst.a as f32 / 255.0;
    let out_a = eff_a + da * (1.0 - eff_a);
    if out_a <= 1e-6 {
        return Some(ColorRgba::TRANSPARENT);
    }

    let inv_src = 1.0 - eff_a;
    let r = ((src.r as f32 * eff_a + dst.r as f32 * da * inv_src) / out_a)
        .round()
        .clamp(0.0, 255.0) as u8;
    let g = ((src.g as f32 * eff_a + dst.g as f32 * da * inv_src) / out_a)
        .round()
        .clamp(0.0, 255.0) as u8;
    let b = ((src.b as f32 * eff_a + dst.b as f32 * da * inv_src) / out_a)
        .round()
        .clamp(0.0, 255.0) as u8;
    let a = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
    Some(ColorRgba::new(r, g, b, a))
}

#[inline]
fn blend_fill_pixel(
    target: &mut PixelBuffer,
    x: i32,
    y: i32,
    color: ColorRgba,
    opacity: f32,
    preserve_alpha: bool,
    selection: Option<&SelectionMask>,
) -> bool {
    let sel_factor = match selection {
        Some(mask) => mask.get(x, y) as f32 / 255.0,
        None => 1.0,
    };
    let dst = target.get_pixel(x, y);
    if let Some(out) = compute_fill_pixel(dst, color, opacity, preserve_alpha, sel_factor) {
        target.set_pixel(x, y, out);
        true
    } else {
        false
    }
}

#[allow(clippy::too_many_arguments)]
pub fn flood_fill(
    target: &mut PixelBuffer,
    sample_source: &PixelBuffer,
    x: i32,
    y: i32,
    color: ColorRgba,
    tolerance: u8,
    opacity: f32,
    preserve_alpha: bool,
    selection: Option<&SelectionMask>,
) -> usize {
    let w = target.width as i32;
    let h = target.height as i32;
    if w <= 0 || h <= 0 || x < 0 || y < 0 || x >= w || y >= h {
        return 0;
    }

    let seed_sel = match selection {
        Some(mask) => mask.get(x, y) as f32 / 255.0,
        None => 1.0,
    };
    if seed_sel <= 0.0 {
        return 0;
    }

    let seed_color = sample_source.get_pixel(x, y);
    let target_seed = target.get_pixel(x, y);

    // O(1) early exit when seed already matches the resulting fill color and target won't change
    let blended_seed = compute_fill_pixel(target_seed, color, opacity, preserve_alpha, seed_sel);
    match blended_seed {
        None => return 0,
        Some(res) if res == target_seed && seed_color == color => return 0,
        _ => {}
    }

    let mut visited = vec![false; (w as usize) * (h as usize)];
    let mut stack: Vec<(i32, i32)> = Vec::with_capacity(256);
    stack.push((x, y));

    let mut filled = 0usize;

    let can_fill = |px: i32, py: i32, visited: &[bool]| -> bool {
        if px < 0 || py < 0 || px >= w || py >= h {
            return false;
        }
        let idx = (py as usize) * (w as usize) + (px as usize);
        if visited[idx] {
            return false;
        }
        if let Some(mask) = selection {
            if mask.get(px, py) == 0 {
                return false;
            }
        }
        color_within_tolerance(sample_source.get_pixel(px, py), seed_color, tolerance)
    };

    while let Some((sx, sy)) = stack.pop() {
        if !can_fill(sx, sy, &visited) {
            continue;
        }

        // Expand left
        let mut lx = sx;
        while lx > 0 && can_fill(lx - 1, sy, &visited) {
            lx -= 1;
        }

        // Expand right
        let mut rx = sx;
        while rx + 1 < w && can_fill(rx + 1, sy, &visited) {
            rx += 1;
        }

        let row_offset = (sy as usize) * (w as usize);
        let mut above_in_span = false;
        let mut below_in_span = false;

        for px in lx..=rx {
            visited[row_offset + (px as usize)] = true;
            if blend_fill_pixel(target, px, sy, color, opacity, preserve_alpha, selection) {
                filled += 1;
            }

            if sy > 0 {
                let match_above = can_fill(px, sy - 1, &visited);
                if match_above && !above_in_span {
                    stack.push((px, sy - 1));
                    above_in_span = true;
                } else if !match_above {
                    above_in_span = false;
                }
            }

            if sy + 1 < h {
                let match_below = can_fill(px, sy + 1, &visited);
                if match_below && !below_in_span {
                    stack.push((px, sy + 1));
                    below_in_span = true;
                } else if !match_below {
                    below_in_span = false;
                }
            }
        }
    }

    filled
}

pub fn apply_solid_fill(
    target: &mut PixelBuffer,
    color: ColorRgba,
    opacity: f32,
    preserve_alpha: bool,
    selection: Option<&SelectionMask>,
) -> usize {
    let mut filled = 0usize;
    for y in 0..target.height as i32 {
        for x in 0..target.width as i32 {
            if blend_fill_pixel(target, x, y, color, opacity, preserve_alpha, selection) {
                filled += 1;
            }
        }
    }
    filled
}

#[allow(clippy::too_many_arguments)]
pub fn apply_gradient_fill(
    target: &mut PixelBuffer,
    radial: bool,
    start: Point2D,
    end: Point2D,
    stops: &[GradientStop],
    opacity: f32,
    preserve_alpha: bool,
    selection: Option<&SelectionMask>,
) -> usize {
    if stops.is_empty() || target.width == 0 || target.height == 0 {
        return 0;
    }

    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let len_sq = dx * dx + dy * dy;
    let radius = len_sq.sqrt();

    let mut filled = 0usize;
    for y in 0..target.height as i32 {
        let py = y as f32;
        for x in 0..target.width as i32 {
            let px = x as f32;
            let t = if radial {
                if radius <= 1e-6 {
                    0.0
                } else {
                    ((px - start.x).hypot(py - start.y) / radius).clamp(0.0, 1.0)
                }
            } else if len_sq <= 1e-6 {
                0.0
            } else {
                (((px - start.x) * dx + (py - start.y) * dy) / len_sq).clamp(0.0, 1.0)
            };

            let color = sample_gradient(stops, t);
            if blend_fill_pixel(target, x, y, color, opacity, preserve_alpha, selection) {
                filled += 1;
            }
        }
    }
    filled
}

pub fn apply_lasso_fill(
    target: &mut PixelBuffer,
    polygon: &[Point2D],
    color: ColorRgba,
    opacity: f32,
    preserve_alpha: bool,
    selection: Option<&SelectionMask>,
) -> usize {
    if polygon.len() < 3 || target.width == 0 || target.height == 0 {
        return 0;
    }

    let w = target.width as i32;
    let h = target.height as i32;

    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for p in polygon {
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
    }

    let y_start = (min_y.floor() as i32).clamp(0, h - 1);
    let y_end = (max_y.ceil() as i32).clamp(0, h - 1);

    let mut intersections: Vec<f32> = Vec::with_capacity(polygon.len());
    let mut filled = 0usize;

    for y in y_start..=y_end {
        let yf = y as f32 + 0.5;
        intersections.clear();

        let n = polygon.len();
        for i in 0..n {
            let p0 = polygon[i];
            let p1 = polygon[(i + 1) % n];
            if (p0.y <= yf && p1.y > yf) || (p1.y <= yf && p0.y > yf) {
                let t = (yf - p0.y) / (p1.y - p0.y);
                intersections.push(p0.x + t * (p1.x - p0.x));
            }
        }

        if intersections.len() < 2 {
            continue;
        }
        intersections.sort_by(|a, b| a.total_cmp(b));

        for span in intersections.chunks_exact(2) {
            let x0 = ((span[0] - 0.5).ceil() as i32).max(0);
            let x1 = ((span[1] - 0.5).floor() as i32).min(w - 1);
            if x0 > x1 {
                continue;
            }
            for x in x0..=x1 {
                if blend_fill_pixel(target, x, y, color, opacity, preserve_alpha, selection) {
                    filled += 1;
                }
            }
        }
    }

    filled
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gradient_presets_sampling_and_reversal() {
        let presets = default_gradient_presets();
        assert!(presets.len() >= 8);

        let bw = &presets[0].stops;
        assert_eq!(sample_gradient(bw, 0.0), ColorRgba::BLACK);
        assert_eq!(sample_gradient(bw, 1.0), ColorRgba::WHITE);
        let mid = sample_gradient(bw, 0.5);
        assert!((mid.r as i32 - 128).abs() <= 1);
        assert!((mid.g as i32 - 128).abs() <= 1);
        assert!((mid.b as i32 - 128).abs() <= 1);

        let rev = reverse_gradient_stops(bw);
        assert_eq!(sample_gradient(&rev, 0.0), ColorRgba::WHITE);
        assert_eq!(sample_gradient(&rev, 1.0), ColorRgba::BLACK);
    }

    #[test]
    fn flood_fill_respects_tolerance_sample_all_layers_and_o1_matching_exit() {
        // O(1) matching seed exit
        let red = ColorRgba::rgb(255, 0, 0);
        let mut solid = PixelBuffer::new_filled(16, 16, red);
        let sample = solid.clone();
        let count_same = flood_fill(&mut solid, &sample, 4, 4, red, 10, 1.0, false, None);
        assert_eq!(count_same, 0);

        // Tolerance: slightly varied background with a high-contrast wall at x = 8
        let mut buf = PixelBuffer::new_filled(16, 8, ColorRgba::rgb(100, 100, 100));
        buf.set_pixel(2, 2, ColorRgba::rgb(108, 95, 104)); // within tolerance 12
        for y in 0..8 {
            buf.set_pixel(8, y, ColorRgba::rgb(0, 0, 0)); // wall
        }
        let sample_wall = buf.clone();
        let blue = ColorRgba::rgb(0, 0, 255);
        let filled = flood_fill(&mut buf, &sample_wall, 0, 0, blue, 12, 1.0, false, None);
        assert_eq!(filled, 8 * 8);
        assert_eq!(buf.get_pixel(2, 2), blue);
        assert_eq!(buf.get_pixel(8, 0), ColorRgba::rgb(0, 0, 0));
        assert_eq!(buf.get_pixel(10, 4), ColorRgba::rgb(100, 100, 100));

        // Sample-all-layers: sample_source has a wall, target is blank; filling with same color as sample_source still fills target!
        let mut blank_target = PixelBuffer::new(16, 8);
        let filled_from_composite = flood_fill(
            &mut blank_target,
            &sample_wall,
            0,
            0,
            ColorRgba::rgb(100, 100, 100),
            12,
            1.0,
            false,
            None,
        );
        assert_eq!(filled_from_composite, 8 * 8);
        assert_eq!(blank_target.get_pixel(0, 0), ColorRgba::rgb(100, 100, 100));
        assert_eq!(blank_target.get_pixel(10, 4), ColorRgba::TRANSPARENT);
    }

    #[test]
    fn flood_fill_respects_selection_and_preserve_alpha() {
        let mut buf = PixelBuffer::new(8, 8);
        // Only left half (x < 4) has opaque pixels
        for y in 0..8 {
            for x in 0..4 {
                buf.set_pixel(x, y, ColorRgba::new(200, 200, 200, 180));
            }
        }
        // Selection covers y in 2..6
        let mut sel = SelectionMask::new(8, 8);
        for y in 2..6 {
            for x in 0..8 {
                sel.set(x, y, 255);
            }
        }
        let sample = PixelBuffer::new_filled(8, 8, ColorRgba::WHITE);
        let filled = flood_fill(
            &mut buf,
            &sample,
            1,
            3,
            ColorRgba::rgb(255, 0, 0),
            0,
            1.0,
            true,
            Some(&sel),
        );
        // Only the 4x4 region where alpha > 0 AND selection > 0 is modified
        assert_eq!(filled, 16);
        // Alpha preserved at 180
        assert_eq!(buf.get_pixel(1, 3), ColorRgba::new(255, 0, 0, 180));
        // Transparent pixel inside selection stays transparent
        assert_eq!(buf.get_pixel(5, 3), ColorRgba::TRANSPARENT);
        // Opaque pixel outside selection stays untouched
        assert_eq!(buf.get_pixel(1, 0), ColorRgba::new(200, 200, 200, 180));
    }

    #[test]
    fn solid_and_gradient_fills_linear_and_radial() {
        let mut buf = PixelBuffer::new(11, 11);
        let n = apply_solid_fill(&mut buf, ColorRgba::rgb(10, 20, 30), 1.0, false, None);
        assert_eq!(n, 121);
        assert_eq!(buf.get_pixel(5, 5), ColorRgba::rgb(10, 20, 30));

        let stops = vec![
            GradientStop {
                position: 0.0,
                color: ColorRgba::BLACK,
            },
            GradientStop {
                position: 1.0,
                color: ColorRgba::WHITE,
            },
        ];

        // Linear horizontal gradient from x=0 to x=10
        apply_gradient_fill(
            &mut buf,
            false,
            Point2D::new(0.0, 0.0),
            Point2D::new(10.0, 0.0),
            &stops,
            1.0,
            false,
            None,
        );
        assert_eq!(buf.get_pixel(0, 5), ColorRgba::BLACK);
        assert_eq!(buf.get_pixel(10, 5), ColorRgba::WHITE);
        assert!((buf.get_pixel(5, 5).r as i32 - 128).abs() <= 1);

        // Radial gradient from center (5, 5) with radius 5
        apply_gradient_fill(
            &mut buf,
            true,
            Point2D::new(5.0, 5.0),
            Point2D::new(10.0, 5.0),
            &stops,
            1.0,
            false,
            None,
        );
        assert_eq!(buf.get_pixel(5, 5), ColorRgba::BLACK);
        assert_eq!(buf.get_pixel(10, 5), ColorRgba::WHITE);
        assert_eq!(buf.get_pixel(0, 5), ColorRgba::WHITE);
    }

    #[test]
    fn lasso_fill_handles_concave_u_shape_polygon() {
        // Concave U-shape on a 20x20 canvas:
        // Outer bounds [2..18, 2..18], notch cut out at [7..13, 2..12]
        let u_poly = vec![
            Point2D::new(2.0, 2.0),
            Point2D::new(7.0, 2.0),
            Point2D::new(7.0, 12.0),
            Point2D::new(13.0, 12.0),
            Point2D::new(13.0, 2.0),
            Point2D::new(18.0, 2.0),
            Point2D::new(18.0, 18.0),
            Point2D::new(2.0, 18.0),
        ];

        let mut buf = PixelBuffer::new(20, 20);
        let green = ColorRgba::rgb(0, 200, 0);
        let filled = apply_lasso_fill(&mut buf, &u_poly, green, 1.0, false, None);

        // Total area = 16*16 - 6*10 = 256 - 60 = 196 pixels
        assert_eq!(filled, 196);
        // Inside left arm
        assert_eq!(buf.get_pixel(4, 6), green);
        // Inside right arm
        assert_eq!(buf.get_pixel(15, 6), green);
        // Inside bottom bar
        assert_eq!(buf.get_pixel(10, 15), green);
        // Inside concave notch -> MUST remain transparent
        assert_eq!(buf.get_pixel(10, 6), ColorRgba::TRANSPARENT);
        // Outside polygon
        assert_eq!(buf.get_pixel(0, 0), ColorRgba::TRANSPARENT);
    }
}
