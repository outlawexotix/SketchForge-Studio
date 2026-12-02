use std::f32::consts::PI;

use crate::engine::blend_modes::{composite_buffer_over, CompositeOptions};
use crate::types::{
    BlendMode, BlurMode, ColorRgba, FxLayerData, HalftonePattern, OutlineMode, ParticlePreset,
    PixelBuffer,
};

#[inline]
fn to_u8(v: f32) -> u8 {
    if !v.is_finite() {
        return 0;
    }
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[inline]
fn luma(c: ColorRgba) -> f32 {
    (0.299 * c.r as f32 + 0.587 * c.g as f32 + 0.114 * c.b as f32) / 255.0
}

/// Deterministic splitmix64 PRNG step.
#[inline]
fn next_u64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[inline]
fn next_f32(state: &mut u64) -> f32 {
    ((next_u64(state) >> 40) as f32) / ((1u32 << 24) as f32)
}

/// Returns true when the FX layer outputs a full replacement of the composite
/// below (when its blend mode is `Normal`), vs. an overlay rendered on top.
pub fn fx_replaces_below(fx: &FxLayerData) -> bool {
    match fx {
        FxLayerData::Particles { .. } | FxLayerData::Glow { .. } => false,
        FxLayerData::ExtractOutline { .. }
        | FxLayerData::DropShadow { .. }
        | FxLayerData::ChromaticAberration { .. }
        | FxLayerData::Halftone { .. }
        | FxLayerData::Blur { .. }
        | FxLayerData::Pixelate { .. }
        | FxLayerData::Emboss { .. }
        | FxLayerData::GradientMap { .. }
        | FxLayerData::Levels { .. } => true,
    }
}

/// Evaluate a Special FX layer live over the composited artwork beneath it.
pub fn render_fx_layer(
    source_below: &PixelBuffer,
    fx: &FxLayerData,
    frame_index: usize,
) -> PixelBuffer {
    if source_below.width == 0 || source_below.height == 0 {
        return PixelBuffer::new(source_below.width, source_below.height);
    }

    match fx {
        FxLayerData::ExtractOutline {
            threshold,
            thickness,
            color,
            overlay_original,
            mode,
            detail,
            smoothing,
            black_point,
            black_softness,
            contrast,
            invert_tones,
        } => render_extract_outline(
            source_below,
            *threshold,
            *thickness,
            *color,
            *overlay_original,
            *mode,
            *detail,
            *smoothing,
            *black_point,
            *black_softness,
            *contrast,
            *invert_tones,
        ),
        FxLayerData::Glow {
            radius,
            intensity,
            threshold,
            color_tint,
            inner,
        } => render_glow(source_below, *radius, *intensity, *threshold, *color_tint, *inner),
        FxLayerData::Particles {
            preset,
            count,
            size,
            angle_deg,
            speed,
            color,
            seed,
        } => render_particles(
            source_below.width,
            source_below.height,
            *preset,
            *count,
            *size,
            *angle_deg,
            *speed,
            *color,
            *seed,
            frame_index,
        ),
        FxLayerData::DropShadow {
            offset_x,
            offset_y,
            blur_radius,
            color,
            opacity,
        } => render_drop_shadow(source_below, *offset_x, *offset_y, *blur_radius, *color, *opacity),
        FxLayerData::ChromaticAberration {
            shift_x,
            shift_y,
            glitch_scanlines,
            seed,
        } => render_chromatic_aberration(source_below, *shift_x, *shift_y, *glitch_scanlines, *seed),
        FxLayerData::Halftone {
            cell_size,
            angle_deg,
            ink_color,
            pattern,
        } => render_halftone(source_below, *cell_size, *angle_deg, *ink_color, *pattern),
        FxLayerData::Blur {
            radius,
            angle_deg,
            mode,
        } => render_blur(source_below, *radius, *angle_deg, *mode),
        FxLayerData::Pixelate { block_size } => render_pixelate(source_below, *block_size),
        FxLayerData::Emboss {
            angle_deg,
            strength,
            height,
        } => render_emboss(source_below, *angle_deg, *strength, *height),
        FxLayerData::GradientMap {
            shadow,
            midtone,
            highlight,
            intensity,
        } => render_gradient_map(source_below, *shadow, *midtone, *highlight, *intensity),
        FxLayerData::Levels {
            black_in,
            gamma,
            white_in,
            black_out,
            white_out,
        } => render_levels(
            source_below,
            *black_in,
            *gamma,
            *white_in,
            *black_out,
            *white_out,
        ),
    }
}

fn build_gaussian_kernel(radius: f32) -> Vec<f32> {
    let r = radius.clamp(0.5, 64.0);
    let half = r.ceil() as usize;
    let sigma = (r / 2.5).max(0.5);
    let two_sigma2 = 2.0 * sigma * sigma;
    let mut kernel = Vec::with_capacity(half * 2 + 1);
    let mut sum = 0.0_f32;
    for i in -(half as i32)..=(half as i32) {
        let w = (-(i * i) as f32 / two_sigma2).exp();
        kernel.push(w);
        sum += w;
    }
    if sum > 0.0 {
        for w in &mut kernel {
            *w /= sum;
        }
    }
    kernel
}

fn gaussian_blur_rgba_f32(src: &[[f32; 4]], w: usize, h: usize, radius: f32) -> Vec<[f32; 4]> {
    if w == 0 || h == 0 || radius <= 0.05 {
        return src.to_vec();
    }
    let kernel = build_gaussian_kernel(radius);
    let half = (kernel.len() / 2) as i32;

    let mut tmp = vec![[0.0_f32; 4]; w * h];
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let mut acc = [0.0_f32; 4];
            for (ki, &kw) in kernel.iter().enumerate() {
                let sx = (x as i32 + ki as i32 - half).clamp(0, w as i32 - 1) as usize;
                let p = src[row + sx];
                acc[0] += p[0] * kw;
                acc[1] += p[1] * kw;
                acc[2] += p[2] * kw;
                acc[3] += p[3] * kw;
            }
            tmp[row + x] = acc;
        }
    }

    let mut out = vec![[0.0_f32; 4]; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut acc = [0.0_f32; 4];
            for (ki, &kw) in kernel.iter().enumerate() {
                let sy = (y as i32 + ki as i32 - half).clamp(0, h as i32 - 1) as usize;
                let p = tmp[sy * w + x];
                acc[0] += p[0] * kw;
                acc[1] += p[1] * kw;
                acc[2] += p[2] * kw;
                acc[3] += p[3] * kw;
            }
            out[y * w + x] = acc;
        }
    }
    out
}

