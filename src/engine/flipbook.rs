use std::time::Duration;

use crate::engine::blend_modes::{composite_buffer_over, CompositeOptions};
use crate::types::{
    BlendMode, ColorRgba, FlipBookFrame, FlipBookState, FlipBookTrack, PixelBuffer,
    MAX_FLIPBOOK_FRAMES,
};

fn reindex_frames(fb: &mut FlipBookState) {
    for (i, frame) in fb.frames.iter_mut().enumerate() {
        frame.index = i;
    }
    if fb.frames.is_empty() {
        fb.current_frame = 0;
    } else if fb.current_frame >= fb.frames.len() {
        fb.current_frame = fb.frames.len() - 1;
    }
}

fn new_blank_frame(index: usize, width: u32, height: u32) -> FlipBookFrame {
    FlipBookFrame {
        id: format!("frame-{}", index + 1),
        index,
        hold_frames: 1,
        keyframe: true,
        tag: String::new(),
        background: None,
        midground: None,
        foreground: Some(PixelBuffer::new(width, height)),
    }
}

/// Return the exposure time for a frame in timeline ticks at the current FPS.
/// A zero hold or a missing frame uses one tick, and a zero FPS uses one FPS.
pub fn frame_duration(fb: &FlipBookState, frame_index: usize) -> Duration {
    let hold = fb
        .frames
        .get(frame_index)
        .map_or(1, |frame| frame.hold_frames.max(1));
    Duration::from_secs_f64(f64::from(hold) / f64::from(fb.fps.max(1)))
}

/// Create a new FlipBook animation timeline clamped to `1..=MAX_FLIPBOOK_FRAMES`.
pub fn create_flipbook(width: u32, height: u32, fps: u32, initial_frames: usize) -> FlipBookState {
    let count = initial_frames.clamp(1, MAX_FLIPBOOK_FRAMES);
    let mut frames = Vec::with_capacity(count);
    for i in 0..count {
        frames.push(new_blank_frame(i, width, height));
    }
    FlipBookState {
        enabled: true,
        fps: fps.clamp(1, 120),
        current_frame: 0,
        active_track: FlipBookTrack::Foreground,
        frames,
        ..Default::default()
    }
}

/// Insert a new blank frame (enforcing `MAX_FLIPBOOK_FRAMES = 1000`).
pub fn add_flipbook_frame(
    fb: &mut FlipBookState,
    width: u32,
    height: u32,
    after_index: Option<usize>,
) -> Result<usize, String> {
    if fb.frames.len() >= MAX_FLIPBOOK_FRAMES {
        return Err(format!(
            "FlipBook cannot exceed {MAX_FLIPBOOK_FRAMES} frames"
        ));
    }
    let insert_at = match after_index {
        Some(idx) => (idx + 1).min(fb.frames.len()),
        None => fb.frames.len(),
    };
    let next_id_num = fb.frames.len() + 1;
    let mut frame = new_blank_frame(insert_at, width, height);
    frame.id = format!("frame-{next_id_num}-{}", insert_at);
    fb.frames.insert(insert_at, frame);
    reindex_frames(fb);
    fb.current_frame = insert_at;
    Ok(insert_at)
}

/// Duplicate an existing frame immediately after `index` (enforcing `MAX_FLIPBOOK_FRAMES`).
pub fn duplicate_flipbook_frame(fb: &mut FlipBookState, index: usize) -> Result<usize, String> {
    if fb.frames.len() >= MAX_FLIPBOOK_FRAMES {
        return Err(format!(
            "FlipBook cannot exceed {MAX_FLIPBOOK_FRAMES} frames"
        ));
    }
    let src = fb
        .frames
        .get(index)
        .cloned()
        .ok_or_else(|| format!("Frame index {index} out of bounds"))?;
    let mut dup = src;
    dup.id = format!("{}-copy-{}", dup.id, fb.frames.len() + 1);
    let insert_at = (index + 1).min(fb.frames.len());
    fb.frames.insert(insert_at, dup);
    reindex_frames(fb);
    fb.current_frame = insert_at;
    Ok(insert_at)
}

