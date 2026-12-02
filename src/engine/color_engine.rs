use crate::types::{ColorHarmonyMode, ColorPalette, ColorRgba, PaletteRole, PixelBuffer};

#[inline]
fn to_u8(v: f32) -> u8 {
    if !v.is_finite() {
        return 0;
    }
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Convert RGB (0..255) to HSL: H in [0, 360), S in [0, 1], L in [0, 1].
pub fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;

    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let l = (max + min) * 0.5;
    let d = max - min;

    if d <= 1e-6 {
        return (0.0, 0.0, l);
    }

    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };

    let mut h = if (max - rf).abs() <= 1e-6 {
        ((gf - bf) / d) + if gf < bf { 6.0 } else { 0.0 }
    } else if (max - gf).abs() <= 1e-6 {
        ((bf - rf) / d) + 2.0
    } else {
        ((rf - gf) / d) + 4.0
    };
    h = (h * 60.0).rem_euclid(360.0);
    (h, s.clamp(0.0, 1.0), l.clamp(0.0, 1.0))
}

/// Convert HSL (H in degrees, S in [0, 1], L in [0, 1]) to RGB (0..255).
pub fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (u8, u8, u8) {
    let h = h.rem_euclid(360.0) / 360.0;
    let s = s.clamp(0.0, 1.0);
    let l = l.clamp(0.0, 1.0);

    if s <= 1e-6 {
        let v = to_u8(l);
        return (v, v, v);
    }

    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;

    let hue_to_rgb = |mut t: f32| -> f32 {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            return p + (q - p) * 6.0 * t;
        }
        if t < 0.5 {
            return q;
        }
        if t < 2.0 / 3.0 {
            return p + (q - p) * (2.0 / 3.0 - t) * 6.0;
        }
        p
    };

    (
        to_u8(hue_to_rgb(h + 1.0 / 3.0)),
        to_u8(hue_to_rgb(h)),
        to_u8(hue_to_rgb(h - 1.0 / 3.0)),
    )
}

/// Convert RGB (0..255) to HSV: H in [0, 360), S in [0, 1], V in [0, 1].
pub fn rgb_to_hsv(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;

    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let d = max - min;
    let v = max;
    let s = if max > 1e-6 { d / max } else { 0.0 };

    if d <= 1e-6 {
        return (0.0, s, v);
    }

    let mut h = if (max - rf).abs() <= 1e-6 {
        ((gf - bf) / d) + if gf < bf { 6.0 } else { 0.0 }
    } else if (max - gf).abs() <= 1e-6 {
        ((bf - rf) / d) + 2.0
    } else {
        ((rf - gf) / d) + 4.0
    };
    h = (h * 60.0).rem_euclid(360.0);
    (h, s.clamp(0.0, 1.0), v.clamp(0.0, 1.0))
}

/// Convert HSV (H in degrees, S in [0, 1], V in [0, 1]) to RGB (0..255).
pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (u8, u8, u8) {
    let h = h.rem_euclid(360.0);
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);

    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;

    let (r1, g1, b1) = match h as u32 {
        0..=59 => (c, x, 0.0),
        60..=119 => (x, c, 0.0),
        120..=179 => (0.0, c, x),
        180..=239 => (0.0, x, c),
        240..=299 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };

    (to_u8(r1 + m), to_u8(g1 + m), to_u8(b1 + m))
}

/// Convert RGB (0..255) to CMYK (each in [0, 1]).
pub fn rgb_to_cmyk(r: u8, g: u8, b: u8) -> (f32, f32, f32, f32) {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;

    let k = 1.0 - rf.max(gf).max(bf);
    if k >= 1.0 - 1e-6 {
        return (0.0, 0.0, 0.0, 1.0);
    }
    let denom = 1.0 - k;
    let c = ((1.0 - rf - k) / denom).clamp(0.0, 1.0);
    let m = ((1.0 - gf - k) / denom).clamp(0.0, 1.0);
    let y = ((1.0 - bf - k) / denom).clamp(0.0, 1.0);
    (c, m, y, k.clamp(0.0, 1.0))
}

pub fn rgb_to_hex(color: ColorRgba) -> String {
    color.to_hex()
}