fn sample_bilinear(buf: &PixelBuffer, fx: f32, fy: f32) -> [f32; 4] {
    let w = buf.width as i32;
    let h = buf.height as i32;
    if w <= 0 || h <= 0 {
        return [0.0; 4];
    }
    let x0 = fx.floor() as i32;
    let y0 = fy.floor() as i32;
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;

    let p00 = buf.get_pixel(x0.clamp(0, w - 1), y0.clamp(0, h - 1));
    let p10 = buf.get_pixel((x0 + 1).clamp(0, w - 1), y0.clamp(0, h - 1));
    let p01 = buf.get_pixel(x0.clamp(0, w - 1), (y0 + 1).clamp(0, h - 1));
    let p11 = buf.get_pixel((x0 + 1).clamp(0, w - 1), (y0 + 1).clamp(0, h - 1));

    let lerp = |a: u8, b: u8, t: f32| a as f32 + (b as f32 - a as f32) * t;
    let r = lerp(lerp(p00.r, p10.r, tx) as u8, lerp(p01.r, p11.r, tx) as u8, ty) / 255.0;
    let g = lerp(lerp(p00.g, p10.g, tx) as u8, lerp(p01.g, p11.g, tx) as u8, ty) / 255.0;
    let b = lerp(lerp(p00.b, p10.b, tx) as u8, lerp(p01.b, p11.b, tx) as u8, ty) / 255.0;
    let a = lerp(lerp(p00.a, p10.a, tx) as u8, lerp(p01.a, p11.a, tx) as u8, ty) / 255.0;
    [r, g, b, a]
}

