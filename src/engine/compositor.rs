use crate::engine::blend_modes::{composite_buffer_over, CompositeOptions};
use crate::engine::fx_layers::{fx_replaces_below, render_fx_layer};
use crate::types::{
    AlphaMaskMode, BlendMode, ColorRgba, LayerKind, LayerNode, PixelBuffer, TextAlign,
    TextLayerData,
};

/// 5x7 monochrome bitmap glyph lookup for printable ASCII (32..=126).
/// Each entry has 7 rows; the low 5 bits (bit 4 = leftmost, bit 0 = rightmost) encode pixels.
fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch {
        ' ' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
        '!' => [0x04, 0x04, 0x04, 0x04, 0x04, 0x00, 0x04],
        '"' => [0x0A, 0x0A, 0x00, 0x00, 0x00, 0x00, 0x00],
        '#' => [0x0A, 0x1F, 0x0A, 0x0A, 0x1F, 0x0A, 0x00],
        '$' => [0x04, 0x0F, 0x14, 0x0E, 0x05, 0x1E, 0x04],
        '%' => [0x18, 0x19, 0x02, 0x04, 0x08, 0x13, 0x03],
        '&' => [0x08, 0x14, 0x14, 0x08, 0x15, 0x12, 0x0D],
        '\'' => [0x04, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00],
        '(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        '*' => [0x00, 0x0A, 0x04, 0x1F, 0x04, 0x0A, 0x00],
        '+' => [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00],
        ',' => [0x00, 0x00, 0x00, 0x00, 0x04, 0x04, 0x08],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        '/' => [0x01, 0x02, 0x02, 0x04, 0x08, 0x08, 0x10],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x06, 0x08, 0x10, 0x1F],
        '3' => [0x1F, 0x02, 0x04, 0x06, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        ':' => [0x00, 0x0C, 0x0C, 0x00, 0x0C, 0x0C, 0x00],
        ';' => [0x00, 0x0C, 0x0C, 0x00, 0x0C, 0x04, 0x08],
        '<' => [0x02, 0x04, 0x08, 0x10, 0x08, 0x04, 0x02],
        '=' => [0x00, 0x00, 0x1F, 0x00, 0x1F, 0x00, 0x00],
        '>' => [0x08, 0x04, 0x02, 0x01, 0x02, 0x04, 0x08],
        '?' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x00, 0x04],
        '@' => [0x0E, 0x11, 0x17, 0x15, 0x17, 0x10, 0x0E],
        'A' | 'a' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' | 'b' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' | 'c' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' | 'd' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' | 'e' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' | 'f' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' | 'g' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' | 'h' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' | 'i' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' | 'j' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0C],
        'K' | 'k' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' | 'l' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' | 'm' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' | 'n' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' | 'o' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' | 'p' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' | 'q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' | 'r' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' | 's' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' | 't' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' | 'u' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' | 'v' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' | 'w' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' | 'x' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' | 'y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' | 'z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '[' => [0x0E, 0x08, 0x08, 0x08, 0x08, 0x08, 0x0E],
        '\\' => [0x10, 0x08, 0x08, 0x04, 0x02, 0x02, 0x01],
        ']' => [0x0E, 0x02, 0x02, 0x02, 0x02, 0x02, 0x0E],
        '^' => [0x04, 0x0A, 0x11, 0x00, 0x00, 0x00, 0x00],
        '_' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1F],
        '`' => [0x08, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00],
        '{' => [0x02, 0x04, 0x04, 0x08, 0x04, 0x04, 0x02],
        '|' => [0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        '}' => [0x08, 0x04, 0x04, 0x02, 0x04, 0x04, 0x08],
        '~' => [0x00, 0x08, 0x15, 0x02, 0x00, 0x00, 0x00],
        _ => [0x1F, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1F],
    }
}

