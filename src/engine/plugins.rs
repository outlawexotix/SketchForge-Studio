use std::collections::HashSet;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine as _;
use serde::{Deserialize, Serialize};

use crate::engine::compositor::composite_document;
use crate::engine::file_io::{decode_image_bytes, encode_png};
use crate::types::{
    BlendMode, BrushPreset, ColorPalette, ColorRgba, DocumentState, FxLayerData, LayerKind,
    LayerNode, PixelBuffer,
};

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum PluginKind {
    #[default]
    FilterChain,
    Generator,
    BrushPack,
    ColorPalette,
    ExternalCommand,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConvolutionKernel {
    pub size: usize,
    pub weights: Vec<f32>,
    pub divisor: f32,
    pub bias: f32,
}

impl ConvolutionKernel {
    pub fn validate(&self) -> Result<(), String> {
        if self.size != 3 && self.size != 5 {
            return Err(format!(
                "ConvolutionKernel size must be 3 or 5, got {}",
                self.size
            ));
        }
        let expected = self.size * self.size;
        if self.weights.len() != expected {
            return Err(format!(
                "ConvolutionKernel weights length {} does not match {}x{}",
                self.weights.len(),
                self.size,
                self.size
            ));
        }
        if !self.divisor.is_finite() || !self.bias.is_finite() {
            return Err("ConvolutionKernel divisor and bias must be finite".to_string());
        }
        if self.weights.iter().any(|w| !w.is_finite()) {
            return Err("ConvolutionKernel weights must all be finite".to_string());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PluginAction {
    AddFxLayer {
        name: String,
        fx: FxLayerData,
        blend_mode: BlendMode,
        opacity: f32,
    },
    ApplyConvolution {
        kernel: ConvolutionKernel,
    },
    ApplyColorMatrix {
        matrix: [f32; 20],
    },
    GenerateComicGrid {
        rows: u32,
        cols: u32,
        gutter: u32,
        border_px: u32,
        border_color: ColorRgba,
    },
    GenerateVignette {
        strength: f32,
        softness: f32,
        grain: f32,
        color: ColorRgba,
    },
    GenerateStarburst {
        rays: u32,
        color: ColorRgba,
        opacity: f32,
    },
    ExternalProcess {
        command: String,
        args: Vec<String>,
        timeout_ms: u64,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub kind: PluginKind,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub actions: Vec<PluginAction>,
    #[serde(default)]
    pub brushes: Vec<BrushPreset>,
    #[serde(default)]
    pub palettes: Vec<ColorPalette>,
    #[serde(default)]
    pub source_path: Option<String>,
}

impl PluginManifest {
    pub fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty() {
            return Err("Plugin manifest id cannot be empty".to_string());
        }
        if self.name.trim().is_empty() {
            return Err(format!("Plugin '{}' name cannot be empty", self.id));
        }
        for action in &self.actions {
            match action {
                PluginAction::ApplyConvolution { kernel } => kernel.validate()?,
                PluginAction::ApplyColorMatrix { matrix } => {
                    if matrix.iter().any(|v| !v.is_finite()) {
                        return Err(format!(
                            "Plugin '{}' color matrix contains non-finite values",
                            self.id
                        ));
                    }
                }
                PluginAction::ExternalProcess { command, .. } => {
                    if command.trim().is_empty() {
                        return Err(format!(
                            "Plugin '{}' ExternalProcess command cannot be empty",
                            self.id
                        ));
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default)]
pub struct PluginRegistry {
    pub plugins: Vec<PluginManifest>,
    approved_external_processes: HashSet<String>,
}

impl PluginRegistry {
    /// Create a registry pre-populated with the 3 clean-room built-in plugins.
    pub fn new_with_builtins() -> Self {
        Self {
            plugins: vec![
                builtin_comic_panels_plugin(),
                builtin_neon_outline_glow_plugin(),
                builtin_vintage_vignette_plugin(),
            ],
            approved_external_processes: HashSet::new(),
        }
    }

    /// Standard plugin discovery directories: `./plugins` and `%LOCALAPPDATA%\SketchForgeNative\plugins`.
    pub fn default_plugin_dirs() -> Vec<PathBuf> {
        let mut dirs = vec![PathBuf::from("plugins")];
        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            if !local_app_data.trim().is_empty() {
                dirs.push(
                    PathBuf::from(local_app_data)
                        .join("SketchForgeNative")
                        .join("plugins"),
                );
                return dirs;
            }
        }
        if let Some(base) = directories::BaseDirs::new() {
            dirs.push(
                base.data_local_dir()
                    .join("SketchForgeNative")
                    .join("plugins"),
            );
        }
        dirs
    }

    /// Discover `*/plugin.json` manifests inside `dir`. Malformed manifests are safely
    /// skipped and reported in the returned error list.
    pub fn discover_from_dir(&mut self, dir: &Path) -> Vec<String> {
        let mut errors = Vec::new();
        if !dir.exists() || !dir.is_dir() {
            return errors;
        }

        let entries = match fs::read_dir(dir) {
            Ok(rd) => rd,
            Err(e) => {
                errors.push(format!("Failed to read plugin dir '{}': {e}", dir.display()));
                return errors;
            }
        };

        let mut manifest_paths: Vec<PathBuf> = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let candidate = path.join("plugin.json");
                if candidate.is_file() {
                    manifest_paths.push(candidate);
                }
            }
        }
        manifest_paths.sort();

        for path in manifest_paths {
            let raw = match fs::read_to_string(&path) {
                Ok(s) => s,
                Err(e) => {
                    errors.push(format!("Failed to read '{}': {e}", path.display()));
                    continue;
                }
            };
            let mut manifest: PluginManifest = match serde_json::from_str(&raw) {
                Ok(m) => m,
                Err(e) => {
                    errors.push(format!("Malformed plugin manifest '{}': {e}", path.display()));
                    continue;
                }
            };
            if let Err(e) = manifest.validate() {
                errors.push(format!("Invalid plugin manifest '{}': {e}", path.display()));
                continue;
            }
            manifest.source_path = Some(path.to_string_lossy().to_string());

            if let Some(existing) = self.plugins.iter_mut().find(|p| p.id == manifest.id) {
                *existing = manifest;
            } else {
                self.plugins.push(manifest);
            }
        }

        errors
    }

    /// Reload built-ins and re-scan all default plugin directories.
    pub fn reload_defaults(&mut self) -> Vec<String> {
        *self = Self::new_with_builtins();
        let mut errors = Vec::new();
        for dir in Self::default_plugin_dirs() {
            errors.extend(self.discover_from_dir(&dir));
        }
        errors
    }

    pub fn get(&self, id: &str) -> Option<&PluginManifest> {
        self.plugins.iter().find(|p| p.id == id)
    }

    pub fn set_enabled(&mut self, id: &str, enabled: bool) -> bool {
        if let Some(p) = self.plugins.iter_mut().find(|p| p.id == id) {
            p.enabled = enabled;
            true
        } else {
            false
        }
    }

    /// External commands are approved in the Plugin Manager for this session only.
    pub fn set_external_process_approved(&mut self, id: &str, approved: bool) -> bool {
        let Some(plugin) = self.get(id) else {
            return false;
        };
        let has_external = plugin
            .actions
            .iter()
            .any(|action| matches!(action, PluginAction::ExternalProcess { .. }));
        if !has_external {
            return false;
        }
        if approved {
            self.approved_external_processes.insert(id.to_string());
        } else {
            self.approved_external_processes.remove(id);
        }
        true
    }

    pub fn external_process_approved(&self, id: &str) -> bool {
        self.approved_external_processes.contains(id)
    }

    pub fn has_external_process(&self, id: &str) -> bool {
        self.get(id).is_some_and(|plugin| {
            plugin
                .actions
                .iter()
                .any(|action| matches!(action, PluginAction::ExternalProcess { .. }))
        })
    }

    /// Describe the document and host capabilities a plugin may use before execution.
    pub fn capability_summary(&self, id: &str) -> Option<Vec<String>> {
        let plugin = self.get(id)?;
        let mut capabilities = Vec::new();
        if plugin
            .actions
            .iter()
            .any(|action| matches!(action, PluginAction::ExternalProcess { .. }))
        {
            capabilities.push(
                "Read: receives a PNG of the merged canvas, canvas dimensions, and active layer name."
                    .to_string(),
            );
            capabilities.push(
                "Write: may replace active raster pixels with a returned PNG. The command also runs as this user without an operating-system sandbox and can access files or network available to the app."
                    .to_string(),
            );
            for action in &plugin.actions {
                if let PluginAction::ExternalProcess { command, args, .. } = action {
                    capabilities.push(format!(
                        "Command: {} {}",
                        command,
                        args.join(" ")
                    ));
                }
            }
        } else {
            if plugin.actions.iter().any(|action| {
                matches!(
                    action,
                    PluginAction::ApplyConvolution { .. } | PluginAction::ApplyColorMatrix { .. }
                )
            }) {
                capabilities.push("Read: active raster layer pixels and canvas dimensions.".to_string());
                capabilities.push("Write: active raster layer pixels.".to_string());
            }
            if plugin.actions.iter().any(|action| {
                matches!(
                    action,
                    PluginAction::AddFxLayer { .. }
                        | PluginAction::GenerateComicGrid { .. }
                        | PluginAction::GenerateVignette { .. }
                        | PluginAction::GenerateStarburst { .. }
                )
            }) {
                capabilities.push("Read: canvas dimensions and existing composited artwork for live effects.".to_string());
                capabilities.push("Write: adds generated raster or live effect layers to the document.".to_string());
            }
            if !plugin.brushes.is_empty() || !plugin.palettes.is_empty() {
                capabilities.push(format!(
                    "Provides {} brush preset(s) and {} palette(s); execution does not install them automatically.",
                    plugin.brushes.len(),
                    plugin.palettes.len()
                ));
            }
            if capabilities.is_empty() {
                capabilities.push("No document read or write actions are declared.".to_string());
            }
        }
        Some(capabilities)
    }

    /// Execute an enabled plugin on `doc`, applying its actions to the active raster layer
    /// or appending non-destructive FX / generated layers.
    pub fn execute_plugin(
        &self,
        id: &str,
        doc: &mut DocumentState,
        frame_index: usize,
    ) -> Result<String, String> {
        let (staged, summary) = self.execute_plugin_preview(id, doc, frame_index)?;
        *doc = staged;
        Ok(summary)
    }

    /// Run against a clone so callers can inspect and accept or discard output atomically.
    pub fn execute_plugin_preview(
        &self,
        id: &str,
        doc: &DocumentState,
        frame_index: usize,
    ) -> Result<(DocumentState, String), String> {
        let mut staged = doc.clone();
        let summary = self.execute_plugin_in_place(id, &mut staged, frame_index)?;
        Ok((staged, summary))
    }

    fn execute_plugin_in_place(
        &self,
        id: &str,
        doc: &mut DocumentState,
        frame_index: usize,
    ) -> Result<String, String> {
        let plugin = self
            .get(id)
            .ok_or_else(|| format!("Plugin '{id}' not found"))?;
        if !plugin.enabled {
            return Err(format!("Plugin '{}' is disabled", plugin.name));
        }
        if plugin
            .actions
            .iter()
            .any(|action| matches!(action, PluginAction::ExternalProcess { .. }))
            && !self.external_process_approved(id)
        {
            return Err(format!(
                "Plugin '{}' requires explicit external-process approval in Plugin Manager",
                plugin.name
            ));
        }
        plugin.validate()?;

        let mut summary_parts: Vec<String> = Vec::new();

        for (step_idx, action) in plugin.actions.iter().enumerate() {
            match action {
                PluginAction::AddFxLayer {
                    name,
                    fx,
                    blend_mode,
                    opacity,
                } => {
                    let layer_id = next_plugin_layer_id(doc, &plugin.id, step_idx);
                    let node = LayerNode {
                        id: layer_id.clone(),
                        name: name.clone(),
                        kind: LayerKind::Effect,
                        visible: true,
                        opacity: opacity.clamp(0.0, 1.0),
                        blend_mode: *blend_mode,
                        fx_data: Some(fx.clone()),
                        ..Default::default()
                    };
                    doc.layers.push(node);
                    doc.active_layer_id = Some(layer_id);
                    doc.dirty = true;
                    summary_parts.push(format!("added FX layer '{name}'"));
                }
                PluginAction::ApplyConvolution { kernel } => {
                    let buf = get_or_create_active_raster_mut(doc)?;
                    *buf = apply_convolution_to_buffer(buf, kernel)?;
                    doc.dirty = true;
                    summary_parts.push(format!(
                        "applied {}x{} convolution",
                        kernel.size, kernel.size
                    ));
                }
                PluginAction::ApplyColorMatrix { matrix } => {
                    let buf = get_or_create_active_raster_mut(doc)?;
                    apply_color_matrix_in_place(buf, matrix);
                    doc.dirty = true;
                    summary_parts.push("applied 4x5 color matrix".to_string());
                }
                PluginAction::GenerateComicGrid {
                    rows,
                    cols,
                    gutter,
                    border_px,
                    border_color,
                } => {
                    let grid_buf = generate_comic_grid_buffer(
                        doc.width,
                        doc.height,
                        *rows,
                        *cols,
                        *gutter,
                        *border_px,
                        *border_color,
                    );
                    let layer_id = next_plugin_layer_id(doc, &plugin.id, step_idx);
                    doc.layers.push(LayerNode {
                        id: layer_id.clone(),
                        name: format!("{} ({}x{})", plugin.name, (*rows).max(1), (*cols).max(1)),
                        kind: LayerKind::Raster,
                        visible: true,
                        opacity: 1.0,
                        blend_mode: BlendMode::Normal,
                        buffer: Some(grid_buf),
                        ..Default::default()
                    });
                    doc.active_layer_id = Some(layer_id);
                    doc.dirty = true;
                    summary_parts.push(format!(
                        "generated {}x{} comic grid",
                        (*rows).max(1),
                        (*cols).max(1)
                    ));
                }
                PluginAction::GenerateVignette {
                    strength,
                    softness,
                    grain,
                    color,
                } => {
                    let vig_buf = generate_vignette_buffer(
                        doc.width,
                        doc.height,
                        *strength,
                        *softness,
                        *grain,
                        *color,
                        frame_index as u64,
                    );
                    let layer_id = next_plugin_layer_id(doc, &plugin.id, step_idx);
                    doc.layers.push(LayerNode {
                        id: layer_id.clone(),
                        name: "Vintage Vignette".to_string(),
                        kind: LayerKind::Raster,
                        visible: true,
                        opacity: 1.0,
                        blend_mode: BlendMode::Normal,
                        buffer: Some(vig_buf),
                        ..Default::default()
                    });
                    doc.active_layer_id = Some(layer_id);
                    doc.dirty = true;
                    summary_parts.push("generated vignette overlay".to_string());
                }
                PluginAction::GenerateStarburst {
                    rays,
                    color,
                    opacity,
                } => {
                    let burst_buf =
                        generate_starburst_buffer(doc.width, doc.height, *rays, *color);
                    let layer_id = next_plugin_layer_id(doc, &plugin.id, step_idx);
                    doc.layers.push(LayerNode {
                        id: layer_id.clone(),
                        name: format!("Starburst ({} rays)", (*rays).max(3)),
                        kind: LayerKind::Raster,
                        visible: true,
                        opacity: opacity.clamp(0.0, 1.0),
                        blend_mode: BlendMode::Normal,
                        buffer: Some(burst_buf),
                        ..Default::default()
                    });
                    doc.active_layer_id = Some(layer_id);
                    doc.dirty = true;
                    summary_parts.push(format!("generated {}-ray starburst", (*rays).max(3)));
                }
                PluginAction::ExternalProcess {
                    command,
                    args,
                    timeout_ms,
                } => {
                    let msg = run_external_plugin_process(
                        doc,
                        frame_index,
                        command,
                        args,
                        *timeout_ms,
                    )?;
                    doc.dirty = true;
                    summary_parts.push(msg);
                }
            }
        }

        if summary_parts.is_empty() {
            if !plugin.brushes.is_empty() {
                summary_parts.push(format!("provides {} brush preset(s)", plugin.brushes.len()));
            }
            if !plugin.palettes.is_empty() {
                summary_parts.push(format!("provides {} color palette(s)", plugin.palettes.len()));
            }
        }

        Ok(format!(
            "Executed plugin '{}': {}",
            plugin.name,
            if summary_parts.is_empty() {
                "no-op".to_string()
            } else {
                summary_parts.join(", ")
            }
        ))
    }
}

fn next_plugin_layer_id(doc: &DocumentState, plugin_id: &str, step_idx: usize) -> String {
    let base = format!("plugin-{plugin_id}-{}-{step_idx}", doc.layers.len() + 1);
    if !doc.layers.iter().any(|l| l.id == base) {
        return base;
    }
    for n in 1..10_000 {
        let cand = format!("{base}-{n}");
        if !doc.layers.iter().any(|l| l.id == cand) {
            return cand;
        }
    }
    format!("{base}-overflow")
}

fn get_or_create_active_raster_mut(doc: &mut DocumentState) -> Result<&mut PixelBuffer, String> {
    let w = doc.width;
    let h = doc.height;

    // 1. Prefer the active layer if it is Raster
    if let Some(active_id) = doc.active_layer_id.clone() {
        if let Some(pos) = doc
            .layers
            .iter()
            .position(|l| l.id == active_id && l.kind == LayerKind::Raster)
        {
            let layer = &mut doc.layers[pos];
            return Ok(layer
                .buffer
                .get_or_insert_with(|| PixelBuffer::new(w, h)));
        }
    }

    // 2. Fallback to the topmost Raster layer
    if let Some(pos) = doc
        .layers
        .iter()
        .rposition(|l| l.kind == LayerKind::Raster)
    {
        let layer = &mut doc.layers[pos];
        return Ok(layer
            .buffer
            .get_or_insert_with(|| PixelBuffer::new(w, h)));
    }

    // 3. Create a fresh Raster layer if none exists
    let new_id = format!("layer-{}", doc.layers.len() + 1);
    doc.layers.push(LayerNode {
        id: new_id.clone(),
        name: format!("Layer {}", doc.layers.len() + 1),
        kind: LayerKind::Raster,
        buffer: Some(PixelBuffer::new(w, h)),
        ..Default::default()
    });
    doc.active_layer_id = Some(new_id);
    doc.layers
        .last_mut()
        .and_then(|l| l.buffer.as_mut())
        .ok_or_else(|| "Failed to create raster layer".to_string())
}

pub fn apply_convolution_to_buffer(
    src: &PixelBuffer,
    kernel: &ConvolutionKernel,
) -> Result<PixelBuffer, String> {
    kernel.validate()?;
    let w = src.width as i32;
    let h = src.height as i32;
    let mut out = PixelBuffer::new(src.width, src.height);
    if w == 0 || h == 0 {
        return Ok(out);
    }

    let half = (kernel.size / 2) as i32;
    let div = if kernel.divisor.abs() < 1e-6 {
        1.0
    } else {
        kernel.divisor
    };
    let bias_255 = kernel.bias * 255.0;

    for y in 0..h {
        for x in 0..w {
            let center = src.get_pixel(x, y);
            let mut acc_r = 0.0f32;
            let mut acc_g = 0.0f32;
            let mut acc_b = 0.0f32;

            for ky in -half..=half {
                let sy = (y + ky).clamp(0, h - 1);
                let row_off = ((ky + half) as usize) * kernel.size;
                for kx in -half..=half {
                    let sx = (x + kx).clamp(0, w - 1);
                    let weight = kernel.weights[row_off + (kx + half) as usize];
                    let px = src.get_pixel(sx, sy);
                    acc_r += px.r as f32 * weight;
                    acc_g += px.g as f32 * weight;
                    acc_b += px.b as f32 * weight;
                }
            }

            let r = (acc_r / div + bias_255).clamp(0.0, 255.0).round() as u8;
            let g = (acc_g / div + bias_255).clamp(0.0, 255.0).round() as u8;
            let b = (acc_b / div + bias_255).clamp(0.0, 255.0).round() as u8;
            out.set_pixel(x, y, ColorRgba::new(r, g, b, center.a));
        }
    }

    Ok(out)
}

pub fn apply_color_matrix_in_place(buf: &mut PixelBuffer, m: &[f32; 20]) {
    for chunk in buf.data.chunks_exact_mut(4) {
        if chunk[3] == 0 {
            continue;
        }
        let r = chunk[0] as f32 / 255.0;
        let g = chunk[1] as f32 / 255.0;
        let b = chunk[2] as f32 / 255.0;
        let a = chunk[3] as f32 / 255.0;

        let nr = (m[0] * r + m[1] * g + m[2] * b + m[3] * a + m[4]).clamp(0.0, 1.0);
        let ng = (m[5] * r + m[6] * g + m[7] * b + m[8] * a + m[9]).clamp(0.0, 1.0);
        let nb = (m[10] * r + m[11] * g + m[12] * b + m[13] * a + m[14]).clamp(0.0, 1.0);
        let na = (m[15] * r + m[16] * g + m[17] * b + m[18] * a + m[19]).clamp(0.0, 1.0);

        chunk[0] = (nr * 255.0).round() as u8;
        chunk[1] = (ng * 255.0).round() as u8;
        chunk[2] = (nb * 255.0).round() as u8;
        chunk[3] = (na * 255.0).round() as u8;
    }
}

pub fn generate_comic_grid_buffer(
    width: u32,
    height: u32,
    rows: u32,
    cols: u32,
    gutter: u32,
    border_px: u32,
    border_color: ColorRgba,
) -> PixelBuffer {
    let mut buf = PixelBuffer::new(width, height);
    if width == 0 || height == 0 {
        return buf;
    }

    let rows = rows.clamp(1, 16);
    let cols = cols.clamp(1, 16);
    let max_gutter_x = width / (cols + 1).max(1);
    let max_gutter_y = height / (rows + 1).max(1);
    let g = gutter.min(max_gutter_x).min(max_gutter_y);
    let bw = border_px.max(1);

    let total_gx = g * (cols + 1);
    let total_gy = g * (rows + 1);
    let cell_w = width.saturating_sub(total_gx) / cols;
    let cell_h = height.saturating_sub(total_gy) / rows;
    if cell_w == 0 || cell_h == 0 {
        return buf;
    }

    for r in 0..rows {
        let y0 = (g + r * (cell_h + g)) as i32;
        let y1 = (y0 + cell_h as i32).min(height as i32);
        for c in 0..cols {
            let x0 = (g + c * (cell_w + g)) as i32;
            let x1 = (x0 + cell_w as i32).min(width as i32);

            for y in y0..y1 {
                let near_top = (y - y0) < bw as i32;
                let near_bot = (y1 - 1 - y) < bw as i32;
                for x in x0..x1 {
                    let near_left = (x - x0) < bw as i32;
                    let near_right = (x1 - 1 - x) < bw as i32;
                    if near_top || near_bot || near_left || near_right {
                        buf.set_pixel(x, y, border_color);
                    }
                }
            }
        }
    }

    buf
}

#[inline]
fn hash_noise(x: u32, y: u32, seed: u64) -> f32 {
    let mut h = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (y as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ seed.wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 30;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 27;
    ((h >> 40) as f32) / ((1u32 << 24) as f32)
}

pub fn generate_vignette_buffer(
    width: u32,
    height: u32,
    strength: f32,
    softness: f32,
    grain: f32,
    color: ColorRgba,
    seed: u64,
) -> PixelBuffer {
    let mut buf = PixelBuffer::new(width, height);
    if width == 0 || height == 0 {
        return buf;
    }

    let strength = strength.clamp(0.0, 1.0);
    let softness = softness.clamp(0.05, 1.0);
    let grain = grain.clamp(0.0, 1.0);
    let cx = (width as f32 - 1.0) * 0.5;
    let cy = (height as f32 - 1.0) * 0.5;
    let inv_rx = 1.0 / (width as f32 * 0.5).max(1.0);
    let inv_ry = 1.0 / (height as f32 * 0.5).max(1.0);

    let inner = (1.0 - softness).clamp(0.0, 0.95);
    let outer = 1.42f32; // sqrt(2) corner distance

    for y in 0..height {
        let dy = (y as f32 - cy) * inv_ry;
        for x in 0..width {
            let dx = (x as f32 - cx) * inv_rx;
            let dist = dx.hypot(dy);
            let t = ((dist - inner) / (outer - inner).max(0.01)).clamp(0.0, 1.0);
            // Smoothstep falloff
            let smooth = t * t * (3.0 - 2.0 * t);
            let mut alpha = smooth * strength * (color.a as f32 / 255.0);

            if grain > 0.0 {
                let n = (hash_noise(x, y, seed) - 0.5) * grain * 0.35;
                alpha = (alpha + n * (0.25 + 0.75 * smooth)).clamp(0.0, 1.0);
            }

            let a_u8 = (alpha * 255.0).round() as u8;
            if a_u8 > 0 {
                buf.set_pixel(x as i32, y as i32, ColorRgba::new(color.r, color.g, color.b, a_u8));
            }
        }
    }

    buf
}

pub fn generate_starburst_buffer(
    width: u32,
    height: u32,
    rays: u32,
    color: ColorRgba,
) -> PixelBuffer {
    let mut buf = PixelBuffer::new(width, height);
    if width == 0 || height == 0 {
        return buf;
    }
    let rays = rays.clamp(3, 128) as f32;
    let cx = width as f32 * 0.5;
    let cy = height as f32 * 0.5;
    let two_pi = std::f32::consts::TAU;

    for y in 0..height {
        let dy = y as f32 - cy;
        for x in 0..width {
            let dx = x as f32 - cx;
            let angle = dy.atan2(dx).rem_euclid(two_pi);
            let sector = ((angle / two_pi) * (rays * 2.0)).floor() as u32;
            if sector % 2 == 0 {
                buf.set_pixel(x as i32, y as i32, color);
            }
        }
    }
    buf
}

#[derive(Debug, Serialize)]
struct ExternalPluginInput {
    width: u32,
    height: u32,
    layer_name: String,
    png_base64: String,
}

#[derive(Debug, Deserialize)]
struct ExternalPluginOutput {
    #[serde(default)]
    png_base64: Option<String>,
    #[serde(default)]
    message: Option<String>,
}

fn run_external_plugin_process(
    doc: &mut DocumentState,
    frame_index: usize,
    command: &str,
    args: &[String],
    timeout_ms: u64,
) -> Result<String, String> {
    if command.trim().is_empty() {
        return Err("External plugin command cannot be empty".to_string());
    }
    let timeout = Duration::from_millis(timeout_ms.clamp(100, 30_000));

    let active_name = doc
        .active_layer_id
        .as_ref()
        .and_then(|id| doc.layers.iter().find(|l| &l.id == id))
        .map(|l| l.name.clone())
        .unwrap_or_else(|| "Composite".to_string());

    let comp = composite_document(
        &doc.layers,
        doc.width,
        doc.height,
        doc.background_color,
        doc.background_visible,
        frame_index,
    );
    let png_bytes = encode_png(&comp)?;
    let input_payload = ExternalPluginInput {
        width: doc.width,
        height: doc.height,
        layer_name: active_name,
        png_base64: BASE64_STANDARD.encode(&png_bytes),
    };
    let input_json = serde_json::to_string(&input_payload)
        .map_err(|e| format!("Failed to serialize external plugin input: {e}"))?;

    let mut child = Command::new(command)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to spawn external plugin '{command}': {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(input_json.as_bytes())
            .map_err(|e| format!("Failed writing to external plugin stdin: {e}"))?;
        let _ = stdin.write_all(b"\n");
    }

    let stdout_pipe = child.stdout.take();
    let stdout_handle = thread::spawn(move || -> Vec<u8> {
        let mut buf = Vec::new();
        if let Some(mut out) = stdout_pipe {
            let _ = out.read_to_end(&mut buf);
        }
        buf
    });

    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let raw_out = stdout_handle.join().unwrap_or_default();
                if !status.success() {
                    return Err(format!(
                        "External plugin '{command}' exited with status {status}"
                    ));
                }
                let out_str = String::from_utf8_lossy(&raw_out);
                let parsed: ExternalPluginOutput = serde_json::from_str(out_str.trim())
                    .map_err(|e| format!("External plugin returned invalid JSON: {e}"))?;
                if let Some(b64) = parsed.png_base64 {
                    let decoded_png = BASE64_STANDARD
                        .decode(b64.trim())
                        .map_err(|e| format!("Invalid png_base64 from external plugin: {e}"))?;
                    let px_buf = decode_image_bytes(&decoded_png)?;
                    let dst = get_or_create_active_raster_mut(doc)?;
                    *dst = px_buf;
                }
                return Ok(parsed
                    .message
                    .unwrap_or_else(|| format!("ran external command '{command}'")));
            }
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!(
                        "External plugin '{command}' timed out after {}ms",
                        timeout.as_millis()
                    ));
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(e) => {
                let _ = child.kill();
                return Err(format!("Failed waiting for external plugin '{command}': {e}"));
            }
        }
    }
}

pub fn builtin_comic_panels_plugin() -> PluginManifest {
    PluginManifest {
        id: "comic-panels".to_string(),
        name: "Comic Panel Grid".to_string(),
        version: "1.0.0".to_string(),
        author: "SketchForge Studio".to_string(),
        description: "Generates a crisp 2x2 comic page panel grid with gutters and ink borders."
            .to_string(),
        kind: PluginKind::Generator,
        enabled: true,
        actions: vec![PluginAction::GenerateComicGrid {
            rows: 2,
            cols: 2,
            gutter: 18,
            border_px: 4,
            border_color: ColorRgba::BLACK,
        }],
        brushes: Vec::new(),
        palettes: Vec::new(),
        source_path: None,
    }
}

pub fn builtin_neon_outline_glow_plugin() -> PluginManifest {
    PluginManifest {
        id: "neon-outline-glow".to_string(),
        name: "Neon Outline + Glow".to_string(),
        version: "1.0.0".to_string(),
        author: "SketchForge Studio".to_string(),
        description: "Adds a live cyan Extract Outline FX layer paired with an Additive Neon Glow FX layer."
            .to_string(),
        kind: PluginKind::FilterChain,
        enabled: true,
        actions: vec![
            PluginAction::AddFxLayer {
                name: "Neon Outline".to_string(),
                fx: FxLayerData::ExtractOutline {
                    threshold: 0.18,
                    thickness: 2.0,
                    color: ColorRgba::rgb(0, 245, 255),
                    overlay_original: true,
                    mode: crate::types::OutlineMode::SobelEdges,
                    detail: 1.15,
                    smoothing: 0.5,
                    black_point: 0.0,
                    black_softness: 0.16,
                    contrast: 1.6,
                    invert_tones: false,
                },
                blend_mode: BlendMode::Normal,
                opacity: 1.0,
            },
            PluginAction::AddFxLayer {
                name: "Neon Glow".to_string(),
                fx: FxLayerData::Glow {
                    radius: 10.0,
                    intensity: 1.4,
                    threshold: 0.3,
                    color_tint: Some(ColorRgba::rgb(0, 220, 255)),
                    inner: false,
                },
                blend_mode: BlendMode::Add,
                opacity: 0.85,
            },
        ],
        brushes: Vec::new(),
        palettes: Vec::new(),
        source_path: None,
    }
}

pub fn builtin_vintage_vignette_plugin() -> PluginManifest {
    // Subtle warm sepia-tinted 4x5 RGBA color matrix
    let vintage_matrix: [f32; 20] = [
        0.92, 0.14, 0.04, 0.0, 0.02, // R
        0.06, 0.86, 0.08, 0.0, 0.01, // G
        0.02, 0.10, 0.72, 0.0, 0.0,  // B
        0.0,  0.0,  0.0,  1.0, 0.0,  // A
    ];
    PluginManifest {
        id: "vintage-vignette".to_string(),
        name: "Vintage Vignette".to_string(),
        version: "1.0.0".to_string(),
        author: "SketchForge Studio".to_string(),
        description: "Applies warm analog film color grading and adds a soft grained vignette overlay."
            .to_string(),
        kind: PluginKind::FilterChain,
        enabled: true,
        actions: vec![
            PluginAction::ApplyColorMatrix {
                matrix: vintage_matrix,
            },
            PluginAction::GenerateVignette {
                strength: 0.65,
                softness: 0.45,
                grain: 0.12,
                color: ColorRgba::rgb(28, 18, 12),
            },
        ],
        brushes: Vec::new(),
        palettes: Vec::new(),
        source_path: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir_for_test(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("sketchforge_plugins_{tag}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn make_test_doc(w: u32, h: u32) -> DocumentState {
        let mut buf = PixelBuffer::new(w, h);
        for y in 8..(h as i32 - 8) {
            for x in 8..(w as i32 - 8) {
                buf.set_pixel(x, y, ColorRgba::rgb(120, 160, 210));
            }
        }
        DocumentState {
            width: w,
            height: h,
            layers: vec![LayerNode {
                id: "layer-1".to_string(),
                name: "Layer 1".to_string(),
                kind: LayerKind::Raster,
                buffer: Some(buf),
                ..Default::default()
            }],
            active_layer_id: Some("layer-1".to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn builtins_load_and_enable_disable_toggle_works() {
        let mut reg = PluginRegistry::new_with_builtins();
        assert_eq!(reg.plugins.len(), 3);
        assert!(reg.get("comic-panels").is_some());
        assert!(reg.get("neon-outline-glow").is_some());
        assert!(reg.get("vintage-vignette").is_some());

        assert!(reg.set_enabled("comic-panels", false));
        assert!(!reg.get("comic-panels").unwrap().enabled);
        let mut doc = make_test_doc(64, 64);
        assert!(reg.execute_plugin("comic-panels", &mut doc, 0).is_err());

        assert!(reg.set_enabled("comic-panels", true));
        assert!(reg.execute_plugin("comic-panels", &mut doc, 0).is_ok());
        assert!(!reg.set_enabled("non-existent", true));
    }

    #[test]
    fn discover_from_temp_dir_loads_valid_and_skips_malformed() {
        let dir = temp_dir_for_test("discover");
        let good_dir = dir.join("custom-star");
        let bad_dir = dir.join("broken-plugin");
        fs::create_dir_all(&good_dir).unwrap();
        fs::create_dir_all(&bad_dir).unwrap();

        let good_manifest = PluginManifest {
            id: "custom-starburst".to_string(),
            name: "Custom Starburst".to_string(),
            version: "0.1.0".to_string(),
            author: "Tester".to_string(),
            description: "Radial burst".to_string(),
            kind: PluginKind::Generator,
            enabled: true,
            actions: vec![PluginAction::GenerateStarburst {
                rays: 12,
                color: ColorRgba::rgb(255, 200, 0),
                opacity: 0.75,
            }],
            brushes: Vec::new(),
            palettes: Vec::new(),
            source_path: None,
        };
        fs::write(
            good_dir.join("plugin.json"),
            serde_json::to_string_pretty(&good_manifest).unwrap(),
        )
        .unwrap();
        fs::write(bad_dir.join("plugin.json"), "{ not valid json").unwrap();

        let mut reg = PluginRegistry::new_with_builtins();
        let errs = reg.discover_from_dir(&dir);
        assert_eq!(errs.len(), 1, "malformed manifest should produce 1 error");
        let loaded = reg.get("custom-starburst").expect("valid plugin loaded");
        assert!(loaded.source_path.is_some());

        let mut doc = make_test_doc(48, 48);
        reg.execute_plugin("custom-starburst", &mut doc, 0).unwrap();
        assert_eq!(doc.layers.len(), 2);
        let burst_buf = doc.layers[1].buffer.as_ref().unwrap();
        assert!(burst_buf.data.chunks_exact(4).any(|p| p[3] > 0));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn execute_all_three_bundled_plugins_produces_expected_changes() {
        let reg = PluginRegistry::new_with_builtins();

        // 1. Comic Panel Grid
        let mut doc1 = make_test_doc(120, 120);
        reg.execute_plugin("comic-panels", &mut doc1, 0).unwrap();
        assert_eq!(doc1.layers.len(), 2);
        let grid = doc1.layers[1].buffer.as_ref().unwrap();
        let opaque_pixels = grid.data.chunks_exact(4).filter(|p| p[3] > 0).count();
        assert!(opaque_pixels > 100, "comic grid should draw panel borders");

        // 2. Neon Outline + Glow
        let mut doc2 = make_test_doc(64, 64);
        reg.execute_plugin("neon-outline-glow", &mut doc2, 0).unwrap();
        assert_eq!(doc2.layers.len(), 3);
        assert_eq!(doc2.layers[1].kind, LayerKind::Effect);
        assert_eq!(doc2.layers[2].kind, LayerKind::Effect);
        let comp = composite_document(
            &doc2.layers,
            doc2.width,
            doc2.height,
            ColorRgba::BLACK,
            true,
            0,
        );
        assert!(comp.data.chunks_exact(4).any(|p| p[2] > 200));

        // 3. Vintage Vignette
        let mut doc3 = make_test_doc(64, 64);
        let before_px = doc3.layers[0].buffer.as_ref().unwrap().get_pixel(32, 32);
        reg.execute_plugin("vintage-vignette", &mut doc3, 0).unwrap();
        assert_eq!(doc3.layers.len(), 2);
        let after_px = doc3.layers[0].buffer.as_ref().unwrap().get_pixel(32, 32);
        assert_ne!(before_px, after_px, "color matrix should tint active raster layer");
        let vig = doc3.layers[1].buffer.as_ref().unwrap();
        assert!(
            vig.get_pixel(0, 0).a > vig.get_pixel(32, 32).a,
            "vignette corner should be darker than center"
        );
    }

    #[test]
    fn convolution_and_color_matrix_actions_transform_pixels() {
        let mut reg = PluginRegistry::new_with_builtins();
        reg.plugins.push(PluginManifest {
            id: "sharpen-and-invert".to_string(),
            name: "Sharpen + Invert".to_string(),
            version: "1.0.0".to_string(),
            author: "Test".to_string(),
            description: "3x3 sharpen + invert color matrix".to_string(),
            kind: PluginKind::FilterChain,
            enabled: true,
            actions: vec![
                PluginAction::ApplyConvolution {
                    kernel: ConvolutionKernel {
                        size: 3,
                        weights: vec![0.0, -1.0, 0.0, -1.0, 5.0, -1.0, 0.0, -1.0, 0.0],
                        divisor: 1.0,
                        bias: 0.0,
                    },
                },
                PluginAction::ApplyColorMatrix {
                    matrix: [
                        -1.0, 0.0, 0.0, 0.0, 1.0,
                        0.0, -1.0, 0.0, 0.0, 1.0,
                        0.0, 0.0, -1.0, 0.0, 1.0,
                        0.0, 0.0, 0.0, 1.0, 0.0,
                    ],
                },
            ],
            brushes: Vec::new(),
            palettes: Vec::new(),
            source_path: None,
        });

        let mut doc = make_test_doc(32, 32);
        let orig = doc.layers[0].buffer.as_ref().unwrap().get_pixel(16, 16);
        reg.execute_plugin("sharpen-and-invert", &mut doc, 0)
            .unwrap();
        let after = doc.layers[0].buffer.as_ref().unwrap().get_pixel(16, 16);
        assert_eq!(after.r, 255 - orig.r);
        assert_eq!(after.g, 255 - orig.g);
        assert_eq!(after.b, 255 - orig.b);
        assert_eq!(after.a, orig.a);
    }

    #[test]
    fn bundled_disk_manifests_deserialize_cleanly() {
        let mut reg = PluginRegistry::default();
        let errs = reg.discover_from_dir(Path::new("plugins"));
        assert!(errs.is_empty(), "bundled plugin manifests had errors: {errs:?}");
        assert_eq!(reg.plugins.len(), 3);
        assert!(reg.get("comic-panels").is_some());
        assert!(reg.get("neon-outline-glow").is_some());
        assert!(reg.get("vintage-vignette").is_some());
    }
}