fn gaussian_blur_scalar_f32(src: &[f32], w: usize, h: usize, radius: f32) -> Vec<f32> {
    if w == 0 || h == 0 || radius <= 0.05 {
        return src.to_vec();
    }
    let kernel = build_gaussian_kernel(radius);
    let half = (kernel.len() / 2) as i32;

    let mut tmp = vec![0.0_f32; w * h];
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let mut acc = 0.0_f32;
            for (ki, &kw) in kernel.iter().enumerate() {
                let sx = (x as i32 + ki as i32 - half).clamp(0, w as i32 - 1) as usize;
                acc += src[row + sx] * kw;
            }
            tmp[row + x] = acc;
        }
    }

    let mut out = vec![0.0_f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0_f32;
            for (ki, &kw) in kernel.iter().enumerate() {
                let sy = (y as i32 + ki as i32 - half).clamp(0, h as i32 - 1) as usize;
                acc += tmp[sy * w + x] * kw;
            }
            out[y * w + x] = acc;
        }
    }
    out
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if (edge1 - edge0).abs() < 1e-6 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[allow(clippy::too_many_arguments)]
fn render_extract_outline(
    src: &PixelBuffer,
    threshold: f32,
    thickness: f32,
    color: ColorRgba,
    overlay_original: bool,
    mode: OutlineMode,
    detail: f32,
    smoothing: f32,
    black_point: f32,
    black_softness: f32,
    contrast: f32,
    invert_tones: bool,
) -> PixelBuffer {
    let w = src.width as usize;
    let h = src.height as usize;
    let thresh = threshold.clamp(0.01, 0.98);
    let detail_k = detail.clamp(0.0, 2.5);
    let smooth_r = smoothing.clamp(0.0, 6.0);
    let bp = black_point.clamp(0.0, 0.90);
    let bsoft = black_softness.clamp(0.02, 0.65);
    let contrast_k = contrast.clamp(0.4, 5.0);

    let mut r_grid = vec![0.0_f32; w * h];
    let mut g_grid = vec![0.0_f32; w * h];
    let mut b_grid = vec![0.0_f32; w * h];
    let mut raw_lum = vec![0.0_f32; w * h];
    let mut alpha_grid = vec![0.0_f32; w * h];

    for y in 0..h {
        for x in 0..w {
            let px = src.get_pixel(x as i32, y as i32);
            let a = px.a as f32 / 255.0;
            let idx = y * w + x;
            let mut rv = px.r as f32 / 255.0;
            let mut gv = px.g as f32 / 255.0;
            let mut bv = px.b as f32 / 255.0;
            let mut lv = luma(px);
            if invert_tones {
                rv = 1.0 - rv;
                gv = 1.0 - gv;
                bv = 1.0 - bv;
                lv = 1.0 - lv;
            }
            // Composite transparent pixels over white for clean luminance tone math
            raw_lum[idx] = lv * a + (1.0 - a);
            r_grid[idx] = rv * a;
            g_grid[idx] = gv * a;
            b_grid[idx] = bv * a;
            alpha_grid[idx] = a;
        }
    }

    // Optional pre-denoise smoothing before edge extraction
    let lum_smooth = if smooth_r > 0.05 {
        gaussian_blur_scalar_f32(&raw_lum, w, h, smooth_r)
    } else {
        raw_lum.clone()
    };

    // For Scharr/Hybrid modes, also lightly smooth RGB when smoothing is elevated
    let (r_use, g_use, b_use) = if smooth_r > 0.35
        && matches!(mode, OutlineMode::HybridInk | OutlineMode::SobelEdges)
    {
        let rgb_r = smooth_r * 0.75;
        (
            gaussian_blur_scalar_f32(&r_grid, w, h, rgb_r),
            gaussian_blur_scalar_f32(&g_grid, w, h, rgb_r),
            gaussian_blur_scalar_f32(&b_grid, w, h, rgb_r),
        )
    } else {
        (r_grid, g_grid, b_grid)
    };

    // Multi-scale Gaussian buffers for XDoG / Adaptive / Hybrid fine line definition
    let dog_wide = if matches!(
        mode,
        OutlineMode::HybridInk | OutlineMode::DifferenceOfGaussians | OutlineMode::AdaptiveInk
    ) {
        let fine_r = (smooth_r.max(0.6) + 0.4).min(4.0);
        let wide_r = match mode {
            OutlineMode::AdaptiveInk => (fine_r * 3.5).clamp(2.5, 14.0),
            _ => (fine_r * 2.1).clamp(1.6, 9.0),
        };
        Some(gaussian_blur_scalar_f32(&lum_smooth, w, h, wide_r))
    } else {
        None
    };

    let sample = |grid: &[f32], x: i32, y: i32| -> f32 {
        let cx = x.clamp(0, w as i32 - 1) as usize;
        let cy = y.clamp(0, h as i32 - 1) as usize;
        grid[cy * w + cx]
    };

    let scharr = |grid: &[f32], x: i32, y: i32| -> f32 {
        let tl = sample(grid, x - 1, y - 1);
        let tc = sample(grid, x, y - 1);
        let tr = sample(grid, x + 1, y - 1);
        let ml = sample(grid, x - 1, y);
        let mr = sample(grid, x + 1, y);
        let bl = sample(grid, x - 1, y + 1);
        let bc = sample(grid, x, y + 1);
        let br = sample(grid, x + 1, y + 1);

        // Scharr 3x3 (3, 10, 3) has superior rotational symmetry & crisp diagonal line definition
        let gx = -3.0 * tl + 3.0 * tr - 10.0 * ml + 10.0 * mr - 3.0 * bl + 3.0 * br;
        let gy = -3.0 * tl - 10.0 * tc - 3.0 * tr + 3.0 * bl + 10.0 * bc + 3.0 * br;
        (gx * gx + gy * gy).sqrt() * (1.0 / 16.0)
    };

    let mut edges = vec![0.0_f32; w * h];
    let gain = ((1.0 - thresh) * 0.34).max(0.04);

    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let idx = (y as usize) * w + (x as usize);
            let a = alpha_grid[idx];

            // 1. Edge / ridge strength according to selected mode
            let line_val = match mode {
                OutlineMode::SobelEdges => {
                    let mag = scharr(&lum_smooth, x, y)
                        .max(scharr(&r_use, x, y))
                        .max(scharr(&g_use, x, y))
                        .max(scharr(&b_use, x, y))
                        .max(scharr(&alpha_grid, x, y));
                    let boosted = mag * (0.75 + 0.5 * detail_k);
                    if boosted >= thresh {
                        ((boosted - thresh) / gain).clamp(0.0, 1.0)
                    } else {
                        0.0
                    }
                }
                OutlineMode::DifferenceOfGaussians => {
                    let wide = dog_wide.as_ref().map(|b| b[idx]).unwrap_or(lum_smooth[idx]);
                    // Dark ridges have lum_smooth < wide; alpha edge catches transparent silhouettes
                    let dog = ((wide - lum_smooth[idx]) * (2.6 + 2.4 * detail_k)).max(0.0);
                    let alpha_edge = scharr(&alpha_grid, x, y);
                    let combined = dog.max(alpha_edge);
                    if combined >= thresh * 0.65 {
                        ((combined - thresh * 0.65) / (gain * 0.85)).clamp(0.0, 1.0)
                    } else {
                        0.0
                    }
                }
                OutlineMode::AdaptiveInk => {
                    let local_mean = dog_wide.as_ref().map(|b| b[idx]).unwrap_or(lum_smooth[idx]);
                    let deficit = ((local_mean - lum_smooth[idx]) * (2.0 + 1.8 * detail_k)).max(0.0);
                    let alpha_edge = scharr(&alpha_grid, x, y);
                    let combined = deficit.max(alpha_edge);
                    let t = thresh * 0.55;
                    if combined >= t {
                        ((combined - t) / (gain * 0.75)).clamp(0.0, 1.0)
                    } else {
                        0.0
                    }
                }
                OutlineMode::HybridInk => {
                    let grad = scharr(&lum_smooth, x, y)
                        .max(scharr(&r_use, x, y))
                        .max(scharr(&g_use, x, y))
                        .max(scharr(&b_use, x, y))
                        .max(scharr(&alpha_grid, x, y));
                    let wide = dog_wide.as_ref().map(|b| b[idx]).unwrap_or(lum_smooth[idx]);
                    let ridge = ((wide - lum_smooth[idx]) * (2.4 + 2.2 * detail_k)).max(0.0);
                    let combined = (grad * (0.85 + 0.35 * detail_k)).max(ridge);
                    if combined >= thresh {
                        ((combined - thresh) / gain).clamp(0.0, 1.0)
                    } else {
                        0.0
                    }
                }
            };

            // 2. Mid-Range Blacks / Shadow Ink Fill (opaque pixels darker than black_point)
            let shadow_ink = if bp > 0.005 && a > 0.05 {
                let low = (bp - bsoft * 0.45).max(0.0);
                let high = (bp + bsoft * 0.85).min(1.0);
                // Invert smoothstep: darker luma -> stronger ink
                (1.0 - smoothstep(low, high, lum_smooth[idx])) * a
            } else {
                0.0
            };

            // Combine line definition + mid-range blacks, then apply crispness contrast curve
            let raw_ink = line_val.max(shadow_ink);
            let crisp = if raw_ink > 0.001 {
                // S-curve / contrast boost anchored around mid-alpha 0.38 so fine lines darken cleanly
                let centered = ((raw_ink - 0.38) * contrast_k + 0.38).clamp(0.0, 1.0);
                // Preserve very strong blacks and smooth ramp
                centered.powf((1.25 / contrast_k).clamp(0.35, 1.5))
            } else {
                0.0
            };
            edges[idx] = crisp;
        }
    }

    // Morphological dilation for thickness > 1.0, or gentle 4-neighbor thinning for thickness < 1.0
    let final_edges = if thickness > 1.05 {
        let r_f = (thickness - 1.0).max(0.0) * 0.5;
        let dilate_r = r_f.ceil() as i32;
        let r2 = r_f * r_f;
        let mut dilated = vec![0.0_f32; w * h];
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let mut m = edges[(y as usize) * w + (x as usize)];
                for dy in -dilate_r..=dilate_r {
                    for dx in -dilate_r..=dilate_r {
                        if (dx * dx + dy * dy) as f32 <= r2 + 0.5 {
                            let nx = (x + dx).clamp(0, w as i32 - 1) as usize;
                            let ny = (y + dy).clamp(0, h as i32 - 1) as usize;
                            m = m.max(edges[ny * w + nx]);
                        }
                    }
                }
                dilated[(y as usize) * w + (x as usize)] = m;
            }
        }
        dilated
    } else if thickness < 0.95 {
        let blend = (1.0 - thickness).clamp(0.0, 0.5) * 2.0;
        let mut thinned = vec![0.0_f32; w * h];
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let c = sample(&edges, x, y);
                let min_n = sample(&edges, x - 1, y)
                    .min(sample(&edges, x + 1, y))
                    .min(sample(&edges, x, y - 1))
                    .min(sample(&edges, x, y + 1));
                thinned[(y as usize) * w + (x as usize)] = c * (1.0 - blend) + min_n * blend;
            }
        }
        thinned
    } else {
        edges
    };

    let mut outline = PixelBuffer::new(src.width, src.height);
    let base_a = color.a as f32 / 255.0;
    for y in 0..h {
        for x in 0..w {
            let e = final_edges[y * w + x];
            if e > 0.004 {
                outline.set_pixel(
                    x as i32,
                    y as i32,
                    ColorRgba::new(color.r, color.g, color.b, to_u8(e * base_a)),
                );
            }
        }
    }

    if overlay_original {
        let mut out = src.clone();
        composite_buffer_over(
            &mut out,
            &outline,
            &CompositeOptions {
                mode: BlendMode::Normal,
                opacity: 1.0,
                ..Default::default()
            },
        );
        out
    } else {
        outline
    }
}

