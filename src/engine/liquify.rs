use crate::types::{ColorRgba, PixelBuffer};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LiquifyMode {
    #[default]
    Push,
    Bloat,
    Pinch,
    TwirlCw,
    TwirlCcw,
}

impl LiquifyMode {
    pub const ALL: [Self; 5] = [
        Self::Push,
        Self::Bloat,
        Self::Pinch,
        Self::TwirlCw,
        Self::TwirlCcw,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Push => "Push",
            Self::Bloat => "Bloat (Expand)",
            Self::Pinch => "Pinch (Contract)",
            Self::TwirlCw => "Twirl CW",
            Self::TwirlCcw => "Twirl CCW",
        }
    }
}

#[inline]
fn sample_bilinear_rgba(buf: &PixelBuffer, fx: f32, fy: f32) -> ColorRgba {
    let w = buf.width as i32;
    let h = buf.height as i32;
    if w <= 0 || h <= 0 {
        return ColorRgba::TRANSPARENT;
    }
    let x0 = fx.floor() as i32;
    let y0 = fy.floor() as i32;
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;

    let get = |x: i32, y: i32| {
        if x < 0 || y < 0 || x >= w || y >= h {
            ColorRgba::TRANSPARENT
        } else {
            buf.get_pixel(x, y)
        }
    };

    let p00 = get(x0, y0);
    let p10 = get(x0 + 1, y0);
    let p01 = get(x0, y0 + 1);
    let p11 = get(x0 + 1, y0 + 1);

    let w00 = (1.0 - tx) * (1.0 - ty);
    let w10 = tx * (1.0 - ty);
    let w01 = (1.0 - tx) * ty;
    let w11 = tx * ty;

    let a00 = (p00.a as f32 / 255.0) * w00;
    let a10 = (p10.a as f32 / 255.0) * w10;
    let a01 = (p01.a as f32 / 255.0) * w01;
    let a11 = (p11.a as f32 / 255.0) * w11;
    let out_a = (a00 + a10 + a01 + a11).clamp(0.0, 1.0);
    if out_a <= 1e-5 {
        return ColorRgba::TRANSPARENT;
    }
    let r = ((p00.r as f32 * a00 + p10.r as f32 * a10 + p01.r as f32 * a01 + p11.r as f32 * a11)
        / out_a)
        .round()
        .clamp(0.0, 255.0) as u8;
    let g = ((p00.g as f32 * a00 + p10.g as f32 * a10 + p01.g as f32 * a01 + p11.g as f32 * a11)
        / out_a)
        .round()
        .clamp(0.0, 255.0) as u8;
    let b = ((p00.b as f32 * a00 + p10.b as f32 * a10 + p01.b as f32 * a01 + p11.b as f32 * a11)
        / out_a)
        .round()
        .clamp(0.0, 255.0) as u8;
    ColorRgba::new(r, g, b, (out_a * 255.0).round().clamp(0.0, 255.0) as u8)
}

/// Applies one interactive Liquify brush dab in-place onto `buf` inside the affected circle.
pub fn apply_liquify_dab(
    buf: &mut PixelBuffer,
    cx: f32,
    cy: f32,
    dx: f32,
    dy: f32,
    radius: f32,
    strength: f32,
    mode: LiquifyMode,
) {
    let w = buf.width as i32;
    let h = buf.height as i32;
    let r = radius.clamp(4.0, 400.0);
    let st = strength.clamp(0.02, 1.0);
    if w <= 0 || h <= 0 {
        return;
    }

    let min_x = (cx - r).floor().max(0.0) as i32;
    let max_x = (cx + r).ceil().min((w - 1) as f32) as i32;
    let min_y = (cy - r).floor().max(0.0) as i32;
    let max_y = (cy + r).ceil().min((h - 1) as f32) as i32;
    if min_x > max_x || min_y > max_y {
        return;
    }

    let patch_w = (max_x - min_x + 1) as usize;
    let patch_h = (max_y - min_y + 1) as usize;
    let mut out = vec![ColorRgba::TRANSPARENT; patch_w * patch_h];
    let r2 = r * r;

    for y in min_y..=max_y {
        let ry = y as f32 - cy;
        for x in min_x..=max_x {
            let rx = x as f32 - cx;
            let dist2 = rx * rx + ry * ry;
            let pidx = ((y - min_y) as usize) * patch_w + ((x - min_x) as usize);
            if dist2 >= r2 {
                out[pidx] = buf.get_pixel(x, y);
                continue;
            }
            let norm = (dist2.sqrt() / r).clamp(0.0, 1.0);
            // Smooth cubic/cosine falloff (1 at center -> 0 at radius edge)
            let falloff = (1.0 - norm * norm) * (1.0 - norm * norm);

            let (sx, sy) = match mode {
                LiquifyMode::Push => (x as f32 - dx * falloff * st, y as f32 - dy * falloff * st),
                LiquifyMode::Bloat => {
                    let k = 1.0 - falloff * st * 0.45;
                    (cx + rx * k, cy + ry * k)
                }
                LiquifyMode::Pinch => {
                    let k = 1.0 + falloff * st * 0.55;
                    (cx + rx * k, cy + ry * k)
                }
                LiquifyMode::TwirlCw | LiquifyMode::TwirlCcw => {
                    let sign = if mode == LiquifyMode::TwirlCw { -1.0 } else { 1.0 };
                    let theta = sign * falloff * st * 0.55;
                    let c = theta.cos();
                    let s = theta.sin();
                    (cx + rx * c - ry * s, cy + rx * s + ry * c)
                }
            };
            out[pidx] = sample_bilinear_rgba(buf, sx, sy);
        }
    }

    for y in min_y..=max_y {
        for x in min_x..=max_x {
            let pidx = ((y - min_y) as usize) * patch_w + ((x - min_x) as usize);
            buf.set_pixel(x, y, out[pidx]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn liquify_push_moves_pixel_mass_in_drag_direction() {
        let mut buf = PixelBuffer::new(32, 32);
        for y in 12..20 {
            for x in 12..20 {
                buf.set_pixel(x, y, ColorRgba::rgb(255, 0, 0));
            }
        }
        apply_liquify_dab(&mut buf, 16.0, 16.0, 6.0, 0.0, 12.0, 1.0, LiquifyMode::Push);
        // Pixel at (21, 16) which was empty should now receive pushed red paint
        assert!(buf.get_pixel(21, 16).r > 120 && buf.get_pixel(21, 16).a > 120);
    }

    #[test]
    fn liquify_bloat_expands_dot_outward() {
        let mut buf = PixelBuffer::new(32, 32);
        for y in 14..18 {
            for x in 14..18 {
                buf.set_pixel(x, y, ColorRgba::rgb(0, 200, 255));
            }
        }
        apply_liquify_dab(&mut buf, 16.0, 16.0, 0.0, 0.0, 10.0, 1.0, LiquifyMode::Bloat);
        assert!(buf.get_pixel(18, 16).a > 100, "Bloat should expand dot outward");
    }
}
