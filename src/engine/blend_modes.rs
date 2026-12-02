use crate::types::{BlendMode, ColorRgba, PixelBuffer, SelectionMask};

#[derive(Debug, Clone)]
pub struct CompositeOptions<'a> {
    pub mode: BlendMode,
    pub opacity: f32,
    pub preserve_alpha: bool,
    pub clipping_base: Option<&'a PixelBuffer>,
    pub alpha_mask: Option<&'a PixelBuffer>,
    pub inverse_alpha_mask: Option<&'a PixelBuffer>,
    pub selection_mask: Option<&'a SelectionMask>,
}

impl Default for CompositeOptions<'_> {
    fn default() -> Self {
        Self {
            mode: BlendMode::Normal,
            opacity: 1.0,
            preserve_alpha: false,
            clipping_base: None,
            alpha_mask: None,
            inverse_alpha_mask: None,
            selection_mask: None,
        }
    }
}

#[inline]
fn to_u8(v: f32) -> u8 {
    if !v.is_finite() {
        return 0;
    }
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[inline]
pub fn blend_channel(mode: BlendMode, bg: u8, fg: u8) -> u8 {
    let b = bg as f32 / 255.0;
    let f = fg as f32 / 255.0;

    let res = match mode {
        BlendMode::Normal | BlendMode::Replace => f,
        BlendMode::Multiply => b * f,
        BlendMode::Add => (b + f).min(1.0),
        BlendMode::Screen => 1.0 - (1.0 - b) * (1.0 - f),
        BlendMode::Overlay => {
            if b < 0.5 {
                2.0 * b * f
            } else {
                1.0 - 2.0 * (1.0 - b) * (1.0 - f)
            }
        }
        BlendMode::Darken => b.min(f),
        BlendMode::Lighten => b.max(f),
        BlendMode::ColorBurn => {
            if b >= 1.0 {
                1.0
            } else if f <= 0.0 {
                0.0
            } else {
                (1.0 - (1.0 - b) / f).max(0.0)
            }
        }
        BlendMode::ColorDodge => {
            if b <= 0.0 {
                0.0
            } else if f >= 1.0 {
                1.0
            } else {
                (b / (1.0 - f)).min(1.0)
            }
        }
        BlendMode::LinearBurn => (b + f - 1.0).max(0.0),
        BlendMode::SoftLight => {
            if f <= 0.5 {
                b - (1.0 - 2.0 * f) * b * (1.0 - b)
            } else {
                let d = if b <= 0.25 {
                    ((16.0 * b - 12.0) * b + 4.0) * b
                } else {
                    b.sqrt()
                };
                b + (2.0 * f - 1.0) * (d - b)
            }
        }
        BlendMode::HardLight => {
            if f < 0.5 {
                2.0 * b * f
            } else {
                1.0 - 2.0 * (1.0 - b) * (1.0 - f)
            }
        }
        BlendMode::VividLight => {
            if f <= 0.5 {
                let f2 = 2.0 * f;
                if f2 <= 0.0 {
                    0.0
                } else {
                    (1.0 - (1.0 - b) / f2).clamp(0.0, 1.0)
                }
            } else {
                let f2 = 2.0 * (f - 0.5);
                if f2 >= 1.0 {
                    1.0
                } else {
                    (b / (1.0 - f2)).clamp(0.0, 1.0)
                }
            }
        }
        BlendMode::LinearLight => (b + 2.0 * f - 1.0).clamp(0.0, 1.0),
        BlendMode::PinLight => {
            if f < 0.5 {
                b.min(2.0 * f)
            } else {
                b.max(2.0 * (f - 0.5))
            }
        }
        BlendMode::HardMix => {
            if b + f >= 1.0 {
                1.0
            } else {
                0.0
            }
        }
        BlendMode::Difference => (b - f).abs(),
        BlendMode::Exclusion => b + f - 2.0 * b * f,
        BlendMode::Glow => (b + f * (1.0 + 0.5 * b)).min(1.0),
        BlendMode::SoftGlow => (b + f * (1.0 - b) * 0.75 + f * f * 0.25).min(1.0),
        // Non-separable HSL modes fall back to foreground channel if invoked per-channel.
        BlendMode::Hue | BlendMode::Saturation | BlendMode::Color | BlendMode::Luminosity => f,
    };

    to_u8(res)
}

#[inline]
fn rec601_lum(c: [f32; 3]) -> f32 {
    0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]
}

