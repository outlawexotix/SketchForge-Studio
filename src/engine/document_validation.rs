use std::collections::HashSet;

use crate::types::{DocumentState, FlipBookState, LayerKind, LayerNode};

/// Find structural inconsistencies that can cause project edits or exports to be lost.
pub fn validate_document(doc: &DocumentState, flipbook: Option<&FlipBookState>) -> Vec<String> {
    let mut issues = Vec::new();
    if doc.width == 0 || doc.height == 0 {
        issues.push(format!(
            "Canvas dimensions are invalid: {}x{}",
            doc.width, doc.height
        ));
    } else if doc.width > 8192 || doc.height > 8192 {
        issues.push(format!(
            "Canvas exceeds the 8192-pixel limit: {}x{}",
            doc.width, doc.height
        ));
    }
    if doc.layers.is_empty() {
        issues.push("Document has no layers".to_string());
    }

    let mut ids = HashSet::new();
    let mut root_layer_ids = HashSet::new();
    for layer in &doc.layers {
        root_layer_ids.insert(layer.id.as_str());
        validate_layer(
            layer,
            &layer.name,
            doc.width,
            doc.height,
            &mut ids,
            &mut issues,
        );
    }
    if let Some(active_id) = doc.active_layer_id.as_deref() {
        if !root_layer_ids.contains(active_id) {
            issues.push(format!(
                "Active layer '{active_id}' is not in the document layer stack"
            ));
        }
    }
    let expected_selection_len = (doc.width as usize).saturating_mul(doc.height as usize);
    for saved in &doc.saved_selections {
        if saved.mask.width != doc.width
            || saved.mask.height != doc.height
            || saved.mask.data.len() != expected_selection_len
        {
            issues.push(format!(
                "Saved selection '{}' has invalid canvas dimensions",
                saved.name
            ));
        }
    }

    if let Some(flipbook) = flipbook.or(doc.flipbook.as_ref()) {
        if flipbook.enabled && flipbook.frames.is_empty() {
            issues.push("FlipBook is enabled but has no frames".to_string());
        }
        if !flipbook.frames.is_empty() && flipbook.current_frame >= flipbook.frames.len() {
            issues.push(format!(
                "FlipBook current frame {} is outside its {} frames",
                flipbook.current_frame,
                flipbook.frames.len()
            ));
        }
        let mut frame_ids = HashSet::new();
        for frame in &flipbook.frames {
            if frame.id.trim().is_empty() || !frame_ids.insert(frame.id.as_str()) {
                issues.push(format!(
                    "FlipBook frame {} has an empty or duplicate ID",
                    frame.index + 1
                ));
            }
            if frame.hold_frames == 0 {
                issues.push(format!(
                    "FlipBook frame {} has a zero-length hold",
                    frame.index + 1
                ));
            }
            for (track_name, buffer) in [
                ("background", frame.background.as_ref()),
                ("midground", frame.midground.as_ref()),
                ("foreground", frame.foreground.as_ref()),
            ] {
                if let Some(buffer) = buffer {
                    if buffer.width != doc.width || buffer.height != doc.height {
                        issues.push(format!(
                            "FlipBook frame {} {track_name} track is {}x{}; canvas is {}x{}",
                            frame.index + 1,
                            buffer.width,
                            buffer.height,
                            doc.width,
                            doc.height
                        ));
                    }
                }
            }
        }
    }
    issues
}

fn validate_layer(
    layer: &LayerNode,
    path: &str,
    width: u32,
    height: u32,
    ids: &mut HashSet<String>,
    issues: &mut Vec<String>,
) {
    if layer.id.trim().is_empty() || !ids.insert(layer.id.clone()) {
        issues.push(format!("Layer '{path}' has an empty or duplicate ID"));
    }
    if !layer.opacity.is_finite() || !(0.0..=1.0).contains(&layer.opacity) {
        issues.push(format!(
            "Layer '{path}' has invalid opacity {}",
            layer.opacity
        ));
    }
    for (kind, buffer) in [
        ("buffer", layer.buffer.as_ref()),
        ("mask", layer.mask.as_ref()),
    ] {
        if let Some(buffer) = buffer {
            if buffer.width != width || buffer.height != height {
                issues.push(format!(
                    "Layer '{path}' {kind} is {}x{}; canvas is {width}x{height}",
                    buffer.width, buffer.height
                ));
            }
        }
    }
    if layer.kind == LayerKind::Text && layer.text_data.is_none() {
        issues.push(format!("Text layer '{path}' has no text data"));
    }
    if layer.kind == LayerKind::Effect && layer.fx_data.is_none() {
        issues.push(format!("Effect layer '{path}' has no effect data"));
    }
    for child in &layer.children {
        validate_layer(
            child,
            &format!("{path}/{}", child.name),
            width,
            height,
            ids,
            issues,
        );
    }
}
