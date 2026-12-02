use std::borrow::Borrow;
use std::fs::{self, OpenOptions};
use std::io::{Cursor, Write};
use std::path::Path;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::{ColorType, ImageEncoder, ImageFormat, RgbaImage};
use serde::Serialize;

use crate::engine::compositor::composite_document;
use crate::engine::flipbook::{composite_flipbook_frame_for_export, frame_duration};
use crate::types::{
    ActionMacro, BlendMode, ColorRgba, DocumentState, FlipBookState, LayerKind, LayerNode,
    PixelBuffer,
};

fn to_rgba_image(buf: &PixelBuffer) -> Result<RgbaImage, String> {
    RgbaImage::from_raw(buf.width, buf.height, buf.data.clone())
        .ok_or_else(|| "PixelBuffer dimensions do not match byte length".to_string())
}

pub fn encode_png(buf: &PixelBuffer) -> Result<Vec<u8>, String> {
    let img = to_rgba_image(buf)?;
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, ImageFormat::Png)
        .map_err(|e| format!("PNG encode failed: {e}"))?;
    Ok(out.into_inner())
}

pub fn encode_jpeg(buf: &PixelBuffer, quality: u8) -> Result<Vec<u8>, String> {
    let mut rgb = Vec::with_capacity((buf.width as usize) * (buf.height as usize) * 3);
    for px in buf.data.chunks_exact(4) {
        let a = px[3] as f32 / 255.0;
        // Composite over white background for JPEG (no alpha channel)
        let r = (px[0] as f32 * a + 255.0 * (1.0 - a)).round() as u8;
        let g = (px[1] as f32 * a + 255.0 * (1.0 - a)).round() as u8;
        let b = (px[2] as f32 * a + 255.0 * (1.0 - a)).round() as u8;
        rgb.push(r);
        rgb.push(g);
        rgb.push(b);
    }
    let mut out = Vec::new();
    let enc = JpegEncoder::new_with_quality(&mut out, quality.clamp(1, 100));
    enc.write_image(&rgb, buf.width, buf.height, ColorType::Rgb8.into())
        .map_err(|e| format!("JPEG encode failed: {e}"))?;
    Ok(out)
}

pub fn encode_bmp(buf: &PixelBuffer) -> Result<Vec<u8>, String> {
    let img = to_rgba_image(buf)?;
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, ImageFormat::Bmp)
        .map_err(|e| format!("BMP encode failed: {e}"))?;
    Ok(out.into_inner())
}

pub fn encode_tiff_rgba(buf: &PixelBuffer) -> Result<Vec<u8>, String> {
    let img = to_rgba_image(buf)?;
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, ImageFormat::Tiff)
        .map_err(|e| format!("TIFF encode failed: {e}"))?;
    Ok(out.into_inner())
}

pub fn verify_tiff_bytes(bytes: &[u8]) -> Result<(u32, u32), String> {
    if bytes.len() < 8 {
        return Err("TIFF data too short".to_string());
    }
    let valid_magic = (bytes[0] == b'I' && bytes[1] == b'I' && bytes[2] == 42 && bytes[3] == 0)
        || (bytes[0] == b'M' && bytes[1] == b'M' && bytes[2] == 0 && bytes[3] == 42);
    if !valid_magic {
        return Err("Invalid TIFF header magic".to_string());
    }
    let dyn_img = image::load_from_memory_with_format(bytes, ImageFormat::Tiff)
        .map_err(|e| format!("TIFF decode verification failed: {e}"))?;
    Ok((dyn_img.width(), dyn_img.height()))
}

/// Decode PNG, JPEG, BMP, TIFF, GIF via `image`, with PSD (`8BPS`) fallback.
pub fn decode_image_bytes(bytes: &[u8]) -> Result<PixelBuffer, String> {
    if bytes.len() >= 4 && &bytes[0..4] == b"8BPS" {
        let (w, h, layers) = decode_psd(bytes)?;
        return Ok(composite_document(
            &layers,
            w,
            h,
            ColorRgba::TRANSPARENT,
            false,
            0,
        ));
    }

    let dyn_img =
        image::load_from_memory(bytes).map_err(|e| format!("Image decode failed: {e}"))?;
    let rgba = dyn_img.to_rgba8();
    Ok(PixelBuffer {
        width: rgba.width(),
        height: rgba.height(),
        data: rgba.into_raw(),
    })
}

fn blend_mode_to_psd_key(mode: BlendMode) -> [u8; 4] {
    match mode {
        BlendMode::Normal | BlendMode::Replace => *b"norm",
        BlendMode::Multiply => *b"mul ",
        BlendMode::Add => *b"lddg",
        BlendMode::Screen => *b"scrn",
        BlendMode::Overlay => *b"over",
        BlendMode::Darken => *b"dark",
        BlendMode::Lighten => *b"lite",
        BlendMode::ColorBurn => *b"idiv",
        BlendMode::ColorDodge => *b"div ",
        BlendMode::LinearBurn => *b"lbrn",
        BlendMode::SoftLight => *b"sLit",
        BlendMode::HardLight => *b"hLit",
        BlendMode::VividLight => *b"vLit",
        BlendMode::LinearLight => *b"lLit",
        BlendMode::PinLight => *b"pLit",
        BlendMode::HardMix => *b"hMix",
        BlendMode::Difference => *b"diff",
        BlendMode::Exclusion => *b"smud",
        BlendMode::Hue => *b"hue ",
        BlendMode::Saturation => *b"sat ",
        BlendMode::Color => *b"colr",
        BlendMode::Luminosity => *b"lum ",
        BlendMode::Glow => *b"lddg",
        BlendMode::SoftGlow => *b"scrn",
    }
}