fn render_glow(
    src: &PixelBuffer,
    radius: f32,
    intensity: f32,
    threshold: f32,
    color_tint: Option<ColorRgba>,
    inner: bool,
) -> PixelBuffer {
    let w = src.width as usize;
    let h = src.height as usize;
    let thresh = threshold.clamp(0.0, 1.0);
    let strength = intensity.max(0.0);

    let mut pass = vec![[0.0_f32; 4]; w * h];
    if inner {
        let tint = color_tint.unwrap_or(ColorRgba::WHITE);
        let tr = tint.r as f32 / 255.0;
        let tg = tint.g as f32 / 255.0;
        let tb = tint.b as f32 / 255.0;
        for y in 0..h {
            for x in 0..w {
                let px = src.get_pixel(x as i32, y as i32);
                let inv_a = 1.0 - (px.a as f32 / 255.0);
                pass[y * w + x] = [tr * inv_a, tg * inv_a, tb * inv_a, inv_a];
            }
        }
    } else {
        for y in 0..h {
            for x in 0..w {
                let px = src.get_pixel(x as i32, y as i32);
                let a = px.a as f32 / 255.0;
                if a <= 0.0 {
                    continue;
                }
                let lum = luma(px);
                if lum >= thresh {
                    let boost = ((lum - thresh) / (1.0 - thresh).max(0.05)).clamp(0.0, 1.0);
                    let (r, g, b) = if let Some(t) = color_tint {
                        (t.r as f32 / 255.0, t.g as f32 / 255.0, t.b as f32 / 255.0)
                    } else {
                        (px.r as f32 / 255.0, px.g as f32 / 255.0, px.b as f32 / 255.0)
                    };
                    let wa = a * boost;
                    pass[y * w + x] = [r * wa, g * wa, b * wa, wa];
                }
            }
        }
    }

    let blurred = gaussian_blur_rgba_f32(&pass, w, h, radius.max(0.5));
    let mut out = PixelBuffer::new(src.width, src.height);
    for y in 0..h {
        for x in 0..w {
            let p = blurred[y * w + x];
            let mut a = (p[3] * strength).clamp(0.0, 1.0);
            if inner {
                let orig_a = src.get_pixel(x as i32, y as i32).a as f32 / 255.0;
                a *= orig_a;
            }
            if a <= 0.002 {
                continue;
            }
            let denom = p[3].max(1e-5);
            let r = (p[0] / denom).clamp(0.0, 1.0);
            let g = (p[1] / denom).clamp(0.0, 1.0);
            let b = (p[2] / denom).clamp(0.0, 1.0);
            out.set_pixel(
                x as i32,
                y as i32,
                ColorRgba::new(to_u8(r), to_u8(g), to_u8(b), to_u8(a)),
            );
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn render_particles(
    width: u32,
    height: u32,
    preset: ParticlePreset,
    count: u32,
    size: f32,
    angle_deg: f32,
    speed: f32,
    color: ColorRgba,
    seed: u64,
    frame_index: usize,
) -> PixelBuffer {
    let mut out = PixelBuffer::new(width, height);
    if width == 0 || height == 0 || count == 0 {
        return out;
    }

    let w_f = width as f32;
    let h_f = height as f32;
    let rad = angle_deg.to_radians();
    let dir_x = rad.cos();
    let dir_y = rad.sin();
    let base_size = size.clamp(0.5, 64.0);
    let n = count.min(4000);
    let t = frame_index as f32;

    let mut rng = seed ^ 0xA5A5_5A5A_1234_5678;

    for _ in 0..n {
        let x0 = next_f32(&mut rng) * w_f;
        let y0 = next_f32(&mut rng) * h_f;
        let speed_mul = 0.5 + next_f32(&mut rng) * 1.0;
        let size_mul = 0.55 + next_f32(&mut rng) * 0.9;
        let phase = next_f32(&mut rng) * PI * 2.0;
        let alpha_mul = 0.45 + next_f32(&mut rng) * 0.55;

        let sway = match preset {
            ParticlePreset::Snowflakes | ParticlePreset::DustMotes => (t * 0.25 + phase).sin() * 3.0,
            ParticlePreset::Embers => (t * 0.35 + phase).sin() * 2.0,
            _ => 0.0,
        };

        let px = (x0 + dir_x * speed * speed_mul * t + sway).rem_euclid(w_f);
        let py = (y0 + dir_y * speed * speed_mul * t).rem_euclid(h_f);
        let r = (base_size * size_mul).max(0.75);

        let twinkle = match preset {
            ParticlePreset::Starlight => 0.4 + 0.6 * (0.5 + 0.5 * (t * 0.6 + phase).sin()),
            ParticlePreset::DustMotes => 0.45,
            _ => 1.0,
        };
        let p_alpha = (color.a as f32 / 255.0) * alpha_mul * twinkle;

        match preset {
            ParticlePreset::Rain | ParticlePreset::Sparks => {
                let streak_len = if matches!(preset, ParticlePreset::Rain) {
                    (r * 4.5).max(3.0)
                } else {
                    (r * 2.5).max(2.0)
                };
                let steps = (streak_len.ceil() as i32).max(2);
                for s in 0..=steps {
                    let frac = s as f32 / steps as f32;
                    let sx = px - dir_x * streak_len * frac;
                    let sy = py - dir_y * streak_len * frac;
                    let fade = 1.0 - frac * 0.75;
                    let thick = if matches!(preset, ParticlePreset::Rain) {
                        (r * 0.35).max(0.7)
                    } else {
                        (r * 0.65 * (1.0 - frac * 0.4)).max(0.7)
                    };
                    stamp_soft_disc(&mut out, sx, sy, thick, color, p_alpha * fade);
                }
            }
            ParticlePreset::Starlight => {
                stamp_star_flare(&mut out, px, py, r * 1.6, color, p_alpha);
            }
            ParticlePreset::Snowflakes => {
                stamp_soft_disc(&mut out, px, py, r, color, p_alpha * 0.9);
                stamp_star_flare(&mut out, px, py, r * 1.1, ColorRgba::WHITE, p_alpha * 0.6);
            }
            ParticlePreset::Embers | ParticlePreset::DustMotes => {
                stamp_soft_disc(&mut out, px, py, r, color, p_alpha);
            }
        }
    }

    out
}

fn blend_add_pixel(buf: &mut PixelBuffer, x: i32, y: i32, color: ColorRgba, alpha: f32) {
    if x < 0 || y < 0 || x >= buf.width as i32 || y >= buf.height as i32 || alpha <= 0.002 {
        return;
    }
    let a = alpha.clamp(0.0, 1.0);
    let dst = buf.get_pixel(x, y);
    let da = dst.a as f32 / 255.0;
    let out_a = (a + da * (1.0 - a)).clamp(0.0, 1.0);
    if out_a <= 1e-5 {
        return;
    }
    let sr = color.r as f32 / 255.0;
    let sg = color.g as f32 / 255.0;
    let sb = color.b as f32 / 255.0;
    let dr = dst.r as f32 / 255.0;
    let dg = dst.g as f32 / 255.0;
    let db = dst.b as f32 / 255.0;

    let out_r = ((sr * a + dr * da * (1.0 - a)) / out_a).clamp(0.0, 1.0);
    let out_g = ((sg * a + dg * da * (1.0 - a)) / out_a).clamp(0.0, 1.0);
    let out_b = ((sb * a + db * da * (1.0 - a)) / out_a).clamp(0.0, 1.0);

    buf.set_pixel(x, y, ColorRgba::new(to_u8(out_r), to_u8(out_g), to_u8(out_b), to_u8(out_a)));
}

fn stamp_soft_disc(
    buf: &mut PixelBuffer,
    cx: f32,
    cy: f32,
    radius: f32,
    color: ColorRgba,
    alpha: f32,
) {
    let r = radius.max(0.5);
    let min_x = (cx - r).floor() as i32;
    let max_x = (cx + r).ceil() as i32;
    let min_y = (cy - r).floor() as i32;
    let max_y = (cy + r).ceil() as i32;

    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist <= r {
                let falloff = (1.0 - dist / r).powf(1.4);
                blend_add_pixel(buf, x, y, color, alpha * falloff);
            }
        }
    }
}

fn stamp_star_flare(
    buf: &mut PixelBuffer,
    cx: f32,
    cy: f32,
    radius: f32,
    color: ColorRgba,
    alpha: f32,
) {
    let r = radius.max(1.0);
    let min_x = (cx - r).floor() as i32;
    let max_x = (cx + r).ceil() as i32;
    let min_y = (cy - r).floor() as i32;
    let max_y = (cy + r).ceil() as i32;

    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let dx = (x as f32 + 0.5 - cx).abs();
            let dy = (y as f32 + 0.5 - cy).abs();
            let dist = (dx * dx + dy * dy).sqrt();
            if dist > r {
                continue;
            }
            let cross = ((1.0 - dx / r).max(0.0) * (1.0 - (dy / (r * 0.28)).min(1.0)))
                .max((1.0 - dy / r).max(0.0) * (1.0 - (dx / (r * 0.28)).min(1.0)));
            let core = (1.0 - dist / (r * 0.45)).max(0.0);
            let intensity = cross.max(core);
            if intensity > 0.01 {
                blend_add_pixel(buf, x, y, color, alpha * intensity);
            }
        }
    }
}