/// Render a `TextLayerData` onto a fresh `PixelBuffer` using the built-in 5x7 scalable bitmap font.
pub fn render_text_layer(text_data: &TextLayerData, w: u32, h: u32) -> PixelBuffer {
    let mut out = PixelBuffer::new(w, h);
    if text_data.text.is_empty() || w == 0 || h == 0 {
        return out;
    }

    let scale = (text_data.font_size / 7.0).max(1.0);
    let glyph_w = 5.0 * scale;
    let advance_x = 6.0 * scale;
    let line_h = 7.0 * scale * text_data.line_height.max(0.8);

    // Split into lines (respecting explicit newlines and optional max_width)
    let mut lines: Vec<String> = Vec::new();
    for raw_line in text_data.text.split('\n') {
        if let Some(max_w) = text_data.max_width {
            let max_chars = ((max_w / advance_x).floor() as usize).max(1);
            let chars: Vec<char> = raw_line.chars().collect();
            if chars.is_empty() {
                lines.push(String::new());
            } else {
                for chunk in chars.chunks(max_chars) {
                    lines.push(chunk.iter().collect());
                }
            }
        } else {
            lines.push(raw_line.to_string());
        }
    }

    let bold_extra = if text_data.bold {
        (scale * 0.35).ceil() as i32
    } else {
        0
    };

    for (line_idx, line) in lines.iter().enumerate() {
        let line_px_w = line.chars().count() as f32 * advance_x;
        let start_x = match text_data.align {
            TextAlign::Left => text_data.x,
            TextAlign::Center => text_data.x - line_px_w * 0.5,
            TextAlign::Right => text_data.x - line_px_w,
        };
        let start_y = text_data.y + line_idx as f32 * line_h;

        for (ci, ch) in line.chars().enumerate() {
            let rows = glyph_5x7(ch);
            let gx0 = start_x + ci as f32 * advance_x;
            for (ry, &bits) in rows.iter().enumerate() {
                let shear = if text_data.italic {
                    ((6 - ry) as f32) * scale * 0.18
                } else {
                    0.0
                };
                for rx in 0..5 {
                    if (bits & (1 << (4 - rx))) != 0 {
                        let px0 = (gx0 + rx as f32 * scale + shear).floor() as i32;
                        let py0 = (start_y + ry as f32 * scale).floor() as i32;
                        let pw = (glyph_w / 5.0).ceil() as i32 + bold_extra;
                        let ph = scale.ceil() as i32;
                        for dy in 0..ph {
                            for dx in 0..pw {
                                out.set_pixel(px0 + dx, py0 + dy, text_data.color);
                            }
                        }
                    }
                }
            }
        }
    }

    out
}

/// Apply an alpha-mask buffer directly onto `dst` (used for standalone alpha-mask layers).
fn apply_alpha_mask_to_dst(dst: &mut PixelBuffer, mask: &PixelBuffer, inverse: bool) {
    let w = dst.width.min(mask.width) as i32;
    let h = dst.height.min(mask.height) as i32;
    for y in 0..h {
        for x in 0..w {
            let mut px = dst.get_pixel(x, y);
            if px.a == 0 {
                continue;
            }
            let ma = mask.get_pixel(x, y).a as f32 / 255.0;
            let factor = if inverse { 1.0 - ma } else { ma };
            px.a = ((px.a as f32) * factor).clamp(0.0, 255.0).round() as u8;
            if px.a == 0 {
                dst.set_pixel(x, y, ColorRgba::TRANSPARENT);
            } else {
                dst.set_pixel(x, y, px);
            }
        }
    }
}

/// Render a single layer's own pixel content (for Raster, Group, Text, Background).
fn render_layer_source(layer: &LayerNode, w: u32, h: u32, frame_index: usize) -> Option<PixelBuffer> {
    match layer.kind {
        LayerKind::Raster | LayerKind::Background => layer.buffer.clone(),
        LayerKind::Text => layer
            .text_data
            .as_ref()
            .map(|td| render_text_layer(td, w, h))
            .or_else(|| layer.buffer.clone()),
        LayerKind::Group => Some(composite_layers_internal(
            &layer.children,
            w,
            h,
            ColorRgba::TRANSPARENT,
            false,
            frame_index,
        )),
        LayerKind::Effect => None,
    }
}