fn psd_key_to_blend_mode(key: &[u8; 4]) -> BlendMode {
    match key {
        b"mul " => BlendMode::Multiply,
        b"lddg" => BlendMode::Add,
        b"scrn" => BlendMode::Screen,
        b"over" => BlendMode::Overlay,
        b"dark" => BlendMode::Darken,
        b"lite" => BlendMode::Lighten,
        b"idiv" => BlendMode::ColorBurn,
        b"div " => BlendMode::ColorDodge,
        b"lbrn" => BlendMode::LinearBurn,
        b"sLit" => BlendMode::SoftLight,
        b"hLit" => BlendMode::HardLight,
        b"vLit" => BlendMode::VividLight,
        b"lLit" => BlendMode::LinearLight,
        b"pLit" => BlendMode::PinLight,
        b"hMix" => BlendMode::HardMix,
        b"diff" => BlendMode::Difference,
        b"smud" => BlendMode::Exclusion,
        b"hue " => BlendMode::Hue,
        b"sat " => BlendMode::Saturation,
        b"colr" => BlendMode::Color,
        b"lum " => BlendMode::Luminosity,
        _ => BlendMode::Normal,
    }
}

fn push_u16_be(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_be_bytes());
}
fn push_i16_be(out: &mut Vec<u8>, v: i16) {
    out.extend_from_slice(&v.to_be_bytes());
}
fn push_u32_be(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_be_bytes());
}
fn push_i32_be(out: &mut Vec<u8>, v: i32) {
    out.extend_from_slice(&v.to_be_bytes());
}

fn read_u16_be(data: &[u8], pos: &mut usize) -> Result<u16, String> {
    if *pos + 2 > data.len() {
        return Err("Unexpected EOF reading u16".to_string());
    }
    let v = u16::from_be_bytes([data[*pos], data[*pos + 1]]);
    *pos += 2;
    Ok(v)
}

fn read_i16_be(data: &[u8], pos: &mut usize) -> Result<i16, String> {
    Ok(read_u16_be(data, pos)? as i16)
}

fn read_u32_be(data: &[u8], pos: &mut usize) -> Result<u32, String> {
    if *pos + 4 > data.len() {
        return Err("Unexpected EOF reading u32".to_string());
    }
    let v = u32::from_be_bytes([data[*pos], data[*pos + 1], data[*pos + 2], data[*pos + 3]]);
    *pos += 4;
    Ok(v)
}

fn read_i32_be(data: &[u8], pos: &mut usize) -> Result<i32, String> {
    Ok(read_u32_be(data, pos)? as i32)
}