fn render_drop_shadow(
    src: &PixelBuffer,
    offset_x: f32,
    offset_y: f32,
    blur_radius: f32,
    color: ColorRgba,
    opacity: f32,
) -> PixelBuffer {
    let w = src.width as usize;
    let h = src.height as usize;
    let ox = offset_x.round() as i32;
    let oy = offset_y.round() as i32;
    let op = opacity.clamp(0.0, 1.0) * (color.a as f32 / 255.0);

    let mut shifted = vec![[0.0_f32; 4]; w * h];
    let cr = color.r as f32 / 255.0;
    let cg = color.g as f32 / 255.0;
    let cb = color.b as f32 / 255.0;

    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let sx = x - ox;
            let sy = y - oy;
            let a = (src.get_pixel(sx, sy).a as f32 / 255.0) * op;
            shifted[(y as usize) * w + (x as usize)] = [cr * a, cg * a, cb * a, a];
        }
    }

    let blurred = gaussian_blur_rgba_f32(&shifted, w, h, blur_radius.max(0.0));
    let mut out = PixelBuffer::new(src.width, src.height);
    for y in 0..h {
        for x in 0..w {
            let p = blurred[y * w + x];
            let a = p[3].clamp(0.0, 1.0);
            if a > 0.002 {
                out.set_pixel(
                    x as i32,
                    y as i32,
                    ColorRgba::new(color.r, color.g, color.b, to_u8(a)),
                );
            }
        }
    }

    // Place original artwork cleanly on top of the shadow
    composite_buffer_over(
        &mut out,
        src,
        &CompositeOptions {
            mode: BlendMode::Normal,
            opacity: 1.0,
            ..Default::default()
        },
    );
    out
}

fn render_chromatic_aberration(
    src: &PixelBuffer,
    shift_x: f32,
    shift_y: f32,
    glitch_scanlines: f32,
    seed: u64,
) -> PixelBuffer {
    let w = src.width as usize;
    let h = src.height as usize;
    let mut out = PixelBuffer::new(src.width, src.height);
    let glitch = glitch_scanlines.clamp(0.0, 1.0);
    let mut rng = seed ^ 0x517C_C1B7_2722_0A95;

    let mut row_offsets = vec![0.0_f32; h];
    if glitch > 0.0 {
        let mut y = 0;
        while y < h {
            let band_h = 1 + (next_u64(&mut rng) % 4) as usize;
            let trigger = next_f32(&mut rng) < glitch * 0.45;
            let offset = if trigger {
                (next_f32(&mut rng) * 2.0 - 1.0) * (shift_x.abs().max(2.0) * 2.5 * glitch)
            } else {
                0.0
            };
            for row in row_offsets.iter_mut().skip(y).take(band_h) {
                *row = offset;
            }
            y += band_h;
        }
    }

    for y in 0..h {
        let gx = row_offsets[y];
        for x in 0..w {
            let fx = x as f32 + gx;
            let fy = y as f32;
            let r_s = sample_bilinear(src, fx + shift_x, fy + shift_y);
            let g_s = sample_bilinear(src, fx, fy);
            let b_s = sample_bilinear(src, fx - shift_x, fy - shift_y);
            let a = r_s[3].max(g_s[3]).max(b_s[3]);
            out.set_pixel(
                x as i32,
                y as i32,
                ColorRgba::new(to_u8(r_s[0]), to_u8(g_s[1]), to_u8(b_s[2]), to_u8(a)),
            );
        }
    }
    out
}

