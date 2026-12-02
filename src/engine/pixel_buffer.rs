use std::f32::consts::PI;

use crate::types::{ColorRgba, PixelBuffer, ResampleFilter};

impl PixelBuffer {
    pub fn new(width: u32, height: u32) -> Self {
        let len = (width as usize)
            .saturating_mul(height as usize)
            .saturating_mul(4);
        Self {
            width,
            height,
            data: vec![0; len],
        }
    }

    pub fn new_filled(width: u32, height: u32, fill: ColorRgba) -> Self {
        let mut buf = Self::new(width, height);
        buf.fill(fill);
        buf
    }

    pub fn clear(&mut self) {
        self.data.fill(0);
    }

    pub fn fill(&mut self, color: ColorRgba) {
        let rgba = [color.r, color.g, color.b, color.a];
        for chunk in self.data.chunks_exact_mut(4) {
            chunk.copy_from_slice(&rgba);
        }
    }

    #[inline]
    pub fn get_pixel(&self, x: i32, y: i32) -> ColorRgba {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return ColorRgba::TRANSPARENT;
        }
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        if idx + 3 >= self.data.len() {
            return ColorRgba::TRANSPARENT;
        }
        ColorRgba::new(
            self.data[idx],
            self.data[idx + 1],
            self.data[idx + 2],
            self.data[idx + 3],
        )
    }

    #[inline]
    pub fn set_pixel(&mut self, x: i32, y: i32, color: ColorRgba) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        if idx + 3 >= self.data.len() {
            return;
        }
        self.data[idx] = color.r;
        self.data[idx + 1] = color.g;
        self.data[idx + 2] = color.b;
        self.data[idx + 3] = color.a;
    }

    pub fn crop(&self, x: i32, y: i32, w: i32, h: i32) -> PixelBuffer {
        let out_w = w.max(1) as u32;
        let out_h = h.max(1) as u32;
        let mut out = PixelBuffer::new(out_w, out_h);

        for oy in 0..out_h as i32 {
            let sy = y.saturating_add(oy);
            if sy < 0 || sy >= self.height as i32 {
                continue;
            }
            for ox in 0..out_w as i32 {
                let sx = x.saturating_add(ox);
                if sx < 0 || sx >= self.width as i32 {
                    continue;
                }
                out.set_pixel(ox, oy, self.get_pixel(sx, sy));
            }
        }
        out
    }

    pub fn resize_canvas(
        &self,
        new_w: u32,
        new_h: u32,
        anchor_x: f32,
        anchor_y: f32,
    ) -> PixelBuffer {
        let out_w = new_w.max(1);
        let out_h = new_h.max(1);
        let ax = anchor_x.clamp(0.0, 1.0);
        let ay = anchor_y.clamp(0.0, 1.0);

        let offset_x = ((out_w as f32 - self.width as f32) * ax).round() as i32;
        let offset_y = ((out_h as f32 - self.height as f32) * ay).round() as i32;

        let mut out = PixelBuffer::new(out_w, out_h);
        for sy in 0..self.height as i32 {
            let dy = sy + offset_y;
            if dy < 0 || dy >= out_h as i32 {
                continue;
            }
            for sx in 0..self.width as i32 {
                let dx = sx + offset_x;
                if dx < 0 || dx >= out_w as i32 {
                    continue;
                }
                out.set_pixel(dx, dy, self.get_pixel(sx, sy));
            }
        }
        out
    }

    pub fn resample(&self, new_w: u32, new_h: u32, filter: ResampleFilter) -> PixelBuffer {
        let out_w = new_w.max(1);
        let out_h = new_h.max(1);

        if self.width == 0 || self.height == 0 {
            return PixelBuffer::new(out_w, out_h);
        }
        if out_w == self.width && out_h == self.height {
            return self.clone();
        }

        if filter == ResampleFilter::Nearest {
            return self.resample_nearest(out_w, out_h);
        }

        let src_w = self.width as usize;
        let src_h = self.height as usize;
        let dst_w = out_w as usize;
        let dst_h = out_h as usize;

        // Convert source RGBA8 into premultiplied linear float [r*a, g*a, b*a, a]
        let mut premul = vec![[0.0_f32; 4]; src_w * src_h];
        for i in 0..(src_w * src_h) {
            let b = i * 4;
            let a = self.data[b + 3] as f32 / 255.0;
            premul[i] = [
                (self.data[b] as f32 / 255.0) * a,
                (self.data[b + 1] as f32 / 255.0) * a,
                (self.data[b + 2] as f32 / 255.0) * a,
                a,
            ];
        }

        // Horizontal pass: src_w x src_h -> dst_w x src_h
        let x_weights = build_resample_weights(src_w, dst_w, filter);
        let mut horiz = vec![[0.0_f32; 4]; dst_w * src_h];
        for y in 0..src_h {
            let src_row = y * src_w;
            let dst_row = y * dst_w;
            for (dx, taps) in x_weights.iter().enumerate() {
                let mut acc = [0.0_f32; 4];
                for &(sx, w) in taps {
                    let p = premul[src_row + sx];
                    acc[0] += p[0] * w;
                    acc[1] += p[1] * w;
                    acc[2] += p[2] * w;
                    acc[3] += p[3] * w;
                }
                horiz[dst_row + dx] = acc;
            }
        }

        // Vertical pass: dst_w x src_h -> dst_w x dst_h
        let y_weights = build_resample_weights(src_h, dst_h, filter);
        let mut out = PixelBuffer::new(out_w, out_h);
        for (dy, taps) in y_weights.iter().enumerate() {
            for dx in 0..dst_w {
                let mut acc = [0.0_f32; 4];
                for &(sy, w) in taps {
                    let p = horiz[sy * dst_w + dx];
                    acc[0] += p[0] * w;
                    acc[1] += p[1] * w;
                    acc[2] += p[2] * w;
                    acc[3] += p[3] * w;
                }
                let a = acc[3].clamp(0.0, 1.0);
                let (r, g, b) = if a > 1e-6 {
                    (
                        (acc[0] / a).clamp(0.0, 1.0),
                        (acc[1] / a).clamp(0.0, 1.0),
                        (acc[2] / a).clamp(0.0, 1.0),
                    )
                } else {
                    (0.0, 0.0, 0.0)
                };
                let idx = (dy * dst_w + dx) * 4;
                out.data[idx] = (r * 255.0).round() as u8;
                out.data[idx + 1] = (g * 255.0).round() as u8;
                out.data[idx + 2] = (b * 255.0).round() as u8;
                out.data[idx + 3] = (a * 255.0).round() as u8;
            }
        }

        out
    }

    fn resample_nearest(&self, out_w: u32, out_h: u32) -> PixelBuffer {
        let mut out = PixelBuffer::new(out_w, out_h);
        let x_ratio = self.width as f32 / out_w as f32;
        let y_ratio = self.height as f32 / out_h as f32;
        let max_x = (self.width - 1) as i32;
        let max_y = (self.height - 1) as i32;

        for dy in 0..out_h {
            let sy = (((dy as f32 + 0.5) * y_ratio).floor() as i32).clamp(0, max_y);
            for dx in 0..out_w {
                let sx = (((dx as f32 + 0.5) * x_ratio).floor() as i32).clamp(0, max_x);
                out.set_pixel(dx as i32, dy as i32, self.get_pixel(sx, sy));
            }
        }
        out
    }

    pub fn flip(&self, horizontal: bool) -> PixelBuffer {
        let mut out = PixelBuffer::new(self.width, self.height);
        for y in 0..self.height as i32 {
            let dy = if horizontal {
                y
            } else {
                (self.height as i32) - 1 - y
            };
            for x in 0..self.width as i32 {
                let dx = if horizontal {
                    (self.width as i32) - 1 - x
                } else {
                    x
                };
                out.set_pixel(dx, dy, self.get_pixel(x, y));
            }
        }
        out
    }

    pub fn rotate90(&self, clockwise: bool) -> PixelBuffer {
        let out_w = self.height;
        let out_h = self.width;
        let mut out = PixelBuffer::new(out_w, out_h);

        for y in 0..self.height as i32 {
            for x in 0..self.width as i32 {
                let (dx, dy) = if clockwise {
                    ((self.height as i32) - 1 - y, x)
                } else {
                    (y, (self.width as i32) - 1 - x)
                };
                out.set_pixel(dx, dy, self.get_pixel(x, y));
            }
        }
        out
    }
}