/// Encode a multi-layer RGBA document as a valid PSD v1 (`8BPS`) binary file.
pub fn encode_psd_layered(
    layers: &[LayerNode],
    width: u32,
    height: u32,
) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 {
        return Err("PSD dimensions must be non-zero".to_string());
    }

    // Flatten non-raster / nested layers into exportable raster slices while preserving top-level layers
    let mut export_layers: Vec<(LayerNode, PixelBuffer)> = Vec::new();
    for layer in layers {
        let buf = match layer.kind {
            LayerKind::Raster | LayerKind::Background => layer
                .buffer
                .clone()
                .unwrap_or_else(|| PixelBuffer::new(width, height)),
            _ => composite_document(
                std::slice::from_ref(layer),
                width,
                height,
                ColorRgba::TRANSPARENT,
                false,
                0,
            ),
        };
        export_layers.push((layer.clone(), buf));
    }

    let mut out = Vec::new();

    // 1. File Header (26 bytes)
    out.extend_from_slice(b"8BPS");
    push_u16_be(&mut out, 1); // PSD v1
    out.extend_from_slice(&[0u8; 6]); // reserved
    push_u16_be(&mut out, 4); // RGBA channels
    push_u32_be(&mut out, height);
    push_u32_be(&mut out, width);
    push_u16_be(&mut out, 8); // 8 bits per channel
    push_u16_be(&mut out, 3); // RGB color mode

    // 2. Color Mode Data (empty)
    push_u32_be(&mut out, 0);

    // 3. Image Resources (empty)
    push_u32_be(&mut out, 0);

    // 4. Layer and Mask Information
    let mut layer_info = Vec::new();
    let layer_count = export_layers.len().min(i16::MAX as usize) as i16;
    push_i16_be(&mut layer_info, layer_count);

    let channel_len = 2u32 + width * height;
    let channel_ids: [i16; 4] = [-1, 0, 1, 2]; // A, R, G, B

    // Layer records
    for (layer, _) in &export_layers {
        push_i32_be(&mut layer_info, 0); // top
        push_i32_be(&mut layer_info, 0); // left
        push_i32_be(&mut layer_info, height as i32); // bottom
        push_i32_be(&mut layer_info, width as i32); // right
        push_u16_be(&mut layer_info, 4); // 4 channels
        for &cid in &channel_ids {
            push_i16_be(&mut layer_info, cid);
            push_u32_be(&mut layer_info, channel_len);
        }
        layer_info.extend_from_slice(b"8BIM");
        layer_info.extend_from_slice(&blend_mode_to_psd_key(layer.blend_mode));
        layer_info.push((layer.opacity.clamp(0.0, 1.0) * 255.0).round() as u8);
        layer_info.push(if layer.clipping_mask { 1 } else { 0 });
        let flags = if layer.visible { 0x00 } else { 0x02 };
        layer_info.push(flags);
        layer_info.push(0); // filler

        // Extra data
        let name_bytes = layer.name.as_bytes();
        let name_len = name_bytes.len().min(255);
        let pascal_raw_len = 1 + name_len;
        let pascal_padded_len = (pascal_raw_len + 3) & !3;
        let extra_len = 4 + 4 + pascal_padded_len as u32;
        push_u32_be(&mut layer_info, extra_len);
        push_u32_be(&mut layer_info, 0); // mask data length
        push_u32_be(&mut layer_info, 0); // blending ranges length
        layer_info.push(name_len as u8);
        layer_info.extend_from_slice(&name_bytes[..name_len]);
        for _ in pascal_raw_len..pascal_padded_len {
            layer_info.push(0);
        }
    }

    // Channel image data (planar per layer: A, R, G, B)
    let px_count = (width as usize) * (height as usize);
    for (_, buf) in &export_layers {
        for &offset in &[3usize, 0, 1, 2] {
            push_u16_be(&mut layer_info, 0); // Raw compression
            for i in 0..px_count {
                let idx = i * 4 + offset;
                layer_info.push(buf.data.get(idx).copied().unwrap_or(0));
            }
        }
    }

    if layer_info.len() % 2 != 0 {
        layer_info.push(0);
    }

    let mut layer_mask_section = Vec::new();
    push_u32_be(&mut layer_mask_section, layer_info.len() as u32);
    layer_mask_section.extend_from_slice(&layer_info);
    push_u32_be(&mut layer_mask_section, 0); // Global layer mask info

    push_u32_be(&mut out, layer_mask_section.len() as u32);
    out.extend_from_slice(&layer_mask_section);

    // 5. Merged Image Data (planar R, G, B, A)
    let merged = composite_document(layers, width, height, ColorRgba::TRANSPARENT, false, 0);
    push_u16_be(&mut out, 0); // Raw compression
    for offset in 0..4 {
        for i in 0..px_count {
            out.push(merged.data.get(i * 4 + offset).copied().unwrap_or(0));
        }
    }

    Ok(out)
}

fn decode_packbits_row(data: &[u8], expected_len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(expected_len);
    let mut i = 0;
    while i < data.len() && out.len() < expected_len {
        let n = data[i] as i8;
        i += 1;
        if n >= 0 {
            let count = (n as usize) + 1;
            let end = (i + count).min(data.len());
            out.extend_from_slice(&data[i..end]);
            i = end;
        } else if n != -128 {
            let count = (-n as usize) + 1;
            if i < data.len() {
                let val = data[i];
                i += 1;
                for _ in 0..count {
                    if out.len() >= expected_len {
                        break;
                    }
                    out.push(val);
                }
            }
        }
    }
    out.resize(expected_len, 0);
    out
}