fn render_halftone(
    src: &PixelBuffer,
    cell_size: f32,
    angle_deg: f32,
    ink_color: ColorRgba,
    pattern: HalftonePattern,
) -> PixelBuffer {
    let w = src.width as usize;
    let h = src.height as usize;
    let cell = cell_size.clamp(2.0, 64.0);
    let rad = angle_deg.to_radians();
    let cos_a = rad.cos();
    let sin_a = rad.sin();
    let mut out = PixelBuffer::new(src.width, src.height);

    for y in 0..h {
        for x in 0..w {
            let px = src.get_pixel(x as i32, y as i32);
            let alpha = px.a as f32 / 255.0;
            if alpha <= 0.002 {
                continue;
            }
            let darkness = (1.0 - luma(px)).clamp(0.0, 1.0);
            let fx = x as f32;
            let fy = y as f32;
            let rx = fx * cos_a + fy * sin_a;
            let ry = -fx * sin_a + fy * cos_a;

            let u = (rx / cell).rem_euclid(1.0) - 0.5;
            let v = (ry / cell).rem_euclid(1.0) - 0.5;

            let coverage = match pattern {
                HalftonePattern::Dot => {
                    let dist = (u * u + v * v).sqrt();
                    let radius = darkness.sqrt() * 0.68;
                    ((radius - dist) * cell * 0.5 + 0.5).clamp(0.0, 1.0)
                }
                HalftonePattern::Line => {
                    let dist = v.abs();
                    let half_w = darkness * 0.5;
                    ((half_w - dist) * cell * 0.5 + 0.5).clamp(0.0, 1.0)
                }
                HalftonePattern::Cross => {
                    let dist = u.abs().min(v.abs());
                    let half_w = darkness * 0.36;
                    ((half_w - dist) * cell * 0.5 + 0.5).clamp(0.0, 1.0)
                }
            };

            let ink_a = coverage * (ink_color.a as f32 / 255.0);
            let out_r = (255.0 * (1.0 - ink_a) + ink_color.r as f32 * ink_a).round() as u8;
            let out_g = (255.0 * (1.0 - ink_a) + ink_color.g as f32 * ink_a).round() as u8;
            let out_b = (255.0 * (1.0 - ink_a) + ink_color.b as f32 * ink_a).round() as u8;
            out.set_pixel(x as i32, y as i32, ColorRgba::new(out_r, out_g, out_b, px.a));
        }
    }
    out
}

fn render_blur(src: &PixelBuffer, radius: f32, angle_deg: f32, mode: BlurMode) -> PixelBuffer {
    let w = src.width as usize;
    let h = src.height as usize;
    let r = radius.clamp(0.0, 64.0);
    if r <= 0.05 {
        return src.clone();
    }

    let mut premul = vec![[0.0_f32; 4]; w * h];
    for y in 0..h {
        for x in 0..w {
            let px = src.get_pixel(x as i32, y as i32);
            let a = px.a as f32 / 255.0;
            premul[y * w + x] = [
                (px.r as f32 / 255.0) * a,
                (px.g as f32 / 255.0) * a,
                (px.b as f32 / 255.0) * a,
                a,
            ];
        }
    }

    let res = match mode {
        BlurMode::Gaussian => gaussian_blur_rgba_f32(&premul, w, h, r),
        BlurMode::Motion => {
            let rad = angle_deg.to_radians();
            let dx = rad.cos();
            let dy = rad.sin();
            let steps = (r.ceil() as i32).max(1);
            let mut out = vec![[0.0_f32; 4]; w * h];
            let inv = 1.0 / (steps * 2 + 1) as f32;
            for y in 0..h {
                for x in 0..w {
                    let mut acc = [0.0_f32; 4];
                    for s in -steps..=steps {
                        let sx = (x as f32 + dx * s as f32).round() as i32;
                        let sy = (y as f32 + dy * s as f32).round() as i32;
                        let cx = sx.clamp(0, w as i32 - 1) as usize;
                        let cy = sy.clamp(0, h as i32 - 1) as usize;
                        let p = premul[cy * w + cx];
                        acc[0] += p[0];
                        acc[1] += p[1];
                        acc[2] += p[2];
                        acc[3] += p[3];
                    }
                    out[y * w + x] = [acc[0] * inv, acc[1] * inv, acc[2] * inv, acc[3] * inv];
                }
            }
            out
        }
        BlurMode::Radial => {
            let cx_f = w as f32 * 0.5;
            let cy_f = h as f32 * 0.5;
            let steps = (r.ceil() as usize).clamp(2, 24);
            let scale = (r / (w.max(h) as f32).max(1.0)).min(0.45);
            let mut out = vec![[0.0_f32; 4]; w * h];
            let inv = 1.0 / steps as f32;
            for y in 0..h {
                for x in 0..w {
                    let vx = x as f32 - cx_f;
                    let vy = y as f32 - cy_f;
                    let mut acc = [0.0_f32; 4];
                    for s in 0..steps {
                        let t = 1.0 - (s as f32 / (steps - 1) as f32) * scale;
                        let sx = (cx_f + vx * t).round() as i32;
                        let sy = (cy_f + vy * t).round() as i32;
                        let cx = sx.clamp(0, w as i32 - 1) as usize;
                        let cy = sy.clamp(0, h as i32 - 1) as usize;
                        let p = premul[cy * w + cx];
                        acc[0] += p[0];
                        acc[1] += p[1];
                        acc[2] += p[2];
                        acc[3] += p[3];
                    }
                    out[y * w + x] = [acc[0] * inv, acc[1] * inv, acc[2] * inv, acc[3] * inv];
                }
            }
            out
        }
    };

    let mut out = PixelBuffer::new(src.width, src.height);
    for y in 0..h {
        for x in 0..w {
            let p = res[y * w + x];
            let a = p[3].clamp(0.0, 1.0);
            if a <= 1e-5 {
                continue;
            }
            out.set_pixel(
                x as i32,
                y as i32,
                ColorRgba::new(
                    to_u8(p[0] / a),
                    to_u8(p[1] / a),
                    to_u8(p[2] / a),
                    to_u8(a),
                ),
            );
        }
    }
    out
}

