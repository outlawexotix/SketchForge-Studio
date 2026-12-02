use serde::{Deserialize, Serialize};

use crate::types::{ColorRgba, PixelBuffer, Point2D, SelectionMask, SelectionMode};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct RectI {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct MarchingAntsEdge {
    pub x1: i32,
    pub y1: i32,
    pub x2: i32,
    pub y2: i32,
}

pub fn create_selection_mask(w: u32, h: u32) -> SelectionMask {
    SelectionMask::new(w, h)
}

pub fn select_all(w: u32, h: u32) -> SelectionMask {
    SelectionMask::new_filled(w, h, 255)
}

pub fn invert_selection(mask: &SelectionMask) -> SelectionMask {
    let mut out = mask.clone();
    out.invert();
    out
}

pub fn has_selection(mask: Option<&SelectionMask>) -> bool {
    matches!(mask, Some(m) if !m.is_empty())
}

pub fn get_selection_bounds(mask: &SelectionMask) -> Option<RectI> {
    let w = mask.width as i32;
    let h = mask.height as i32;
    if w <= 0 || h <= 0 {
        return None;
    }

    let mut min_x = i32::MAX;
    let mut min_y = i32::MAX;
    let mut max_x = i32::MIN;
    let mut max_y = i32::MIN;

    for y in 0..h {
        let row = (y as usize) * (mask.width as usize);
        for x in 0..w {
            if mask.data.get(row + x as usize).copied().unwrap_or(0) > 0 {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }

    if min_x > max_x || min_y > max_y {
        None
    } else {
        Some(RectI {
            x: min_x,
            y: min_y,
            width: max_x - min_x + 1,
            height: max_y - min_y + 1,
        })
    }
}

fn combine_selection_masks(
    existing: Option<&SelectionMask>,
    shape: &SelectionMask,
    mode: SelectionMode,
) -> SelectionMask {
    if mode == SelectionMode::Replace {
        return shape.clone();
    }

    let w = shape.width;
    let h = shape.height;
    let mut out = SelectionMask::new(w, h);

    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let a = existing.map(|m| m.get(x, y)).unwrap_or(0);
            let b = shape.get(x, y);
            let v = match mode {
                SelectionMode::Replace => b,
                SelectionMode::Add => a.max(b),
                SelectionMode::Subtract => a.saturating_sub(b),
                SelectionMode::Intersect => a.min(b),
            };
            out.set(x, y, v);
        }
    }

    out
}

pub fn apply_rect_selection(
    existing: Option<&SelectionMask>,
    w: u32,
    h: u32,
    rect: RectI,
    mode: SelectionMode,
) -> SelectionMask {
    let mut shape = SelectionMask::new(w, h);
    if w > 0 && h > 0 && rect.width != 0 && rect.height != 0 {
        let (x0, x1) = if rect.width >= 0 {
            (rect.x, rect.x.saturating_add(rect.width))
        } else {
            (rect.x.saturating_add(rect.width), rect.x)
        };
        let (y0, y1) = if rect.height >= 0 {
            (rect.y, rect.y.saturating_add(rect.height))
        } else {
            (rect.y.saturating_add(rect.height), rect.y)
        };

        let cx0 = x0.max(0);
        let cx1 = x1.min(w as i32);
        let cy0 = y0.max(0);
        let cy1 = y1.min(h as i32);

        for y in cy0..cy1 {
            for x in cx0..cx1 {
                shape.set(x, y, 255);
            }
        }
    }

    combine_selection_masks(existing, &shape, mode)
}

pub fn apply_polygon_selection(
    existing: Option<&SelectionMask>,
    w: u32,
    h: u32,
    polygon: &[Point2D],
    mode: SelectionMode,
) -> SelectionMask {
    let mut shape = SelectionMask::new(w, h);
    if polygon.len() >= 3 && w > 0 && h > 0 {
        let iw = w as i32;
        let ih = h as i32;

        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for p in polygon {
            min_y = min_y.min(p.y);
            max_y = max_y.max(p.y);
        }

        let y_start = (min_y.floor() as i32).clamp(0, ih - 1);
        let y_end = (max_y.ceil() as i32).clamp(0, ih - 1);
        let mut intersections: Vec<f32> = Vec::with_capacity(polygon.len());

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
                let x1 = ((span[1] - 0.5).floor() as i32).min(iw - 1);
                if x0 > x1 {
                    continue;
                }
                for x in x0..=x1 {
                    shape.set(x, y, 255);
                }
            }
        }
    }

    combine_selection_masks(existing, &shape, mode)
}