/// Delete a frame at `index`. Prevents deleting the last remaining frame.
pub fn delete_flipbook_frame(fb: &mut FlipBookState, index: usize) -> Result<(), String> {
    if fb.frames.len() <= 1 {
        return Err("Cannot delete the last remaining FlipBook frame".to_string());
    }
    if index >= fb.frames.len() {
        return Err(format!("Frame index {index} out of bounds"));
    }
    fb.frames.remove(index);
    reindex_frames(fb);
    Ok(())
}

/// Move a frame from `from` to `to`.
pub fn reorder_flipbook_frame(
    fb: &mut FlipBookState,
    from: usize,
    to: usize,
) -> Result<(), String> {
    if from >= fb.frames.len() || to >= fb.frames.len() {
        return Err(format!(
            "Reorder indices ({from} -> {to}) out of bounds for {} frames",
            fb.frames.len()
        ));
    }
    if from == to {
        return Ok(());
    }
    let item = fb.frames.remove(from);
    fb.frames.insert(to, item);
    reindex_frames(fb);
    fb.current_frame = to;
    Ok(())
}

fn tint_buffer(src: &PixelBuffer, tint: ColorRgba) -> PixelBuffer {
    let mut out = PixelBuffer::new(src.width, src.height);
    for y in 0..src.height as i32 {
        for x in 0..src.width as i32 {
            let px = src.get_pixel(x, y);
            if px.a == 0 {
                continue;
            }
            let r = ((px.r as f32 * 0.35) + (tint.r as f32 * 0.65)).round() as u8;
            let g = ((px.g as f32 * 0.35) + (tint.g as f32 * 0.65)).round() as u8;
            let b = ((px.b as f32 * 0.35) + (tint.b as f32 * 0.65)).round() as u8;
            out.set_pixel(x, y, ColorRgba::new(r, g, b, px.a));
        }
    }
    out
}

fn composite_frame_tracks(
    fb: &FlipBookState,
    frame: &FlipBookFrame,
    w: u32,
    h: u32,
) -> PixelBuffer {
    let mut dst = PixelBuffer::new(w, h);
    let opts = CompositeOptions {
        mode: BlendMode::Normal,
        opacity: 1.0,
        ..Default::default()
    };
    if fb.background_track_visible {
        if let Some(bg) = &frame.background {
            composite_buffer_over(&mut dst, bg, &opts);
        }
    }
    if fb.midground_track_visible {
        if let Some(mg) = &frame.midground {
            composite_buffer_over(&mut dst, mg, &opts);
        }
    }
    if fb.foreground_track_visible {
        if let Some(fg) = &frame.foreground {
            composite_buffer_over(&mut dst, fg, &opts);
        }
    }
    dst
}

/// Composite a FlipBook frame with optional previous/next onion-skin ghosting.
pub fn composite_flipbook_frame(
    fb: &FlipBookState,
    frame_index: usize,
    w: u32,
    h: u32,
    bg: ColorRgba,
    bg_visible: bool,
) -> PixelBuffer {
    composite_frame(fb, frame_index, w, h, bg, bg_visible, fb.onion_skin_enabled)
}

/// Render the animation frame without onion-skin guides for export and sampling.
pub fn composite_flipbook_frame_for_export(
    fb: &FlipBookState,
    frame_index: usize,
    w: u32,
    h: u32,
    bg: ColorRgba,
    bg_visible: bool,
) -> PixelBuffer {
    composite_frame(fb, frame_index, w, h, bg, bg_visible, false)
}