fn render_pixelate(src: &PixelBuffer, block_size: u32) -> PixelBuffer {
    let bs = block_size.max(1) as usize;
    let w = src.width as usize;
    let h = src.height as usize;
    let mut out = PixelBuffer::new(src.width, src.height);

    let mut by = 0;
    while by < h {
        let y_end = (by + bs).min(h);
        let mut bx = 0;
        while bx < w {
            let x_end = (bx + bs).min(w);
            let mut sum_r = 0.0_f32;
            let mut sum_g = 0.0_f32;
            let mut sum_b = 0.0_f32;
            let mut sum_a = 0.0_f32;
            let mut count = 0.0_f32;

            for y in by..y_end {
                for x in bx..x_end {
                    let px = src.get_pixel(x as i32, y as i32);
                    let a = px.a as f32 / 255.0;
                    sum_r += (px.r as f32 / 255.0) * a;
                    sum_g += (px.g as f32 / 255.0) * a;
                    sum_b += (px.b as f32 / 255.0) * a;
                    sum_a += a;
                    count += 1.0;
                }
            }

            let avg_a = if count > 0.0 { sum_a / count } else { 0.0 };
            let col = if avg_a > 1e-5 {
                ColorRgba::new(
                    to_u8(sum_r / sum_a),
                    to_u8(sum_g / sum_a),
                    to_u8(sum_b / sum_a),
                    to_u8(avg_a),
                )
            } else {
                ColorRgba::TRANSPARENT
            };

            for y in by..y_end {
                for x in bx..x_end {
                    out.set_pixel(x as i32, y as i32, col);
                }
            }
            bx += bs;
        }
        by += bs;
    }

    out
}

fn render_emboss(src: &PixelBuffer, angle_deg: f32, strength: f32, height: f32) -> PixelBuffer {
    let w = src.width as usize;
    let h = src.height as usize;
    let rad = angle_deg.to_radians();
    let dist = height.clamp(0.5, 8.0);
    let dx = rad.cos() * dist;
    let dy = rad.sin() * dist;
    let mut out = PixelBuffer::new(src.width, src.height);

    for y in 0..h {
        for x in 0..w {
            let center = src.get_pixel(x as i32, y as i32);
            if center.a == 0 {
                continue;
            }
            let p1 = sample_bilinear(src, x as f32 + dx, y as f32 + dy);
            let p2 = sample_bilinear(src, x as f32 - dx, y as f32 - dy);
            let l1 = (0.299 * p1[0] + 0.587 * p1[1] + 0.114 * p1[2]) * p1[3];
            let l2 = (0.299 * p2[0] + 0.587 * p2[1] + 0.114 * p2[2]) * p2[3];
            let v = (0.5 + (l1 - l2) * strength).clamp(0.0, 1.0);
            let c = to_u8(v);
            out.set_pixel(x as i32, y as i32, ColorRgba::new(c, c, c, center.a));
        }
    }
    out
}

fn render_gradient_map(
    src: &PixelBuffer,
    shadow: ColorRgba,
    midtone: ColorRgba,
    highlight: ColorRgba,
    intensity: f32,
) -> PixelBuffer {
    let mut out = PixelBuffer::new(src.width, src.height);
    let mix = intensity.clamp(0.0, 1.0);
    for y in 0..src.height as i32 {
        for x in 0..src.width as i32 {
            let px = src.get_pixel(x, y);
            if px.a == 0 {
                continue;
            }
            let lum = luma(px).clamp(0.0, 1.0);
            let (c0, c1, t) = if lum < 0.5 {
                (shadow, midtone, lum * 2.0)
            } else {
                (midtone, highlight, (lum - 0.5) * 2.0)
            };
            let mr = c0.r as f32 + (c1.r as f32 - c0.r as f32) * t;
            let mg = c0.g as f32 + (c1.g as f32 - c0.g as f32) * t;
            let mb = c0.b as f32 + (c1.b as f32 - c0.b as f32) * t;
            let r = (px.r as f32 * (1.0 - mix) + mr * mix).round().clamp(0.0, 255.0) as u8;
            let g = (px.g as f32 * (1.0 - mix) + mg * mix).round().clamp(0.0, 255.0) as u8;
            let b = (px.b as f32 * (1.0 - mix) + mb * mix).round().clamp(0.0, 255.0) as u8;
            out.set_pixel(x, y, ColorRgba::new(r, g, b, px.a));
        }
    }
    out
}