/// Decode a PSD v1 (`8BPS`) file into `(width, height, Vec<LayerNode>)`.
pub fn decode_psd(bytes: &[u8]) -> Result<(u32, u32, Vec<LayerNode>), String> {
    if bytes.len() < 26 || &bytes[0..4] != b"8BPS" {
        return Err("Not a valid PSD (8BPS) file".to_string());
    }
    let mut pos = 4usize;
    let version = read_u16_be(bytes, &mut pos)?;
    if version != 1 {
        return Err(format!("Unsupported PSD version: {version}"));
    }
    pos += 6; // reserved
    let channels = read_u16_be(bytes, &mut pos)?;
    let height = read_u32_be(bytes, &mut pos)?;
    let width = read_u32_be(bytes, &mut pos)?;
    let depth = read_u16_be(bytes, &mut pos)?;
    let color_mode = read_u16_be(bytes, &mut pos)?;
    if depth != 8 || color_mode != 3 {
        return Err(format!(
            "Unsupported PSD format (depth={depth}, color_mode={color_mode})"
        ));
    }

    // Skip Color Mode Data
    let color_data_len = read_u32_be(bytes, &mut pos)? as usize;
    pos = pos
        .checked_add(color_data_len)
        .filter(|&p| p <= bytes.len())
        .ok_or("Invalid PSD color mode section")?;

    // Skip Image Resources
    let res_len = read_u32_be(bytes, &mut pos)? as usize;
    pos = pos
        .checked_add(res_len)
        .filter(|&p| p <= bytes.len())
        .ok_or("Invalid PSD image resources section")?;

    // Layer and Mask Information
    let layer_mask_len = read_u32_be(bytes, &mut pos)? as usize;
    let layer_mask_end = pos
        .checked_add(layer_mask_len)
        .filter(|&p| p <= bytes.len())
        .ok_or("Invalid PSD layer section length")?;

    let mut layers: Vec<LayerNode> = Vec::new();

    if layer_mask_len >= 6 {
        let layer_info_len = read_u32_be(bytes, &mut pos)? as usize;
        if layer_info_len >= 2 && pos + layer_info_len <= layer_mask_end {
            let raw_count = read_i16_be(bytes, &mut pos)?;
            let count = raw_count.unsigned_abs() as usize;

            struct LayerMeta {
                top: i32,
                left: i32,
                bottom: i32,
                right: i32,
                channels: Vec<(i16, usize)>,
                blend_mode: BlendMode,
                opacity: f32,
                clipping: bool,
                visible: bool,
                name: String,
            }

            let mut metas = Vec::with_capacity(count);
            for idx in 0..count {
                let top = read_i32_be(bytes, &mut pos)?;
                let left = read_i32_be(bytes, &mut pos)?;
                let bottom = read_i32_be(bytes, &mut pos)?;
                let right = read_i32_be(bytes, &mut pos)?;
                let ch_count = read_u16_be(bytes, &mut pos)? as usize;
                let mut chs = Vec::with_capacity(ch_count);
                for _ in 0..ch_count {
                    let cid = read_i16_be(bytes, &mut pos)?;
                    let clen = read_u32_be(bytes, &mut pos)? as usize;
                    chs.push((cid, clen));
                }
                if pos + 12 > layer_mask_end {
                    return Err("Truncated PSD layer record".to_string());
                }
                // 8BIM signature
                pos += 4;
                let key = [bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]];
                pos += 4;
                let opacity = bytes[pos] as f32 / 255.0;
                let clipping = bytes[pos + 1] != 0;
                let visible = (bytes[pos + 2] & 0x02) == 0;
                pos += 4;

                let extra_len = read_u32_be(bytes, &mut pos)? as usize;
                let extra_end = pos
                    .checked_add(extra_len)
                    .filter(|&p| p <= layer_mask_end)
                    .ok_or("Invalid PSD layer extra data")?;

                // Mask data + blending ranges + Pascal name
                let mask_len = read_u32_be(bytes, &mut pos)? as usize;
                pos = (pos + mask_len).min(extra_end);
                let blend_range_len = read_u32_be(bytes, &mut pos)? as usize;
                pos = (pos + blend_range_len).min(extra_end);
                let name = if pos < extra_end {
                    let nlen = bytes[pos] as usize;
                    pos += 1;
                    let nend = (pos + nlen).min(extra_end);
                    String::from_utf8_lossy(&bytes[pos..nend]).to_string()
                } else {
                    format!("Layer {}", idx + 1)
                };
                pos = extra_end;

                metas.push(LayerMeta {
                    top,
                    left,
                    bottom,
                    right,
                    channels: chs,
                    blend_mode: psd_key_to_blend_mode(&key),
                    opacity,
                    clipping,
                    visible,
                    name,
                });
            }

            // Read channel image data for each layer
            for (idx, meta) in metas.into_iter().enumerate() {
                let lw = (meta.right - meta.left).max(0) as usize;
                let lh = (meta.bottom - meta.top).max(0) as usize;
                let mut buf = PixelBuffer::new(width, height);
                let mut has_alpha = false;

                for (cid, clen) in meta.channels {
                    let ch_end = pos
                        .checked_add(clen)
                        .filter(|&p| p <= layer_mask_end)
                        .ok_or("Truncated PSD channel data")?;
                    if clen >= 2 && lw > 0 && lh > 0 {
                        let compression = read_u16_be(bytes, &mut pos)?;
                        let plane = if compression == 0 {
                            let need = lw * lh;
                            let avail = (ch_end - pos).min(need);
                            let mut v = bytes[pos..pos + avail].to_vec();
                            v.resize(need, 0);
                            v
                        } else if compression == 1 {
                            let mut row_lens = Vec::with_capacity(lh);
                            for _ in 0..lh {
                                row_lens.push(read_u16_be(bytes, &mut pos)? as usize);
                            }
                            let mut v = Vec::with_capacity(lw * lh);
                            for rlen in row_lens {
                                let rend = (pos + rlen).min(ch_end);
                                v.extend_from_slice(&decode_packbits_row(&bytes[pos..rend], lw));
                                pos = rend;
                            }
                            v
                        } else {
                            vec![0u8; lw * lh]
                        };

                        let ch_offset = match cid {
                            0 => Some(0usize),
                            1 => Some(1usize),
                            2 => Some(2usize),
                            -1 => {
                                has_alpha = true;
                                Some(3usize)
                            }
                            _ => None,
                        };
                        if let Some(off) = ch_offset {
                            for ry in 0..lh {
                                let dy = meta.top + ry as i32;
                                if dy < 0 || dy >= height as i32 {
                                    continue;
                                }
                                for rx in 0..lw {
                                    let dx = meta.left + rx as i32;
                                    if dx < 0 || dx >= width as i32 {
                                        continue;
                                    }
                                    let dst_i = ((dy as usize) * (width as usize) + (dx as usize))
                                        * 4
                                        + off;
                                    buf.data[dst_i] = plane[ry * lw + rx];
                                }
                            }
                        }
                    }
                    pos = ch_end;
                }

                if !has_alpha {
                    for chunk in buf.data.chunks_exact_mut(4) {
                        chunk[3] = 255;
                    }
                }

                layers.push(LayerNode {
                    id: format!("psd-layer-{}", idx + 1),
                    name: meta.name,
                    kind: LayerKind::Raster,
                    visible: meta.visible,
                    opacity: meta.opacity,
                    blend_mode: meta.blend_mode,
                    clipping_mask: meta.clipping,
                    buffer: Some(buf),
                    ..Default::default()
                });
            }
        }
    }

    pos = layer_mask_end;

    // Fallback to merged image data if no layer records were present
    if layers.is_empty() && pos + 2 <= bytes.len() {
        let compression = read_u16_be(bytes, &mut pos)?;
        let mut buf = PixelBuffer::new(width, height);
        let px_count = (width as usize) * (height as usize);
        if compression == 0 {
            let ch_n = (channels as usize).min(4);
            for ch in 0..ch_n {
                for i in 0..px_count {
                    if pos < bytes.len() {
                        buf.data[i * 4 + ch] = bytes[pos];
                        pos += 1;
                    }
                }
            }
            if ch_n < 4 {
                for chunk in buf.data.chunks_exact_mut(4) {
                    chunk[3] = 255;
                }
            }
        }
        layers.push(LayerNode {
            id: "psd-flattened".to_string(),
            name: "Background".to_string(),
            kind: LayerKind::Raster,
            buffer: Some(buf),
            ..Default::default()
        });
    }

    Ok((width, height, layers))
}

