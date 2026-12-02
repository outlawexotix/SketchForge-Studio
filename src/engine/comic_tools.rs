use std::f32::consts::PI;

use crate::engine::compositor::render_text_layer;
use crate::types::{ColorRgba, PixelBuffer, TextAlign, TextLayerData};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SpeechBubbleStyle {
    #[default]
    Oval,
    RoundedRect,
    ShoutBurst,
    ThoughtCloud,
}

impl SpeechBubbleStyle {
    pub const ALL: [Self; 4] = [
        Self::Oval,
        Self::RoundedRect,
        Self::ShoutBurst,
        Self::ThoughtCloud,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Oval => "Classic Oval",
            Self::RoundedRect => "Rounded Box",
            Self::ShoutBurst => "Action / Shout Burst",
            Self::ThoughtCloud => "Thought Cloud",
        }
    }
}

#[derive(Debug, Clone)]
pub struct SpeechBubbleParams {
    pub style: SpeechBubbleStyle,
    pub center_x: f32,
    pub center_y: f32,
    pub width: f32,
    pub height: f32,
    pub tail_angle_deg: f32,
    pub tail_length: f32,
    pub stroke_width: f32,
    pub fill_color: ColorRgba,
    pub stroke_color: ColorRgba,
    pub text: String,
    pub text_size: f32,
}