fn render_levels(
    src: &PixelBuffer,
    black_in: f32,
    gamma: f32,
    white_in: f32,
    black_out: f32,
    white_out: f32,
) -> PixelBuffer {
    let mut out = PixelBuffer::new(src.width, src.height);
    let bi = black_in.clamp(0.0, 0.98);
    let wi = white_in.clamp(bi + 0.01, 1.0);
    let inv_range = 1.0 / (wi - bi);
    let inv_gamma = 1.0 / gamma.clamp(0.1, 5.0);
    let bo = black_out.clamp(0.0, 1.0);
    let wo = white_out.clamp(0.0, 1.0);

    let map_ch = |v: u8| -> u8 {
        let f = v as f32 / 255.0;
        let norm = ((f - bi) * inv_range).clamp(0.0, 1.0);
        let curved = norm.powf(inv_gamma);
        to_u8(bo + curved * (wo - bo))
    };

    for y in 0..src.height as i32 {
        for x in 0..src.width as i32 {
            let px = src.get_pixel(x, y);
            if px.a == 0 {
                continue;
            }
            out.set_pixel(
                x,
                y,
                ColorRgba::new(map_ch(px.r), map_ch(px.g), map_ch(px.b), px.a),
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::ALL_FX_KINDS;

    fn make_white_box(w: u32, h: u32) -> PixelBuffer {
        let mut buf = PixelBuffer::new(w, h);
        for y in 6..18 {
            for x in 6..18 {
                buf.set_pixel(x, y, ColorRgba::WHITE);
            }
        }
        buf
    }

    #[test]
    fn fx_registry_has_all_11_kinds() {
        assert_eq!(ALL_FX_KINDS.len(), 11);
        for kind in ALL_FX_KINDS {
            let data = FxLayerData::default_for(kind);
            assert_eq!(data.kind(), kind);
            assert!(!kind.display_name().is_empty());
        }
    }

    #[test]
    fn extract_outline_detects_edges_on_white_box() {
        let src = make_white_box(24, 24);
        let fx = FxLayerData::ExtractOutline {
            threshold: 0.15,
            thickness: 1.0,
            color: ColorRgba::rgb(255, 0, 0),
            overlay_original: false,
            mode: OutlineMode::SobelEdges,
            detail: 1.0,
            smoothing: 0.0,
            black_point: 0.0,
            black_softness: 0.15,
            contrast: 1.5,
            invert_tones: false,
        };
        let out = render_fx_layer(&src, &fx, 0);
        // Border of box at x=6, y=12 should be outlined in red
        let edge_px = out.get_pixel(6, 12);
        assert!(edge_px.a > 100 && edge_px.r == 255);
        // Deep interior at (12, 12) and far exterior at (1, 1) should be transparent
        assert_eq!(out.get_pixel(12, 12).a, 0);
        assert_eq!(out.get_pixel(1, 1).a, 0);
    }

    #[test]
    fn extract_outline_midrange_blacks_and_hybrid_modes_fill_dark_tones() {
        let mut src = PixelBuffer::new_filled(32, 32, ColorRgba::WHITE);
        // Paint a dark mid-range gray block (luma ~0.18) in the center
        for y in 8..24 {
            for x in 8..24 {
                src.set_pixel(x, y, ColorRgba::rgb(46, 46, 46));
            }
        }
        let fx = FxLayerData::ExtractOutline {
            threshold: 0.12,
            thickness: 1.2,
            color: ColorRgba::BLACK,
            overlay_original: false,
            mode: OutlineMode::HybridInk,
            detail: 1.2,
            smoothing: 0.5,
            black_point: 0.30,
            black_softness: 0.12,
            contrast: 1.8,
            invert_tones: false,
        };
        let out = render_fx_layer(&src, &fx, 0);
        // Center of dark mid-tone block should be filled with solid black ink, not hollow
        assert!(out.get_pixel(16, 16).a > 180);
        // Bright white paper outside should remain clean/transparent
        assert_eq!(out.get_pixel(1, 1).a, 0);
    }

    #[test]
    fn glow_spreads_halo_around_bright_pixel() {
        let mut src = PixelBuffer::new(25, 25);
        src.set_pixel(12, 12, ColorRgba::WHITE);
        let fx = FxLayerData::Glow {
            radius: 5.0,
            intensity: 3.0,
            threshold: 0.5,
            color_tint: Some(ColorRgba::rgb(0, 200, 255)),
            inner: false,
        };
        let out = render_fx_layer(&src, &fx, 0);
        // Neighboring pixel (14, 12) should receive glow halo
        let halo = out.get_pixel(14, 12);
        assert!(halo.a > 0);
        assert!(halo.b > halo.r);
    }

    #[test]
    fn particles_are_deterministic_and_animate_by_frame() {
        let src = PixelBuffer::new(32, 32);
        let fx = FxLayerData::Particles {
            preset: ParticlePreset::Sparks,
            count: 25,
            size: 2.0,
            angle_deg: 0.0,
            speed: 3.0,
            color: ColorRgba::rgb(255, 220, 80),
            seed: 99,
        };
        let f0_a = render_fx_layer(&src, &fx, 0);
        let f0_b = render_fx_layer(&src, &fx, 0);
        let f1 = render_fx_layer(&src, &fx, 5);

        assert_eq!(f0_a, f0_b, "Particles must be deterministic for same seed+frame");
        assert!(f0_a.data.iter().any(|&v| v > 0), "Particles must render visible pixels");
        assert_ne!(f0_a, f1, "Particles must move when frame_index advances");

        // Verify all 6 presets execute cleanly
        for preset in [
            ParticlePreset::Sparks,
            ParticlePreset::Embers,
            ParticlePreset::Snowflakes,
            ParticlePreset::Starlight,
            ParticlePreset::Rain,
            ParticlePreset::DustMotes,
        ] {
            let p_fx = FxLayerData::Particles {
                preset,
                count: 15,
                size: 2.0,
                angle_deg: 45.0,
                speed: 2.0,
                color: ColorRgba::WHITE,
                seed: 7,
            };
            let res = render_fx_layer(&src, &p_fx, 2);
            assert!(res.data.iter().any(|&v| v > 0));
        }
    }

    #[test]
    fn drop_shadow_chromatic_halftone_blur_pixelate_emboss_work() {
        let src = make_white_box(24, 24);

        // DropShadow
        let shadow = render_fx_layer(
            &src,
            &FxLayerData::DropShadow {
                offset_x: 3.0,
                offset_y: 3.0,
                blur_radius: 2.0,
                color: ColorRgba::BLACK,
                opacity: 0.8,
            },
            0,
        );
        // Offset region (19, 19) should have shadow alpha > 0 while original was transparent
        assert!(shadow.get_pixel(19, 19).a > 0);
        // Original box center remains white
        assert_eq!(shadow.get_pixel(12, 12), ColorRgba::WHITE);

        // ChromaticAberration
        let ca = render_fx_layer(
            &src,
            &FxLayerData::ChromaticAberration {
                shift_x: 2.0,
                shift_y: 0.0,
                glitch_scanlines: 0.3,
                seed: 12,
            },
            0,
        );
        assert!(ca.get_pixel(4, 12).r > ca.get_pixel(4, 12).b);

        // Halftone (Dot, Line, Cross)
        let mut gray = PixelBuffer::new_filled(16, 16, ColorRgba::rgb(120, 120, 120));
        for pattern in [HalftonePattern::Dot, HalftonePattern::Line, HalftonePattern::Cross] {
            let ht = render_fx_layer(
                &gray,
                &FxLayerData::Halftone {
                    cell_size: 4.0,
                    angle_deg: 30.0,
                    ink_color: ColorRgba::BLACK,
                    pattern,
                },
                0,
            );
            let min_r = ht.data.chunks_exact(4).map(|c| c[0]).min().unwrap();
            let max_r = ht.data.chunks_exact(4).map(|c| c[0]).max().unwrap();
            assert!(max_r > min_r, "Halftone {:?} should create tonal contrast", pattern);
        }

        // Blur (Gaussian, Motion, Radial)
        for mode in [BlurMode::Gaussian, BlurMode::Motion, BlurMode::Radial] {
            let bl = render_fx_layer(
                &src,
                &FxLayerData::Blur {
                    radius: 3.0,
                    angle_deg: 0.0,
                    mode,
                },
                0,
            );
            assert_eq!(bl.width, src.width);
            assert_ne!(bl, src);
        }

        // Pixelate
        gray.set_pixel(0, 0, ColorRgba::rgb(255, 0, 0));
        let pix = render_fx_layer(&gray, &FxLayerData::Pixelate { block_size: 4 }, 0);
        // Entire 4x4 top-left block should share identical averaged color
        assert_eq!(pix.get_pixel(0, 0), pix.get_pixel(3, 3));

        // Emboss
        let emb = render_fx_layer(
            &src,
            &FxLayerData::Emboss {
                angle_deg: 135.0,
                strength: 2.0,
                height: 1.0,
            },
            0,
        );
        // Top-left edge vs bottom-right edge should differ (highlight vs shadow)
        let tl = emb.get_pixel(6, 6).r;
        let br = emb.get_pixel(17, 17).r;
        assert_ne!(tl, br);
    }
}