/// Build a 256-entry GIF Global Color Table:
/// 0..216 = 6x6x6 RGB cube, 216..255 = grayscale ramp, 255 = transparent sentinel.
fn build_gif_palette() -> [u8; 256 * 3] {
    let mut pal = [0u8; 256 * 3];
    let mut idx = 0usize;
    for r in 0..6 {
        for g in 0..6 {
            for b in 0..6 {
                pal[idx * 3] = (r * 51) as u8;
                pal[idx * 3 + 1] = (g * 51) as u8;
                pal[idx * 3 + 2] = (b * 51) as u8;
                idx += 1;
            }
        }
    }
    for i in 0..39 {
        let v = ((i * 255) / 38) as u8;
        pal[(216 + i) * 3] = v;
        pal[(216 + i) * 3 + 1] = v;
        pal[(216 + i) * 3 + 2] = v;
    }
    pal
}

#[inline]
fn quantize_rgba_to_gif_index(r: u8, g: u8, b: u8, a: u8) -> u8 {
    if a < 128 {
        return 255; // transparent index
    }
    let ri = ((r as u16 * 5 + 127) / 255) as u8;
    let gi = ((g as u16 * 5 + 127) / 255) as u8;
    let bi = ((b as u16 * 5 + 127) / 255) as u8;
    ri * 36 + gi * 6 + bi
}

fn lzw_encode_gif(indices: &[u8], min_code_size: u8) -> Vec<u8> {
    let clear_code: u16 = 1 << min_code_size;
    let eoi_code: u16 = clear_code + 1;
    let mut code_size: u8 = min_code_size + 1;
    let mut next_code: u16 = eoi_code + 1;

    // Flat dictionary: (prefix, suffix) -> code, reset on Clear
    let mut dict = std::collections::HashMap::<(u16, u8), u16>::with_capacity(4096);

    let mut bitstream: Vec<u8> = Vec::new();
    let mut bit_buf: u32 = 0;
    let mut bit_count: u8 = 0;

    let emit = |code: u16, size: u8, buf: &mut u32, cnt: &mut u8, out: &mut Vec<u8>| {
        *buf |= (code as u32) << *cnt;
        *cnt += size;
        while *cnt >= 8 {
            out.push((*buf & 0xFF) as u8);
            *buf >>= 8;
            *cnt -= 8;
        }
    };

    emit(
        clear_code,
        code_size,
        &mut bit_buf,
        &mut bit_count,
        &mut bitstream,
    );

    if let Some(&first) = indices.first() {
        let mut prefix = first as u16;
        for &k in &indices[1..] {
            if let Some(&found) = dict.get(&(prefix, k)) {
                prefix = found;
            } else {
                emit(
                    prefix,
                    code_size,
                    &mut bit_buf,
                    &mut bit_count,
                    &mut bitstream,
                );
                if next_code < 4096 {
                    dict.insert((prefix, k), next_code);
                    // Bump code_size when next_code reaches 1 << code_size (up to 12 bits)
                    if next_code == (1u16 << code_size) && code_size < 12 {
                        code_size += 1;
                    }
                    next_code += 1;
                } else {
                    emit(
                        clear_code,
                        code_size,
                        &mut bit_buf,
                        &mut bit_count,
                        &mut bitstream,
                    );
                    dict.clear();
                    code_size = min_code_size + 1;
                    next_code = eoi_code + 1;
                }
                prefix = k as u16;
            }
        }
        emit(
            prefix,
            code_size,
            &mut bit_buf,
            &mut bit_count,
            &mut bitstream,
        );
    }

    // Emit EOI at current code_size (after any final code-size bump)
    emit(
        eoi_code,
        code_size,
        &mut bit_buf,
        &mut bit_count,
        &mut bitstream,
    );
    if bit_count > 0 {
        bitstream.push((bit_buf & 0xFF) as u8);
    }

    // Wrap into GIF LZW sub-blocks (max 255 bytes each) + terminator
    let mut out = Vec::with_capacity(bitstream.len() + bitstream.len() / 255 + 4);
    out.push(min_code_size);
    for chunk in bitstream.chunks(255) {
        out.push(chunk.len() as u8);
        out.extend_from_slice(chunk);
    }
    out.push(0x00);
    out
}