fn filter_radius(filter: ResampleFilter) -> f32 {
    match filter {
        ResampleFilter::Nearest => 0.5,
        ResampleFilter::Bilinear => 1.0,
        ResampleFilter::Bicubic => 2.0,
        ResampleFilter::Lanczos => 3.0,
    }
}

fn eval_kernel(filter: ResampleFilter, x: f32) -> f32 {
    let ax = x.abs();
    match filter {
        ResampleFilter::Nearest => {
            if ax <= 0.5 {
                1.0
            } else {
                0.0
            }
        }
        ResampleFilter::Bilinear => (1.0 - ax).max(0.0),
        ResampleFilter::Bicubic => {
            // Catmull-Rom spline (a = -0.5)
            if ax < 1.0 {
                (1.5 * ax - 2.5) * ax * ax + 1.0
            } else if ax < 2.0 {
                ((-0.5 * ax + 2.5) * ax - 4.0) * ax + 2.0
            } else {
                0.0
            }
        }
        ResampleFilter::Lanczos => {
            const A: f32 = 3.0;
            if ax < 1e-6 {
                1.0
            } else if ax < A {
                let pix = PI * ax;
                let pix_a = pix / A;
                (pix.sin() / pix) * (pix_a.sin() / pix_a)
            } else {
                0.0
            }
        }
    }
}