/// Parse `#RGB`, `#RGBA`, `#RRGGBB`, or `#RRGGBBAA` with safe fallback to `ColorRgba::BLACK`.
pub fn hex_to_rgb(hex: &str) -> ColorRgba {
    let s = hex.trim().trim_start_matches('#');
    match s.len() {
        3 => {
            let expand = |ch: &str| u8::from_str_radix(ch, 16).ok().map(|v| v * 17);
            match (expand(&s[0..1]), expand(&s[1..2]), expand(&s[2..3])) {
                (Some(r), Some(g), Some(b)) => ColorRgba::new(r, g, b, 255),
                _ => ColorRgba::BLACK,
            }
        }
        4 => {
            let expand = |ch: &str| u8::from_str_radix(ch, 16).ok().map(|v| v * 17);
            match (
                expand(&s[0..1]),
                expand(&s[1..2]),
                expand(&s[2..3]),
                expand(&s[3..4]),
            ) {
                (Some(r), Some(g), Some(b), Some(a)) => ColorRgba::new(r, g, b, a),
                _ => ColorRgba::BLACK,
            }
        }
        6 | 8 => ColorRgba::from_hex(s).unwrap_or(ColorRgba::BLACK),
        _ => ColorRgba::BLACK,
    }
}

pub fn compute_color_harmony(rgba: ColorRgba, mode: ColorHarmonyMode) -> Vec<ColorRgba> {
    let (h, s, l) = rgb_to_hsl(rgba.r, rgba.g, rgba.b);
    let mk = |dh: f32, ds: f32, dl: f32| {
        let (r, g, b) = hsl_to_rgb(
            (h + dh).rem_euclid(360.0),
            (s + ds).clamp(0.0, 1.0),
            (l + dl).clamp(0.05, 0.95),
        );
        ColorRgba::new(r, g, b, rgba.a)
    };

    match mode {
        ColorHarmonyMode::Complementary => vec![rgba, mk(180.0, 0.0, 0.0)],
        ColorHarmonyMode::Analogous => vec![mk(-30.0, 0.0, 0.0), rgba, mk(30.0, 0.0, 0.0)],
        ColorHarmonyMode::Triadic => vec![rgba, mk(120.0, 0.0, 0.0), mk(240.0, 0.0, 0.0)],
        ColorHarmonyMode::SplitComplementary => {
            vec![rgba, mk(150.0, 0.0, 0.0), mk(210.0, 0.0, 0.0)]
        }
        ColorHarmonyMode::Tetradic => vec![
            rgba,
            mk(90.0, 0.0, 0.0),
            mk(180.0, 0.0, 0.0),
            mk(270.0, 0.0, 0.0),
        ],
        ColorHarmonyMode::Monochromatic => vec![
            mk(0.0, 0.0, -0.25),
            mk(0.0, 0.0, -0.12),
            rgba,
            mk(0.0, 0.0, 0.12),
            mk(0.0, 0.0, 0.25),
        ],
    }
}

pub fn randomize_color(rgba: ColorRgba, amount: f32, seed: u64) -> ColorRgba {
    let amt = amount.clamp(0.0, 1.0);
    if amt <= 0.0 {
        return rgba;
    }

    let mut state = seed ^ 0x9E37_79B9_7F4A_7C15;
    let mut next_signed = || -> f32 {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        let v = (((z ^ (z >> 31)) >> 40) as f32) / ((1u32 << 24) as f32);
        v * 2.0 - 1.0
    };

    let (h, s, l) = rgb_to_hsl(rgba.r, rgba.g, rgba.b);
    let nh = (h + next_signed() * 180.0 * amt).rem_euclid(360.0);
    let ns = (s + next_signed() * 0.5 * amt).clamp(0.0, 1.0);
    let nl = (l + next_signed() * 0.35 * amt).clamp(0.05, 0.95);
    let (r, g, b) = hsl_to_rgb(nh, ns, nl);
    ColorRgba::new(r, g, b, rgba.a)
}

