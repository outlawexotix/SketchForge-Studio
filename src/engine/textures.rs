use std::f32::consts::PI;

use crate::types::{TextureDef, TextureKind};

const DEFAULT_TEX_SIZE: u32 = 64;

pub const PROCEDURAL_TEXTURE_IDS: [&str; 18] = [
    "soft-round",
    "hard-round",
    "bristle",
    "charcoal-grain",
    "cold-press-paper",
    "canvas-weave",
    "watercolor-wash",
    "splatter-dots",
    "stipple-fine",
    "halftone-dots",
    "halftone-grid",
    "cross-pattern",
    "star-pattern",
    "hex-pattern",
    "fur-strands",
    "leaf-stamp",
    "cloud-puff",
    "grunge-noise",
];

#[inline]
fn hash2d(ix: i32, iy: i32, seed: u32) -> f32 {
    let mut h = (ix as u32).wrapping_mul(374_761_393)
        ^ (iy as u32).wrapping_mul(668_265_263)
        ^ seed.wrapping_mul(2_246_822_519);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^= h >> 16;
    (h as f32) / (u32::MAX as f32)
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if (edge1 - edge0).abs() < 1e-6 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn tileable_value_noise(u: f32, v: f32, freq: i32, seed: u32) -> f32 {
    let f = freq.max(1);
    let x = u.rem_euclid(1.0) * f as f32;
    let y = v.rem_euclid(1.0) * f as f32;

    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let x1 = (x0 + 1).rem_euclid(f);
    let y1 = (y0 + 1).rem_euclid(f);
    let x0m = x0.rem_euclid(f);
    let y0m = y0.rem_euclid(f);

    let fx = x - x.floor();
    let fy = y - y.floor();
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sy = fy * fy * (3.0 - 2.0 * fy);

    let n00 = hash2d(x0m, y0m, seed);
    let n10 = hash2d(x1, y0m, seed);
    let n01 = hash2d(x0m, y1, seed);
    let n11 = hash2d(x1, y1, seed);

    let nx0 = n00 + (n10 - n00) * sx;
    let nx1 = n01 + (n11 - n01) * sx;
    nx0 + (nx1 - nx0) * sy
}

fn tileable_fbm(u: f32, v: f32, base_freq: i32, octaves: u32, seed: u32) -> f32 {
    let mut sum = 0.0_f32;
    let mut amp = 0.5_f32;
    let mut norm = 0.0_f32;
    let mut freq = base_freq.max(1);

    for oct in 0..octaves {
        sum += amp * tileable_value_noise(u, v, freq, seed.wrapping_add(oct * 101));
        norm += amp;
        amp *= 0.5;
        freq = freq.saturating_mul(2);
    }

    if norm > 0.0 {
        (sum / norm).clamp(0.0, 1.0)
    } else {
        0.5
    }
}

/// Evaluates a procedural texture at UV coordinates in `[0.0, 1.0]`.
pub fn eval_texture_uv(texture_id: &str, u: f32, v: f32) -> f32 {
    let u = u.rem_euclid(1.0);
    let v = v.rem_euclid(1.0);
    let nx = u * 2.0 - 1.0;
    let ny = v * 2.0 - 1.0;
    let r = (nx * nx + ny * ny).sqrt();

    let val = match texture_id {
        "soft-round" => 1.0 - smoothstep(0.0, 1.0, r),
        "hard-round" => 1.0 - smoothstep(0.88, 1.0, r),
        "bristle" => {
            if r >= 1.0 {
                0.0
            } else {
                let envelope = 1.0 - smoothstep(0.65, 1.0, r);
                let mut accum = 0.0_f32;
                for i in 0..24 {
                    let a = hash2d(i, 1, 17) * 2.0 * PI;
                    let rad = hash2d(i, 2, 17).sqrt() * 0.78;
                    let bx = a.cos() * rad;
                    let by = a.sin() * rad;
                    let br = 0.07 + hash2d(i, 3, 17) * 0.11;
                    let d = ((nx - bx).powi(2) + (ny - by).powi(2)).sqrt();
                    accum = accum.max(1.0 - smoothstep(br * 0.3, br, d));
                }
                let streaks = tileable_value_noise(u, v, 14, 29);
                (envelope * (0.25 + 0.75 * accum) * (0.7 + 0.3 * streaks)).clamp(0.0, 1.0)
            }
        }
        "charcoal-grain" => {
            let coarse = tileable_fbm(u, v, 8, 4, 41);
            let fine = tileable_value_noise(u, v, 32, 43);
            let tooth = (coarse * 0.7 + fine * 0.3 - 0.18) * 1.45;
            tooth.clamp(0.0, 1.0)
        }
        "cold-press-paper" => {
            let hills = tileable_fbm(u, v, 6, 4, 53);
            let pits = tileable_value_noise(u, v, 24, 59);
            (0.25 + 0.55 * hills + 0.20 * pits).clamp(0.0, 1.0)
        }
        "canvas-weave" => {
            let warp = (u * 2.0 * PI * 16.0).sin() * 0.5 + 0.5;
            let weft = (v * 2.0 * PI * 16.0).sin() * 0.5 + 0.5;
            let checker = ((u * 16.0).floor() as i32 + (v * 16.0).floor() as i32) & 1;
            let thread = if checker == 0 {
                warp * 0.75 + weft * 0.25
            } else {
                weft * 0.75 + warp * 0.25
            };
            let fibers = tileable_fbm(u, v, 12, 2, 67);
            (0.2 + 0.65 * thread + 0.15 * fibers).clamp(0.0, 1.0)
        }
        "watercolor-wash" => {
            let cloud = tileable_fbm(u, v, 4, 4, 71);
            let edge_bloom = (cloud - 0.5).abs() * 1.8;
            (0.35 + 0.55 * cloud + 0.25 * edge_bloom).clamp(0.0, 1.0)
        }
        "splatter-dots" => {
            let mut val = 0.0_f32;
            for i in 0..28 {
                let a = hash2d(i, 10, 83) * 2.0 * PI;
                let dist = hash2d(i, 11, 83).powf(0.75) * 0.88;
                let sx = a.cos() * dist;
                let sy = a.sin() * dist;
                let sr = 0.04 + hash2d(i, 12, 83).powi(2) * 0.16;
                let d = ((nx - sx).powi(2) + (ny - sy).powi(2)).sqrt();
                val = val.max(1.0 - smoothstep(sr * 0.6, sr, d));
            }
            val
        }
        "stipple-fine" => {
            let gx = (u * 24.0).floor() as i32;
            let gy = (v * 24.0).floor() as i32;
            let fx = (u * 24.0).fract() - 0.5;
            let fy = (v * 24.0).fract() - 0.5;
            let jx = (hash2d(gx, gy, 97) - 0.5) * 0.55;
            let jy = (hash2d(gx, gy, 101) - 0.5) * 0.55;
            let keep = hash2d(gx, gy, 103);
            if keep > 0.32 {
                let d = ((fx - jx).powi(2) + (fy - jy).powi(2)).sqrt();
                1.0 - smoothstep(0.12, 0.28, d)
            } else {
                0.0
            }
        }
        "halftone-dots" => {
            let cells = 8.0_f32;
            let fx = (u * cells).fract() - 0.5;
            let fy = (v * cells).fract() - 0.5;
            let d = (fx * fx + fy * fy).sqrt();
            1.0 - smoothstep(0.24, 0.34, d)
        }
        "halftone-grid" => {
            let cells = 8.0_f32;
            let fx = ((u * cells).fract() - 0.5).abs();
            let fy = ((v * cells).fract() - 0.5).abs();
            let line = fx.min(fy);
            1.0 - smoothstep(0.08, 0.16, line)
        }
        "cross-pattern" => {
            if r >= 1.0 {
                0.0
            } else {
                let arm = (nx.abs().min(ny.abs())).min(1.0);
                let cross = 1.0 - smoothstep(0.16, 0.26, arm);
                let bounds = 1.0 - smoothstep(0.82, 0.96, nx.abs().max(ny.abs()));
                cross * bounds
            }
        }
        "star-pattern" => {
            if r >= 1.0 {
                0.0
            } else {
                let theta = ny.atan2(nx);
                let spokes = (theta * 5.0).cos() * 0.5 + 0.5;
                let star_r = 0.38 + 0.54 * spokes;
                1.0 - smoothstep(star_r - 0.08, star_r + 0.04, r)
            }
        }
        "hex-pattern" => {
            let s = 6.0_f32;
            let px = u * s;
            let py = v * s * 1.154_700_5;
            let row = py.floor() as i32;
            let offset = if (row & 1) == 0 { 0.0 } else { 0.5 };
            let fx = (px + offset).fract() - 0.5;
            let fy = py.fract() - 0.5;
            let ax = fx.abs();
            let ay = fy.abs();
            let hex_d = (ax * 0.866_025_4 + ay * 0.5).max(ay);
            1.0 - smoothstep(0.36, 0.44, hex_d)
        }
        "fur-strands" => {
            if r >= 1.0 {
                0.0
            } else {
                let mut strand = 0.0_f32;
                for i in 0..14 {
                    let sx = -0.65 + (i as f32 / 13.0) * 1.3;
                    let curve = (ny * 2.2 + hash2d(i, 4, 131) * 3.0).sin() * 0.12;
                    let dx = (nx - sx - curve).abs();
                    let width = (1.0 - ny.abs()).max(0.0) * 0.065;
                    if width > 1e-4 {
                        strand = strand.max(1.0 - smoothstep(width * 0.3, width, dx));
                    }
                }
                strand * (1.0 - smoothstep(0.75, 1.0, r))
            }
        }
        "leaf-stamp" => {
            // Pointed leaf silhouette along Y axis with subtle central vein
            let len = ny.abs();
            if len >= 0.95 {
                0.0
            } else {
                let half_w = (1.0 - (len / 0.95).powf(1.35)).max(0.0) * 0.62;
                let inside = 1.0 - smoothstep(half_w - 0.06, half_w + 0.03, nx.abs());
                let vein = 1.0 - 0.25 * (1.0 - smoothstep(0.015, 0.05, nx.abs()));
                (inside * vein).clamp(0.0, 1.0)
            }
        }
        "cloud-puff" => {
            let puffs = [
                (0.0_f32, 0.05_f32, 0.48_f32),
                (-0.36, 0.14, 0.36),
                (0.36, 0.14, 0.36),
                (-0.18, -0.22, 0.38),
                (0.20, -0.18, 0.34),
            ];
            let mut m = 0.0_f32;
            for (px, py, pr) in puffs {
                let d = ((nx - px).powi(2) + (ny - py).powi(2)).sqrt();
                m = m.max(1.0 - smoothstep(pr * 0.25, pr, d));
            }
            let wisp = tileable_fbm(u, v, 6, 3, 149);
            (m * (0.65 + 0.35 * wisp)).clamp(0.0, 1.0)
        }
        "grunge-noise" => {
            let base = tileable_fbm(u, v, 5, 4, 163);
            let grit = tileable_value_noise(u, v, 28, 167);
            let scratch = ((u * 9.0 + v * 3.0 + base * 2.0).sin() * 0.5 + 0.5).powi(3);
            (base * 0.55 + grit * 0.30 + scratch * 0.15).clamp(0.0, 1.0)
        }
        _ => tileable_fbm(u, v, 8, 3, 199),
    };

    val.clamp(0.0, 1.0)
}

fn build_texture(id: &str, name: &str, kind: TextureKind, width: u32, height: u32) -> TextureDef {
    let w = width.max(1);
    let h = height.max(1);
    let mut data = Vec::with_capacity((w * h) as usize);
    for py in 0..h {
        let v = (py as f32 + 0.5) / h as f32;
        for px in 0..w {
            let u = (px as f32 + 0.5) / w as f32;
            let val = eval_texture_uv(id, u, v);
            data.push((val * 255.0).round() as u8);
        }
    }
    TextureDef {
        id: id.to_string(),
        name: name.to_string(),
        kind,
        width: w,
        height: h,
        data,
    }
}

pub fn procedural_textures() -> Vec<TextureDef> {
    let specs: [(&str, &str, TextureKind); 18] = [
        ("soft-round", "Soft Round", TextureKind::Shape),
        ("hard-round", "Hard Round", TextureKind::Shape),
        ("bristle", "Bristle", TextureKind::Shape),
        ("charcoal-grain", "Charcoal Grain", TextureKind::Grain),
        ("cold-press-paper", "Cold Press Paper", TextureKind::Paper),
        ("canvas-weave", "Canvas Weave", TextureKind::Paper),
        ("watercolor-wash", "Watercolor Wash", TextureKind::Grain),
        ("splatter-dots", "Splatter Dots", TextureKind::Shape),
        ("stipple-fine", "Stipple Fine", TextureKind::Grain),
        ("halftone-dots", "Halftone Dots", TextureKind::Grain),
        ("halftone-grid", "Halftone Grid", TextureKind::Grain),
        ("cross-pattern", "Cross Pattern", TextureKind::Shape),
        ("star-pattern", "Star Pattern", TextureKind::Shape),
        ("hex-pattern", "Hex Pattern", TextureKind::Grain),
        ("fur-strands", "Fur Strands", TextureKind::Shape),
        ("leaf-stamp", "Leaf Stamp", TextureKind::Shape),
        ("cloud-puff", "Cloud Puff", TextureKind::Shape),
        ("grunge-noise", "Grunge Noise", TextureKind::Grain),
    ];

    specs
        .into_iter()
        .map(|(id, name, kind)| build_texture(id, name, kind, DEFAULT_TEX_SIZE, DEFAULT_TEX_SIZE))
        .collect()
}

pub fn generate_stamp_mask(
    size: usize,
    hardness: f32,
    squish: f32,
    angle_rad: f32,
    texture_id: Option<&str>,
) -> Vec<f32> {
    if size == 0 {
        return Vec::new();
    }

    let hard = hardness.clamp(0.0, 1.0);
    let sq = squish.clamp(0.05, 1.0);
    let cos_a = angle_rad.cos();
    let sin_a = angle_rad.sin();

    let mut mask = vec![0.0_f32; size * size];

    if size == 1 {
        let base = 1.0_f32;
        let tex = texture_id
            .map(|id| eval_texture_uv(id, 0.5, 0.5))
            .unwrap_or(1.0);
        mask[0] = (base * tex).clamp(0.0, 1.0);
        return mask;
    }

    let inv_size = 1.0 / (size as f32);
    let inner = hard * 0.95;

    for py in 0..size {
        let ny = (py as f32 + 0.5) * inv_size * 2.0 - 1.0;
        let row = py * size;
        for px in 0..size {
            let nx = (px as f32 + 0.5) * inv_size * 2.0 - 1.0;

            let rx = nx * cos_a + ny * sin_a;
            let ry = -nx * sin_a + ny * cos_a;
            let sy = ry / sq;

            let dist = (rx * rx + sy * sy).sqrt();
            if dist >= 1.0 {
                continue;
            }

            let radial = if hard >= 0.999 {
                1.0
            } else if dist <= inner {
                1.0
            } else {
                let t = ((dist - inner) / (1.0 - inner)).clamp(0.0, 1.0);
                1.0 - t * t * (3.0 - 2.0 * t)
            };

            let alpha = match texture_id {
                Some(tid) => {
                    let u = (rx * 0.5 + 0.5).clamp(0.0, 0.999_999);
                    let v = (sy * 0.5 + 0.5).clamp(0.0, 0.999_999);
                    radial * eval_texture_uv(tid, u, v)
                }
                None => radial,
            };

            mask[row + px] = alpha.clamp(0.0, 1.0);
        }
    }

    mask
}

pub fn sample_paper_texture(
    texture_id: &str,
    x: f32,
    y: f32,
    scale: f32,
    brightness: f32,
    contrast: f32,
    invert: bool,
) -> f32 {
    if !x.is_finite() || !y.is_finite() {
        return 0.5;
    }
    let period = 64.0 * scale.max(0.05);
    let u = (x / period).rem_euclid(1.0);
    let v = (y / period).rem_euclid(1.0);

    let mut val = eval_texture_uv(texture_id, u, v);
    val = (val - 0.5) * contrast.max(0.0) + 0.5;
    val += brightness;
    if invert {
        val = 1.0 - val;
    }
    val.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn procedural_textures_has_at_least_18_unique_textures() {
        let textures = procedural_textures();
        assert!(textures.len() >= 18);

        let ids: HashSet<&str> = textures.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids.len(), textures.len(), "texture IDs must be unique");

        for expected in PROCEDURAL_TEXTURE_IDS {
            assert!(ids.contains(expected), "missing texture id: {expected}");
        }

        for tex in &textures {
            assert_eq!(tex.data.len(), (tex.width * tex.height) as usize);
            assert!(tex.data.iter().any(|&b| b > 0), "texture {} is all black", tex.id);
        }
    }

    #[test]
    fn generate_stamp_mask_safe_for_size_one_and_textured_stamps() {
        let m1 = generate_stamp_mask(1, 0.5, 1.0, 0.0, None);
        assert_eq!(m1.len(), 1);
        assert!((0.0..=1.0).contains(&m1[0]));
        assert!(m1[0] > 0.9);

        let m_zero = generate_stamp_mask(0, 0.5, 1.0, 0.0, None);
        assert!(m_zero.is_empty());

        for tex_id in PROCEDURAL_TEXTURE_IDS {
            let mask = generate_stamp_mask(24, 0.7, 0.8, 0.4, Some(tex_id));
            assert_eq!(mask.len(), 24 * 24);
            assert!(
                mask.iter().all(|&v| v.is_finite() && (0.0..=1.0).contains(&v)),
                "mask out of bounds for {tex_id}"
            );
            assert!(
                mask.iter().any(|&v| v > 0.05),
                "mask for {tex_id} should have non-zero coverage"
            );
        }
    }

    #[test]
    fn sample_paper_texture_is_deterministic_and_supports_invert_and_contrast() {
        let a = sample_paper_texture("cold-press-paper", 13.5, 27.25, 1.0, 0.0, 1.0, false);
        let b = sample_paper_texture("cold-press-paper", 13.5, 27.25, 1.0, 0.0, 1.0, false);
        assert_eq!(a, b);
        assert!((0.0..=1.0).contains(&a));

        let inv = sample_paper_texture("cold-press-paper", 13.5, 27.25, 1.0, 0.0, 1.0, true);
        assert!((a + inv - 1.0).abs() < 1e-5);

        // Negative coords and tiny scale remain valid and clamped
        let neg = sample_paper_texture("canvas-weave", -120.0, -45.5, 0.0, 0.1, 1.5, false);
        assert!((0.0..=1.0).contains(&neg));
    }
}