fn composite_single_layer(
    dst: &mut PixelBuffer,
    layer: &LayerNode,
    clipping_base: Option<&PixelBuffer>,
    w: u32,
    h: u32,
    bg: ColorRgba,
    bg_visible: bool,
    frame_index: usize,
) -> Option<PixelBuffer> {
    if !layer.visible {
        return None;
    }

    if layer.kind == LayerKind::Effect {
        let Some(fx) = layer.fx_data.as_ref() else {
            return None;
        };
        let mut fx_buf = render_fx_layer(dst, fx, frame_index);
        let mode = if fx_replaces_below(fx) && layer.blend_mode == BlendMode::Normal {
            // For ExtractOutline in Line-Art Only mode, keep the paper background visible underneath
            // so dark ink outlines don't disappear against a dark viewport surround.
            if matches!(
                fx,
                crate::types::FxLayerData::ExtractOutline {
                    overlay_original: false,
                    ..
                }
            ) && bg_visible
                && !layer.clipping_mask
            {
                let mut paper = PixelBuffer::new_filled(w, h, bg);
                composite_buffer_over(
                    &mut paper,
                    &fx_buf,
                    &CompositeOptions {
                        mode: BlendMode::Normal,
                        opacity: 1.0,
                        preserve_alpha: false,
                        clipping_base: None,
                        alpha_mask: None,
                        inverse_alpha_mask: None,
                        selection_mask: None,
                    },
                );
                fx_buf = paper;
            }
            BlendMode::Replace
        } else {
            layer.blend_mode
        };
        let (alpha_mask, inverse_alpha_mask) = match (layer.mask.as_ref(), layer.alpha_mask_mode) {
            (Some(m), AlphaMaskMode::InverseMask) => (None, Some(m)),
            (Some(m), _) => (Some(m), None),
            (None, _) => (None, None),
        };
        composite_buffer_over(
            dst,
            &fx_buf,
            &CompositeOptions {
                mode,
                opacity: layer.opacity,
                preserve_alpha: layer.preserve_alpha,
                clipping_base: if layer.clipping_mask {
                    clipping_base
                } else {
                    None
                },
                alpha_mask,
                inverse_alpha_mask,
                selection_mask: None,
            },
        );
        return Some(fx_buf);
    }

    let src = render_layer_source(layer, w, h, frame_index)?;

    // Standalone alpha-mask layer (no dedicated `mask` buffer, `alpha_mask_mode != None`):
    // masks the composite below even when `opacity == 0.0`, then composites its own RGB if opacity > 0.
    if layer.mask.is_none() && layer.alpha_mask_mode != AlphaMaskMode::None {
        apply_alpha_mask_to_dst(
            dst,
            &src,
            layer.alpha_mask_mode == AlphaMaskMode::InverseMask,
        );
        if layer.opacity > 0.0 {
            composite_buffer_over(
                dst,
                &src,
                &CompositeOptions {
                    mode: layer.blend_mode,
                    opacity: layer.opacity,
                    preserve_alpha: layer.preserve_alpha,
                    clipping_base: if layer.clipping_mask {
                        clipping_base
                    } else {
                        None
                    },
                    alpha_mask: None,
                    inverse_alpha_mask: None,
                    selection_mask: None,
                },
            );
        }
        return Some(src);
    }

    let (alpha_mask, inverse_alpha_mask) = match (layer.mask.as_ref(), layer.alpha_mask_mode) {
        (Some(m), AlphaMaskMode::InverseMask) => (None, Some(m)),
        (Some(m), _) => (Some(m), None),
        (None, _) => (None, None),
    };

    composite_buffer_over(
        dst,
        &src,
        &CompositeOptions {
            mode: layer.blend_mode,
            opacity: layer.opacity,
            preserve_alpha: layer.preserve_alpha,
            clipping_base: if layer.clipping_mask {
                clipping_base
            } else {
                None
            },
            alpha_mask,
            inverse_alpha_mask,
            selection_mask: None,
        },
    );

    Some(src)
}

fn composite_layers_internal(
    layers: &[LayerNode],
    w: u32,
    h: u32,
    bg: ColorRgba,
    bg_visible: bool,
    frame_index: usize,
) -> PixelBuffer {
    let mut dst = if bg_visible {
        PixelBuffer::new_filled(w, h, bg)
    } else {
        PixelBuffer::new(w, h)
    };

    let mut last_base_for_clip: Option<PixelBuffer> = None;

    for layer in layers {
        if !layer.visible {
            if !layer.clipping_mask {
                last_base_for_clip = None;
            }
            continue;
        }

        let rendered = composite_single_layer(
            &mut dst,
            layer,
            last_base_for_clip.as_ref(),
            w,
            h,
            bg,
            bg_visible,
            frame_index,
        );

        if !layer.clipping_mask {
            last_base_for_clip = rendered;
        }
    }

    dst
}