impl Default for SpeechBubbleParams {
    fn default() -> Self {
        Self {
            style: SpeechBubbleStyle::Oval,
            center_x: 0.5,
            center_y: 0.35,
            width: 320.0,
            height: 160.0,
            tail_angle_deg: 120.0,
            tail_length: 75.0,
            stroke_width: 4.0,
            fill_color: ColorRgba::WHITE,
            stroke_color: ColorRgba::BLACK,
            text: "POW!".to_string(),
            text_size: 28.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SpeedLinesMode {
    #[default]
    RadialFocus,
    ParallelHorizontal,
    ParallelVertical,
    DiagonalSlash,
}

impl SpeedLinesMode {
    pub const ALL: [Self; 4] = [
        Self::RadialFocus,
        Self::ParallelHorizontal,
        Self::ParallelVertical,
        Self::DiagonalSlash,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::RadialFocus => "Radial Focus Burst",
            Self::ParallelHorizontal => "Horizontal Speed Lines",
            Self::ParallelVertical => "Vertical Drop Lines",
            Self::DiagonalSlash => "Diagonal Action Lines",
        }
    }
}

#[derive(Debug, Clone)]
pub struct SpeedLinesParams {
    pub mode: SpeedLinesMode,
    pub center_x: f32,
    pub center_y: f32,
    pub line_count: u32,
    pub inner_clear_radius: f32,
    pub thickness: f32,
    pub color: ColorRgba,
    pub seed: u64,
}

impl Default for SpeedLinesParams {
    fn default() -> Self {
        Self {
            mode: SpeedLinesMode::RadialFocus,
            center_x: 0.5,
            center_y: 0.5,
            line_count: 90,
            inner_clear_radius: 0.28,
            thickness: 2.6,
            color: ColorRgba::BLACK,
            seed: 42,
        }
    }
}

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

fn point_in_triangle(px: f32, py: f32, a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> bool {
    let sign = |p1: (f32, f32), p2: (f32, f32), p3: (f32, f32)| {
        (p1.0 - p3.0) * (p2.1 - p3.1) - (p2.0 - p3.0) * (p1.1 - p3.1)
    };
    let d1 = sign((px, py), a, b);
    let d2 = sign((px, py), b, c);
    let d3 = sign((px, py), c, a);
    let has_neg = (d1 < 0.0) || (d2 < 0.0) || (d3 < 0.0);
    let has_pos = (d1 > 0.0) || (d2 > 0.0) || (d3 > 0.0);
    !(has_neg && has_pos)
}

/// Renders a crisp comic speech bubble with aimable tail and optional caption text.
pub fn render_speech_bubble(w: u32, h: u32, p: &SpeechBubbleParams) -> PixelBuffer {
    let mut out = PixelBuffer::new(w, h);
    if w == 0 || h == 0 {
        return out;
    }

    let cx = p.center_x.clamp(0.05, 0.95) * w as f32;
    let cy = p.center_y.clamp(0.05, 0.95) * h as f32;
    let rx = (p.width * 0.5).max(20.0);
    let ry = (p.height * 0.5).max(16.0);
    let sw = p.stroke_width.clamp(1.0, 20.0);

    // Tail triangle anchored on the ellipse perimeter
    let rad = p.tail_angle_deg.to_radians();
    let dir_x = rad.cos();
    let dir_y = rad.sin();
    let perp_x = -dir_y;
    let perp_y = dir_x;
    let base_cx = cx + dir_x * (rx * 0.72);
    let base_cy = cy + dir_y * (ry * 0.72);
    let base_half = (rx.min(ry) * 0.22).clamp(10.0, 32.0);
    let tail_a = (base_cx + perp_x * base_half, base_cy + perp_y * base_half);
    let tail_b = (base_cx - perp_x * base_half, base_cy - perp_y * base_half);
    let tail_tip = (
        cx + dir_x * (rx + p.tail_length),
        cy + dir_y * (ry + p.tail_length),
    );

    let inside_body = |x: f32, y: f32, inset: f32| -> bool {
        let dx = x - cx;
        let dy = y - cy;
        let arx = (rx - inset).max(2.0);
        let ary = (ry - inset).max(2.0);
        match p.style {
            SpeechBubbleStyle::Oval => (dx * dx) / (arx * arx) + (dy * dy) / (ary * ary) <= 1.0,
            SpeechBubbleStyle::RoundedRect => {
                let corner = (arx.min(ary) * 0.35).max(4.0);
                let qx = (dx.abs() - (arx - corner)).max(0.0);
                let qy = (dy.abs() - (ary - corner)).max(0.0);
                qx * qx + qy * qy <= corner * corner
            }
            SpeechBubbleStyle::ShoutBurst => {
                let ang = dy.atan2(dx);
                let spikes = 14.0;
                let wave = ((ang * spikes).sin().abs()).powf(0.6);
                let scale = 0.78 + 0.28 * wave;
                let nx = dx / (arx * scale);
                let ny = dy / (ary * scale);
                nx * nx + ny * ny <= 1.0
            }
            SpeechBubbleStyle::ThoughtCloud => {
                // Core ellipse + 10 scalloped puffs around perimeter
                let nx = dx / (arx * 0.85);
                let ny = dy / (ary * 0.85);
                if nx * nx + ny * ny <= 1.0 {
                    return true;
                }
                let puffs = 10usize;
                let puff_r = (arx.min(ary) * 0.34).max(6.0);
                for i in 0..puffs {
                    let a = (i as f32) * (2.0 * PI / puffs as f32);
                    let px = cx + a.cos() * arx * 0.82;
                    let py = cy + a.sin() * ary * 0.82;
                    let ddx = x - px;
                    let ddy = y - py;
                    if ddx * ddx + ddy * ddy <= puff_r * puff_r {
                        return true;
                    }
                }
                false
            }
        }
    };

    let inside_tail = |x: f32, y: f32, expand: f32| -> bool {
        if p.tail_length <= 2.0 {
            return false;
        }
        if p.style == SpeechBubbleStyle::ThoughtCloud {
            // 2 trailing thought bubbles along tail direction
            for (frac, r_base) in [(0.42_f32, 13.0_f32), (0.84_f32, 7.5_f32)] {
                let bx = cx + dir_x * (rx + p.tail_length * frac);
                let by = cy + dir_y * (ry + p.tail_length * frac);
                let rr = r_base + expand;
                if (x - bx).powi(2) + (y - by).powi(2) <= rr * rr {
                    return true;
                }
            }
            false
        } else {
            let ta = (
                tail_a.0 + perp_x * expand,
                tail_a.1 + perp_y * expand,
            );
            let tb = (
                tail_b.0 - perp_x * expand,
                tail_b.1 - perp_y * expand,
            );
            let tt = (
                tail_tip.0 + dir_x * expand,
                tail_tip.1 + dir_y * expand,
            );
            point_in_triangle(x, y, ta, tb, tt)
        }
    };

    for y in 0..h as i32 {
        let fy = y as f32 + 0.5;
        for x in 0..w as i32 {
            let fx = x as f32 + 0.5;
            let in_fill = inside_body(fx, fy, sw) || inside_tail(fx, fy, 0.0);
            if in_fill {
                out.set_pixel(x, y, p.fill_color);
            } else if inside_body(fx, fy, 0.0) || inside_tail(fx, fy, sw) {
                out.set_pixel(x, y, p.stroke_color);
            }
        }
    }

    // Render caption text centered inside bubble
    if !p.text.trim().is_empty() {
        let td = TextLayerData {
            text: p.text.clone(),
            font_size: p.text_size.clamp(10.0, 120.0),
            color: p.stroke_color,
            x: cx,
            y: cy - p.text_size * 0.55,
            align: TextAlign::Center,
            bold: true,
            ..Default::default()
        };
        let text_buf = render_text_layer(&td, w, h);
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let tp = text_buf.get_pixel(x, y);
                if tp.a > 0 {
                    out.set_pixel(x, y, tp);
                }
            }
        }
    }

    out
}

/// Renders manga radial focus lines or directional parallel speed lines onto a transparent buffer.
pub fn render_speed_lines(w: u32, h: u32, p: &SpeedLinesParams) -> PixelBuffer {
    let mut out = PixelBuffer::new(w, h);
    if w == 0 || h == 0 {
        return out;
    }

    let wf = w as f32;
    let hf = h as f32;
    let max_dim = wf.hypot(hf);
    let count = p.line_count.clamp(12, 400);
    let mut rng = p.seed.wrapping_add(0x517C_C1B7_2722_0A95);
    let base_thick = p.thickness.clamp(0.8, 12.0);

    let draw_tapered_ray = |buf: &mut PixelBuffer,
                            x0: f32,
                            y0: f32,
                            x1: f32,
                            y1: f32,
                            thick0: f32,
                            thick1: f32,
                            col: ColorRgba| {
        let dist = (x1 - x0).hypot(y1 - y0).max(1.0);
        let steps = dist.ceil() as i32;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let px = x0 + (x1 - x0) * t;
            let py = y0 + (y1 - y0) * t;
            let rad = (thick0 + (thick1 - thick0) * t) * 0.5;
            let r_i = rad.ceil() as i32;
            let r2 = rad * rad;
            let ix = px.round() as i32;
            let iy = py.round() as i32;
            for dy in -r_i..=r_i {
                for dx in -r_i..=r_i {
                    if (dx * dx + dy * dy) as f32 <= r2 + 0.25 {
                        let gx = ix + dx;
                        let gy = iy + dy;
                        if gx >= 0 && gy >= 0 && gx < buf.width as i32 && gy < buf.height as i32 {
                            buf.set_pixel(gx, gy, col);
                        }
                    }
                }
            }
        }
    };