/// Deterministic k-means++ palette extraction from a PixelBuffer.
pub fn extract_palette_from_buffer(buf: &PixelBuffer, count: usize) -> Vec<ColorRgba> {
    if count == 0 || buf.width == 0 || buf.height == 0 {
        return Vec::new();
    }

    // Collect opaque/semi-opaque samples (strided if large so it stays fast)
    let total_px = (buf.width as usize).saturating_mul(buf.height as usize);
    let stride = (total_px / 4096).max(1);
    let mut samples: Vec<[f32; 3]> = Vec::new();
    for i in (0..total_px).step_by(stride) {
        let b = i * 4;
        if b + 3 < buf.data.len() && buf.data[b + 3] >= 16 {
            samples.push([
                buf.data[b] as f32,
                buf.data[b + 1] as f32,
                buf.data[b + 2] as f32,
            ]);
        }
    }

    if samples.is_empty() {
        return Vec::new();
    }

    let k = count.min(samples.len());
    let dist2 = |a: [f32; 3], b: [f32; 3]| -> f32 {
        let dr = a[0] - b[0];
        let dg = a[1] - b[1];
        let db = a[2] - b[2];
        dr * dr + dg * dg + db * db
    };

    // Deterministic k-means++ initialization: start with first sample, then pick farthest sample each time
    let mut centroids: Vec<[f32; 3]> = Vec::with_capacity(k);
    centroids.push(samples[0]);

    while centroids.len() < k {
        let mut best_idx = 0usize;
        let mut best_dist = -1.0_f32;
        for (i, &s) in samples.iter().enumerate() {
            let d = centroids
                .iter()
                .map(|&c| dist2(s, c))
                .fold(f32::INFINITY, f32::min);
            if d > best_dist {
                best_dist = d;
                best_idx = i;
            }
        }
        centroids.push(samples[best_idx]);
    }

    let mut counts = vec![0usize; k];
    for _ in 0..16 {
        let mut sums = vec![[0.0_f32; 3]; k];
        counts.fill(0);

        for &s in &samples {
            let mut best_c = 0usize;
            let mut best_d = f32::INFINITY;
            for (ci, &c) in centroids.iter().enumerate() {
                let d = dist2(s, c);
                if d < best_d {
                    best_d = d;
                    best_c = ci;
                }
            }
            sums[best_c][0] += s[0];
            sums[best_c][1] += s[1];
            sums[best_c][2] += s[2];
            counts[best_c] += 1;
        }

        let mut moved = false;
        for ci in 0..k {
            if counts[ci] > 0 {
                let inv = 1.0 / counts[ci] as f32;
                let next = [sums[ci][0] * inv, sums[ci][1] * inv, sums[ci][2] * inv];
                if dist2(next, centroids[ci]) > 0.25 {
                    moved = true;
                }
                centroids[ci] = next;
            }
        }
        if !moved {
            break;
        }
    }

    let mut ranked: Vec<(usize, ColorRgba)> = centroids
        .into_iter()
        .zip(counts)
        .filter(|(_, cnt)| *cnt > 0)
        .map(|(c, cnt)| {
            (
                cnt,
                ColorRgba::rgb(
                    c[0].clamp(0.0, 255.0).round() as u8,
                    c[1].clamp(0.0, 255.0).round() as u8,
                    c[2].clamp(0.0, 255.0).round() as u8,
                ),
            )
        })
        .collect();

    ranked.sort_by(|a, b| b.0.cmp(&a.0));
    ranked.into_iter().map(|(_, c)| c).collect()
}

pub fn builtin_color_palettes() -> Vec<ColorPalette> {
    vec![
        ColorPalette {
            id: "palette-skin-tones".to_string(),
            name: "Skin Tones".to_string(),
            roles: vec![PaletteRole::Unassigned; 8],
            swatches: vec![
                hex_to_rgb("#FCE7D6"),
                hex_to_rgb("#F4D0B5"),
                hex_to_rgb("#E8B494"),
                hex_to_rgb("#D89772"),
                hex_to_rgb("#C07A54"),
                hex_to_rgb("#9E5B3C"),
                hex_to_rgb("#784027"),
                hex_to_rgb("#4D2718"),
            ],
        },
        ColorPalette {
            id: "palette-landscapes".to_string(),
            name: "Landscapes".to_string(),
            roles: vec![PaletteRole::Unassigned; 8],
            swatches: vec![
                hex_to_rgb("#87CEEB"),
                hex_to_rgb("#3B7EA1"),
                hex_to_rgb("#2E5E4E"),
                hex_to_rgb("#4E8B57"),
                hex_to_rgb("#A7C957"),
                hex_to_rgb("#D4A373"),
                hex_to_rgb("#8D6E63"),
                hex_to_rgb("#4A4E69"),
            ],
        },
        ColorPalette {
            id: "palette-holi".to_string(),
            name: "Holi".to_string(),
            roles: vec![PaletteRole::Unassigned; 8],
            swatches: vec![
                hex_to_rgb("#FF2A85"),
                hex_to_rgb("#FF7A00"),
                hex_to_rgb("#FFD500"),
                hex_to_rgb("#00C853"),
                hex_to_rgb("#00B0FF"),
                hex_to_rgb("#651FFF"),
                hex_to_rgb("#FF4081"),
                hex_to_rgb("#1DE9B6"),
            ],
        },
        ColorPalette {
            id: "palette-planet-inspired".to_string(),
            name: "Planet Inspired".to_string(),
            roles: vec![PaletteRole::Unassigned; 8],
            swatches: vec![
                hex_to_rgb("#0B1026"),
                hex_to_rgb("#1B2A4A"),
                hex_to_rgb("#2E86AB"),
                hex_to_rgb("#4ECDC4"),
                hex_to_rgb("#C85A32"),
                hex_to_rgb("#E0A458"),
                hex_to_rgb("#D9D2C5"),
                hex_to_rgb("#F7FFF7"),
            ],
        },
    ]
}

pub fn serialize_color_palette(palette: &ColorPalette) -> Result<String, String> {
    serde_json::to_string_pretty(palette).map_err(|e| format!("Failed to serialize palette: {e}"))
}