/// Encode a sequence of frames as a valid animated GIF89a with NETSCAPE2.0 loop,
/// transparency (index 255), and clean variable-width LZW compression.
pub fn encode_animated_gif89a(
    frames: &[PixelBuffer],
    w: u32,
    h: u32,
    delay_cs: u16,
    loop_forever: bool,
) -> Vec<u8> {
    encode_gif_frames(
        frames.iter().map(|frame| (frame, delay_cs)),
        w,
        h,
        loop_forever,
    )
}

/// Encode the timeline one frame at a time, honoring holds and loop settings.
pub fn encode_flipbook_gif89a(
    flipbook: &FlipBookState,
    width: u32,
    height: u32,
    background: ColorRgba,
    background_visible: bool,
) -> Vec<u8> {
    let fps = u64::from(flipbook.fps.max(1));
    let mut elapsed_ticks = 0u64;
    let mut elapsed_cs = 0u64;
    let frames = flipbook.frames.iter().enumerate().map(|(index, frame)| {
        // Round cumulative time to centiseconds to avoid drift at rates like 24 FPS.
        elapsed_ticks += u64::from(frame.hold_frames.max(1));
        let end_cs = (elapsed_ticks * 100 + fps / 2) / fps;
        let delay_cs = (end_cs - elapsed_cs).clamp(2, u64::from(u16::MAX)) as u16;
        elapsed_cs = end_cs;
        let pixels = composite_flipbook_frame_for_export(
            flipbook,
            index,
            width,
            height,
            background,
            background_visible,
        );
        (pixels, delay_cs)
    });
    encode_gif_frames(frames, width, height, flipbook.loop_playback)
}

fn encode_gif_frames<B: Borrow<PixelBuffer>>(
    frames: impl IntoIterator<Item = (B, u16)>,
    w: u32,
    h: u32,
    loop_forever: bool,
) -> Vec<u8> {
    let gw = w.min(u16::MAX as u32) as u16;
    let gh = h.min(u16::MAX as u32) as u16;
    let mut out = Vec::new();

    // Header
    out.extend_from_slice(b"GIF89a");

    // Logical Screen Descriptor
    out.extend_from_slice(&gw.to_le_bytes());
    out.extend_from_slice(&gh.to_le_bytes());
    out.push(0xF7); // Global color table flag=1, color res=7, sort=0, size=7 (256 colors)
    out.push(255); // Background color index (transparent)
    out.push(0); // Pixel aspect ratio

    // Global Color Table (768 bytes)
    out.extend_from_slice(&build_gif_palette());

    // NETSCAPE2.0 Application Extension for infinite looping
    if loop_forever {
        out.extend_from_slice(&[0x21, 0xFF, 0x0B]);
        out.extend_from_slice(b"NETSCAPE2.0");
        out.extend_from_slice(&[0x03, 0x01, 0x00, 0x00, 0x00]);
    }

    for (frame, delay_cs) in frames {
        let frame = frame.borrow();
        let delay_bytes = delay_cs.to_le_bytes();
        // Graphic Control Extension (disposal=2 restore bg, transparent flag=1, index=255)
        out.extend_from_slice(&[
            0x21,
            0xF9,
            0x04,
            0x09,
            delay_bytes[0],
            delay_bytes[1],
            255,
            0x00,
        ]);

        // Image Descriptor
        out.push(0x2C);
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&gw.to_le_bytes());
        out.extend_from_slice(&gh.to_le_bytes());
        out.push(0x00); // No local color table

        let mut indices = Vec::with_capacity((gw as usize) * (gh as usize));
        for y in 0..gh as i32 {
            for x in 0..gw as i32 {
                let px = frame.get_pixel(x, y);
                indices.push(quantize_rgba_to_gif_index(px.r, px.g, px.b, px.a));
            }
        }

        out.extend_from_slice(&lzw_encode_gif(&indices, 8));
    }

    // GIF Trailer
    out.push(0x3B);
    out
}

const MAX_SPRITE_SHEET_SIDE: u32 = 8192;
const MAX_SPRITE_SHEET_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Serialize)]
struct SpriteSheetMetadata<'a> {
    version: u32,
    image: &'a str,
    width: u32,
    height: u32,
    fps: u32,
    loop_playback: bool,
    frames: Vec<SpriteSheetFrame<'a>>,
}