fn build_resample_weights(
    src_len: usize,
    dst_len: usize,
    filter: ResampleFilter,
) -> Vec<Vec<(usize, f32)>> {
    let ratio = src_len as f32 / dst_len as f32;
    let scale = ratio.max(1.0);
    let support = filter_radius(filter) * scale;
    let max_idx = (src_len as i32) - 1;

    let mut table = Vec::with_capacity(dst_len);
    for dst_i in 0..dst_len {
        let center = (dst_i as f32 + 0.5) * ratio - 0.5;
        let left = (center - support).floor() as i32;
        let right = (center + support).ceil() as i32;

        let mut taps = Vec::with_capacity((right - left + 1).max(1) as usize);
        let mut sum = 0.0_f32;
        for src_i in left..=right {
            let clamped = src_i.clamp(0, max_idx) as usize;
            let dist = (src_i as f32 - center) / scale;
            let w = eval_kernel(filter, dist);
            if w.abs() > 1e-7 {
                taps.push((clamped, w));
                sum += w;
            }
        }

        if sum.abs() > 1e-7 {
            let inv = 1.0 / sum;
            for tap in &mut taps {
                tap.1 *= inv;
            }
        } else {
            let fallback = (center.round() as i32).clamp(0, max_idx) as usize;
            taps.clear();
            taps.push((fallback, 1.0));
        }
        table.push(taps);
    }
    table
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{ALL_BLEND_MODES, ALL_BRUSH_SETS, MAX_FLIPBOOK_FRAMES};

    #[test]
    fn constants_match_spec() {
        assert_eq!(ALL_BLEND_MODES.len(), 25);
        assert_eq!(ALL_BRUSH_SETS.len(), 18);
        assert_eq!(MAX_FLIPBOOK_FRAMES, 1000);
    }

    #[test]
    fn oob_get_and_set_pixel_are_safe() {
        let mut buf = PixelBuffer::new(4, 4);
        assert_eq!(buf.get_pixel(-1, 0), ColorRgba::TRANSPARENT);
        assert_eq!(buf.get_pixel(0, -5), ColorRgba::TRANSPARENT);
        assert_eq!(buf.get_pixel(4, 0), ColorRgba::TRANSPARENT);
        assert_eq!(buf.get_pixel(0, 4), ColorRgba::TRANSPARENT);

        buf.set_pixel(-1, -1, ColorRgba::WHITE);
        buf.set_pixel(4, 4, ColorRgba::WHITE);
        assert!(buf.data.iter().all(|&b| b == 0));

        let c = ColorRgba::new(10, 20, 30, 40);
        buf.set_pixel(2, 3, c);
        assert_eq!(buf.get_pixel(2, 3), c);

        buf.clear();
        assert_eq!(buf.get_pixel(2, 3), ColorRgba::TRANSPARENT);
    }

    #[test]
    fn crop_handles_zero_negative_and_oob_safely() {
        let mut buf = PixelBuffer::new(4, 4);
        let red = ColorRgba::rgb(255, 0, 0);
        buf.set_pixel(1, 2, red);

        let zero = buf.crop(0, 0, 0, 0);
        assert_eq!(zero.width, 1);
        assert_eq!(zero.height, 1);

        let neg = buf.crop(-10, -10, -5, -3);
        assert_eq!(neg.width, 1);
        assert_eq!(neg.height, 1);
        assert_eq!(neg.get_pixel(0, 0), ColorRgba::TRANSPARENT);

        let cropped = buf.crop(-1, 1, 4, 3);
        assert_eq!(cropped.width, 4);
        assert_eq!(cropped.height, 3);
        assert_eq!(cropped.get_pixel(0, 0), ColorRgba::TRANSPARENT);
        assert_eq!(cropped.get_pixel(2, 1), red);
    }

    #[test]
    fn resize_canvas_anchors_correctly() {
        let src = PixelBuffer::new_filled(2, 2, ColorRgba::rgb(10, 20, 30));
        let centered = src.resize_canvas(4, 4, 0.5, 0.5);
        assert_eq!(centered.width, 4);
        assert_eq!(centered.height, 4);
        assert_eq!(centered.get_pixel(0, 0), ColorRgba::TRANSPARENT);
        assert_eq!(centered.get_pixel(1, 1), ColorRgba::rgb(10, 20, 30));
        assert_eq!(centered.get_pixel(2, 2), ColorRgba::rgb(10, 20, 30));
        assert_eq!(centered.get_pixel(3, 3), ColorRgba::TRANSPARENT);
    }

    #[test]
    fn resample_all_four_filters_preserve_solid_color_and_dimensions() {
        let color = ColorRgba::new(120, 60, 200, 180);
        let src = PixelBuffer::new_filled(8, 6, color);

        for filter in [
            ResampleFilter::Nearest,
            ResampleFilter::Bilinear,
            ResampleFilter::Bicubic,
            ResampleFilter::Lanczos,
        ] {
            let up = src.resample(16, 12, filter);
            assert_eq!(up.width, 16);
            assert_eq!(up.height, 12);
            let px = up.get_pixel(8, 6);
            assert!((px.r as i32 - color.r as i32).abs() <= 1);
            assert!((px.g as i32 - color.g as i32).abs() <= 1);
            assert!((px.b as i32 - color.b as i32).abs() <= 1);
            assert!((px.a as i32 - color.a as i32).abs() <= 1);

            let down = src.resample(4, 3, filter);
            assert_eq!(down.width, 4);
            assert_eq!(down.height, 3);
            let px2 = down.get_pixel(2, 1);
            assert!((px2.r as i32 - color.r as i32).abs() <= 1);
            assert!((px2.g as i32 - color.g as i32).abs() <= 1);
            assert!((px2.b as i32 - color.b as i32).abs() <= 1);
            assert!((px2.a as i32 - color.a as i32).abs() <= 1);
        }
    }

    #[test]
    fn resample_premultiplied_alpha_avoids_dark_fringing() {
        let mut src = PixelBuffer::new(2, 1);
        src.set_pixel(0, 0, ColorRgba::new(255, 0, 0, 255));
        src.set_pixel(1, 0, ColorRgba::new(0, 0, 0, 0));

        let down = src.resample(1, 1, ResampleFilter::Bilinear);
        let px = down.get_pixel(0, 0);
        // Premultiplied average: r*a = 0.5, a = 0.5 => unpremultiplied r = 1.0 (255), a = 128
        assert_eq!(px.r, 255);
        assert_eq!(px.g, 0);
        assert_eq!(px.b, 0);
        assert!((px.a as i32 - 128).abs() <= 1);
    }

    #[test]
    fn flip_horizontal_and_vertical() {
        let mut buf = PixelBuffer::new(2, 2);
        let c00 = ColorRgba::rgb(1, 0, 0);
        let c10 = ColorRgba::rgb(2, 0, 0);
        let c01 = ColorRgba::rgb(3, 0, 0);
        let c11 = ColorRgba::rgb(4, 0, 0);
        buf.set_pixel(0, 0, c00);
        buf.set_pixel(1, 0, c10);
        buf.set_pixel(0, 1, c01);
        buf.set_pixel(1, 1, c11);

        let fh = buf.flip(true);
        assert_eq!(fh.get_pixel(0, 0), c10);
        assert_eq!(fh.get_pixel(1, 0), c00);
        assert_eq!(fh.get_pixel(0, 1), c11);
        assert_eq!(fh.get_pixel(1, 1), c01);

        let fv = buf.flip(false);
        assert_eq!(fv.get_pixel(0, 0), c01);
        assert_eq!(fv.get_pixel(1, 0), c11);
        assert_eq!(fv.get_pixel(0, 1), c00);
        assert_eq!(fv.get_pixel(1, 1), c10);
    }

    #[test]
    fn rotate90_clockwise_and_counterclockwise() {
        // 3x2 buffer
        let mut buf = PixelBuffer::new(3, 2);
        let tl = ColorRgba::rgb(10, 0, 0);
        let tr = ColorRgba::rgb(20, 0, 0);
        let bl = ColorRgba::rgb(30, 0, 0);
        buf.set_pixel(0, 0, tl);
        buf.set_pixel(2, 0, tr);
        buf.set_pixel(0, 1, bl);

        let cw = buf.rotate90(true);
        assert_eq!(cw.width, 2);
        assert_eq!(cw.height, 3);
        assert_eq!(cw.get_pixel(1, 0), tl);
        assert_eq!(cw.get_pixel(1, 2), tr);
        assert_eq!(cw.get_pixel(0, 0), bl);

        let ccw = buf.rotate90(false);
        assert_eq!(ccw.width, 2);
        assert_eq!(ccw.height, 3);
        assert_eq!(ccw.get_pixel(0, 2), tl);
        assert_eq!(ccw.get_pixel(0, 0), tr);
        assert_eq!(ccw.get_pixel(1, 2), bl);

        // CW then CCW restores original
        assert_eq!(cw.rotate90(false), buf);
    }
}
