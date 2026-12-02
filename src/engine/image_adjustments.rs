use crate::engine::color_engine::{hsl_to_rgb, rgb_to_hsl};
use crate::types::{ColorRgba, ImageAdjustParams, PixelBuffer, SelectionMask};

#[inline]
fn to_u8(v: f32) -> u8 {
    if !v.is_finite() {
        return 0;
    }
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Apply non-destructive color/tonal adjustments to a PixelBuffer, optionally
/// masked by a SelectionMask.
pub fn apply_image_adjustments(
    src: &PixelBuffer,
    params: &ImageAdjustParams,
    selection: Option<&SelectionMask>,
) -> PixelBuffer {
    let mut out = src.clone();
    let w = src.width as i32;
    let h = src.height as i32;

    let contrast_factor = {
        let c = params.contrast.clamp(-100.0, 100.0) * 2.55;
        (259.0 * (c + 255.0)) / (255.0 * (259.0 - c)).max(1.0)
    };
    let brightness_delta = params.brightness.clamp(-100.0, 100.0) / 100.0;
    let r_bal = params.red_balance.clamp(-100.0, 100.0) / 100.0;
    let g_bal = params.green_balance.clamp(-100.0, 100.0) / 100.0;
    let b_bal = params.blue_balance.clamp(-100.0, 100.0) / 100.0;

    for y in 0..h {
        for x in 0..w {
            let sel_w = match selection {
                Some(mask) => mask.get(x, y) as f32 / 255.0,
                None => 1.0,
            };
            if sel_w <= 0.0 {
                continue;
            }

            let px = src.get_pixel(x, y);
            if px.a == 0 {
                continue;
            }

            let mut r = px.r;
            let mut g = px.g;
            let mut b = px.b;

            // 1. Grayscale
            if params.grayscale {
                let lum = (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32)
                    .clamp(0.0, 255.0)
                    .round() as u8;
                r = lum;
                g = lum;
                b = lum;
            }

            // 2. Colorize or HSL shift
            if params.colorize {
                let lum = (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) / 255.0;
                let target_h = params.hue_shift.rem_euclid(360.0);
                let target_s = if params.saturation > 0.0 {
                    (params.saturation / 100.0).clamp(0.0, 1.0)
                } else {
                    0.5
                };
                let target_l = (lum + params.lightness / 100.0).clamp(0.0, 1.0);
                let (cr, cg, cb) = hsl_to_rgb(target_h, target_s, target_l);
                r = cr;
                g = cg;
                b = cb;
            } else if params.hue_shift.abs() > 1e-4
                || params.saturation.abs() > 1e-4
                || params.lightness.abs() > 1e-4
            {
                let (h_deg, s, l) = rgb_to_hsl(r, g, b);
                let nh = (h_deg + params.hue_shift).rem_euclid(360.0);
                let ns = (s + params.saturation / 100.0).clamp(0.0, 1.0);
                let nl = (l + params.lightness / 100.0).clamp(0.0, 1.0);
                let (hr, hg, hb) = hsl_to_rgb(nh, ns, nl);
                r = hr;
                g = hg;
                b = hb;
            }

            // 3. Brightness, Contrast & RGB Color Balance
            let mut rf = r as f32 / 255.0;
            let mut gf = g as f32 / 255.0;
            let mut bf = b as f32 / 255.0;

            if params.brightness.abs() > 1e-4 {
                rf += brightness_delta;
                gf += brightness_delta;
                bf += brightness_delta;
            }
            if params.contrast.abs() > 1e-4 {
                rf = (rf - 0.5) * contrast_factor + 0.5;
                gf = (gf - 0.5) * contrast_factor + 0.5;
                bf = (bf - 0.5) * contrast_factor + 0.5;
            }
            if r_bal.abs() > 1e-4 {
                rf += r_bal;
            }
            if g_bal.abs() > 1e-4 {
                gf += g_bal;
            }
            if b_bal.abs() > 1e-4 {
                bf += b_bal;
            }

            rf = rf.clamp(0.0, 1.0);
            gf = gf.clamp(0.0, 1.0);
            bf = bf.clamp(0.0, 1.0);

            // 4. Invert
            if params.invert {
                rf = 1.0 - rf;
                gf = 1.0 - gf;
                bf = 1.0 - bf;
            }

            // Blend with original by selection weight
            let orig_r = px.r as f32 / 255.0;
            let orig_g = px.g as f32 / 255.0;
            let orig_b = px.b as f32 / 255.0;

            let out_r = to_u8(orig_r * (1.0 - sel_w) + rf * sel_w);
            let out_g = to_u8(orig_g * (1.0 - sel_w) + gf * sel_w);
            let out_b = to_u8(orig_b * (1.0 - sel_w) + bf * sel_w);

            out.set_pixel(x, y, ColorRgba::new(out_r, out_g, out_b, px.a));
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adjustments_invert_grayscale_brightness_and_selection_mask() {
        let mut src = PixelBuffer::new_filled(4, 2, ColorRgba::rgb(200, 100, 50));
        src.set_pixel(0, 0, ColorRgba::rgb(255, 0, 0));

        // Invert
        let inv = apply_image_adjustments(
            &src,
            &ImageAdjustParams {
                invert: true,
                ..Default::default()
            },
            None,
        );
        assert_eq!(inv.get_pixel(0, 0), ColorRgba::rgb(0, 255, 255));
        assert_eq!(inv.get_pixel(1, 0), ColorRgba::rgb(55, 155, 205));

        // Grayscale
        let gray = apply_image_adjustments(
            &src,
            &ImageAdjustParams {
                grayscale: true,
                ..Default::default()
            },
            None,
        );
        let gpx = gray.get_pixel(1, 0);
        assert_eq!(gpx.r, gpx.g);
        assert_eq!(gpx.g, gpx.b);

        // Selection mask restricts adjustment
        let mut sel = SelectionMask::new(4, 2);
        sel.set(0, 0, 255);
        let masked = apply_image_adjustments(
            &src,
            &ImageAdjustParams {
                invert: true,
                ..Default::default()
            },
            Some(&sel),
        );
        assert_eq!(masked.get_pixel(0, 0), ColorRgba::rgb(0, 255, 255));
        assert_eq!(masked.get_pixel(1, 0), ColorRgba::rgb(200, 100, 50));
    }

    #[test]
    fn colorize_turns_grayscale_into_saturated_hue() {
        let gray = PixelBuffer::new_filled(4, 4, ColorRgba::rgb(128, 128, 128));
        let colored = apply_image_adjustments(
            &gray,
            &ImageAdjustParams {
                hue_shift: 210.0,
                saturation: 80.0,
                colorize: true,
                ..Default::default()
            },
            None,
        );
        let px = colored.get_pixel(2, 2);
        assert!(px.b > px.r + 60, "Expected blue-tinted colorize, got {:?}", px);
    }

    #[test]
    fn remove_background_border_flood_preserves_interior_white_and_clears_backdrop() {
        // White backdrop, red ring subject, white eye inside the ring
        let mut src = PixelBuffer::new_filled(24, 24, ColorRgba::WHITE);
        for y in 4..20 {
            for x in 4..20 {
                src.set_pixel(x, y, ColorRgba::rgb(210, 35, 45));
            }
        }
        for y in 9..15 {
            for x in 9..15 {
                src.set_pixel(x, y, ColorRgba::WHITE);
            }
        }
        let out = remove_background(&src, &RemoveBackgroundParams::default());
        assert_eq!(out.get_pixel(0, 0).a, 0, "Outer backdrop must be removed");
        assert_eq!(out.get_pixel(6, 6).a, 255, "Red subject must remain opaque");
        assert_eq!(
            out.get_pixel(12, 12).a,
            255,
            "Enclosed interior white must be protected by BorderFlood"
        );
    }

    #[test]
    fn remove_background_global_color_and_white_paper_modes_work() {
        let mut src = PixelBuffer::new_filled(16, 16, ColorRgba::rgb(0, 220, 40));
        for y in 4..12 {
            for x in 4..12 {
                src.set_pixel(x, y, ColorRgba::rgb(40, 40, 200));
            }
        }
        // Hole of green inside the blue square
        src.set_pixel(8, 8, ColorRgba::rgb(0, 220, 40));

        let global = remove_background(
            &src,
            &RemoveBackgroundParams {
                mode: RemoveBgMode::GlobalColor,
                auto_detect_border: true,
                tolerance: 30.0,
                softness: 8.0,
                ..Default::default()
            },
        );
        assert_eq!(global.get_pixel(1, 1).a, 0);
        assert_eq!(global.get_pixel(8, 8).a, 0, "GlobalColor should clear enclosed green hole");
        assert_eq!(global.get_pixel(5, 5).a, 255);

        let mut ink = PixelBuffer::new_filled(12, 12, ColorRgba::WHITE);
        ink.set_pixel(6, 6, ColorRgba::rgb(12, 12, 12));
        let paper = remove_background(
            &ink,
            &RemoveBackgroundParams {
                mode: RemoveBgMode::WhitePaper,
                tolerance: 25.0,
                softness: 20.0,
                ..Default::default()
            },
        );
        assert_eq!(paper.get_pixel(0, 0).a, 0);
        assert!(paper.get_pixel(6, 6).a > 230);
    }

    #[test]
    fn remove_background_protects_bottom_touching_portrait_and_centered_imports() {
        // 32x32 canvas with a centered 20x20 imported photo surrounded by transparent padding
        // Inside the photo: light blue sky backdrop + dark red portrait torso touching the bottom edge
        let mut src = PixelBuffer::new(32, 32);
        let sky = ColorRgba::rgb(175, 210, 240);
        let torso = ColorRgba::rgb(120, 35, 45);
        for y in 6..26 {
            for x in 6..26 {
                src.set_pixel(x, y, sky);
            }
        }
        // Head + torso touching bottom edge (y = 25)
        for y in 12..26 {
            for x in 11..21 {
                src.set_pixel(x, y, torso);
            }
        }

        let out = remove_background(&src, &RemoveBackgroundParams::default());
        assert_eq!(out.get_pixel(7, 7).a, 0, "Upper-left sky inside imported bounds must be removed");
        assert_eq!(out.get_pixel(24, 7).a, 0, "Upper-right sky inside imported bounds must be removed");
        assert_eq!(out.get_pixel(16, 18).a, 255, "Portrait center must stay intact");
        assert_eq!(
            out.get_pixel(16, 25).a,
            255,
            "Portrait torso touching bottom edge must NOT be removed"
        );
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RemoveBgMode {
    #[default]
    BorderFlood,
    SubjectSalience,
    GlobalColor,
    WhitePaper,
}

impl RemoveBgMode {
    pub const ALL: [Self; 4] = [
        Self::BorderFlood,
        Self::SubjectSalience,
        Self::GlobalColor,
        Self::WhitePaper,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::BorderFlood => "Smart Edge Flood (Clean Backdrops)",
            Self::SubjectSalience => "Smart Subject Cutout (Complex Photos)",
            Self::GlobalColor => "Global Color Key (Logos & Chroma)",
            Self::WhitePaper => "White Paper to Alpha (Line Art)",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RemoveBackgroundParams {
    pub mode: RemoveBgMode,
    pub auto_detect_border: bool,
    pub key_color: ColorRgba,
    pub tolerance: f32,
    pub softness: f32,
    pub choke: i32,
    pub defringe: f32,
    pub invert_mask: bool,
    /// Optional painted scribbles: `1` = Keep Subject (Green), `2` = Remove Background (Red), `0` = Unmarked.
    pub guide_strokes: Vec<u8>,
}

impl Default for RemoveBackgroundParams {
    fn default() -> Self {
        Self {
            mode: RemoveBgMode::BorderFlood,
            auto_detect_border: true,
            key_color: ColorRgba::WHITE,
            tolerance: 24.0,
            softness: 10.0,
            choke: 0,
            defringe: 0.45,
            invert_mask: false,
            guide_strokes: Vec::new(),
        }
    }
}

#[inline]
fn perceptual_rgb_dist(a: ColorRgba, b: ColorRgba) -> f32 {
    let dr = a.r as f32 - b.r as f32;
    let dg = a.g as f32 - b.g as f32;
    let db = a.b as f32 - b.b as f32;
    ((2.0 * dr * dr + 4.0 * dg * dg + 3.0 * db * db) / 9.0).sqrt()
}

/// Finds the tight bounding box `(min_x, min_y, max_x, max_y)` of opaque pixels (`a > 16`).
fn opaque_content_bounds(src: &PixelBuffer) -> Option<(usize, usize, usize, usize)> {
    let w = src.width as usize;
    let h = src.height as usize;
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0usize;
    let mut max_y = 0usize;
    let mut found = false;
    for y in 0..h {
        for x in 0..w {
            if src.get_pixel(x as i32, y as i32).a > 16 {
                found = true;
                if x < min_x {
                    min_x = x;
                }
                if x > max_x {
                    max_x = x;
                }
                if y < min_y {
                    min_y = y;
                }
                if y > max_y {
                    max_y = y;
                }
            }
        }
    }
    found.then_some((min_x, min_y, max_x, max_y))
}

fn cluster_colors(samples: &[(ColorRgba, usize)], radius: f32, max_clusters: usize) -> Vec<(ColorRgba, usize)> {
    let mut clusters: Vec<(f32, f32, f32, usize)> = Vec::new();
    for &(s, weight) in samples {
        let mut matched = false;
        for c in &mut clusters {
            let avg = ColorRgba::rgb(
                (c.0 / c.3 as f32).round() as u8,
                (c.1 / c.3 as f32).round() as u8,
                (c.2 / c.3 as f32).round() as u8,
            );
            if perceptual_rgb_dist(s, avg) <= radius {
                c.0 += s.r as f32 * weight as f32;
                c.1 += s.g as f32 * weight as f32;
                c.2 += s.b as f32 * weight as f32;
                c.3 += weight;
                matched = true;
                break;
            }
        }
        if !matched && clusters.len() < 16 {
            clusters.push((
                s.r as f32 * weight as f32,
                s.g as f32 * weight as f32,
                s.b as f32 * weight as f32,
                weight,
            ));
        }
    }
    clusters.sort_by(|a, b| b.3.cmp(&a.3));
    clusters
        .into_iter()
        .take(max_clusters)
        .map(|c| {
            (
                ColorRgba::rgb(
                    (c.0 / c.3 as f32).round() as u8,
                    (c.1 / c.3 as f32).round() as u8,
                    (c.2 / c.3 as f32).round() as u8,
                ),
                c.3,
            )
        })
        .collect()
}

fn detect_center_subject_colors(
    src: &PixelBuffer,
    bounds: (usize, usize, usize, usize),
) -> Vec<ColorRgba> {
    let (min_x, min_y, max_x, max_y) = bounds;
    let bw = max_x.saturating_sub(min_x) + 1;
    let bh = max_y.saturating_sub(min_y) + 1;
    let x0 = min_x + bw * 30 / 100;
    let x1 = (min_x + bw * 70 / 100).max(x0 + 1).min(max_x + 1);
    let y0 = min_y + bh * 25 / 100;
    let y1 = (min_y + bh * 75 / 100).max(y0 + 1).min(max_y + 1);
    let step_x = ((x1 - x0) / 16).max(1);
    let step_y = ((y1 - y0) / 16).max(1);

    let mut samples = Vec::new();
    for y in (y0..y1).step_by(step_y) {
        for x in (x0..x1).step_by(step_x) {
            let px = src.get_pixel(x as i32, y as i32);
            if px.a > 24 {
                samples.push((px, 1));
            }
        }
    }
    cluster_colors(&samples, 22.0, 5)
        .into_iter()
        .map(|(c, _)| c)
        .collect()
}

/// Samples the upper perimeter & corners of the **actual opaque image bounding box**
/// (ignoring empty transparent canvas padding and avoiding the bottom-center where
/// portrait/product subjects usually touch the edge).
pub fn detect_border_background_colors(src: &PixelBuffer) -> Vec<ColorRgba> {
    let Some((min_x, min_y, max_x, max_y)) = opaque_content_bounds(src) else {
        return vec![ColorRgba::WHITE];
    };
    let bw = max_x.saturating_sub(min_x) + 1;
    let bh = max_y.saturating_sub(min_y) + 1;
    let step_x = (bw / 36).max(1);
    let step_y = (bh / 36).max(1);

    let mut samples: Vec<(ColorRgba, usize)> = Vec::new();

    // Top edge (weight 2)
    for x in (min_x..=max_x).step_by(step_x) {
        let px = src.get_pixel(x as i32, min_y as i32);
        if px.a > 24 {
            samples.push((px, 2));
        }
    }
    // Upper 70% of left & right edges (weight 2) — avoids bottom-touching subjects
    let side_max_y = min_y + (bh * 70 / 100).max(1).min(bh - 1);
    for y in (min_y..=side_max_y).step_by(step_y) {
        let left = src.get_pixel(min_x as i32, y as i32);
        if left.a > 24 {
            samples.push((left, 2));
        }
        let right = src.get_pixel(max_x as i32, y as i32);
        if right.a > 24 {
            samples.push((right, 2));
        }
    }
    // Strong weight on exact top-left and top-right corners (weight 5)
    for (cx, cy) in [(min_x, min_y), (max_x, min_y)] {
        let px = src.get_pixel(cx as i32, cy as i32);
        if px.a > 24 {
            samples.push((px, 5));
        }
    }
    // Mild weight on bottom-left and bottom-right corners only (weight 1)
    for (cx, cy) in [(min_x, max_y), (max_x, max_y)] {
        let px = src.get_pixel(cx as i32, cy as i32);
        if px.a > 24 {
            samples.push((px, 1));
        }
    }

    if samples.is_empty() {
        return vec![ColorRgba::WHITE];
    }

    let clusters = cluster_colors(&samples, 18.0, 3);
    if clusters.is_empty() {
        return vec![ColorRgba::WHITE];
    }

    // Keep the dominant background cluster, plus at most 1 secondary cluster if it represents
    // >= 22% of the perimeter (handles gentle gradients without accidentally grabbing subject colors).
    let total_w: usize = clusters.iter().map(|c| c.1).sum();
    let mut out = vec![clusters[0].0];
    if let Some(&(sec_col, sec_w)) = clusters.get(1) {
        if sec_w * 100 >= total_w * 22 {
            out.push(sec_col);
        }
    }
    out
}

/// Removes the background from `src` according to `params`, returning a new RGBA `PixelBuffer`
/// with clean transparent background, smooth edge feathering, optional choke, and color defringing.
pub fn remove_background(src: &PixelBuffer, params: &RemoveBackgroundParams) -> PixelBuffer {
    let w = src.width as usize;
    let h = src.height as usize;
    if w == 0 || h == 0 {
        return PixelBuffer::new(src.width, src.height);
    }

    let Some(bounds) = opaque_content_bounds(src) else {
        return PixelBuffer::new(src.width, src.height);
    };
    let (min_x, min_y, max_x, max_y) = bounds;

    let tol = params.tolerance.clamp(1.0, 180.0);
    let soft = params.softness.clamp(0.0, 80.0);
    let max_dist = tol + soft;
    let bg_colors = if params.auto_detect_border {
        detect_border_background_colors(src)
    } else {
        vec![params.key_color]
    };

    let nearest_bg = |px: ColorRgba| -> (f32, ColorRgba) {
        let mut best_d = f32::MAX;
        let mut best_c = bg_colors[0];
        for &c in &bg_colors {
            let d = perceptual_rgb_dist(px, c);
            if d < best_d {
                best_d = d;
                best_c = c;
            }
        }
        (best_d, best_c)
    };

    // Foreground retention mask in [0.0, 1.0] (1.0 = keep subject, 0.0 = remove background)
    let mut keep = vec![1.0_f32; w * h];
    let mut nearest_bg_col = vec![bg_colors[0]; w * h];

    // Transparent padding outside content stays 0.0
    for y in 0..h {
        for x in 0..w {
            if src.get_pixel(x as i32, y as i32).a == 0 {
                keep[y * w + x] = 0.0;
            }
        }
    }

    match params.mode {
        RemoveBgMode::WhitePaper => {
            let white_thresh = (255.0 - tol).clamp(10.0, 254.0);
            let low_thresh = (white_thresh - soft.max(1.0)).clamp(0.0, white_thresh - 1.0);
            for y in min_y..=max_y {
                for x in min_x..=max_x {
                    let idx = y * w + x;
                    let px = src.get_pixel(x as i32, y as i32);
                    if px.a == 0 {
                        keep[idx] = 0.0;
                        continue;
                    }
                    let luma = 0.299 * px.r as f32 + 0.587 * px.g as f32 + 0.114 * px.b as f32;
                    let max_c = px.r.max(px.g).max(px.b) as f32;
                    let min_c = px.r.min(px.g).min(px.b) as f32;
                    let chroma = max_c - min_c;
                    let effective_luma = (luma - chroma * 0.55).clamp(0.0, 255.0);
                    let k = if effective_luma >= white_thresh {
                        0.0
                    } else if effective_luma <= low_thresh {
                        1.0
                    } else {
                        let t = (white_thresh - effective_luma) / (white_thresh - low_thresh);
                        t * t * (3.0 - 2.0 * t)
                    };
                    keep[idx] = k;
                    nearest_bg_col[idx] = ColorRgba::WHITE;
                }
            }
        }
        RemoveBgMode::GlobalColor => {
            for y in min_y..=max_y {
                for x in min_x..=max_x {
                    let idx = y * w + x;
                    let px = src.get_pixel(x as i32, y as i32);
                    if px.a == 0 {
                        keep[idx] = 0.0;
                        continue;
                    }
                    let (d, bg_c) = nearest_bg(px);
                    nearest_bg_col[idx] = bg_c;
                    keep[idx] = if d <= tol {
                        0.0
                    } else if d >= max_dist || soft <= 0.01 {
                        1.0
                    } else {
                        let t = (d - tol) / soft;
                        t * t * (3.0 - 2.0 * t)
                    };
                }
            }
        }
        RemoveBgMode::BorderFlood => {
            let mut visited = vec![false; w * h];
            let mut queue: Vec<(usize, usize)> = Vec::with_capacity((w + h) * 4);
            let step_barrier = (tol * 0.9 + 12.0).clamp(16.0, 95.0);

            let mut try_seed = |x: usize, y: usize| {
                let idx = y * w + x;
                if visited[idx] {
                    return;
                }
                let px = src.get_pixel(x as i32, y as i32);
                if px.a <= 8 {
                    return;
                }
                let (d, bg_c) = nearest_bg(px);
                nearest_bg_col[idx] = bg_c;
                if d <= max_dist {
                    visited[idx] = true;
                    queue.push((x, y));
                }
            };

            // Seed strictly from the opaque image's perimeter (top, left, right, bottom)
            for x in min_x..=max_x {
                try_seed(x, min_y);
                try_seed(x, max_y);
            }
            for y in min_y..=max_y {
                try_seed(min_x, y);
                try_seed(max_x, y);
            }

            let mut head = 0usize;
            while head < queue.len() {
                let (cx, cy) = queue[head];
                head += 1;
                let c_idx = cy * w + cx;
                let c_px = src.get_pixel(cx as i32, cy as i32);
                let (d, bg_c) = nearest_bg(c_px);
                nearest_bg_col[c_idx] = bg_c;

                keep[c_idx] = if d <= tol {
                    0.0
                } else if soft <= 0.01 || d >= max_dist {
                    1.0
                } else {
                    let t = (d - tol) / soft;
                    t * t * (3.0 - 2.0 * t)
                };

                // Stop expanding once we hit the subject boundary
                if keep[c_idx] > 0.55 {
                    continue;
                }

                let neighbors = [
                    (cx.wrapping_sub(1), cy, cx > min_x),
                    (cx + 1, cy, cx < max_x),
                    (cx, cy.wrapping_sub(1), cy > min_y),
                    (cx, cy + 1, cy < max_y),
                ];
                for (nx, ny, valid) in neighbors {
                    if !valid {
                        continue;
                    }
                    let n_idx = ny * w + nx;
                    if visited[n_idx] {
                        continue;
                    }
                    let n_px = src.get_pixel(nx as i32, ny as i32);
                    if n_px.a <= 8 {
                        continue;
                    }
                    let (nd, n_bg) = nearest_bg(n_px);
                    let local_jump = perceptual_rgb_dist(c_px, n_px);
                    nearest_bg_col[n_idx] = n_bg;
                    if nd <= max_dist && local_jump <= step_barrier {
                        visited[n_idx] = true;
                        queue.push((nx, ny));
                    }
                }
            }
        }
        RemoveBgMode::SubjectSalience => {
            // Compare background border model vs center subject model with spatial center prior,
            // then flood-remove only border-connected background pixels so the subject stays solid.
            let fg_colors = detect_center_subject_colors(src, bounds);
            let bw = (max_x - min_x + 1) as f32;
            let bh = (max_y - min_y + 1) as f32;
            let cx_mid = min_x as f32 + bw * 0.5;
            let cy_mid = min_y as f32 + bh * 0.55;

            let mut bg_prob = vec![0.0_f32; w * h];
            for y in min_y..=max_y {
                for x in min_x..=max_x {
                    let idx = y * w + x;
                    let px = src.get_pixel(x as i32, y as i32);
                    if px.a <= 8 {
                        bg_prob[idx] = 1.0;
                        continue;
                    }
                    let (d_bg, bg_c) = nearest_bg(px);
                    nearest_bg_col[idx] = bg_c;
                    let d_fg = fg_colors
                        .iter()
                        .map(|&fc| perceptual_rgb_dist(px, fc))
                        .fold(f32::MAX, f32::min);

                    // Elliptical distance from center (0 at center, ~1 at edges)
                    let nx = (x as f32 - cx_mid) / (bw * 0.5).max(1.0);
                    let ny = (y as f32 - cy_mid) / (bh * 0.55).max(1.0);
                    let edge_bias = ((nx * nx + ny * ny).sqrt() - 0.55).clamp(-0.4, 0.8) * 18.0;

                    // Higher score => more likely background
                    let bg_score = (d_fg - d_bg) + edge_bias + (tol - 24.0) * 1.1;
                    let soft_w = soft.max(6.0);
                    bg_prob[idx] = ((bg_score + soft_w) / (2.0 * soft_w)).clamp(0.0, 1.0);
                }
            }

            // Flood-fill from bounding-box perimeter through pixels with bg_prob >= 0.45
            let mut visited = vec![false; w * h];
            let mut queue: Vec<(usize, usize)> = Vec::with_capacity((w + h) * 4);
            let mut seed = |x: usize, y: usize| {
                let idx = y * w + x;
                if !visited[idx] && bg_prob[idx] >= 0.45 {
                    visited[idx] = true;
                    queue.push((x, y));
                }
            };
            for x in min_x..=max_x {
                seed(x, min_y);
                seed(x, max_y);
            }
            for y in min_y..=max_y {
                seed(min_x, y);
                seed(max_x, y);
            }

            let mut head = 0usize;
            while head < queue.len() {
                let (cx, cy) = queue[head];
                head += 1;
                let idx = cy * w + cx;
                let p = bg_prob[idx];
                keep[idx] = if p >= 0.72 {
                    0.0
                } else {
                    ((0.72 - p) / 0.27).clamp(0.0, 1.0)
                };
                if keep[idx] > 0.55 {
                    continue;
                }
                for (nx, ny, valid) in [
                    (cx.wrapping_sub(1), cy, cx > min_x),
                    (cx + 1, cy, cx < max_x),
                    (cx, cy.wrapping_sub(1), cy > min_y),
                    (cx, cy + 1, cy < max_y),
                ] {
                    if valid {
                        let n_idx = ny * w + nx;
                        if !visited[n_idx] && bg_prob[n_idx] >= 0.45 {
                            visited[n_idx] = true;
                            queue.push((nx, ny));
                        }
                    }
                }
            }
        }
    }

    if params.invert_mask {
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let idx = y * w + x;
                if src.get_pixel(x as i32, y as i32).a > 0 {
                    keep[idx] = 1.0 - keep[idx];
                }
            }
        }
    }

    // Apply interactive brush-guided Keep (1) / Remove (2) scribbles as hard foreground/background overrides
    if params.guide_strokes.len() == w * h {
        for idx in 0..(w * h) {
            match params.guide_strokes[idx] {
                1 => keep[idx] = 1.0,
                2 => keep[idx] = 0.0,
                _ => {}
            }
        }
    }

    // Optional edge choke (positive = shrink foreground / eat fringe; negative = expand)
    if params.choke != 0 {
        let passes = params.choke.unsigned_abs().min(4) as usize;
        let erode = params.choke > 0;
        let mut cur = keep;
        for _ in 0..passes {
            let mut next = cur.clone();
            for y in min_y..=max_y {
                for x in min_x..=max_x {
                    let mut val = cur[y * w + x];
                    for dy in -1_i32..=1 {
                        for dx in -1_i32..=1 {
                            let nx = (x as i32 + dx).clamp(min_x as i32, max_x as i32) as usize;
                            let ny = (y as i32 + dy).clamp(min_y as i32, max_y as i32) as usize;
                            let nv = cur[ny * w + nx];
                            val = if erode { val.min(nv) } else { val.max(nv) };
                        }
                    }
                    next[y * w + x] = val;
                }
            }
            cur = next;
        }
        keep = cur;
    }

    // Compose output RGBA + color decontamination (de-fringe) on semi-transparent boundary pixels
    let defringe = params.defringe.clamp(0.0, 1.0);
    let mut out = PixelBuffer::new(src.width, src.height);
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let idx = y * w + x;
            let px = src.get_pixel(x as i32, y as i32);
            let k = keep[idx].clamp(0.0, 1.0);
            let new_a = ((px.a as f32) * k).round().clamp(0.0, 255.0) as u8;
            if new_a == 0 {
                continue;
            }
            let (mut r, mut g, mut b) = (px.r as f32, px.g as f32, px.b as f32);
            if defringe > 0.01 && k > 0.05 && k < 0.98 {
                let bg = nearest_bg_col[idx];
                let unmix_a = k.max(0.25);
                let clean_r = ((r - (1.0 - unmix_a) * bg.r as f32) / unmix_a).clamp(0.0, 255.0);
                let clean_g = ((g - (1.0 - unmix_a) * bg.g as f32) / unmix_a).clamp(0.0, 255.0);
                let clean_b = ((b - (1.0 - unmix_a) * bg.b as f32) / unmix_a).clamp(0.0, 255.0);
                r = r * (1.0 - defringe) + clean_r * defringe;
                g = g * (1.0 - defringe) + clean_g * defringe;
                b = b * (1.0 - defringe) + clean_b * defringe;
            }
            out.set_pixel(
                x as i32,
                y as i32,
                ColorRgba::new(r.round() as u8, g.round() as u8, b.round() as u8, new_a),
            );
        }
    }
    out
}