#[derive(Serialize)]
struct SpriteSheetFrame<'a> {
    index: usize,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    hold_frames: u32,
    duration_ms: f64,
    tag: &'a str,
    keyframe: bool,
}

/// Write a row-major RGBA sprite sheet and a JSON sidecar with timeline metadata.
pub fn export_flipbook_sprite_sheet(
    path: &Path,
    flipbook: &FlipBookState,
    frame_width: u32,
    frame_height: u32,
    background: ColorRgba,
    background_visible: bool,
) -> Result<(), String> {
    let count = u32::try_from(flipbook.frames.len()).map_err(|_| "Too many frames")?;
    if count == 0 || frame_width == 0 || frame_height == 0 {
        return Err("Sprite sheet requires at least one frame with a nonempty canvas".to_string());
    }

    let (columns, width, height) = (1..=count.min(MAX_SPRITE_SHEET_SIDE / frame_width))
        .filter_map(|columns| {
            let rows = count.div_ceil(columns);
            let width = frame_width * columns;
            let height = frame_height.checked_mul(rows)?;
            let bytes = u64::from(width) * u64::from(height) * 4;
            (height <= MAX_SPRITE_SHEET_SIDE && bytes <= MAX_SPRITE_SHEET_BYTES)
                .then_some((columns, width, height))
        })
        .min_by_key(|&(_, width, height)| (width.max(height), width * height))
        .ok_or("Sprite sheet exceeds 8,192 pixels per side or 128 MiB of RGBA data")?;

    let png_path = path.with_extension("png");
    let image_name = png_path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("Sprite sheet requires a valid PNG filename")?;
    let mut metadata = SpriteSheetMetadata {
        version: 1,
        image: image_name,
        width,
        height,
        fps: flipbook.fps.max(1),
        loop_playback: flipbook.loop_playback,
        frames: Vec::with_capacity(count as usize),
    };
    let sheet_stride = width as usize * 4;
    let frame_stride = frame_width as usize * 4;
    let mut sheet = vec![0; sheet_stride * height as usize];
    for (index, frame) in flipbook.frames.iter().enumerate() {
        let x = index as u32 % columns * frame_width;
        let y = index as u32 / columns * frame_height;
        let pixels = composite_flipbook_frame_for_export(
            flipbook,
            index,
            frame_width,
            frame_height,
            background,
            background_visible,
        );
        for (row, source) in pixels.data.chunks_exact(frame_stride).enumerate() {
            let offset = (y as usize + row) * sheet_stride + x as usize * 4;
            sheet[offset..offset + frame_stride].copy_from_slice(source);
        }
        metadata.frames.push(SpriteSheetFrame {
            index,
            x,
            y,
            width: frame_width,
            height: frame_height,
            hold_frames: frame.hold_frames.max(1),
            duration_ms: frame_duration(flipbook, index).as_secs_f64() * 1000.0,
            tag: &frame.tag,
            keyframe: frame.keyframe,
        });
    }

    let json = serde_json::to_vec_pretty(&metadata)
        .map_err(|error| format!("Sprite sheet metadata encode failed: {error}"))?;
    let json_path = png_path.with_extension("json");
    let mut png_file = create_sprite_sheet_output(&png_path)?;
    let mut json_file = match create_sprite_sheet_output(&json_path) {
        Ok(file) => file,
        Err(error) => {
            drop(png_file);
            let _ = fs::remove_file(&png_path);
            return Err(error);
        }
    };
    let result = PngEncoder::new(&mut png_file)
        .write_image(&sheet, width, height, ColorType::Rgba8.into())
        .map_err(|error| format!("Sprite sheet PNG write failed: {error}"))
        .and_then(|()| {
            json_file
                .write_all(&json)
                .map_err(|error| format!("Sprite sheet metadata write failed: {error}"))
        });
    drop(png_file);
    drop(json_file);
    if result.is_err() {
        let _ = fs::remove_file(&png_path);
        let _ = fs::remove_file(&json_path);
    }
    result
}

fn create_sprite_sheet_output(path: &Path) -> Result<fs::File, String> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| format!("Cannot create '{}': {error}", path.display()))
}

pub fn serialize_project_sfb(doc: &DocumentState) -> Result<String, String> {
    serde_json::to_string_pretty(doc).map_err(|e| format!("Failed to serialize .sfb.json: {e}"))
}

pub fn deserialize_project_sfb(json: &str) -> Result<DocumentState, String> {
    serde_json::from_str(json).map_err(|e| format!("Failed to deserialize .sfb.json: {e}"))
}

pub fn serialize_flipbook_skba(fb: &FlipBookState) -> Result<String, String> {
    serde_json::to_string_pretty(fb).map_err(|e| format!("Failed to serialize .skba: {e}"))
}

pub fn deserialize_flipbook_skba(json: &str) -> Result<FlipBookState, String> {
    serde_json::from_str(json).map_err(|e| format!("Failed to deserialize .skba: {e}"))
}

pub fn serialize_action_macro(mac: &ActionMacro) -> Result<String, String> {
    serde_json::to_string_pretty(mac).map_err(|e| format!("Failed to serialize action macro: {e}"))
}

