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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RemoveBgMode {
    #[default]
    BorderFlood,
    GlobalColor,
    WhitePaper,
}

impl RemoveBgMode {
    pub const ALL: [Self; 3] = [Self::BorderFlood, Self::GlobalColor, Self::WhitePaper];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::BorderFlood => "Smart Edge Flood (Photos & Subjects)",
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
}

impl Default for RemoveBackgroundParams {
    fn default() -> Self {
        Self {
            mode: RemoveBgMode::BorderFlood,
            auto_detect_border: true,
            key_color: ColorRgba::WHITE,
            tolerance: 32.0,
            softness: 14.0,
            choke: 0,
            defringe: 0.55,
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

/// Samples opaque perimeter pixels and clusters them into up to 4 dominant background colors
/// so slightly shaded studio backdrops or gradients are cleanly detected.
pub fn detect_border_background_colors(src: &PixelBuffer) -> Vec<ColorRgba> {
    let w = src.width as i32;
    let h = src.height as i32;
    if w <= 0 || h <= 0 {
        return vec![ColorRgba::WHITE];
    }

    let step_x = (w / 48).max(1);
    let step_y = (h / 48).max(1);
    let mut samples: Vec<ColorRgba> = Vec::new();

    for x in (0..w).step_by(step_x as usize) {
        let top = src.get_pixel(x, 0);
        if top.a > 24 {
            samples.push(top);
        }
        let bot = src.get_pixel(x, h - 1);
        if bot.a > 24 {
            samples.push(bot);
        }
    }
    for y in (0..h).step_by(step_y as usize) {
        let left = src.get_pixel(0, y);
        if left.a > 24 {
            samples.push(left);
        }
        let right = src.get_pixel(w - 1, y);
        if right.a > 24 {
            samples.push(right);
        }
    }
    // Always include exact 4 corners
    for (cx, cy) in [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)] {
        let px = src.get_pixel(cx, cy);
        if px.a > 24 {
            samples.push(px);
        }
    }

    if samples.is_empty() {
        return vec![ColorRgba::WHITE];
    }

    // Simple greedy clustering (radius ~26 in perceptual RGB) -> keep up to 4 most populated clusters
    let mut clusters: Vec<(f32, f32, f32, usize)> = Vec::new();
    for s in samples {
        let mut matched = false;
        for c in &mut clusters {
            let avg = ColorRgba::rgb(
                (c.0 / c.3 as f32).round() as u8,
                (c.1 / c.3 as f32).round() as u8,
                (c.2 / c.3 as f32).round() as u8,
            );
            if perceptual_rgb_dist(s, avg) <= 26.0 {
                c.0 += s.r as f32;
                c.1 += s.g as f32;
                c.2 += s.b as f32;
                c.3 += 1;
                matched = true;
                break;
            }
        }
        if !matched && clusters.len() < 12 {
            clusters.push((s.r as f32, s.g as f32, s.b as f32, 1));
        }
    }

    clusters.sort_by(|a, b| b.3.cmp(&a.3));
    let total: usize = clusters.iter().map(|c| c.3).sum();
    let min_count = (total / 16).max(1);
    let mut out = Vec::new();
    for c in clusters.into_iter().take(4) {
        if c.3 >= min_count || out.is_empty() {
            out.push(ColorRgba::rgb(
                (c.0 / c.3 as f32).round() as u8,
                (c.1 / c.3 as f32).round() as u8,
                (c.2 / c.3 as f32).round() as u8,
            ));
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

    // Foreground retention mask in [0.0, 1.0] (1.0 = keep, 0.0 = remove)
    let mut keep = vec![1.0_f32; w * h];
    let mut nearest_bg_col = vec![bg_colors[0]; w * h];

    match params.mode {
        RemoveBgMode::WhitePaper => {
            let white_thresh = (255.0 - tol).clamp(10.0, 254.0);
            let low_thresh = (white_thresh - soft.max(1.0)).clamp(0.0, white_thresh - 1.0);
            for y in 0..h {
                for x in 0..w {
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
                    // Paper is bright AND low-chroma; colored ink stays visible even if light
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
            for y in 0..h {
                for x in 0..w {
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

            let mut try_seed = |x: usize, y: usize| {
                let idx = y * w + x;
                if visited[idx] {
                    return;
                }
                let px = src.get_pixel(x as i32, y as i32);
                let (d, bg_c) = nearest_bg(px);
                nearest_bg_col[idx] = bg_c;
                if px.a <= 8 || d <= max_dist {
                    visited[idx] = true;
                    queue.push((x, y));
                }
            };

            for x in 0..w {
                try_seed(x, 0);
                try_seed(x, h - 1);
            }
            for y in 0..h {
                try_seed(0, y);
                try_seed(w - 1, y);
            }

            let mut head = 0usize;
            while head < queue.len() {
                let (cx, cy) = queue[head];
                head += 1;
                let c_idx = cy * w + cx;
                let c_px = src.get_pixel(cx as i32, cy as i32);
                let (d, bg_c) = nearest_bg(c_px);
                nearest_bg_col[c_idx] = bg_c;

                keep[c_idx] = if c_px.a <= 8 || d <= tol {
                    0.0
                } else if soft <= 0.01 || d >= max_dist {
                    1.0
                } else {
                    let t = (d - tol) / soft;
                    t * t * (3.0 - 2.0 * t)
                };

                // Only continue flooding through pixels that are predominantly background
                if keep[c_idx] > 0.65 {
                    continue;
                }

                let neighbors = [
                    (cx.wrapping_sub(1), cy, cx > 0),
                    (cx + 1, cy, cx + 1 < w),
                    (cx, cy.wrapping_sub(1), cy > 0),
                    (cx, cy + 1, cy + 1 < h),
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
                    let (nd, n_bg) = nearest_bg(n_px);
                    nearest_bg_col[n_idx] = n_bg;
                    if n_px.a <= 8 || nd <= max_dist {
                        visited[n_idx] = true;
                        queue.push((nx, ny));
                    }
                }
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
            for y in 0..h {
                for x in 0..w {
                    let mut val = cur[y * w + x];
                    for dy in -1_i32..=1 {
                        for dx in -1_i32..=1 {
                            let nx = (x as i32 + dx).clamp(0, w as i32 - 1) as usize;
                            let ny = (y as i32 + dy).clamp(0, h as i32 - 1) as usize;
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
    for y in 0..h {
        for x in 0..w {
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