    match p.mode {
        SpeedLinesMode::RadialFocus => {
            let cx = p.center_x.clamp(0.0, 1.0) * wf;
            let cy = p.center_y.clamp(0.0, 1.0) * hf;
            let inner_r = p.inner_clear_radius.clamp(0.05, 0.7) * wf.min(hf);
            let outer_r = max_dim * 0.85;
            for i in 0..count {
                let jitter = (next_f32(&mut rng) - 0.5) * (2.0 * PI / count as f32) * 0.85;
                let angle = (i as f32) * (2.0 * PI / count as f32) + jitter;
                let start_r = inner_r * (0.78 + next_f32(&mut rng) * 0.52);
                let t_outer = base_thick * (0.65 + next_f32(&mut rng) * 1.15);
                draw_tapered_ray(
                    &mut out,
                    cx + angle.cos() * start_r,
                    cy + angle.sin() * start_r,
                    cx + angle.cos() * outer_r,
                    cy + angle.sin() * outer_r,
                    0.4,
                    t_outer,
                    p.color,
                );
            }
        }
        SpeedLinesMode::ParallelHorizontal => {
            for _ in 0..count {
                let y = next_f32(&mut rng) * hf;
                let x0 = next_f32(&mut rng) * wf * 0.45;
                let len = wf * (0.25 + next_f32(&mut rng) * 0.65);
                let thick = base_thick * (0.5 + next_f32(&mut rng) * 1.0);
                draw_tapered_ray(&mut out, x0, y, x0 + len, y, 0.4, thick, p.color);
            }
        }
        SpeedLinesMode::ParallelVertical => {
            for _ in 0..count {
                let x = next_f32(&mut rng) * wf;
                let y0 = next_f32(&mut rng) * hf * 0.45;
                let len = hf * (0.25 + next_f32(&mut rng) * 0.65);
                let thick = base_thick * (0.5 + next_f32(&mut rng) * 1.0);
                draw_tapered_ray(&mut out, x, y0, x, y0 + len, 0.4, thick, p.color);
            }
        }
        SpeedLinesMode::DiagonalSlash => {
            for _ in 0..count {
                let x0 = (next_f32(&mut rng) - 0.25) * wf;
                let y0 = (next_f32(&mut rng) - 0.25) * hf;
                let len = max_dim * (0.28 + next_f32(&mut rng) * 0.55);
                let thick = base_thick * (0.5 + next_f32(&mut rng) * 1.0);
                let dx = 0.707 * len;
                let dy = 0.707 * len;
                draw_tapered_ray(&mut out, x0, y0, x0 + dx, y0 + dy, 0.4, thick, p.color);
            }
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speech_bubble_renders_fill_stroke_and_tail() {
        let p = SpeechBubbleParams {
            width: 80.0,
            height: 40.0,
            tail_length: 20.0,
            ..Default::default()
        };
        let buf = render_speech_bubble(160, 120, &p);
        let filled = buf.data.chunks_exact(4).filter(|px| px[3] > 0).count();
        assert!(filled > 500, "Speech bubble should render substantial pixels");
    }

    #[test]
    fn speed_lines_radial_leaves_center_clear_and_draws_outer_rays() {
        let p = SpeedLinesParams {
            line_count: 60,
            inner_clear_radius: 0.30,
            ..Default::default()
        };
        let buf = render_speed_lines(128, 128, &p);
        assert_eq!(buf.get_pixel(64, 64).a, 0, "Center of radial speed lines must remain clear");
        let drawn = buf.data.chunks_exact(4).filter(|px| px[3] > 0).count();
        assert!(drawn > 200, "Outer speed lines must be drawn");
    }
}