pub fn parse_action_macro(json: &str) -> Result<ActionMacro, String> {
    serde_json::from_str(json).map_err(|e| format!("Failed to parse action macro: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::flipbook::create_flipbook;
    use crate::types::ActionMacroEvent;

    fn sample_buffer() -> PixelBuffer {
        let mut buf = PixelBuffer::new(8, 6);
        for y in 0..6 {
            for x in 0..8 {
                buf.set_pixel(
                    x,
                    y,
                    ColorRgba::new((x * 30) as u8, (y * 40) as u8, 180, 255),
                );
            }
        }
        buf
    }

    #[test]
    fn png_jpeg_bmp_tiff_round_trips() {
        let buf = sample_buffer();

        let png = encode_png(&buf).unwrap();
        let dec_png = decode_image_bytes(&png).unwrap();
        assert_eq!(dec_png, buf);

        let jpg = encode_jpeg(&buf, 90).unwrap();
        let dec_jpg = decode_image_bytes(&jpg).unwrap();
        assert_eq!(dec_jpg.width, buf.width);
        assert_eq!(dec_jpg.height, buf.height);

        let bmp = encode_bmp(&buf).unwrap();
        let dec_bmp = decode_image_bytes(&bmp).unwrap();
        assert_eq!(dec_bmp.width, buf.width);
        assert_eq!(dec_bmp.height, buf.height);

        let tiff = encode_tiff_rgba(&buf).unwrap();
        assert_eq!(verify_tiff_bytes(&tiff).unwrap(), (8, 6));
        let dec_tiff = decode_image_bytes(&tiff).unwrap();
        assert_eq!(dec_tiff, buf);
    }

    #[test]
    fn psd_layered_round_trip_and_decode_image_fallback() {
        let l1 = LayerNode {
            id: "l1".to_string(),
            name: "Sky".to_string(),
            kind: LayerKind::Raster,
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            buffer: Some(PixelBuffer::new_filled(8, 6, ColorRgba::rgb(40, 120, 220))),
            ..Default::default()
        };
        let l2 = LayerNode {
            id: "l2".to_string(),
            name: "Shadow".to_string(),
            kind: LayerKind::Raster,
            opacity: 0.5,
            blend_mode: BlendMode::Multiply,
            clipping_mask: true,
            buffer: Some(PixelBuffer::new_filled(8, 6, ColorRgba::rgb(120, 60, 40))),
            ..Default::default()
        };

        let bytes = encode_psd_layered(&[l1, l2], 8, 6).unwrap();
        assert_eq!(&bytes[0..4], b"8BPS");

        let (w, h, decoded) = decode_psd(&bytes).unwrap();
        assert_eq!((w, h), (8, 6));
        assert_eq!(decoded.len(), 2);
        assert_eq!(decoded[0].name, "Sky");
        assert_eq!(decoded[1].name, "Shadow");
        assert_eq!(decoded[1].blend_mode, BlendMode::Multiply);
        assert!(decoded[1].clipping_mask);
        assert_eq!(
            decoded[0].buffer.as_ref().unwrap().get_pixel(2, 2),
            ColorRgba::rgb(40, 120, 220)
        );

        // decode_image_bytes handles PSD via fallback
        let flat = decode_image_bytes(&bytes).unwrap();
        assert_eq!((flat.width, flat.height), (8, 6));
    }

    #[test]
    fn animated_gif89a_has_valid_header_netscape_loop_and_trailer() {
        let f1 = PixelBuffer::new_filled(8, 8, ColorRgba::rgb(255, 0, 0));
        let f2 = PixelBuffer::new_filled(8, 8, ColorRgba::rgb(0, 0, 255));
        let gif = encode_animated_gif89a(&[f1, f2], 8, 8, 10, true);

        assert_eq!(&gif[0..6], b"GIF89a");
        assert_eq!(*gif.last().unwrap(), 0x3B);
        assert!(gif.windows(11).any(|w| w == b"NETSCAPE2.0"));

        // Verify the `image` crate can decode our generated GIF89a cleanly!
        let dec = decode_image_bytes(&gif).unwrap();
        assert_eq!((dec.width, dec.height), (8, 8));
        assert_eq!(dec.get_pixel(4, 4), ColorRgba::rgb(255, 0, 0));
    }

    #[test]
    fn sfb_skba_and_action_macro_json_round_trips() {
        let doc = DocumentState {
            name: "Hero Sketch".to_string(),
            width: 64,
            height: 64,
            ..Default::default()
        };
        let sfb = serialize_project_sfb(&doc).unwrap();
        assert_eq!(deserialize_project_sfb(&sfb).unwrap(), doc);

        let fb = create_flipbook(16, 16, 24, 3);
        let skba = serialize_flipbook_skba(&fb).unwrap();
        assert_eq!(deserialize_flipbook_skba(&skba).unwrap(), fb);

        let mac = ActionMacro {
            id: "mac-1".to_string(),
            name: "Quick Flip".to_string(),
            events: vec![
                ActionMacroEvent::FlipHorizontal,
                ActionMacroEvent::InvertColors,
            ],
        };
        let mac_json = serialize_action_macro(&mac).unwrap();
        assert_eq!(parse_action_macro(&mac_json).unwrap(), mac);
    }
}