#[inline]
fn color_sat(c: [f32; 3]) -> f32 {
    c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2])
}

#[inline]
fn clip_color(mut c: [f32; 3]) -> [f32; 3] {
    let l = rec601_lum(c);
    let n = c[0].min(c[1]).min(c[2]);
    let x = c[0].max(c[1]).max(c[2]);

    if n < 0.0 {
        let denom = l - n;
        if denom > 1e-6 {
            for v in &mut c {
                *v = l + ((*v - l) * l) / denom;
            }
        }
    }
    if x > 1.0 {
        let denom = x - l;
        if denom > 1e-6 {
            for v in &mut c {
                *v = l + ((*v - l) * (1.0 - l)) / denom;
            }
        }
    }
    [
        c[0].clamp(0.0, 1.0),
        c[1].clamp(0.0, 1.0),
        c[2].clamp(0.0, 1.0),
    ]
}

#[inline]
fn set_lum(c: [f32; 3], l: f32) -> [f32; 3] {
    let d = l - rec601_lum(c);
    clip_color([c[0] + d, c[1] + d, c[2] + d])
}

#[inline]
fn set_sat(c: [f32; 3], s: f32) -> [f32; 3] {
    let mut idx = [0usize, 1, 2];
    if c[idx[0]] > c[idx[1]] {
        idx.swap(0, 1);
    }
    if c[idx[1]] > c[idx[2]] {
        idx.swap(1, 2);
    }
    if c[idx[0]] > c[idx[1]] {
        idx.swap(0, 1);
    }
    let min_i = idx[0];
    let mid_i = idx[1];
    let max_i = idx[2];

    let mut out = [0.0_f32; 3];
    let range = c[max_i] - c[min_i];
    if range > 1e-6 {
        out[mid_i] = ((c[mid_i] - c[min_i]) * s) / range;
        out[max_i] = s;
        out[min_i] = 0.0;
    }
    out
}

pub fn blend_pixel_rgb(mode: BlendMode, bg: [u8; 3], fg: [u8; 3]) -> [u8; 3] {
    match mode {
        BlendMode::Hue | BlendMode::Saturation | BlendMode::Color | BlendMode::Luminosity => {
            let b = [bg[0] as f32 / 255.0, bg[1] as f32 / 255.0, bg[2] as f32 / 255.0];
            let f = [fg[0] as f32 / 255.0, fg[1] as f32 / 255.0, fg[2] as f32 / 255.0];
            let res = match mode {
                BlendMode::Hue => set_lum(set_sat(f, color_sat(b)), rec601_lum(b)),
                BlendMode::Saturation => set_lum(set_sat(b, color_sat(f)), rec601_lum(b)),
                BlendMode::Color => set_lum(f, rec601_lum(b)),
                BlendMode::Luminosity => set_lum(b, rec601_lum(f)),
                _ => unreachable!(),
            };
            [to_u8(res[0]), to_u8(res[1]), to_u8(res[2])]
        }
        _ => [
            blend_channel(mode, bg[0], fg[0]),
            blend_channel(mode, bg[1], fg[1]),
            blend_channel(mode, bg[2], fg[2]),
        ],
    }
}