/// Composite a full document layer stack (bottom-to-top) including Raster, Group,
/// Text, live Special FX (`LayerKind::Effect`), Clipping Masks, and Alpha/Inverse-Alpha Masks.
pub fn composite_document(
    layers: &[LayerNode],
    w: u32,
    h: u32,
    bg: ColorRgba,
    bg_visible: bool,
    frame_index: usize,
) -> PixelBuffer {
    composite_layers_internal(layers, w, h, bg, bg_visible, frame_index)
}

/// Merge `layers[index]` down into `layers[index - 1]`.
/// Preserves exact parity with `composite_document`, including opacity-0 standalone alpha-mask layers.
pub fn merge_layer_down(
    layers: &mut Vec<LayerNode>,
    index: usize,
    w: u32,
    h: u32,
    frame_index: usize,
) -> bool {
    if index == 0 || index >= layers.len() {
        return false;
    }

    let top = layers[index].clone();
    let bottom = &layers[index - 1];

    let mut merged_buf = render_layer_source(bottom, w, h, frame_index)
        .unwrap_or_else(|| PixelBuffer::new(w, h));
    let clip_ref = merged_buf.clone();

    if top.visible {
        composite_single_layer(
            &mut merged_buf,
            &top,
            Some(&clip_ref),
            w,
            h,
            ColorRgba::TRANSPARENT,
            false,
            frame_index,
        );
    }

    layers[index - 1].kind = LayerKind::Raster;
    layers[index - 1].buffer = Some(merged_buf);
    layers[index - 1].children.clear();
    layers[index - 1].text_data = None;
    layers[index - 1].fx_data = None;
    layers.remove(index);
    true
}

/// Flatten all layers into a single Raster `LayerNode`.
pub fn flatten_layers(
    layers: &[LayerNode],
    w: u32,
    h: u32,
    bg: ColorRgba,
    bg_visible: bool,
    frame_index: usize,
) -> LayerNode {
    let flat = composite_document(layers, w, h, bg, bg_visible, frame_index);
    LayerNode {
        id: "layer-flattened".to_string(),
        name: "Flattened".to_string(),
        kind: LayerKind::Raster,
        buffer: Some(flat),
        ..Default::default()
    }
}