#[inline]
fn color_within_tolerance(a: ColorRgba, b: ColorRgba, tolerance: u8) -> bool {
    let tol = tolerance as i32;
    (a.r as i32 - b.r as i32).abs() <= tol
        && (a.g as i32 - b.g as i32).abs() <= tol
        && (a.b as i32 - b.b as i32).abs() <= tol
        && (a.a as i32 - b.a as i32).abs() <= tol
}

pub fn apply_magic_wand_selection(
    existing: Option<&SelectionMask>,
    source: &PixelBuffer,
    x: i32,
    y: i32,
    tolerance: u8,
    mode: SelectionMode,
) -> SelectionMask {
    let w = source.width as i32;
    let h = source.height as i32;
    let mut shape = SelectionMask::new(source.width, source.height);

    if w > 0 && h > 0 && x >= 0 && y >= 0 && x < w && y < h {
        let seed = source.get_pixel(x, y);
        let mut visited = vec![false; (w as usize) * (h as usize)];
        let mut stack: Vec<(i32, i32)> = Vec::with_capacity(256);
        stack.push((x, y));

        let matches = |px: i32, py: i32, visited: &[bool]| -> bool {
            if px < 0 || py < 0 || px >= w || py >= h {
                return false;
            }
            let idx = (py as usize) * (w as usize) + (px as usize);
            if visited[idx] {
                return false;
            }
            color_within_tolerance(source.get_pixel(px, py), seed, tolerance)
        };

        while let Some((sx, sy)) = stack.pop() {
            if !matches(sx, sy, &visited) {
                continue;
            }

            let mut lx = sx;
            while lx > 0 && matches(lx - 1, sy, &visited) {
                lx -= 1;
            }
            let mut rx = sx;
            while rx + 1 < w && matches(rx + 1, sy, &visited) {
                rx += 1;
            }

            let row_offset = (sy as usize) * (w as usize);
            let mut above = false;
            let mut below = false;

            for px in lx..=rx {
                visited[row_offset + px as usize] = true;
                shape.set(px, sy, 255);

                if sy > 0 {
                    let m = matches(px, sy - 1, &visited);
                    if m && !above {
                        stack.push((px, sy - 1));
                        above = true;
                    } else if !m {
                        above = false;
                    }
                }

                if sy + 1 < h {
                    let m = matches(px, sy + 1, &visited);
                    if m && !below {
                        stack.push((px, sy + 1));
                        below = true;
                    } else if !m {
                        below = false;
                    }
                }
            }
        }
    }

    combine_selection_masks(existing, &shape, mode)
}

pub fn extract_marching_ants_edges(mask: &SelectionMask) -> Vec<MarchingAntsEdge> {
    let w = mask.width as i32;
    let h = mask.height as i32;
    let mut edges = Vec::new();

    for y in 0..h {
        for x in 0..w {
            if mask.get(x, y) == 0 {
                continue;
            }
            if mask.get(x, y - 1) == 0 {
                edges.push(MarchingAntsEdge {
                    x1: x,
                    y1: y,
                    x2: x + 1,
                    y2: y,
                });
            }
            if mask.get(x, y + 1) == 0 {
                edges.push(MarchingAntsEdge {
                    x1: x,
                    y1: y + 1,
                    x2: x + 1,
                    y2: y + 1,
                });
            }
            if mask.get(x - 1, y) == 0 {
                edges.push(MarchingAntsEdge {
                    x1: x,
                    y1: y,
                    x2: x,
                    y2: y + 1,
                });
            }
            if mask.get(x + 1, y) == 0 {
                edges.push(MarchingAntsEdge {
                    x1: x + 1,
                    y1: y,
                    x2: x + 1,
                    y2: y + 1,
                });
            }
        }
    }

    edges
}