pub fn composite_buffer_over(
    dst: &mut PixelBuffer,
    src: &PixelBuffer,
    opts: &CompositeOptions<'_>,
) {
    let w = dst.width.min(src.width);
    let h = dst.height.min(src.height);
    let opacity = opts.opacity.clamp(0.0, 1.0);
    if w == 0 || h == 0 || opacity <= 0.0 {
        return;
    }

    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let mut mask_factor = 1.0_f32;
            if let Some(clip) = opts.clipping_base {
                mask_factor *= clip.get_pixel(x, y).a as f32 / 255.0;
            }
            if let Some(amask) = opts.alpha_mask {
                mask_factor *= amask.get_pixel(x, y).a as f32 / 255.0;
            }
            if let Some(inv_mask) = opts.inverse_alpha_mask {
                mask_factor *= 1.0 - (inv_mask.get_pixel(x, y).a as f32 / 255.0);
            }
            if let Some(sel) = opts.selection_mask {
                mask_factor *= sel.get(x, y) as f32 / 255.0;
            }

            if mask_factor <= 0.0 {
                continue;
            }

            let src_px = src.get_pixel(x, y);
            let dst_px = dst.get_pixel(x, y);

            if opts.mode == BlendMode::Replace {
                let weight = opacity * mask_factor;
                if opts.preserve_alpha {
                    if dst_px.a == 0 {
                        continue;
                    }
                    let inv = 1.0 - weight;
                    let r = (dst_px.r as f32 * inv + src_px.r as f32 * weight).round() as u8;
                    let g = (dst_px.g as f32 * inv + src_px.g as f32 * weight).round() as u8;
                    let b = (dst_px.b as f32 * inv + src_px.b as f32 * weight).round() as u8;
                    dst.set_pixel(x, y, ColorRgba::new(r, g, b, dst_px.a));
                } else {
                    let inv = 1.0 - weight;
                    let da = dst_px.a as f32 / 255.0;
                    let sa = src_px.a as f32 / 255.0;
                    let out_a = (da * inv + sa * weight).clamp(0.0, 1.0);
                    if out_a <= 1e-6 {
                        dst.set_pixel(x, y, ColorRgba::TRANSPARENT);
                    } else {
                        let dw = da * inv;
                        let sw = sa * weight;
                        let r = to_u8(((dst_px.r as f32 / 255.0) * dw + (src_px.r as f32 / 255.0) * sw) / out_a);
                        let g = to_u8(((dst_px.g as f32 / 255.0) * dw + (src_px.g as f32 / 255.0) * sw) / out_a);
                        let b = to_u8(((dst_px.b as f32 / 255.0) * dw + (src_px.b as f32 / 255.0) * sw) / out_a);
                        dst.set_pixel(x, y, ColorRgba::new(r, g, b, to_u8(out_a)));
                    }
                }
                continue;
            }

            let src_a = (src_px.a as f32 / 255.0) * opacity * mask_factor;
            if src_a <= 0.0 {
                continue;
            }

            let dst_a = dst_px.a as f32 / 255.0;
            let blended = blend_pixel_rgb(
                opts.mode,
                [dst_px.r, dst_px.g, dst_px.b],
                [src_px.r, src_px.g, src_px.b],
            );

            let sb = [
                blended[0] as f32 / 255.0,
                blended[1] as f32 / 255.0,
                blended[2] as f32 / 255.0,
            ];
            let s_raw = [
                src_px.r as f32 / 255.0,
                src_px.g as f32 / 255.0,
                src_px.b as f32 / 255.0,
            ];
            let d_raw = [
                dst_px.r as f32 / 255.0,
                dst_px.g as f32 / 255.0,
                dst_px.b as f32 / 255.0,
            ];

            if opts.preserve_alpha {
                if dst_a <= 0.0 {
                    continue;
                }
                let inv_sa = 1.0 - src_a;
                let r = to_u8(inv_sa * d_raw[0] + src_a * sb[0]);
                let g = to_u8(inv_sa * d_raw[1] + src_a * sb[1]);
                let b = to_u8(inv_sa * d_raw[2] + src_a * sb[2]);
                dst.set_pixel(x, y, ColorRgba::new(r, g, b, dst_px.a));
            } else {
                let out_a = src_a + dst_a * (1.0 - src_a);
                if out_a <= 1e-6 {
                    dst.set_pixel(x, y, ColorRgba::TRANSPARENT);
                    continue;
                }
                let cs_eff = [
                    (1.0 - dst_a) * s_raw[0] + dst_a * sb[0],
                    (1.0 - dst_a) * s_raw[1] + dst_a * sb[1],
                    (1.0 - dst_a) * s_raw[2] + dst_a * sb[2],
                ];
                let d_weight = dst_a * (1.0 - src_a);
                let out_r = to_u8((src_a * cs_eff[0] + d_weight * d_raw[0]) / out_a);
                let out_g = to_u8((src_a * cs_eff[1] + d_weight * d_raw[1]) / out_a);
                let out_b = to_u8((src_a * cs_eff[2] + d_weight * d_raw[2]) / out_a);
                let out_a_u8 = to_u8(out_a);
                dst.set_pixel(x, y, ColorRgba::new(out_r, out_g, out_b, out_a_u8));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{ALL_BLEND_MODES, ALL_BRUSH_SETS, MAX_FLIPBOOK_FRAMES};

    #[test]
    fn registry_counts_and_display_names() {
        assert_eq!(ALL_BLEND_MODES.len(), 25);
        assert_eq!(ALL_BRUSH_SETS.len(), 18);
        assert_eq!(MAX_FLIPBOOK_FRAMES, 1000);
        for mode in ALL_BLEND_MODES {
            assert!(!mode.display_name().is_empty());
        }
        for set in ALL_BRUSH_SETS {
            assert!(!set.display_name().is_empty());
        }
    }

    #[test]
    fn all_25_blend_modes_safe_on_extremes_and_midtones() {
        let samples = [
            ([0, 0, 0], [0, 0, 0]),
            ([255, 255, 255], [255, 255, 255]),
            ([0, 0, 0], [255, 255, 255]),
            ([255, 255, 255], [0, 0, 0]),
            ([128, 64, 192], [128, 64, 192]),
            ([128, 64, 192], [0, 0, 0]),
            ([128, 64, 192], [255, 255, 255]),
        ];

        for mode in ALL_BLEND_MODES {
            for (bg, fg) in samples {
                let out = blend_pixel_rgb(mode, bg, fg);
                // Verify all channels are valid u8 values and round-trip without panic
                let _ = (out[0], out[1], out[2]);
            }
        }
    }

    #[test]
    fn exact_math_for_key_blend_modes() {
        // Multiply: (128/255) * (128/255) * 255 ≈ 64
        assert!((blend_channel(BlendMode::Multiply, 128, 128) as i32 - 64).abs() <= 1);
        assert_eq!(blend_channel(BlendMode::Multiply, 255, 100), 100);
        assert_eq!(blend_channel(BlendMode::Multiply, 0, 200), 0);

        // Add
        assert_eq!(blend_channel(BlendMode::Add, 100, 120), 220);
        assert_eq!(blend_channel(BlendMode::Add, 200, 150), 255);

        // Screen: 1 - (1 - 0.5)*(1 - 0.5) = 0.75 -> 191
        assert!((blend_channel(BlendMode::Screen, 128, 128) as i32 - 191).abs() <= 1);
        assert_eq!(blend_channel(BlendMode::Screen, 0, 100), 100);
        assert_eq!(blend_channel(BlendMode::Screen, 255, 100), 255);

        // Difference
        assert_eq!(blend_channel(BlendMode::Difference, 200, 50), 150);
        assert_eq!(blend_channel(BlendMode::Difference, 50, 200), 150);
        assert_eq!(blend_channel(BlendMode::Difference, 128, 128), 0);

        // Replace
        assert_eq!(blend_channel(BlendMode::Replace, 200, 42), 42);

        // Division-by-zero edge cases
        assert_eq!(blend_channel(BlendMode::ColorDodge, 255, 255), 255);
        assert_eq!(blend_channel(BlendMode::ColorBurn, 0, 0), 0);
        assert_eq!(blend_channel(BlendMode::VividLight, 0, 0), 0);
        assert_eq!(blend_channel(BlendMode::VividLight, 255, 255), 255);
    }

    #[test]
    fn composite_replace_overwrites_including_transparency() {
        let mut dst = PixelBuffer::new_filled(2, 2, ColorRgba::new(200, 100, 50, 255));
        let mut src = PixelBuffer::new(2, 2);
        src.set_pixel(0, 0, ColorRgba::new(10, 20, 30, 128));
        // (1, 0) is transparent

        let opts = CompositeOptions {
            mode: BlendMode::Replace,
            opacity: 1.0,
            ..Default::default()
        };
        composite_buffer_over(&mut dst, &src, &opts);

        assert_eq!(dst.get_pixel(0, 0), ColorRgba::new(10, 20, 30, 128));
        assert_eq!(dst.get_pixel(1, 0), ColorRgba::TRANSPARENT);
    }

    #[test]
    fn composite_preserve_alpha_keeps_dst_alpha_and_skips_transparent_dst() {
        let mut dst = PixelBuffer::new(2, 1);
        dst.set_pixel(0, 0, ColorRgba::new(0, 0, 255, 128));
        dst.set_pixel(1, 0, ColorRgba::TRANSPARENT);

        let src = PixelBuffer::new_filled(2, 1, ColorRgba::new(255, 0, 0, 255));
        let opts = CompositeOptions {
            mode: BlendMode::Normal,
            opacity: 1.0,
            preserve_alpha: true,
            ..Default::default()
        };
        composite_buffer_over(&mut dst, &src, &opts);

        assert_eq!(dst.get_pixel(0, 0), ColorRgba::new(255, 0, 0, 128));
        assert_eq!(dst.get_pixel(1, 0), ColorRgba::TRANSPARENT);
    }

    #[test]
    fn composite_respects_clipping_alpha_inverse_and_selection_masks() {
        let src = PixelBuffer::new_filled(4, 1, ColorRgba::rgb(255, 0, 0));

        // 1. Clipping base
        let mut dst = PixelBuffer::new_filled(4, 1, ColorRgba::rgb(0, 0, 255));
        let mut clip = PixelBuffer::new(4, 1);
        clip.set_pixel(0, 0, ColorRgba::new(0, 0, 0, 255));
        let opts = CompositeOptions {
            clipping_base: Some(&clip),
            ..Default::default()
        };
        composite_buffer_over(&mut dst, &src, &opts);
        assert_eq!(dst.get_pixel(0, 0), ColorRgba::rgb(255, 0, 0));
        assert_eq!(dst.get_pixel(1, 0), ColorRgba::rgb(0, 0, 255));

        // 2. Alpha mask
        let mut dst = PixelBuffer::new_filled(4, 1, ColorRgba::rgb(0, 0, 255));
        let mut amask = PixelBuffer::new(4, 1);
        amask.set_pixel(1, 0, ColorRgba::new(255, 255, 255, 255));
        let opts = CompositeOptions {
            alpha_mask: Some(&amask),
            ..Default::default()
        };
        composite_buffer_over(&mut dst, &src, &opts);
        assert_eq!(dst.get_pixel(0, 0), ColorRgba::rgb(0, 0, 255));
        assert_eq!(dst.get_pixel(1, 0), ColorRgba::rgb(255, 0, 0));

        // 3. Inverse alpha mask
        let mut dst = PixelBuffer::new_filled(4, 1, ColorRgba::rgb(0, 0, 255));
        let mut inv = PixelBuffer::new(4, 1);
        inv.set_pixel(2, 0, ColorRgba::new(255, 255, 255, 255));
        let opts = CompositeOptions {
            inverse_alpha_mask: Some(&inv),
            ..Default::default()
        };
        composite_buffer_over(&mut dst, &src, &opts);
        assert_eq!(dst.get_pixel(0, 0), ColorRgba::rgb(255, 0, 0));
        assert_eq!(dst.get_pixel(2, 0), ColorRgba::rgb(0, 0, 255));

        // 4. Selection mask
        let mut dst = PixelBuffer::new_filled(4, 1, ColorRgba::rgb(0, 0, 255));
        let mut sel = SelectionMask::new(4, 1);
        sel.set(3, 0, 255);
        let opts = CompositeOptions {
            selection_mask: Some(&sel),
            ..Default::default()
        };
        composite_buffer_over(&mut dst, &src, &opts);
        assert_eq!(dst.get_pixel(0, 0), ColorRgba::rgb(0, 0, 255));
        assert_eq!(dst.get_pixel(3, 0), ColorRgba::rgb(255, 0, 0));
    }
}