fn composite_frame(
    fb: &FlipBookState,
    frame_index: usize,
    w: u32,
    h: u32,
    bg: ColorRgba,
    bg_visible: bool,
    show_onion: bool,
) -> PixelBuffer {
    let mut out = if bg_visible {
        PixelBuffer::new_filled(w, h, bg)
    } else {
        PixelBuffer::new(w, h)
    };

    if fb.frames.is_empty() || frame_index >= fb.frames.len() {
        return out;
    }

    // Onion skinning (rendered beneath the current frame so active strokes stay crisp)
    if show_onion && fb.onion_opacity > 0.0 {
        let base_op = fb.onion_opacity.clamp(0.0, 1.0);
        let prev_tint = ColorRgba::rgb(235, 75, 75);
        let next_tint = ColorRgba::rgb(55, 195, 130);

        // Previous frames (furthest first)
        let prev_count = fb.onion_prev_frames as usize;
        for dist in (1..=prev_count).rev() {
            if frame_index >= dist {
                let p_idx = frame_index - dist;
                let ghost = composite_frame_tracks(fb, &fb.frames[p_idx], w, h);
                let tinted = tint_buffer(&ghost, prev_tint);
                let falloff = base_op / (dist as f32);
                composite_buffer_over(
                    &mut out,
                    &tinted,
                    &CompositeOptions {
                        mode: BlendMode::Normal,
                        opacity: falloff,
                        ..Default::default()
                    },
                );
            }
        }

        // Next frames (furthest first)
        let next_count = fb.onion_next_frames as usize;
        for dist in (1..=next_count).rev() {
            let n_idx = frame_index + dist;
            if n_idx < fb.frames.len() {
                let ghost = composite_frame_tracks(fb, &fb.frames[n_idx], w, h);
                let tinted = tint_buffer(&ghost, next_tint);
                let falloff = base_op / (dist as f32);
                composite_buffer_over(
                    &mut out,
                    &tinted,
                    &CompositeOptions {
                        mode: BlendMode::Normal,
                        opacity: falloff,
                        ..Default::default()
                    },
                );
            }
        }
    }

    let current = composite_frame_tracks(fb, &fb.frames[frame_index], w, h);
    composite_buffer_over(
        &mut out,
        &current,
        &CompositeOptions {
            mode: BlendMode::Normal,
            opacity: 1.0,
            ..Default::default()
        },
    );

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flipbook_enforces_1000_frame_cap_and_crud_ops() {
        let mut fb = create_flipbook(4, 4, 24, MAX_FLIPBOOK_FRAMES);
        assert_eq!(fb.frames.len(), MAX_FLIPBOOK_FRAMES);
        assert!(add_flipbook_frame(&mut fb, 4, 4, None).is_err());
        assert!(duplicate_flipbook_frame(&mut fb, 0).is_err());

        let mut small = create_flipbook(4, 4, 12, 1);
        assert!(delete_flipbook_frame(&mut small, 0).is_err());
        let idx = add_flipbook_frame(&mut small, 4, 4, Some(0)).unwrap();
        assert_eq!(idx, 1);
        let dup = duplicate_flipbook_frame(&mut small, 1).unwrap();
        assert_eq!(dup, 2);
        assert_eq!(small.frames.len(), 3);

        let id0 = small.frames[0].id.clone();
        reorder_flipbook_frame(&mut small, 0, 2).unwrap();
        assert_eq!(small.frames[2].id, id0);
        delete_flipbook_frame(&mut small, 1).unwrap();
        assert_eq!(small.frames.len(), 2);
    }

    #[test]
    fn flipbook_onion_skin_renders_prev_and_next_ghosts() {
        let mut fb = create_flipbook(8, 8, 24, 3);
        fb.onion_skin_enabled = true;
        fb.onion_prev_frames = 1;
        fb.onion_next_frames = 1;
        fb.onion_opacity = 0.5;

        fb.frames[0]
            .foreground
            .as_mut()
            .unwrap()
            .set_pixel(1, 1, ColorRgba::BLACK);
        fb.frames[1]
            .foreground
            .as_mut()
            .unwrap()
            .set_pixel(4, 4, ColorRgba::BLACK);
        fb.frames[2]
            .foreground
            .as_mut()
            .unwrap()
            .set_pixel(6, 6, ColorRgba::BLACK);

        let comp = composite_flipbook_frame(&fb, 1, 8, 8, ColorRgba::TRANSPARENT, false);
        // Active frame pixel at (4,4) is solid black
        assert_eq!(comp.get_pixel(4, 4), ColorRgba::BLACK);
        // Prev ghost at (1,1) is red-tinted semi-transparent
        let prev_px = comp.get_pixel(1, 1);
        assert!(prev_px.a > 0 && prev_px.a < 255 && prev_px.r > prev_px.b);
        // Next ghost at (6,6) is green-tinted semi-transparent
        let next_px = comp.get_pixel(6, 6);
        assert!(next_px.a > 0 && next_px.a < 255 && next_px.g > next_px.r);
    }
}