pub fn parse_color_palette(json: &str) -> Result<ColorPalette, String> {
    serde_json::from_str(json).map_err(|e| format!("Failed to parse .skcolors JSON: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb_hsl_hsv_cmyk_hex_round_trips() {
        let samples = [
            ColorRgba::rgb(255, 0, 0),
            ColorRgba::rgb(0, 255, 0),
            ColorRgba::rgb(0, 0, 255),
            ColorRgba::rgb(220, 140, 60),
            ColorRgba::rgb(128, 128, 128),
            ColorRgba::rgb(0, 0, 0),
            ColorRgba::rgb(255, 255, 255),
        ];

        for c in samples {
            let (h, s, l) = rgb_to_hsl(c.r, c.g, c.b);
            let (r2, g2, b2) = hsl_to_rgb(h, s, l);
            assert!((c.r as i32 - r2 as i32).abs() <= 1);
            assert!((c.g as i32 - g2 as i32).abs() <= 1);
            assert!((c.b as i32 - b2 as i32).abs() <= 1);

            let (vh, vs, vv) = rgb_to_hsv(c.r, c.g, c.b);
            let (r3, g3, b3) = hsv_to_rgb(vh, vs, vv);
            assert!((c.r as i32 - r3 as i32).abs() <= 1);
            assert!((c.g as i32 - g3 as i32).abs() <= 1);
            assert!((c.b as i32 - b3 as i32).abs() <= 1);

            let hex = rgb_to_hex(c);
            assert_eq!(hex_to_rgb(&hex), c);
        }

        // CMYK pure cyan & black
        let (c, m, y, k) = rgb_to_cmyk(0, 255, 255);
        assert!((c - 1.0).abs() < 1e-4 && m.abs() < 1e-4 && y.abs() < 1e-4 && k.abs() < 1e-4);
        let (_, _, _, kb) = rgb_to_cmyk(0, 0, 0);
        assert!((kb - 1.0).abs() < 1e-4);

        // Safe fallback on malformed hex + shorthand #RGB
        assert_eq!(hex_to_rgb("not-a-color"), ColorRgba::BLACK);
        assert_eq!(hex_to_rgb("#F0A"), ColorRgba::rgb(255, 0, 170));
    }

    #[test]
    fn harmonies_and_randomize_work() {
        let base = ColorRgba::rgb(255, 64, 64);
        assert_eq!(compute_color_harmony(base, ColorHarmonyMode::Complementary).len(), 2);
        assert_eq!(compute_color_harmony(base, ColorHarmonyMode::Analogous).len(), 3);
        assert_eq!(compute_color_harmony(base, ColorHarmonyMode::Triadic).len(), 3);
        assert_eq!(
            compute_color_harmony(base, ColorHarmonyMode::SplitComplementary).len(),
            3
        );
        assert_eq!(compute_color_harmony(base, ColorHarmonyMode::Tetradic).len(), 4);
        assert_eq!(compute_color_harmony(base, ColorHarmonyMode::Monochromatic).len(), 5);

        let r1 = randomize_color(base, 0.5, 42);
        let r2 = randomize_color(base, 0.5, 42);
        assert_eq!(r1, r2);
        assert_ne!(r1, base);
    }

    #[test]
    fn kmeans_extracts_three_stripes_and_palettes_round_trip() {
        let mut buf = PixelBuffer::new(30, 10);
        for y in 0..10 {
            for x in 0..10 {
                buf.set_pixel(x, y, ColorRgba::rgb(240, 20, 20));
            }
            for x in 10..20 {
                buf.set_pixel(x, y, ColorRgba::rgb(20, 220, 40));
            }
            for x in 20..30 {
                buf.set_pixel(x, y, ColorRgba::rgb(30, 60, 240));
            }
        }

        let extracted = extract_palette_from_buffer(&buf, 3);
        assert_eq!(extracted.len(), 3);
        assert!(extracted.iter().any(|c| c.r > 200 && c.g < 60));
        assert!(extracted.iter().any(|c| c.g > 180 && c.r < 60));
        assert!(extracted.iter().any(|c| c.b > 200 && c.r < 60));

        let palettes = builtin_color_palettes();
        assert_eq!(palettes.len(), 4);
        let names: Vec<&str> = palettes.iter().map(|p| p.name.as_str()).collect();
        assert!(names.contains(&"Skin Tones"));
        assert!(names.contains(&"Landscapes"));
        assert!(names.contains(&"Holi"));
        assert!(names.contains(&"Planet Inspired"));

        let json = serialize_color_palette(&palettes[0]).unwrap();
        let parsed = parse_color_palette(&json).unwrap();
        assert_eq!(parsed, palettes[0]);
    }
}