/// Bake/rasterize a `LayerKind::Effect` layer at `index` into a static `LayerKind::Raster` layer
/// evaluated against the composite of all layers beneath it.
pub fn rasterize_fx_layer(
    layers: &[LayerNode],
    index: usize,
    w: u32,
    h: u32,
    bg: ColorRgba,
    bg_visible: bool,
    frame_index: usize,
) -> Option<LayerNode> {
    let layer = layers.get(index)?;
    if layer.kind != LayerKind::Effect {
        return None;
    }
    let fx = layer.fx_data.as_ref()?;
    let below = composite_document(&layers[..index], w, h, bg, bg_visible, frame_index);
    let baked = render_fx_layer(&below, fx, frame_index);

    let mut out = layer.clone();
    out.kind = LayerKind::Raster;
    out.buffer = Some(baked);
    out.fx_data = None;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::FxLayerData;

    fn make_raster(id: &str, buf: PixelBuffer) -> LayerNode {
        LayerNode {
            id: id.to_string(),
            name: id.to_string(),
            kind: LayerKind::Raster,
            buffer: Some(buf),
            ..Default::default()
        }
    }

    #[test]
    fn composite_handles_groups_text_clipping_and_fx_layers() {
        let mut base_buf = PixelBuffer::new(32, 32);
        for y in 8..24 {
            for x in 8..24 {
                base_buf.set_pixel(x, y, ColorRgba::rgb(255, 255, 255));
            }
        }
        let base = make_raster("base", base_buf);

        // Clipping layer: full red, clipped to base's 16x16 box
        let mut clip_layer = make_raster(
            "clip",
            PixelBuffer::new_filled(32, 32, ColorRgba::rgb(255, 0, 0)),
        );
        clip_layer.clipping_mask = true;

        // Nested group containing a Text layer
        let text_layer = LayerNode {
            id: "text".to_string(),
            name: "Title".to_string(),
            kind: LayerKind::Text,
            text_data: Some(TextLayerData {
                text: "HI".to_string(),
                font_size: 14.0,
                color: ColorRgba::rgb(0, 0, 255),
                x: 2.0,
                y: 2.0,
                ..Default::default()
            }),
            ..Default::default()
        };
        let group = LayerNode {
            id: "grp".to_string(),
            name: "Group".to_string(),
            kind: LayerKind::Group,
            children: vec![text_layer],
            ..Default::default()
        };

        // Live FX layer: Glow over everything
        let fx_layer = LayerNode {
            id: "fx-glow".to_string(),
            name: "Glow".to_string(),
            kind: LayerKind::Effect,
            blend_mode: BlendMode::Add,
            fx_data: Some(FxLayerData::Glow {
                radius: 4.0,
                intensity: 1.5,
                threshold: 0.2,
                color_tint: Some(ColorRgba::rgb(0, 255, 0)),
                inner: false,
            }),
            ..Default::default()
        };

        let layers = vec![base, clip_layer, group, fx_layer];
        let comp = composite_document(&layers, 32, 32, ColorRgba::TRANSPARENT, false, 0);

        // Inside base box (16, 16) should be red (clipped), plus green glow
        let center = comp.get_pixel(16, 16);
        assert_eq!(center.r, 255);
        // Outside base box near corner (30, 30) should not be solid red
        assert_ne!(comp.get_pixel(30, 30), ColorRgba::rgb(255, 0, 0));

        // Rasterize FX layer produces a Raster node
        let baked = rasterize_fx_layer(&layers, 3, 32, 32, ColorRgba::TRANSPARENT, false, 0)
            .expect("should rasterize FX layer");
        assert_eq!(baked.kind, LayerKind::Raster);
        assert!(baked.buffer.is_some());
        assert!(baked.fx_data.is_none());
    }

    #[test]
    fn merge_layer_down_opacity_zero_alpha_mask_parity() {
        let bottom = make_raster(
            "bottom",
            PixelBuffer::new_filled(8, 8, ColorRgba::rgb(255, 0, 0)),
        );

        let mut mask_buf = PixelBuffer::new(8, 8);
        for y in 0..8 {
            for x in 0..4 {
                mask_buf.set_pixel(x, y, ColorRgba::WHITE);
            }
        }
        let mut top_mask = make_raster("mask-layer", mask_buf);
        top_mask.alpha_mask_mode = AlphaMaskMode::Mask;
        top_mask.opacity = 0.0; // Opacity 0: must still mask bottom!

        let live = composite_document(
            &[bottom.clone(), top_mask.clone()],
            8,
            8,
            ColorRgba::TRANSPARENT,
            false,
            0,
        );

        let mut stack = vec![bottom, top_mask];
        assert!(merge_layer_down(&mut stack, 1, 8, 8, 0));
        assert_eq!(stack.len(), 1);
        let merged = composite_document(&stack, 8, 8, ColorRgba::TRANSPARENT, false, 0);

        assert_eq!(live, merged, "merge_layer_down must match live composite_document");
        assert_eq!(merged.get_pixel(2, 4), ColorRgba::rgb(255, 0, 0));
        assert_eq!(merged.get_pixel(6, 4).a, 0);
    }

    #[test]
    fn flatten_layers_produces_single_raster_matching_composite() {
        let l1 = make_raster("l1", PixelBuffer::new_filled(6, 6, ColorRgba::rgb(10, 20, 30)));
        let l2 = make_raster("l2", PixelBuffer::new_filled(6, 6, ColorRgba::new(255, 0, 0, 128)));
        let expected = composite_document(&[l1.clone(), l2.clone()], 6, 6, ColorRgba::WHITE, true, 0);
        let flat = flatten_layers(&[l1, l2], 6, 6, ColorRgba::WHITE, true, 0);
        assert_eq!(flat.kind, LayerKind::Raster);
        assert_eq!(flat.buffer.unwrap(), expected);
    }
}