/// Premultiplied bilinear sampling at pixel-center coordinates `(sx, sy)` where pixel `(0, 0)` is at `(0.0, 0.0)`.
fn sample_bilinear_clamped(src: &PixelBuffer, sx: f32, sy: f32) -> ColorRgba {
    let max_x = (src.width as i32) - 1;
    let max_y = (src.height as i32) - 1;

    let x0 = sx.floor() as i32;
    let y0 = sy.floor() as i32;
    let fx = sx - x0 as f32;
    let fy = sy - y0 as f32;

    let cx0 = x0.clamp(0, max_x);
    let cx1 = (x0 + 1).clamp(0, max_x);
    let cy0 = y0.clamp(0, max_y);
    let cy1 = (y0 + 1).clamp(0, max_y);

    let c00 = src.get_pixel(cx0, cy0);
    let c10 = src.get_pixel(cx1, cy0);
    let c01 = src.get_pixel(cx0, cy1);
    let c11 = src.get_pixel(cx1, cy1);

    let w00 = (1.0 - fx) * (1.0 - fy);
    let w10 = fx * (1.0 - fy);
    let w01 = (1.0 - fx) * fy;
    let w11 = fx * fy;

    let premul = |c: ColorRgba, w: f32| -> [f32; 4] {
        let a = c.a as f32 / 255.0;
        [
            (c.r as f32 / 255.0) * a * w,
            (c.g as f32 / 255.0) * a * w,
            (c.b as f32 / 255.0) * a * w,
            a * w,
        ]
    };

    let p00 = premul(c00, w00);
    let p10 = premul(c10, w10);
    let p01 = premul(c01, w01);
    let p11 = premul(c11, w11);

    let a = (p00[3] + p10[3] + p01[3] + p11[3]).clamp(0.0, 1.0);
    if a <= 1e-6 {
        return ColorRgba::TRANSPARENT;
    }

    let r = ((p00[0] + p10[0] + p01[0] + p11[0]) / a).clamp(0.0, 1.0);
    let g = ((p00[1] + p10[1] + p01[1] + p11[1]) / a).clamp(0.0, 1.0);
    let b = ((p00[2] + p10[2] + p01[2] + p11[2]) / a).clamp(0.0, 1.0);

    ColorRgba::new(
        (r * 255.0).round() as u8,
        (g * 255.0).round() as u8,
        (b * 255.0).round() as u8,
        (a * 255.0).round() as u8,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn transform_pixel_buffer(
    src: &PixelBuffer,
    dx: f32,
    dy: f32,
    scale_x: f32,
    scale_y: f32,
    rotation_rad: f32,
    flip_x: bool,
    flip_y: bool,
    out_w: u32,
    out_h: u32,
) -> PixelBuffer {
    let mut out = PixelBuffer::new(out_w, out_h);
    if out_w == 0
        || out_h == 0
        || src.width == 0
        || src.height == 0
        || scale_x.abs() < 1e-6
        || scale_y.abs() < 1e-6
    {
        return out;
    }

    let sw = src.width as f32;
    let sh = src.height as f32;
    let scx = sw * 0.5;
    let scy = sh * 0.5;
    let ocx = out_w as f32 * 0.5 + dx;
    let ocy = out_h as f32 * 0.5 + dy;

    let cos_r = rotation_rad.cos();
    let sin_r = rotation_rad.sin();
    let inv_sx = 1.0 / (scale_x * if flip_x { -1.0 } else { 1.0 });
    let inv_sy = 1.0 / (scale_y * if flip_y { -1.0 } else { 1.0 });

    for oy in 0..out_h as i32 {
        let ty = (oy as f32 + 0.5) - ocy;
        for ox in 0..out_w as i32 {
            let tx = (ox as f32 + 0.5) - ocx;
            // Inverse rotate
            let rx = tx * cos_r + ty * sin_r;
            let ry = -tx * sin_r + ty * cos_r;
            // Inverse scale + flip -> source coordinates in [0, sw) x [0, sh)
            let ux = rx * inv_sx + scx;
            let uy = ry * inv_sy + scy;

            if ux >= 0.0 && ux < sw && uy >= 0.0 && uy < sh {
                let px = sample_bilinear_clamped(src, ux - 0.5, uy - 0.5);
                out.set_pixel(ox, oy, px);
            }
        }
    }

    out
}

fn quad_has_collinear_triple(quad: &[Point2D; 4]) -> bool {
    const TRIPLES: [(usize, usize, usize); 4] = [(0, 1, 2), (0, 1, 3), (0, 2, 3), (1, 2, 3)];
    for (i, j, k) in TRIPLES {
        let a = quad[i];
        let b = quad[j];
        let c = quad[k];
        let cross = (b.x as f64 - a.x as f64) * (c.y as f64 - a.y as f64)
            - (b.y as f64 - a.y as f64) * (c.x as f64 - a.x as f64);
        if !cross.is_finite() || cross.abs() < 1e-6 {
            return true;
        }
    }
    false
}

/// Solves the 3x3 projective homography `H` mapping `src_quad` -> `dst_quad`
/// using 8x8 Gaussian elimination with partial pivoting (`H[8] = 1.0`).
/// Returns `None` if either quad is collinear or degenerate.
pub fn solve_homography(src_quad: [Point2D; 4], dst_quad: [Point2D; 4]) -> Option<[f64; 9]> {
    if quad_has_collinear_triple(&src_quad) || quad_has_collinear_triple(&dst_quad) {
        return None;
    }

    let mut mat = [[0.0_f64; 9]; 8];
    for i in 0..4 {
        let x = src_quad[i].x as f64;
        let y = src_quad[i].y as f64;
        let u = dst_quad[i].x as f64;
        let v = dst_quad[i].y as f64;

        let r0 = i * 2;
        mat[r0] = [x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y, u];

        let r1 = r0 + 1;
        mat[r1] = [0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y, v];
    }

    // Gauss-Jordan elimination with partial pivoting
    for col in 0..8 {
        let mut pivot_row = col;
        let mut max_val = mat[col][col].abs();
        for (row, rdata) in mat.iter().enumerate().skip(col + 1) {
            let val = rdata[col].abs();
            if val > max_val {
                max_val = val;
                pivot_row = row;
            }
        }

        if !max_val.is_finite() || max_val < 1e-10 {
            return None;
        }

        if pivot_row != col {
            mat.swap(col, pivot_row);
        }

        let pivot = mat[col][col];
        for c in col..9 {
            mat[col][c] /= pivot;
        }

        for r in 0..8 {
            if r == col {
                continue;
            }
            let factor = mat[r][col];
            if factor.abs() < 1e-15 {
                continue;
            }
            for c in col..9 {
                mat[r][c] -= factor * mat[col][c];
            }
        }
    }

    let h = [
        mat[0][8], mat[1][8], mat[2][8], mat[3][8], mat[4][8], mat[5][8], mat[6][8], mat[7][8], 1.0,
    ];

    if h.iter().all(|v| v.is_finite()) {
        Some(h)
    } else {
        None
    }
}

pub fn warp_pixel_buffer_quad(
    src: &PixelBuffer,
    dst_quad: [Point2D; 4],
    out_w: u32,
    out_h: u32,
) -> PixelBuffer {
    let mut out = PixelBuffer::new(out_w, out_h);
    if out_w == 0 || out_h == 0 || src.width == 0 || src.height == 0 {
        return out;
    }

    let sw = src.width as f32;
    let sh = src.height as f32;
    let src_quad = [
        Point2D::new(0.0, 0.0),
        Point2D::new(sw, 0.0),
        Point2D::new(sw, sh),
        Point2D::new(0.0, sh),
    ];

    // Inverse homography: destination pixel -> source pixel
    let Some(h_inv) = solve_homography(dst_quad, src_quad) else {
        return out;
    };

    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for p in &dst_quad {
        min_x = min_x.min(p.x);
        min_y = min_y.min(p.y);
        max_x = max_x.max(p.x);
        max_y = max_y.max(p.y);
    }

    let x0 = (min_x.floor() as i32).clamp(0, out_w as i32 - 1);
    let x1 = (max_x.ceil() as i32).clamp(0, out_w as i32 - 1);
    let y0 = (min_y.floor() as i32).clamp(0, out_h as i32 - 1);
    let y1 = (max_y.ceil() as i32).clamp(0, out_h as i32 - 1);

    let sw64 = src.width as f64;
    let sh64 = src.height as f64;

    for oy in y0..=y1 {
        let y = oy as f64 + 0.5;
        for ox in x0..=x1 {
            let x = ox as f64 + 0.5;
            let w = h_inv[6] * x + h_inv[7] * y + h_inv[8];
            if w.abs() < 1e-10 {
                continue;
            }
            let sx = (h_inv[0] * x + h_inv[1] * y + h_inv[2]) / w;
            let sy = (h_inv[3] * x + h_inv[4] * y + h_inv[5]) / w;

            if sx >= 0.0 && sx < sw64 && sy >= 0.0 && sy < sh64 {
                let px = sample_bilinear_clamped(src, (sx - 0.5) as f32, (sy - 0.5) as f32);
                out.set_pixel(ox, oy, px);
            }
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_helpers_empty_invert_and_bounds() {
        let empty = create_selection_mask(12, 10);
        assert!(!has_selection(Some(&empty)));
        assert!(!has_selection(None));
        assert_eq!(get_selection_bounds(&empty), None);

        let inv = invert_selection(&empty);
        assert!(has_selection(Some(&inv)));
        assert_eq!(
            get_selection_bounds(&inv),
            Some(RectI {
                x: 0,
                y: 0,
                width: 12,
                height: 10
            })
        );

        let all = select_all(12, 10);
        assert_eq!(inv, all);
    }

    #[test]
    fn rect_polygon_and_magic_wand_modes_replace_add_subtract() {
        let r1 = apply_rect_selection(
            None,
            20,
            20,
            RectI {
                x: 2,
                y: 2,
                width: 6,
                height: 6,
            },
            SelectionMode::Replace,
        );
        assert_eq!(
            get_selection_bounds(&r1),
            Some(RectI {
                x: 2,
                y: 2,
                width: 6,
                height: 6
            })
        );

        // Add second rect
        let r_add = apply_rect_selection(
            Some(&r1),
            20,
            20,
            RectI {
                x: 6,
                y: 2,
                width: 6,
                height: 6,
            },
            SelectionMode::Add,
        );
        assert_eq!(
            get_selection_bounds(&r_add),
            Some(RectI {
                x: 2,
                y: 2,
                width: 10,
                height: 6
            })
        );

        // Subtract left half
        let r_sub = apply_rect_selection(
            Some(&r_add),
            20,
            20,
            RectI {
                x: 2,
                y: 2,
                width: 4,
                height: 6,
            },
            SelectionMode::Subtract,
        );
        assert_eq!(
            get_selection_bounds(&r_sub),
            Some(RectI {
                x: 6,
                y: 2,
                width: 6,
                height: 6
            })
        );

        // Polygon selection
        let tri = vec![
            Point2D::new(4.0, 4.0),
            Point2D::new(12.0, 4.0),
            Point2D::new(8.0, 12.0),
        ];
        let poly = apply_polygon_selection(None, 20, 20, &tri, SelectionMode::Replace);
        assert_eq!(poly.get(8, 6), 255);
        assert_eq!(poly.get(1, 1), 0);

        // Magic wand selection with tolerance + Subtract mode
        let mut img = PixelBuffer::new_filled(10, 10, ColorRgba::rgb(50, 50, 50));
        for y in 2..6 {
            for x in 2..6 {
                img.set_pixel(x, y, ColorRgba::rgb(200, 200, 200));
            }
        }
        let wand = apply_magic_wand_selection(None, &img, 3, 3, 5, SelectionMode::Replace);
        assert_eq!(
            get_selection_bounds(&wand),
            Some(RectI {
                x: 2,
                y: 2,
                width: 4,
                height: 4
            })
        );

        let all = select_all(10, 10);
        let punched =
            apply_magic_wand_selection(Some(&all), &img, 3, 3, 5, SelectionMode::Subtract);
        assert_eq!(punched.get(3, 3), 0);
        assert_eq!(punched.get(0, 0), 255);
    }

    #[test]
    fn marching_ants_on_10x10_rect_produces_exact_40_edges() {
        let mask = apply_rect_selection(
            None,
            20,
            20,
            RectI {
                x: 5,
                y: 5,
                width: 10,
                height: 10,
            },
            SelectionMode::Replace,
        );
        let edges = extract_marching_ants_edges(&mask);
        assert_eq!(edges.len(), 40);
    }

    #[test]
    fn affine_transform_identity_translate_and_flip() {
        let mut src = PixelBuffer::new(4, 4);
        let red = ColorRgba::rgb(255, 0, 0);
        let green = ColorRgba::rgb(0, 255, 0);
        src.set_pixel(0, 0, red);
        src.set_pixel(3, 0, green);

        let id = transform_pixel_buffer(&src, 0.0, 0.0, 1.0, 1.0, 0.0, false, false, 4, 4);
        assert_eq!(id.get_pixel(0, 0), red);
        assert_eq!(id.get_pixel(3, 0), green);

        let shifted = transform_pixel_buffer(&src, 2.0, 1.0, 1.0, 1.0, 0.0, false, false, 8, 8);
        // Source center (2, 2) maps to output center (6, 5), so (0, 0) -> (4, 3)
        assert_eq!(shifted.get_pixel(4, 3), red);

        let flipped = transform_pixel_buffer(&src, 0.0, 0.0, 1.0, 1.0, 0.0, true, false, 4, 4);
        assert_eq!(flipped.get_pixel(3, 0), red);
        assert_eq!(flipped.get_pixel(0, 0), green);
    }

    #[test]
    fn homography_identity_trapezoid_warp_and_collinear_safety() {
        // Identity warp preserves buffer verbatim
        let mut src = PixelBuffer::new(8, 8);
        for y in 0..8 {
            for x in 0..8 {
                src.set_pixel(x, y, ColorRgba::rgb((x * 30) as u8, (y * 30) as u8, 128));
            }
        }
        let id_quad = [
            Point2D::new(0.0, 0.0),
            Point2D::new(8.0, 0.0),
            Point2D::new(8.0, 8.0),
            Point2D::new(0.0, 8.0),
        ];
        let h_id = solve_homography(id_quad, id_quad).expect("identity homography must succeed");
        assert!((h_id[0] - 1.0).abs() < 1e-6);
        assert!((h_id[4] - 1.0).abs() < 1e-6);
        assert!((h_id[8] - 1.0).abs() < 1e-6);

        let warped_id = warp_pixel_buffer_quad(&src, id_quad, 8, 8);
        assert_eq!(warped_id, src);

        // Perspective trapezoid warp (top pinched inward)
        let solid = PixelBuffer::new_filled(10, 10, ColorRgba::rgb(255, 120, 40));
        let trap_quad = [
            Point2D::new(6.0, 2.0),
            Point2D::new(14.0, 2.0),
            Point2D::new(18.0, 18.0),
            Point2D::new(2.0, 18.0),
        ];
        let warped_trap = warp_pixel_buffer_quad(&solid, trap_quad, 20, 20);
        // Inside trapezoid center
        assert_eq!(warped_trap.get_pixel(10, 10), ColorRgba::rgb(255, 120, 40));
        // Outside pinched top-left corner
        assert_eq!(warped_trap.get_pixel(2, 2), ColorRgba::TRANSPARENT);
        // Inside wider bottom-left
        assert_eq!(warped_trap.get_pixel(4, 16), ColorRgba::rgb(255, 120, 40));

        // Collinear / degenerate quad returns None safely
        let collinear = [
            Point2D::new(0.0, 0.0),
            Point2D::new(5.0, 0.0),
            Point2D::new(10.0, 0.0),
            Point2D::new(10.0, 10.0),
        ];
        assert!(solve_homography(id_quad, collinear).is_none());
        let deg_out = warp_pixel_buffer_quad(&solid, collinear, 12, 12);
        assert!(deg_out.data.iter().all(|&b| b == 0));
    }
}
