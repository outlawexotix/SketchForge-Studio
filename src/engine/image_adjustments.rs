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
}
