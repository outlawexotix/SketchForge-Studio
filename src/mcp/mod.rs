use std::f32::consts::TAU;
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::Path;

use serde_json::{json, Value};

use crate::engine::brush_engine::{render_stroke_path, StrokeOptions, StrokePoint};
use crate::engine::brush_presets::factory_brushes;
use crate::engine::compositor::{composite_document, flatten_layers, merge_layer_down};
use crate::engine::document_validation::validate_document as validate_document_structure;
use crate::engine::file_io::{
    decode_image_bytes, deserialize_project_sfb, encode_animated_gif89a, encode_bmp,
    encode_flipbook_gif89a, encode_jpeg, encode_png, encode_psd_layered, encode_tiff_rgba,
    serialize_project_sfb,
};
use crate::engine::fill_engine::{apply_gradient_fill, flood_fill};
use crate::engine::flipbook::{add_flipbook_frame, composite_flipbook_frame, create_flipbook};
use crate::engine::image_adjustments::apply_image_adjustments;
use crate::engine::plugins::PluginRegistry;
use crate::types::{
    AlphaMaskMode, BlendMode, BlurMode, BrushPreset, ColorRgba, DocumentState, FlipBookState,
    FlipBookTrack, FxKind, FxLayerData, GradientStop, HalftonePattern, ImageAdjustParams,
    LayerKind, LayerNode, ParticlePreset, PixelBuffer, Point2D, TextLayerData, ALL_BRUSH_SETS,
};

const MCP_PROTOCOL_VERSION: &str = "2024-11-05";

#[derive(Clone, Copy)]
enum DrawTarget {
    Raster(usize),
    FlipBook {
        frame_index: usize,
        track: FlipBookTrack,
    },
}

pub struct McpServer {
    pub doc: DocumentState,
    pub flipbook: Option<FlipBookState>,
    pub brushes: Vec<BrushPreset>,
    pub plugins: PluginRegistry,
    initialized: bool,
    layer_seq: usize,
}

impl Default for McpServer {
    fn default() -> Self {
        Self::new()
    }
}

impl McpServer {
    pub fn new() -> Self {
        let mut plugins = PluginRegistry::new_with_builtins();
        for dir in PluginRegistry::default_plugin_dirs() {
            let _ = plugins.discover_from_dir(&dir);
        }
        let doc = make_fresh_document(1024, 1024, "Untitled".to_string(), ColorRgba::WHITE);
        Self {
            doc,
            flipbook: None,
            brushes: factory_brushes(),
            plugins,
            initialized: false,
            layer_seq: 1,
        }
    }

    /// Run the MCP server over stdio using newline-delimited JSON-RPC 2.0.
    /// Writes strictly JSON-RPC responses to stdout and flushes immediately.
    pub fn run_stdio(&mut self) -> Result<(), String> {
        let stdin = io::stdin();
        let stdout = io::stdout();
        let mut out_lock = stdout.lock();

        for line_res in stdin.lock().lines() {
            let line = line_res.map_err(|e| format!("Failed reading stdin: {e}"))?;
            if let Some(response) = self.handle_json_line(&line) {
                writeln!(out_lock, "{response}")
                    .map_err(|e| format!("Failed writing stdout: {e}"))?;
                out_lock
                    .flush()
                    .map_err(|e| format!("Failed flushing stdout: {e}"))?;
            }
        }
        Ok(())
    }

    /// Process a single JSON-RPC 2.0 line synchronously.
    /// Returns `None` for notifications or empty lines, or `Some(json_response)` for requests.
    pub fn handle_json_line(&mut self, line: &str) -> Option<String> {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return None;
        }

        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                return Some(
                    json_rpc_error(Value::Null, -32700, &format!("Parse error: {e}")).to_string(),
                );
            }
        };

        let id = req.get("id").cloned();
        let method = match req.get("method").and_then(Value::as_str) {
            Some(m) => m,
            None => {
                return id.map(|req_id| {
                    json_rpc_error(req_id, -32600, "Invalid Request: missing method").to_string()
                });
            }
        };
        let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

        // JSON-RPC 2.0 notifications (no id, or notifications/*) produce no response
        if method == "notifications/initialized" || method.starts_with("notifications/") {
            if method == "notifications/initialized" {
                self.initialized = true;
            }
            return None;
        }
        let req_id = id?;

        let response = match method {
            "initialize" => {
                self.initialized = true;
                json_rpc_result(
                    req_id,
                    json!({
                        "protocolVersion": MCP_PROTOCOL_VERSION,
                        "capabilities": {
                            "tools": {
                                "listChanged": false
                            }
                        },
                        "serverInfo": {
                            "name": "sketchforge-native",
                            "version": env!("CARGO_PKG_VERSION")
                        }
                    }),
                )
            }
            "ping" => json_rpc_result(req_id, json!({})),
            "tools/list" => json_rpc_result(req_id, json!({ "tools": mcp_tool_definitions() })),
            "tools/call" => {
                let tool_name = params.get("name").and_then(Value::as_str).unwrap_or("");
                let args = params
                    .get("arguments")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                match self.dispatch_tool(tool_name, &args) {
                    Ok(payload) => json_rpc_result(
                        req_id,
                        json!({
                            "content": [
                                {
                                    "type": "text",
                                    "text": serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_string())
                                }
                            ],
                            "isError": false
                        }),
                    ),
                    Err(err_msg) => json_rpc_result(
                        req_id,
                        json!({
                            "content": [
                                {
                                    "type": "text",
                                    "text": err_msg
                                }
                            ],
                            "isError": true
                        }),
                    ),
                }
            }
            other => json_rpc_error(req_id, -32601, &format!("Method not found: {other}")),
        };

        Some(response.to_string())
    }

    fn next_layer_id(&mut self, prefix: &str) -> String {
        loop {
            self.layer_seq += 1;
            let cand = format!("{prefix}-{}", self.layer_seq);
            if !self.doc.layers.iter().any(|l| l.id == cand) {
                return cand;
            }
        }
    }

    fn resolve_target_layer_index(&self, layer_id: Option<&str>) -> Result<usize, String> {
        if let Some(id) = layer_id {
            return self
                .doc
                .layers
                .iter()
                .position(|l| l.id == id)
                .ok_or_else(|| format!("Layer '{id}' not found"));
        }
        if let Some(active) = &self.doc.active_layer_id {
            if let Some(idx) = self.doc.layers.iter().position(|l| &l.id == active) {
                return Ok(idx);
            }
        }
        self.doc
            .layers
            .len()
            .checked_sub(1)
            .ok_or_else(|| "Document has no layers".to_string())
    }

    fn resolve_raster_layer_index(&self, layer_id: Option<&str>) -> Result<usize, String> {
        if let Some(id) = layer_id {
            let idx = self
                .doc
                .layers
                .iter()
                .position(|l| l.id == id)
                .ok_or_else(|| format!("Layer '{id}' not found"))?;
            if self.doc.layers[idx].kind != LayerKind::Raster {
                return Err(format!("Layer '{id}' is not a Raster layer"));
            }
            return Ok(idx);
        }
        if let Some(active) = &self.doc.active_layer_id {
            if let Some(idx) = self
                .doc
                .layers
                .iter()
                .position(|l| &l.id == active && l.kind == LayerKind::Raster)
            {
                return Ok(idx);
            }
        }
        self.doc
            .layers
            .iter()
            .rposition(|l| l.kind == LayerKind::Raster)
            .ok_or_else(|| "No Raster layer available in document".to_string())
    }

    fn resolve_draw_target(&self, args: &Value) -> Result<DrawTarget, String> {
        let has_frame_target = args.get("frame_index").is_some() || args.get("track").is_some();
        if !has_frame_target {
            return Ok(DrawTarget::Raster(self.resolve_raster_layer_index(
                args.get("layer_id").and_then(Value::as_str),
            )?));
        }
        if args.get("layer_id").is_some() {
            return Err("Specify either layer_id or FlipBook frame/track, not both".to_string());
        }

        let flipbook = self.flipbook.as_ref().ok_or(
            "FlipBook frame/track requires an active FlipBook; call flipbook_create first",
        )?;
        let frame_index = args
            .get("frame_index")
            .and_then(Value::as_u64)
            .map(|value| value as usize)
            .unwrap_or(flipbook.current_frame);
        if frame_index >= flipbook.frames.len() {
            return Err(format!(
                "FlipBook frame_index {frame_index} is out of range ({} frames)",
                flipbook.frames.len()
            ));
        }
        let track = match args.get("track").and_then(Value::as_str) {
            None => flipbook.active_track,
            Some(value) if value.eq_ignore_ascii_case("foreground") => FlipBookTrack::Foreground,
            Some(value) if value.eq_ignore_ascii_case("midground") => FlipBookTrack::Midground,
            Some(value) if value.eq_ignore_ascii_case("background") => FlipBookTrack::Background,
            Some(value) => {
                return Err(format!(
                    "Unknown FlipBook track '{value}' (expected foreground, midground, or background)"
                ));
            }
        };
        Ok(DrawTarget::FlipBook { frame_index, track })
    }

    fn draw_target_buffer_mut(
        &mut self,
        target: DrawTarget,
        width: u32,
        height: u32,
    ) -> Result<&mut PixelBuffer, String> {
        match target {
            DrawTarget::Raster(index) => Ok(self
                .doc
                .layers
                .get_mut(index)
                .ok_or_else(|| "Raster target layer no longer exists".to_string())?
                .buffer
                .get_or_insert_with(|| PixelBuffer::new(width, height))),
            DrawTarget::FlipBook { frame_index, track } => {
                let flipbook = self
                    .flipbook
                    .as_mut()
                    .ok_or("FlipBook is not active; call flipbook_create first")?;
                let frame = flipbook
                    .frames
                    .get_mut(frame_index)
                    .ok_or_else(|| format!("FlipBook frame_index {frame_index} is out of range"))?;
                let buffer = match track {
                    FlipBookTrack::Background => &mut frame.background,
                    FlipBookTrack::Midground => &mut frame.midground,
                    FlipBookTrack::Foreground => &mut frame.foreground,
                };
                Ok(buffer.get_or_insert_with(|| PixelBuffer::new(width, height)))
            }
        }
    }

    fn draw_target_source_buffer(
        &self,
        target: DrawTarget,
        sample_all: bool,
        width: u32,
        height: u32,
    ) -> Result<PixelBuffer, String> {
        match target {
            DrawTarget::Raster(_) if sample_all => Ok(composite_document(
                &self.doc.layers,
                width,
                height,
                self.doc.background_color,
                self.doc.background_visible,
                0,
            )),
            DrawTarget::Raster(index) => Ok(self.doc.layers[index]
                .buffer
                .clone()
                .unwrap_or_else(|| PixelBuffer::new(width, height))),
            DrawTarget::FlipBook {
                frame_index,
                track: _,
            } if sample_all => {
                let mut flipbook = self
                    .flipbook
                    .clone()
                    .ok_or("FlipBook is not active; call flipbook_create first")?;
                flipbook.onion_skin_enabled = false;
                Ok(composite_flipbook_frame(
                    &flipbook,
                    frame_index,
                    width,
                    height,
                    self.doc.background_color,
                    self.doc.background_visible,
                ))
            }
            DrawTarget::FlipBook { frame_index, track } => {
                let frame = self
                    .flipbook
                    .as_ref()
                    .and_then(|fb| fb.frames.get(frame_index))
                    .ok_or_else(|| format!("FlipBook frame_index {frame_index} is out of range"))?;
                let buffer = match track {
                    FlipBookTrack::Background => &frame.background,
                    FlipBookTrack::Midground => &frame.midground,
                    FlipBookTrack::Foreground => &frame.foreground,
                };
                Ok(buffer
                    .clone()
                    .unwrap_or_else(|| PixelBuffer::new(width, height)))
            }
        }
    }

    fn draw_target_description(&self, target: DrawTarget) -> Value {
        match target {
            DrawTarget::Raster(index) => json!({ "layer_id": self.doc.layers[index].id }),
            DrawTarget::FlipBook { frame_index, track } => json!({
                "frame_index": frame_index,
                "track": format!("{track:?}").to_ascii_lowercase(),
            }),
        }
    }

    fn mark_draw_target_dirty(&mut self, target: DrawTarget) {
        self.doc.dirty = true;
        if matches!(target, DrawTarget::FlipBook { .. }) {
            self.doc.flipbook = self.flipbook.clone();
        }
    }

    fn dispatch_tool(&mut self, name: &str, args: &Value) -> Result<Value, String> {
        match name {
            "canvas_info" => self.tool_canvas_info(),
            "validate_document" => self.tool_validate_document(),
            "new_canvas" => self.tool_new_canvas(args),
            "open_project" => self.tool_open_project(args),
            "save_project" => self.tool_save_project(args),
            "import_image_layer" => self.tool_import_image_layer(args),
            "list_layers" => self.tool_list_layers(),
            "add_layer" => self.tool_add_layer(args),
            "set_layer_props" => self.tool_set_layer_props(args),
            "add_fx_layer" => self.tool_add_fx_layer(args),
            "merge_down" => self.tool_merge_down(args),
            "flatten_layers" => self.tool_flatten_layers(),
            "draw_stroke" => self.tool_draw_stroke(args),
            "draw_shape" => self.tool_draw_shape(args),
            "flood_fill" => self.tool_flood_fill(args),
            "gradient_fill" => self.tool_gradient_fill(args),
            "apply_image_adjustments" => self.tool_apply_image_adjustments(args),
            "list_brushes" => self.tool_list_brushes(args),
            "list_plugins" => self.tool_list_plugins(),
            "run_plugin" => self.tool_run_plugin(args),
            "flipbook_create" => self.tool_flipbook_create(args),
            "flipbook_add_frame" => self.tool_flipbook_add_frame(args),
            "flipbook_export_gif" => self.tool_flipbook_export_gif(args),
            "export_image" => self.tool_export_image(args),
            _ => Err(format!("Unknown tool: '{name}'")),
        }
    }

    fn tool_canvas_info(&self) -> Result<Value, String> {
        let fb_status = match &self.flipbook {
            Some(fb) => json!({
                "enabled": fb.enabled,
                "fps": fb.fps,
                "frame_count": fb.frames.len(),
                "current_frame": fb.current_frame,
            }),
            None => json!({ "enabled": false, "frame_count": 0 }),
        };
        Ok(json!({
            "id": self.doc.id,
            "name": self.doc.name,
            "width": self.doc.width,
            "height": self.doc.height,
            "dpi": self.doc.dpi,
            "background_color": self.doc.background_color.to_hex(),
            "background_visible": self.doc.background_visible,
            "layer_count": self.doc.layers.len(),
            "active_layer_id": self.doc.active_layer_id,
            "dirty": self.doc.dirty,
            "flipbook": fb_status,
        }))
    }

    fn tool_validate_document(&self) -> Result<Value, String> {
        let issues = validate_document_structure(&self.doc, self.flipbook.as_ref());
        Ok(json!({
            "valid": issues.is_empty(),
            "issue_count": issues.len(),
            "issues": issues,
        }))
    }

    fn tool_new_canvas(&mut self, args: &Value) -> Result<Value, String> {
        let width = args
            .get("width")
            .and_then(Value::as_u64)
            .ok_or("Missing required integer 'width'")?
            .clamp(1, 16384) as u32;
        let height = args
            .get("height")
            .and_then(Value::as_u64)
            .ok_or("Missing required integer 'height'")?
            .clamp(1, 16384) as u32;
        let name = args
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("Untitled")
            .to_string();
        let bg = match args.get("bg_hex").and_then(Value::as_str) {
            Some(hex) => {
                ColorRgba::from_hex(hex).ok_or_else(|| format!("Invalid bg_hex color: '{hex}'"))?
            }
            None => ColorRgba::WHITE,
        };

        self.doc = make_fresh_document(width, height, name, bg);
        self.flipbook = None;
        self.layer_seq = 1;
        self.tool_canvas_info()
    }

    fn tool_open_project(&mut self, args: &Value) -> Result<Value, String> {
        let path = required_str(args, "path")?;
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("Failed to read project '{path}': {e}"))?;
        let doc = deserialize_project_sfb(&raw)?;
        self.flipbook = doc.flipbook.clone();
        self.doc = doc;
        self.layer_seq = self.doc.layers.len() + 1;
        self.tool_canvas_info()
    }

    fn tool_save_project(&mut self, args: &Value) -> Result<Value, String> {
        let path = required_str(args, "path")?;
        self.doc.flipbook = self.flipbook.clone();
        let json_str = serialize_project_sfb(&self.doc)?;
        if let Some(parent) = Path::new(path).parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed creating parent directory: {e}"))?;
            }
        }
        fs::write(path, &json_str).map_err(|e| format!("Failed writing project '{path}': {e}"))?;
        self.doc.dirty = false;
        Ok(json!({
            "saved": true,
            "path": path,
            "bytes": json_str.len(),
        }))
    }

    fn tool_import_image_layer(&mut self, args: &Value) -> Result<Value, String> {
        let path = required_str(args, "path")?;
        let bytes = fs::read(path).map_err(|e| format!("Failed to read image '{path}': {e}"))?;
        let decoded = decode_image_bytes(&bytes)?;
        let src_w = decoded.width;
        let src_h = decoded.height;

        // Fit into document canvas dimensions cleanly (top-left copy if different size)
        let fitted = if src_w == self.doc.width && src_h == self.doc.height {
            decoded
        } else {
            let mut dst = PixelBuffer::new(self.doc.width, self.doc.height);
            let copy_w = src_w.min(self.doc.width) as i32;
            let copy_h = src_h.min(self.doc.height) as i32;
            for y in 0..copy_h {
                for x in 0..copy_w {
                    dst.set_pixel(x, y, decoded.get_pixel(x, y));
                }
            }
            dst
        };

        let default_name = Path::new(path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Imported Image")
            .to_string();
        let layer_name = args
            .get("name")
            .and_then(Value::as_str)
            .map(ToString::to_string)
            .unwrap_or(default_name);

        let id = self.next_layer_id("img");
        self.doc.layers.push(LayerNode {
            id: id.clone(),
            name: layer_name.clone(),
            kind: LayerKind::Raster,
            buffer: Some(fitted),
            ..Default::default()
        });
        self.doc.active_layer_id = Some(id.clone());
        self.doc.dirty = true;

        Ok(json!({
            "layer_id": id,
            "name": layer_name,
            "source_width": src_w,
            "source_height": src_h,
            "canvas_width": self.doc.width,
            "canvas_height": self.doc.height,
        }))
    }

    fn tool_list_layers(&self) -> Result<Value, String> {
        let items: Vec<Value> = self
            .doc
            .layers
            .iter()
            .enumerate()
            .map(|(index, l)| {
                json!({
                    "index": index,
                    "id": l.id,
                    "name": l.name,
                    "kind": format!("{:?}", l.kind),
                    "visible": l.visible,
                    "locked": l.locked,
                    "opacity": l.opacity,
                    "blend_mode": format!("{:?}", l.blend_mode),
                    "preserve_alpha": l.preserve_alpha,
                    "clipping_mask": l.clipping_mask,
                    "alpha_mask_mode": format!("{:?}", l.alpha_mask_mode),
                    "fx_kind": l.fx_data.as_ref().map(|fx| format!("{:?}", fx.kind())),
                    "active": self.doc.active_layer_id.as_deref() == Some(l.id.as_str()),
                })
            })
            .collect();
        Ok(json!({ "layers": items }))
    }

    fn tool_add_layer(&mut self, args: &Value) -> Result<Value, String> {
        let kind_str = args
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or("raster")
            .to_ascii_lowercase();
        let kind = match kind_str.as_str() {
            "raster" => LayerKind::Raster,
            "group" => LayerKind::Group,
            "text" => LayerKind::Text,
            other => {
                return Err(format!(
                    "Unsupported layer kind '{other}' (expected raster, group, or text)"
                ))
            }
        };

        let id = self.next_layer_id("layer");
        let name = args
            .get("name")
            .and_then(Value::as_str)
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("{:?} {}", kind, self.doc.layers.len() + 1));

        let mut node = LayerNode {
            id: id.clone(),
            name: name.clone(),
            kind,
            ..Default::default()
        };

        match kind {
            LayerKind::Raster => {
                node.buffer = Some(PixelBuffer::new(self.doc.width, self.doc.height));
            }
            LayerKind::Text => {
                let text = args
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("Text")
                    .to_string();
                let font_size = args
                    .get("font_size")
                    .and_then(Value::as_f64)
                    .unwrap_or(32.0) as f32;
                let color = args
                    .get("color_hex")
                    .and_then(Value::as_str)
                    .and_then(ColorRgba::from_hex)
                    .unwrap_or(ColorRgba::BLACK);
                let x = args.get("x").and_then(Value::as_f64).unwrap_or(16.0) as f32;
                let y = args.get("y").and_then(Value::as_f64).unwrap_or(16.0) as f32;
                node.text_data = Some(TextLayerData {
                    text,
                    font_size,
                    color,
                    x,
                    y,
                    ..Default::default()
                });
            }
            _ => {}
        }

        self.doc.layers.push(node);
        self.doc.active_layer_id = Some(id.clone());
        self.doc.dirty = true;

        Ok(json!({
            "layer_id": id,
            "name": name,
            "kind": format!("{:?}", kind),
        }))
    }

    fn tool_set_layer_props(&mut self, args: &Value) -> Result<Value, String> {
        let idx = self.resolve_target_layer_index(args.get("layer_id").and_then(Value::as_str))?;
        let layer = &mut self.doc.layers[idx];

        if let Some(v) = args.get("visible").and_then(Value::as_bool) {
            layer.visible = v;
        }
        if let Some(op) = args.get("opacity").and_then(Value::as_f64) {
            layer.opacity = (op as f32).clamp(0.0, 1.0);
        }
        if let Some(bm) = args.get("blend_mode").and_then(Value::as_str) {
            layer.blend_mode = parse_blend_mode(bm)?;
        }
        if let Some(locked) = args.get("locked").and_then(Value::as_bool) {
            layer.locked = locked;
        }
        if let Some(lt) = args
            .get("lock_transparency")
            .or_else(|| args.get("preserve_alpha"))
            .and_then(Value::as_bool)
        {
            layer.preserve_alpha = lt;
        }
        if let Some(cm) = args.get("clipping_mask").and_then(Value::as_bool) {
            layer.clipping_mask = cm;
        }
        if let Some(am) = args.get("alpha_mask_mode").and_then(Value::as_str) {
            layer.alpha_mask_mode = parse_alpha_mask_mode(am)?;
        }
        if let Some(name) = args.get("name").and_then(Value::as_str) {
            layer.name = name.to_string();
        }

        let out = json!({
            "layer_id": layer.id,
            "name": layer.name,
            "visible": layer.visible,
            "opacity": layer.opacity,
            "blend_mode": format!("{:?}", layer.blend_mode),
            "locked": layer.locked,
            "lock_transparency": layer.preserve_alpha,
            "clipping_mask": layer.clipping_mask,
            "alpha_mask_mode": format!("{:?}", layer.alpha_mask_mode),
        });
        self.doc.dirty = true;
        Ok(out)
    }

    fn tool_add_fx_layer(&mut self, args: &Value) -> Result<Value, String> {
        let fx_str = args
            .get("fx_kind")
            .or_else(|| args.get("kind"))
            .and_then(Value::as_str)
            .ok_or("Missing required string 'fx_kind'")?;
        let fx_kind = parse_fx_kind(fx_str)?;
        let params = args.get("params").unwrap_or(args);
        let fx_data = build_fx_data(fx_kind, params)?;

        let id = self.next_layer_id("fx");
        let name = args
            .get("name")
            .and_then(Value::as_str)
            .map(ToString::to_string)
            .unwrap_or_else(|| fx_kind.display_name().to_string());
        let blend_mode = match args.get("blend_mode").and_then(Value::as_str) {
            Some(bm) => parse_blend_mode(bm)?,
            None => match fx_kind {
                FxKind::Glow | FxKind::Particles => BlendMode::Add,
                _ => BlendMode::Normal,
            },
        };
        let opacity = args
            .get("opacity")
            .and_then(Value::as_f64)
            .unwrap_or(1.0)
            .clamp(0.0, 1.0) as f32;

        self.doc.layers.push(LayerNode {
            id: id.clone(),
            name: name.clone(),
            kind: LayerKind::Effect,
            visible: true,
            opacity,
            blend_mode,
            fx_data: Some(fx_data),
            ..Default::default()
        });
        self.doc.active_layer_id = Some(id.clone());
        self.doc.dirty = true;

        Ok(json!({
            "layer_id": id,
            "name": name,
            "fx_kind": format!("{:?}", fx_kind),
            "blend_mode": format!("{:?}", blend_mode),
            "opacity": opacity,
        }))
    }

    fn tool_merge_down(&mut self, args: &Value) -> Result<Value, String> {
        let idx = self.resolve_target_layer_index(args.get("layer_id").and_then(Value::as_str))?;
        if !merge_layer_down(
            &mut self.doc.layers,
            idx,
            self.doc.width,
            self.doc.height,
            0,
        ) {
            return Err(format!("Cannot merge layer at index {idx} down"));
        }
        let target_id = self.doc.layers[idx - 1].id.clone();
        self.doc.active_layer_id = Some(target_id.clone());
        self.doc.dirty = true;
        Ok(json!({
            "merged_into": target_id,
            "layer_count": self.doc.layers.len(),
        }))
    }

    fn tool_flatten_layers(&mut self) -> Result<Value, String> {
        let flat = flatten_layers(
            &self.doc.layers,
            self.doc.width,
            self.doc.height,
            self.doc.background_color,
            self.doc.background_visible,
            0,
        );
        let id = flat.id.clone();
        self.doc.layers = vec![flat];
        self.doc.active_layer_id = Some(id.clone());
        self.doc.dirty = true;
        Ok(json!({
            "layer_id": id,
            "layer_count": 1,
        }))
    }

    fn resolve_brush(&self, args: &Value) -> BrushPreset {
        let mut brush = if let Some(bid) = args.get("brush_id").and_then(Value::as_str) {
            self.brushes
                .iter()
                .find(|b| b.id.eq_ignore_ascii_case(bid) || b.name.eq_ignore_ascii_case(bid))
                .cloned()
                .unwrap_or_default()
        } else {
            self.brushes.first().cloned().unwrap_or_default()
        };

        if let Some(size) = args.get("size").and_then(Value::as_f64) {
            brush.size = (size as f32).clamp(1.0, 500.0);
        }
        if let Some(op) = args.get("opacity").and_then(Value::as_f64) {
            brush.opacity = (op as f32).clamp(0.01, 1.0);
        }
        brush
    }

    fn tool_draw_stroke(&mut self, args: &Value) -> Result<Value, String> {
        let pts_arr = args
            .get("points")
            .and_then(Value::as_array)
            .ok_or("Missing required array 'points'")?;
        if pts_arr.is_empty() {
            return Err("'points' array cannot be empty".to_string());
        }
        let mut points = Vec::with_capacity(pts_arr.len());
        for p in pts_arr {
            let x = p
                .get("x")
                .and_then(Value::as_f64)
                .ok_or("Stroke point missing numeric 'x'")? as f32;
            let y = p
                .get("y")
                .and_then(Value::as_f64)
                .ok_or("Stroke point missing numeric 'y'")? as f32;
            let pressure = p
                .get("pressure")
                .and_then(Value::as_f64)
                .unwrap_or(1.0)
                .clamp(0.05, 1.0) as f32;
            points.push(StrokePoint::new(x, y, pressure));
        }

        let color_hex = args
            .get("color_hex")
            .and_then(Value::as_str)
            .unwrap_or("#000000");
        let color = ColorRgba::from_hex(color_hex)
            .ok_or_else(|| format!("Invalid color_hex: '{color_hex}'"))?;

        let brush = self.resolve_brush(args);
        let target = self.resolve_draw_target(args)?;
        let w = self.doc.width;
        let h = self.doc.height;
        let preserve_alpha = match target {
            DrawTarget::Raster(index) => self.doc.layers[index].preserve_alpha,
            DrawTarget::FlipBook { .. } => false,
        };

        let opts = StrokeOptions {
            preserve_alpha,
            ..Default::default()
        };
        let dabs = render_stroke_path(
            self.draw_target_buffer_mut(target, w, h)?,
            &brush,
            color,
            &points,
            &opts,
        );
        self.mark_draw_target_dirty(target);

        let layer_id = match target {
            DrawTarget::Raster(index) => Some(self.doc.layers[index].id.clone()),
            DrawTarget::FlipBook { .. } => None,
        };
        let (frame_index, track) = match target {
            DrawTarget::Raster(_) => (None, None),
            DrawTarget::FlipBook { frame_index, track } => (
                Some(frame_index),
                Some(format!("{track:?}").to_ascii_lowercase()),
            ),
        };

        Ok(json!({
            "layer_id": layer_id,
            "frame_index": frame_index,
            "track": track,
            "brush_id": brush.id,
            "points_count": points.len(),
            "dabs_rendered": dabs,
        }))
    }

    fn tool_draw_shape(&mut self, args: &Value) -> Result<Value, String> {
        let shape = required_str(args, "shape")?.to_ascii_lowercase();
        let x1 = required_f32(args, "x1")?;
        let y1 = required_f32(args, "y1")?;
        let x2 = required_f32(args, "x2")?;
        let y2 = required_f32(args, "y2")?;
        let color_hex = args
            .get("color_hex")
            .and_then(Value::as_str)
            .unwrap_or("#000000");
        let color = ColorRgba::from_hex(color_hex)
            .ok_or_else(|| format!("Invalid color_hex: '{color_hex}'"))?;
        let brush = self.resolve_brush(args);

        let points: Vec<StrokePoint> = match shape.as_str() {
            "line" => vec![StrokePoint::new(x1, y1, 1.0), StrokePoint::new(x2, y2, 1.0)],
            "rectangle" | "rect" => vec![
                StrokePoint::new(x1, y1, 1.0),
                StrokePoint::new(x2, y1, 1.0),
                StrokePoint::new(x2, y2, 1.0),
                StrokePoint::new(x1, y2, 1.0),
                StrokePoint::new(x1, y1, 1.0),
            ],
            "oval" | "ellipse" => {
                let cx = (x1 + x2) * 0.5;
                let cy = (y1 + y2) * 0.5;
                let rx = ((x2 - x1) * 0.5).abs();
                let ry = ((y2 - y1) * 0.5).abs();
                let steps = 48usize;
                (0..=steps)
                    .map(|i| {
                        let a = TAU * (i as f32) / (steps as f32);
                        StrokePoint::new(cx + rx * a.cos(), cy + ry * a.sin(), 1.0)
                    })
                    .collect()
            }
            other => {
                return Err(format!(
                    "Unsupported shape '{other}' (expected line, rectangle, or oval)"
                ))
            }
        };

        let target = self.resolve_draw_target(args)?;
        let w = self.doc.width;
        let h = self.doc.height;
        let preserve_alpha = match target {
            DrawTarget::Raster(index) => self.doc.layers[index].preserve_alpha,
            DrawTarget::FlipBook { .. } => false,
        };
        let opts = StrokeOptions {
            preserve_alpha,
            ..Default::default()
        };
        let dabs = render_stroke_path(
            self.draw_target_buffer_mut(target, w, h)?,
            &brush,
            color,
            &points,
            &opts,
        );
        self.mark_draw_target_dirty(target);

        let layer_id = match target {
            DrawTarget::Raster(index) => Some(self.doc.layers[index].id.clone()),
            DrawTarget::FlipBook { .. } => None,
        };
        let (frame_index, track) = match target {
            DrawTarget::Raster(_) => (None, None),
            DrawTarget::FlipBook { frame_index, track } => (
                Some(frame_index),
                Some(format!("{track:?}").to_ascii_lowercase()),
            ),
        };

        Ok(json!({
            "layer_id": layer_id,
            "frame_index": frame_index,
            "track": track,
            "shape": shape,
            "dabs_rendered": dabs,
        }))
    }

    fn tool_flood_fill(&mut self, args: &Value) -> Result<Value, String> {
        let x = args
            .get("x")
            .and_then(Value::as_i64)
            .ok_or("Missing required integer 'x'")? as i32;
        let y = args
            .get("y")
            .and_then(Value::as_i64)
            .ok_or("Missing required integer 'y'")? as i32;
        let color_hex = required_str(args, "color_hex")?;
        let color = ColorRgba::from_hex(color_hex)
            .ok_or_else(|| format!("Invalid color_hex: '{color_hex}'"))?;
        let tolerance = args
            .get("tolerance")
            .and_then(Value::as_u64)
            .unwrap_or(16)
            .min(255) as u8;
        let sample_all = args
            .get("sample_all")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let opacity = args
            .get("opacity")
            .and_then(Value::as_f64)
            .unwrap_or(1.0)
            .clamp(0.0, 1.0) as f32;

        let target = self.resolve_draw_target(args)?;
        let w = self.doc.width;
        let h = self.doc.height;
        let sample_buf = self.draw_target_source_buffer(target, sample_all, w, h)?;
        let preserve_alpha = match target {
            DrawTarget::Raster(index) => self.doc.layers[index].preserve_alpha,
            DrawTarget::FlipBook { .. } => false,
        };
        let filled = flood_fill(
            self.draw_target_buffer_mut(target, w, h)?,
            &sample_buf,
            x,
            y,
            color,
            tolerance,
            opacity,
            preserve_alpha,
            None,
        );
        self.mark_draw_target_dirty(target);

        Ok(json!({
            "target": self.draw_target_description(target),
            "pixels_filled": filled,
        }))
    }

    fn tool_gradient_fill(&mut self, args: &Value) -> Result<Value, String> {
        let radial = args
            .get("type")
            .or_else(|| args.get("mode"))
            .and_then(Value::as_str)
            .map(|s| s.eq_ignore_ascii_case("radial"))
            .unwrap_or(false);
        let x1 = required_f32(args, "x1")?;
        let y1 = required_f32(args, "y1")?;
        let x2 = required_f32(args, "x2")?;
        let y2 = required_f32(args, "y2")?;
        let start_hex = args
            .get("start_color_hex")
            .and_then(Value::as_str)
            .unwrap_or("#000000");
        let end_hex = args
            .get("end_color_hex")
            .and_then(Value::as_str)
            .unwrap_or("#FFFFFF");
        let start_col = ColorRgba::from_hex(start_hex)
            .ok_or_else(|| format!("Invalid start_color_hex: '{start_hex}'"))?;
        let end_col = ColorRgba::from_hex(end_hex)
            .ok_or_else(|| format!("Invalid end_color_hex: '{end_hex}'"))?;
        let opacity = args
            .get("opacity")
            .and_then(Value::as_f64)
            .unwrap_or(1.0)
            .clamp(0.0, 1.0) as f32;

        let stops = vec![
            GradientStop {
                position: 0.0,
                color: start_col,
            },
            GradientStop {
                position: 1.0,
                color: end_col,
            },
        ];

        let target = self.resolve_draw_target(args)?;
        let w = self.doc.width;
        let h = self.doc.height;
        let preserve_alpha = match target {
            DrawTarget::Raster(index) => self.doc.layers[index].preserve_alpha,
            DrawTarget::FlipBook { .. } => false,
        };
        let filled = apply_gradient_fill(
            self.draw_target_buffer_mut(target, w, h)?,
            radial,
            Point2D::new(x1, y1),
            Point2D::new(x2, y2),
            &stops,
            opacity,
            preserve_alpha,
            None,
        );
        self.mark_draw_target_dirty(target);

        Ok(json!({
            "target": self.draw_target_description(target),
            "radial": radial,
            "pixels_filled": filled,
        }))
    }

    fn tool_apply_image_adjustments(&mut self, args: &Value) -> Result<Value, String> {
        let params = ImageAdjustParams {
            hue_shift: args.get("hue_shift").and_then(Value::as_f64).unwrap_or(0.0) as f32,
            saturation: args
                .get("saturation")
                .and_then(Value::as_f64)
                .unwrap_or(0.0) as f32,
            lightness: args.get("lightness").and_then(Value::as_f64).unwrap_or(0.0) as f32,
            brightness: args
                .get("brightness")
                .and_then(Value::as_f64)
                .unwrap_or(0.0) as f32,
            contrast: args.get("contrast").and_then(Value::as_f64).unwrap_or(0.0) as f32,
            red_balance: args
                .get("red_balance")
                .and_then(Value::as_f64)
                .unwrap_or(0.0) as f32,
            green_balance: args
                .get("green_balance")
                .and_then(Value::as_f64)
                .unwrap_or(0.0) as f32,
            blue_balance: args
                .get("blue_balance")
                .and_then(Value::as_f64)
                .unwrap_or(0.0) as f32,
            invert: args.get("invert").and_then(Value::as_bool).unwrap_or(false),
            grayscale: args
                .get("grayscale")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            colorize: args
                .get("colorize")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        };

        let target = self.resolve_draw_target(args)?;
        let w = self.doc.width;
        let h = self.doc.height;
        let buf = self.draw_target_buffer_mut(target, w, h)?;
        *buf = apply_image_adjustments(buf, &params, None);
        self.mark_draw_target_dirty(target);

        Ok(json!({
            "target": self.draw_target_description(target),
            "applied": true,
        }))
    }

    fn tool_list_brushes(&self, args: &Value) -> Result<Value, String> {
        let filter_set = args.get("set").and_then(Value::as_str).map(|s| {
            s.chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .collect::<String>()
                .to_ascii_lowercase()
        });

        let sets: Vec<&str> = ALL_BRUSH_SETS.iter().map(|s| s.display_name()).collect();
        let brushes: Vec<Value> = self
            .brushes
            .iter()
            .filter(|b| {
                if let Some(ref f) = filter_set {
                    let norm_dbg = format!("{:?}", b.set).to_ascii_lowercase();
                    let norm_disp: String = b
                        .set
                        .display_name()
                        .chars()
                        .filter(|c| c.is_ascii_alphanumeric())
                        .collect::<String>()
                        .to_ascii_lowercase();
                    norm_dbg == *f || norm_disp == *f
                } else {
                    true
                }
            })
            .map(|b| {
                json!({
                    "id": b.id,
                    "name": b.name,
                    "set": b.set.display_name(),
                    "base_type": format!("{:?}", b.base_type),
                    "size": b.size,
                    "opacity": b.opacity,
                })
            })
            .collect();

        Ok(json!({
            "sets": sets,
            "count": brushes.len(),
            "brushes": brushes,
        }))
    }

    fn tool_list_plugins(&self) -> Result<Value, String> {
        let list: Vec<Value> = self
            .plugins
            .plugins
            .iter()
            .map(|p| {
                json!({
                    "id": p.id,
                    "name": p.name,
                    "version": p.version,
                    "author": p.author,
                    "description": p.description,
                    "kind": format!("{:?}", p.kind),
                    "enabled": p.enabled,
                    "capabilities": self.plugins.capability_summary(&p.id).unwrap_or_default(),
                    "action_count": p.actions.len(),
                })
            })
            .collect();
        Ok(json!({
            "count": list.len(),
            "plugins": list,
        }))
    }

    fn tool_run_plugin(&mut self, args: &Value) -> Result<Value, String> {
        let plugin_id = args
            .get("plugin_id")
            .or_else(|| args.get("id"))
            .and_then(Value::as_str)
            .ok_or("Missing required string 'plugin_id'")?;
        let frame_index = args.get("frame_index").and_then(Value::as_u64).unwrap_or(0) as usize;
        let msg = self
            .plugins
            .execute_plugin(plugin_id, &mut self.doc, frame_index)?;
        Ok(json!({
            "plugin_id": plugin_id,
            "message": msg,
            "layer_count": self.doc.layers.len(),
            "active_layer_id": self.doc.active_layer_id,
        }))
    }

    fn tool_flipbook_create(&mut self, args: &Value) -> Result<Value, String> {
        let fps = args.get("fps").and_then(Value::as_u64).unwrap_or(24) as u32;
        let frames = args.get("frames").and_then(Value::as_u64).unwrap_or(12) as usize;
        let fb = create_flipbook(self.doc.width, self.doc.height, fps, frames);
        let count = fb.frames.len();
        let actual_fps = fb.fps;
        self.flipbook = Some(fb);
        self.doc.flipbook = self.flipbook.clone();
        self.doc.dirty = true;
        Ok(json!({
            "enabled": true,
            "fps": actual_fps,
            "frame_count": count,
        }))
    }

    fn tool_flipbook_add_frame(&mut self, args: &Value) -> Result<Value, String> {
        let fb = self
            .flipbook
            .as_mut()
            .ok_or("FlipBook is not active; call flipbook_create first")?;
        let after_index = args
            .get("after_index")
            .and_then(Value::as_u64)
            .map(|v| v as usize);
        let idx = add_flipbook_frame(fb, self.doc.width, self.doc.height, after_index)?;
        let total = fb.frames.len();
        self.doc.flipbook = self.flipbook.clone();
        self.doc.dirty = true;
        Ok(json!({
            "inserted_index": idx,
            "frame_count": total,
        }))
    }

    fn tool_flipbook_export_gif(&self, args: &Value) -> Result<Value, String> {
        let path = required_str(args, "path")?;
        let fb = self
            .flipbook
            .as_ref()
            .ok_or("FlipBook is not active; call flipbook_create first")?;
        let gif_bytes = encode_flipbook_gif89a(
            fb,
            self.doc.width,
            self.doc.height,
            self.doc.background_color,
            self.doc.background_visible,
        );
        if let Some(parent) = Path::new(path).parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed creating parent dir: {e}"))?;
            }
        }
        fs::write(path, &gif_bytes).map_err(|e| format!("Failed writing GIF '{path}': {e}"))?;
        Ok(json!({
            "exported": true,
            "format": "gif",
            "path": path,
            "frames": fb.frames.len(),
            "bytes": gif_bytes.len(),
        }))
    }

    fn tool_export_image(&self, args: &Value) -> Result<Value, String> {
        let path = required_str(args, "path")?;
        let format = args
            .get("format")
            .and_then(Value::as_str)
            .map(|s| s.to_ascii_lowercase())
            .or_else(|| {
                Path::new(path)
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|s| s.to_ascii_lowercase())
            })
            .unwrap_or_else(|| "png".to_string());
        let frame_index = args.get("frame_index").and_then(Value::as_u64).unwrap_or(0) as usize;
        let quality = args
            .get("quality")
            .and_then(Value::as_u64)
            .unwrap_or(92)
            .clamp(1, 100) as u8;

        let bytes = match format.as_str() {
            "png" => {
                let comp = composite_document(
                    &self.doc.layers,
                    self.doc.width,
                    self.doc.height,
                    self.doc.background_color,
                    self.doc.background_visible,
                    frame_index,
                );
                encode_png(&comp)?
            }
            "jpeg" | "jpg" => {
                let comp = composite_document(
                    &self.doc.layers,
                    self.doc.width,
                    self.doc.height,
                    self.doc.background_color,
                    self.doc.background_visible,
                    frame_index,
                );
                encode_jpeg(&comp, quality)?
            }
            "bmp" => {
                let comp = composite_document(
                    &self.doc.layers,
                    self.doc.width,
                    self.doc.height,
                    self.doc.background_color,
                    self.doc.background_visible,
                    frame_index,
                );
                encode_bmp(&comp)?
            }
            "tiff" | "tif" => {
                let comp = composite_document(
                    &self.doc.layers,
                    self.doc.width,
                    self.doc.height,
                    self.doc.background_color,
                    self.doc.background_visible,
                    frame_index,
                );
                encode_tiff_rgba(&comp)?
            }
            "psd" => encode_psd_layered(&self.doc.layers, self.doc.width, self.doc.height)?,
            "gif" => {
                let comp = composite_document(
                    &self.doc.layers,
                    self.doc.width,
                    self.doc.height,
                    self.doc.background_color,
                    self.doc.background_visible,
                    frame_index,
                );
                encode_animated_gif89a(&[comp], self.doc.width, self.doc.height, 10, true)
            }
            other => {
                return Err(format!(
                "Unsupported export format '{other}' (expected png, jpeg, bmp, tiff, psd, or gif)"
            ))
            }
        };

        if let Some(parent) = Path::new(path).parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed creating parent directory: {e}"))?;
            }
        }
        fs::write(path, &bytes)
            .map_err(|e| format!("Failed writing exported image '{path}': {e}"))?;

        Ok(json!({
            "exported": true,
            "format": format,
            "path": path,
            "width": self.doc.width,
            "height": self.doc.height,
            "bytes": bytes.len(),
        }))
    }
}

fn make_fresh_document(width: u32, height: u32, name: String, bg: ColorRgba) -> DocumentState {
    DocumentState {
        id: "doc-1".to_string(),
        name,
        width,
        height,
        background_color: bg,
        background_visible: true,
        layers: vec![LayerNode {
            id: "layer-1".to_string(),
            name: "Layer 1".to_string(),
            kind: LayerKind::Raster,
            buffer: Some(PixelBuffer::new(width, height)),
            ..Default::default()
        }],
        active_layer_id: Some("layer-1".to_string()),
        ..Default::default()
    }
}

fn json_rpc_result(id: Value, result: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result,
    })
}

fn json_rpc_error(id: Value, code: i32, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message,
        }
    })
}

fn required_str<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("Missing required string '{key}'"))
}

fn required_f32(args: &Value, key: &str) -> Result<f32, String> {
    args.get(key)
        .and_then(Value::as_f64)
        .map(|v| v as f32)
        .ok_or_else(|| format!("Missing required number '{key}'"))
}

fn normalize_key(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase()
}

fn parse_blend_mode(s: &str) -> Result<BlendMode, String> {
    match normalize_key(s).as_str() {
        "normal" => Ok(BlendMode::Normal),
        "multiply" => Ok(BlendMode::Multiply),
        "add" => Ok(BlendMode::Add),
        "screen" => Ok(BlendMode::Screen),
        "overlay" => Ok(BlendMode::Overlay),
        "darken" => Ok(BlendMode::Darken),
        "lighten" => Ok(BlendMode::Lighten),
        "colorburn" => Ok(BlendMode::ColorBurn),
        "colordodge" => Ok(BlendMode::ColorDodge),
        "linearburn" => Ok(BlendMode::LinearBurn),
        "softlight" => Ok(BlendMode::SoftLight),
        "hardlight" => Ok(BlendMode::HardLight),
        "vividlight" => Ok(BlendMode::VividLight),
        "linearlight" => Ok(BlendMode::LinearLight),
        "pinlight" => Ok(BlendMode::PinLight),
        "hardmix" => Ok(BlendMode::HardMix),
        "difference" => Ok(BlendMode::Difference),
        "exclusion" => Ok(BlendMode::Exclusion),
        "hue" => Ok(BlendMode::Hue),
        "saturation" => Ok(BlendMode::Saturation),
        "color" => Ok(BlendMode::Color),
        "luminosity" => Ok(BlendMode::Luminosity),
        "glow" => Ok(BlendMode::Glow),
        "softglow" => Ok(BlendMode::SoftGlow),
        "replace" => Ok(BlendMode::Replace),
        _ => Err(format!("Unknown blend_mode: '{s}'")),
    }
}

fn parse_alpha_mask_mode(s: &str) -> Result<AlphaMaskMode, String> {
    match normalize_key(s).as_str() {
        "none" => Ok(AlphaMaskMode::None),
        "mask" => Ok(AlphaMaskMode::Mask),
        "inversemask" | "inverse" => Ok(AlphaMaskMode::InverseMask),
        _ => Err(format!("Unknown alpha_mask_mode: '{s}'")),
    }
}

fn parse_fx_kind(s: &str) -> Result<FxKind, String> {
    match normalize_key(s).as_str() {
        "extractoutline" | "outline" => Ok(FxKind::ExtractOutline),
        "glow" | "bloom" => Ok(FxKind::Glow),
        "particles" | "particle" => Ok(FxKind::Particles),
        "dropshadow" | "shadow" => Ok(FxKind::DropShadow),
        "chromaticaberration" | "chromatic" | "glitch" => Ok(FxKind::ChromaticAberration),
        "halftone" => Ok(FxKind::Halftone),
        "blur" => Ok(FxKind::Blur),
        "pixelate" | "mosaic" => Ok(FxKind::Pixelate),
        "emboss" => Ok(FxKind::Emboss),
        "gradientmap" | "gradmap" => Ok(FxKind::GradientMap),
        "levels" | "curves" => Ok(FxKind::Levels),
        _ => Err(format!("Unknown fx_kind: '{s}'")),
    }
}

fn build_fx_data(kind: FxKind, p: &Value) -> Result<FxLayerData, String> {
    let mut data = FxLayerData::default_for(kind);
    match &mut data {
        FxLayerData::ExtractOutline {
            threshold,
            thickness,
            color,
            overlay_original,
            mode,
            detail,
            smoothing,
            black_point,
            black_softness,
            contrast,
            invert_tones,
        } => {
            if let Some(v) = p.get("threshold").and_then(Value::as_f64) {
                *threshold = (v as f32).clamp(0.01, 1.0);
            }
            if let Some(v) = p.get("thickness").and_then(Value::as_f64) {
                *thickness = (v as f32).clamp(0.5, 20.0);
            }
            if let Some(hex) = p.get("color_hex").and_then(Value::as_str) {
                *color = ColorRgba::from_hex(hex)
                    .ok_or_else(|| format!("Invalid color_hex: '{hex}'"))?;
            }
            if let Some(v) = p.get("overlay_original").and_then(Value::as_bool) {
                *overlay_original = v;
            }
            if let Some(m) = p.get("mode").and_then(Value::as_str) {
                *mode = match normalize_key(m).as_str() {
                    "hybrid" | "hybridink" => crate::types::OutlineMode::HybridInk,
                    "dog" | "xdog" | "differenceofgaussians" => {
                        crate::types::OutlineMode::DifferenceOfGaussians
                    }
                    "adaptive" | "adaptiveink" => crate::types::OutlineMode::AdaptiveInk,
                    "sobel" | "sobeledges" | "scharr" => crate::types::OutlineMode::SobelEdges,
                    _ => *mode,
                };
            }
            if let Some(v) = p.get("detail").and_then(Value::as_f64) {
                *detail = (v as f32).clamp(0.0, 2.5);
            }
            if let Some(v) = p.get("smoothing").and_then(Value::as_f64) {
                *smoothing = (v as f32).clamp(0.0, 6.0);
            }
            if let Some(v) = p.get("black_point").and_then(Value::as_f64) {
                *black_point = (v as f32).clamp(0.0, 0.9);
            }
            if let Some(v) = p.get("black_softness").and_then(Value::as_f64) {
                *black_softness = (v as f32).clamp(0.02, 0.65);
            }
            if let Some(v) = p.get("contrast").and_then(Value::as_f64) {
                *contrast = (v as f32).clamp(0.4, 5.0);
            }
            if let Some(v) = p.get("invert_tones").and_then(Value::as_bool) {
                *invert_tones = v;
            }
        }
        FxLayerData::Glow {
            radius,
            intensity,
            threshold,
            color_tint,
            inner,
        } => {
            if let Some(v) = p.get("radius").and_then(Value::as_f64) {
                *radius = (v as f32).clamp(1.0, 64.0);
            }
            if let Some(v) = p.get("intensity").and_then(Value::as_f64) {
                *intensity = (v as f32).clamp(0.0, 5.0);
            }
            if let Some(v) = p.get("threshold").and_then(Value::as_f64) {
                *threshold = (v as f32).clamp(0.0, 1.0);
            }
            if let Some(hex) = p
                .get("color_tint_hex")
                .or_else(|| p.get("color_hex"))
                .and_then(Value::as_str)
            {
                *color_tint = Some(
                    ColorRgba::from_hex(hex)
                        .ok_or_else(|| format!("Invalid color_hex: '{hex}'"))?,
                );
            }
            if let Some(v) = p.get("inner").and_then(Value::as_bool) {
                *inner = v;
            }
        }
        FxLayerData::Particles {
            preset,
            count,
            size,
            angle_deg,
            speed,
            color,
            seed,
        } => {
            if let Some(pr) = p.get("preset").and_then(Value::as_str) {
                *preset = match normalize_key(pr).as_str() {
                    "sparks" => ParticlePreset::Sparks,
                    "embers" => ParticlePreset::Embers,
                    "snowflakes" | "snow" => ParticlePreset::Snowflakes,
                    "starlight" | "stars" => ParticlePreset::Starlight,
                    "rain" => ParticlePreset::Rain,
                    "dustmotes" | "dust" => ParticlePreset::DustMotes,
                    _ => return Err(format!("Unknown particle preset: '{pr}'")),
                };
            }
            if let Some(v) = p.get("count").and_then(Value::as_u64) {
                *count = (v as u32).clamp(1, 2000);
            }
            if let Some(v) = p.get("size").and_then(Value::as_f64) {
                *size = (v as f32).clamp(1.0, 64.0);
            }
            if let Some(v) = p.get("angle_deg").and_then(Value::as_f64) {
                *angle_deg = v as f32;
            }
            if let Some(v) = p.get("speed").and_then(Value::as_f64) {
                *speed = v as f32;
            }
            if let Some(hex) = p.get("color_hex").and_then(Value::as_str) {
                *color = ColorRgba::from_hex(hex)
                    .ok_or_else(|| format!("Invalid color_hex: '{hex}'"))?;
            }
            if let Some(v) = p.get("seed").and_then(Value::as_u64) {
                *seed = v;
            }
        }
        FxLayerData::DropShadow {
            offset_x,
            offset_y,
            blur_radius,
            color,
            opacity,
        } => {
            if let Some(v) = p.get("offset_x").and_then(Value::as_f64) {
                *offset_x = v as f32;
            }
            if let Some(v) = p.get("offset_y").and_then(Value::as_f64) {
                *offset_y = v as f32;
            }
            if let Some(v) = p.get("blur_radius").and_then(Value::as_f64) {
                *blur_radius = (v as f32).clamp(0.0, 64.0);
            }
            if let Some(hex) = p.get("color_hex").and_then(Value::as_str) {
                *color = ColorRgba::from_hex(hex)
                    .ok_or_else(|| format!("Invalid color_hex: '{hex}'"))?;
            }
            if let Some(v) = p.get("opacity").and_then(Value::as_f64) {
                *opacity = (v as f32).clamp(0.0, 1.0);
            }
        }
        FxLayerData::ChromaticAberration {
            shift_x,
            shift_y,
            glitch_scanlines,
            seed,
        } => {
            if let Some(v) = p.get("shift_x").and_then(Value::as_f64) {
                *shift_x = v as f32;
            }
            if let Some(v) = p.get("shift_y").and_then(Value::as_f64) {
                *shift_y = v as f32;
            }
            if let Some(v) = p.get("glitch_scanlines").and_then(Value::as_f64) {
                *glitch_scanlines = (v as f32).clamp(0.0, 1.0);
            }
            if let Some(v) = p.get("seed").and_then(Value::as_u64) {
                *seed = v;
            }
        }
        FxLayerData::Halftone {
            cell_size,
            angle_deg,
            ink_color,
            pattern,
        } => {
            if let Some(v) = p.get("cell_size").and_then(Value::as_f64) {
                *cell_size = (v as f32).clamp(2.0, 64.0);
            }
            if let Some(v) = p.get("angle_deg").and_then(Value::as_f64) {
                *angle_deg = v as f32;
            }
            if let Some(hex) = p
                .get("ink_color_hex")
                .or_else(|| p.get("color_hex"))
                .and_then(Value::as_str)
            {
                *ink_color = ColorRgba::from_hex(hex)
                    .ok_or_else(|| format!("Invalid color_hex: '{hex}'"))?;
            }
            if let Some(pat) = p.get("pattern").and_then(Value::as_str) {
                *pattern = match normalize_key(pat).as_str() {
                    "dot" => HalftonePattern::Dot,
                    "line" => HalftonePattern::Line,
                    "cross" => HalftonePattern::Cross,
                    _ => return Err(format!("Unknown halftone pattern: '{pat}'")),
                };
            }
        }
        FxLayerData::Blur {
            radius,
            angle_deg,
            mode,
        } => {
            if let Some(v) = p.get("radius").and_then(Value::as_f64) {
                *radius = (v as f32).clamp(0.5, 64.0);
            }
            if let Some(v) = p.get("angle_deg").and_then(Value::as_f64) {
                *angle_deg = v as f32;
            }
            if let Some(m) = p.get("mode").and_then(Value::as_str) {
                *mode = match normalize_key(m).as_str() {
                    "gaussian" => BlurMode::Gaussian,
                    "motion" => BlurMode::Motion,
                    "radial" => BlurMode::Radial,
                    _ => return Err(format!("Unknown blur mode: '{m}'")),
                };
            }
        }
        FxLayerData::Pixelate { block_size } => {
            if let Some(v) = p.get("block_size").and_then(Value::as_u64) {
                *block_size = (v as u32).clamp(2, 128);
            }
        }
        FxLayerData::Emboss {
            angle_deg,
            strength,
            height,
        } => {
            if let Some(v) = p.get("angle_deg").and_then(Value::as_f64) {
                *angle_deg = v as f32;
            }
            if let Some(v) = p.get("strength").and_then(Value::as_f64) {
                *strength = (v as f32).clamp(0.1, 10.0);
            }
            if let Some(v) = p.get("height").and_then(Value::as_f64) {
                *height = (v as f32).clamp(0.5, 10.0);
            }
        }
        FxLayerData::GradientMap {
            shadow,
            midtone,
            highlight,
            intensity,
        } => {
            if let Some(hex) = p.get("shadow_hex").and_then(Value::as_str) {
                if let Some(c) = ColorRgba::from_hex(hex) {
                    *shadow = c;
                }
            }
            if let Some(hex) = p.get("midtone_hex").and_then(Value::as_str) {
                if let Some(c) = ColorRgba::from_hex(hex) {
                    *midtone = c;
                }
            }
            if let Some(hex) = p.get("highlight_hex").and_then(Value::as_str) {
                if let Some(c) = ColorRgba::from_hex(hex) {
                    *highlight = c;
                }
            }
            if let Some(v) = p.get("intensity").and_then(Value::as_f64) {
                *intensity = (v as f32).clamp(0.0, 1.0);
            }
        }
        FxLayerData::Levels {
            black_in,
            gamma,
            white_in,
            black_out,
            white_out,
        } => {
            if let Some(v) = p.get("black_in").and_then(Value::as_f64) {
                *black_in = (v as f32).clamp(0.0, 0.98);
            }
            if let Some(v) = p.get("gamma").and_then(Value::as_f64) {
                *gamma = (v as f32).clamp(0.1, 5.0);
            }
            if let Some(v) = p.get("white_in").and_then(Value::as_f64) {
                *white_in = (v as f32).clamp(0.02, 1.0);
            }
            if let Some(v) = p.get("black_out").and_then(Value::as_f64) {
                *black_out = (v as f32).clamp(0.0, 1.0);
            }
            if let Some(v) = p.get("white_out").and_then(Value::as_f64) {
                *white_out = (v as f32).clamp(0.0, 1.0);
            }
        }
    }
    Ok(data)
}

fn tool_def(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": {
            "type": "object",
            "properties": properties,
            "required": required,
        }
    })
}

pub fn mcp_tool_definitions() -> Vec<Value> {
    vec![
        tool_def(
            "canvas_info",
            "Return current document dimensions, name, layer count, active layer, and FlipBook status.",
            json!({}),
            &[],
        ),
        tool_def(
            "validate_document",
            "Check layer IDs, active-layer references, buffer dimensions, opacity values, and FlipBook frame consistency.",
            json!({}),
            &[],
        ),
        tool_def(
            "new_canvas",
            "Create a new blank document with specified dimensions and optional background color.",
            json!({
                "width": { "type": "integer", "minimum": 1 },
                "height": { "type": "integer", "minimum": 1 },
                "name": { "type": "string" },
                "bg_hex": { "type": "string", "description": "#RRGGBB or #RRGGBBAA" }
            }),
            &["width", "height"],
        ),
        tool_def(
            "open_project",
            "Open a SketchForge .sfb.json project file from disk.",
            json!({
                "path": { "type": "string" }
            }),
            &["path"],
        ),
        tool_def(
            "save_project",
            "Save the current document as a SketchForge .sfb.json project file to disk.",
            json!({
                "path": { "type": "string" }
            }),
            &["path"],
        ),
        tool_def(
            "import_image_layer",
            "Load a PNG, JPEG, BMP, TIFF, GIF, or PSD image from disk and insert it as a new raster layer.",
            json!({
                "path": { "type": "string" },
                "name": { "type": "string" }
            }),
            &["path"],
        ),
        tool_def(
            "list_layers",
            "List all layers in the current document with id, name, kind, visibility, opacity, blend_mode, and fx_kind.",
            json!({}),
            &[],
        ),
        tool_def(
            "add_layer",
            "Add a new Raster, Group, or Text layer to the document.",
            json!({
                "kind": { "type": "string", "enum": ["raster", "group", "text"] },
                "name": { "type": "string" },
                "text": { "type": "string" },
                "font_size": { "type": "number" },
                "color_hex": { "type": "string" },
                "x": { "type": "number" },
                "y": { "type": "number" }
            }),
            &[],
        ),
        tool_def(
            "set_layer_props",
            "Update layer visibility, opacity, blend_mode, locked, lock_transparency, clipping_mask, alpha_mask_mode, or name.",
            json!({
                "layer_id": { "type": "string" },
                "name": { "type": "string" },
                "visible": { "type": "boolean" },
                "opacity": { "type": "number", "minimum": 0.0, "maximum": 1.0 },
                "blend_mode": { "type": "string" },
                "locked": { "type": "boolean" },
                "lock_transparency": { "type": "boolean" },
                "clipping_mask": { "type": "boolean" },
                "alpha_mask_mode": { "type": "string", "enum": ["none", "mask", "inverse_mask"] }
            }),
            &[],
        ),
        tool_def(
            "add_fx_layer",
            "Add one of the 9 non-destructive live Special FX layers (extract_outline, glow, particles, drop_shadow, chromatic_aberration, halftone, blur, pixelate, emboss).",
            json!({
                "fx_kind": {
                    "type": "string",
                    "enum": [
                        "extract_outline", "glow", "particles", "drop_shadow",
                        "chromatic_aberration", "halftone", "blur", "pixelate", "emboss"
                    ]
                },
                "name": { "type": "string" },
                "blend_mode": { "type": "string" },
                "opacity": { "type": "number" },
                "params": { "type": "object" }
            }),
            &["fx_kind"],
        ),
        tool_def(
            "merge_down",
            "Merge the target or active layer down into the layer immediately beneath it.",
            json!({
                "layer_id": { "type": "string" }
            }),
            &[],
        ),
        tool_def(
            "flatten_layers",
            "Flatten all visible layers into a single Raster layer.",
            json!({}),
            &[],
        ),
        tool_def(
            "draw_stroke",
            "Render a pressure-sensitive brush stroke. Target a raster layer with layer_id, or target a FlipBook frame using frame_index and optional track.",
            json!({
                "layer_id": { "type": "string" },
                "frame_index": { "type": "integer", "minimum": 0 },
                "track": { "type": "string", "enum": ["foreground", "midground", "background"] },
                "brush_id": { "type": "string" },
                "color_hex": { "type": "string" },
                "size": { "type": "number" },
                "opacity": { "type": "number" },
                "points": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "x": { "type": "number" },
                            "y": { "type": "number" },
                            "pressure": { "type": "number" }
                        },
                        "required": ["x", "y"]
                    }
                }
            }),
            &["points", "color_hex"],
        ),
        tool_def(
            "draw_shape",
            "Draw a geometric line, rectangle, or oval using the specified brush. Target a raster layer with layer_id, or a FlipBook frame using frame_index and optional track.",
            json!({
                "layer_id": { "type": "string" },
                "frame_index": { "type": "integer", "minimum": 0 },
                "track": { "type": "string", "enum": ["foreground", "midground", "background"] },
                "shape": { "type": "string", "enum": ["line", "rectangle", "oval"] },
                "x1": { "type": "number" },
                "y1": { "type": "number" },
                "x2": { "type": "number" },
                "y2": { "type": "number" },
                "brush_id": { "type": "string" },
                "color_hex": { "type": "string" },
                "size": { "type": "number" },
                "opacity": { "type": "number" }
            }),
            &["shape", "x1", "y1", "x2", "y2"],
        ),
        tool_def(
            "flood_fill",
            "Run scanline flood fill at (x, y) with tolerance and optional sample-all-layers. Target a raster layer with layer_id, or a FlipBook frame using frame_index and optional track.",
            json!({
                "layer_id": { "type": "string" },
                "frame_index": { "type": "integer", "minimum": 0 },
                "track": { "type": "string", "enum": ["foreground", "midground", "background"] },
                "x": { "type": "integer" },
                "y": { "type": "integer" },
                "color_hex": { "type": "string" },
                "tolerance": { "type": "integer", "minimum": 0, "maximum": 255 },
                "sample_all": { "type": "boolean" },
                "opacity": { "type": "number" }
            }),
            &["x", "y", "color_hex"],
        ),
        tool_def(
            "gradient_fill",
            "Render a linear or radial gradient fill onto a raster layer or selected FlipBook frame track.",
            json!({
                "layer_id": { "type": "string" },
                "frame_index": { "type": "integer", "minimum": 0 },
                "track": { "type": "string", "enum": ["foreground", "midground", "background"] },
                "type": { "type": "string", "enum": ["linear", "radial"] },
                "x1": { "type": "number" },
                "y1": { "type": "number" },
                "x2": { "type": "number" },
                "y2": { "type": "number" },
                "start_color_hex": { "type": "string" },
                "end_color_hex": { "type": "string" },
                "opacity": { "type": "number" }
            }),
            &["x1", "y1", "x2", "y2"],
        ),
        tool_def(
            "apply_image_adjustments",
            "Apply brightness, contrast, HSL, RGB color balance, grayscale, colorize, or invert to a raster layer or selected FlipBook frame track.",
            json!({
                "layer_id": { "type": "string" },
                "frame_index": { "type": "integer", "minimum": 0 },
                "track": { "type": "string", "enum": ["foreground", "midground", "background"] },
                "hue_shift": { "type": "number" },
                "saturation": { "type": "number" },
                "lightness": { "type": "number" },
                "brightness": { "type": "number" },
                "contrast": { "type": "number" },
                "red_balance": { "type": "number" },
                "green_balance": { "type": "number" },
                "blue_balance": { "type": "number" },
                "grayscale": { "type": "boolean" },
                "invert": { "type": "boolean" },
                "colorize": { "type": "boolean" }
            }),
            &[],
        ),
        tool_def(
            "list_brushes",
            "List available brush sets and brush presets, optionally filtered by set name.",
            json!({
                "set": { "type": "string" }
            }),
            &[],
        ),
        tool_def(
            "list_plugins",
            "List all discovered and built-in plugins with their enabled status and metadata.",
            json!({}),
            &[],
        ),
        tool_def(
            "run_plugin",
            "Execute an enabled plugin by ID on the active document.",
            json!({
                "plugin_id": { "type": "string" },
                "frame_index": { "type": "integer", "minimum": 0 }
            }),
            &["plugin_id"],
        ),
        tool_def(
            "flipbook_create",
            "Initialize a 2D FlipBook animation timeline on the current canvas.",
            json!({
                "fps": { "type": "integer", "minimum": 1, "maximum": 120 },
                "frames": { "type": "integer", "minimum": 1, "maximum": 1000 }
            }),
            &[],
        ),
        tool_def(
            "flipbook_add_frame",
            "Add a blank frame to the active FlipBook timeline.",
            json!({
                "after_index": { "type": "integer", "minimum": 0 }
            }),
            &[],
        ),
        tool_def(
            "flipbook_export_gif",
            "Export the active FlipBook animation timeline as an animated GIF89a file.",
            json!({
                "path": { "type": "string" }
            }),
            &["path"],
        ),
        tool_def(
            "export_image",
            "Export composited artwork to disk as png, jpeg, bmp, tiff, layered psd, or gif.",
            json!({
                "path": { "type": "string" },
                "format": { "type": "string", "enum": ["png", "jpeg", "bmp", "tiff", "psd", "gif"] },
                "quality": { "type": "integer", "minimum": 1, "maximum": 100 },
                "frame_index": { "type": "integer", "minimum": 0 }
            }),
            &["path"],
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::file_io::decode_psd;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir_for_mcp(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("sketchforge_mcp_{tag}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn call_rpc(server: &mut McpServer, req: Value) -> Value {
        let resp_str = server
            .handle_json_line(&req.to_string())
            .expect("expected JSON-RPC response");
        serde_json::from_str(&resp_str).expect("valid JSON-RPC response")
    }

    fn call_tool(server: &mut McpServer, id: u64, name: &str, arguments: Value) -> Value {
        let resp = call_rpc(
            server,
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "method": "tools/call",
                "params": {
                    "name": name,
                    "arguments": arguments,
                }
            }),
        );
        let result = resp.get("result").expect("missing result");
        assert_eq!(
            result.get("isError").and_then(Value::as_bool),
            Some(false),
            "tool '{name}' returned error: {result}"
        );
        let text = result["content"][0]["text"]
            .as_str()
            .expect("tool content text");
        serde_json::from_str(text).expect("tool JSON payload")
    }

    #[test]
    fn mcp_end_to_end_protocol_workflow_and_exports() {
        let dir = temp_dir_for_mcp("e2e");
        let mut server = McpServer::new();

        // 1. initialize
        let init = call_rpc(
            &mut server,
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {
                    "protocolVersion": "2024-11-05",
                    "clientInfo": { "name": "test-client", "version": "1.0" }
                }
            }),
        );
        assert_eq!(init["result"]["protocolVersion"], "2024-11-05");
        assert_eq!(init["result"]["serverInfo"]["name"], "sketchforge-native");

        // notifications/initialized must return None (no stdout noise)
        assert!(server
            .handle_json_line(
                &json!({
                    "jsonrpc": "2.0",
                    "method": "notifications/initialized"
                })
                .to_string()
            )
            .is_none());

        // ping
        let ping = call_rpc(
            &mut server,
            json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" }),
        );
        assert!(ping["result"].is_object());

        // 2. tools/list (>= 18 tools)
        let list = call_rpc(
            &mut server,
            json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/list" }),
        );
        let tools = list["result"]["tools"].as_array().expect("tools array");
        assert!(
            tools.len() >= 18,
            "expected >= 18 MCP tools, got {}",
            tools.len()
        );

        // 3. new_canvas
        let info = call_tool(
            &mut server,
            4,
            "new_canvas",
            json!({
                "width": 64,
                "height": 64,
                "name": "MCP Neon Scene",
                "bg_hex": "#101420"
            }),
        );
        assert_eq!(info["width"], 64);
        assert_eq!(info["height"], 64);

        // 4. draw_stroke
        let stroke = call_tool(
            &mut server,
            5,
            "draw_stroke",
            json!({
                "color_hex": "#FF3399",
                "size": 8.0,
                "points": [
                    { "x": 10.0, "y": 10.0, "pressure": 0.9 },
                    { "x": 54.0, "y": 54.0, "pressure": 1.0 }
                ]
            }),
        );
        assert!(stroke["dabs_rendered"].as_u64().unwrap() > 0);

        // 5. add_fx_layer: extract_outline, glow, particles
        call_tool(
            &mut server,
            6,
            "add_fx_layer",
            json!({
                "fx_kind": "extract_outline",
                "params": { "color_hex": "#00FFFF", "thickness": 2.0, "overlay_original": true }
            }),
        );
        call_tool(
            &mut server,
            7,
            "add_fx_layer",
            json!({
                "fx_kind": "glow",
                "params": { "radius": 6.0, "intensity": 1.5, "color_hex": "#00EEFF" }
            }),
        );
        call_tool(
            &mut server,
            8,
            "add_fx_layer",
            json!({
                "fx_kind": "particles",
                "params": { "preset": "starlight", "count": 25, "color_hex": "#FFEE88", "seed": 7 }
            }),
        );

        // 6. run_plugin
        let plugins_list = call_tool(&mut server, 9, "list_plugins", json!({}));
        assert!(plugins_list["count"].as_u64().unwrap() >= 3);
        let plug_res = call_tool(
            &mut server,
            10,
            "run_plugin",
            json!({ "plugin_id": "comic-panels" }),
        );
        assert!(plug_res["message"]
            .as_str()
            .unwrap()
            .contains("Comic Panel Grid"));

        // 7. import_image_layer from a temp PNG
        let src_png_path = dir.join("stamp.png");
        let stamp_buf = PixelBuffer::new_filled(16, 16, ColorRgba::rgb(40, 220, 80));
        fs::write(&src_png_path, encode_png(&stamp_buf).unwrap()).unwrap();
        let imported = call_tool(
            &mut server,
            11,
            "import_image_layer",
            json!({ "path": src_png_path.to_string_lossy(), "name": "Imported Stamp" }),
        );
        assert_eq!(imported["source_width"], 16);
        assert_eq!(imported["name"], "Imported Stamp");

        // 8. export_image as PNG and layered PSD and verify decoding
        let out_png = dir.join("out.png");
        let out_psd = dir.join("out.psd");

        let png_res = call_tool(
            &mut server,
            12,
            "export_image",
            json!({ "path": out_png.to_string_lossy(), "format": "png" }),
        );
        assert_eq!(png_res["exported"], true);
        let png_bytes = fs::read(&out_png).expect("exported PNG exists");
        let decoded_png = decode_image_bytes(&png_bytes).expect("exported PNG decodes cleanly");
        assert_eq!(decoded_png.width, 64);
        assert_eq!(decoded_png.height, 64);

        let psd_res = call_tool(
            &mut server,
            13,
            "export_image",
            json!({ "path": out_psd.to_string_lossy(), "format": "psd" }),
        );
        assert_eq!(psd_res["exported"], true);
        let psd_bytes = fs::read(&out_psd).expect("exported PSD exists");
        let (pw, ph, psd_layers) = decode_psd(&psd_bytes).expect("exported PSD decodes cleanly");
        assert_eq!((pw, ph), (64, 64));
        assert!(
            psd_layers.len() >= 5,
            "expected multi-layer PSD, got {} layers",
            psd_layers.len()
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn mcp_covers_shapes_fills_adjustments_brushes_flipbook_and_project_io() {
        let dir = temp_dir_for_mcp("misc");
        let mut server = McpServer::new();
        call_tool(
            &mut server,
            1,
            "new_canvas",
            json!({ "width": 32, "height": 32, "name": "Misc" }),
        );

        call_tool(
            &mut server,
            2,
            "draw_shape",
            json!({ "shape": "rectangle", "x1": 4, "y1": 4, "x2": 28, "y2": 28, "color_hex": "#2244FF", "size": 3 }),
        );
        call_tool(
            &mut server,
            3,
            "flood_fill",
            json!({ "x": 16, "y": 16, "color_hex": "#FFCC00", "tolerance": 10 }),
        );
        call_tool(
            &mut server,
            4,
            "gradient_fill",
            json!({ "type": "radial", "x1": 16, "y1": 16, "x2": 32, "y2": 16, "start_color_hex": "#FF000080", "end_color_hex": "#0000FF80" }),
        );
        call_tool(
            &mut server,
            5,
            "apply_image_adjustments",
            json!({ "brightness": 10.0, "contrast": 15.0 }),
        );

        let brushes = call_tool(&mut server, 6, "list_brushes", json!({ "set": "Basic" }));
        assert!(brushes["count"].as_u64().unwrap() >= 4);

        // Save and reopen project
        let proj_path = dir.join("scene.sfb.json");
        call_tool(
            &mut server,
            7,
            "save_project",
            json!({ "path": proj_path.to_string_lossy() }),
        );
        let reopened = call_tool(
            &mut server,
            8,
            "open_project",
            json!({ "path": proj_path.to_string_lossy() }),
        );
        assert_eq!(reopened["name"], "Misc");

        // FlipBook create, add frame, export GIF
        call_tool(
            &mut server,
            9,
            "flipbook_create",
            json!({ "fps": 12, "frames": 2 }),
        );
        let added = call_tool(&mut server, 10, "flipbook_add_frame", json!({}));
        assert_eq!(added["frame_count"], 3);

        let gif_path = dir.join("anim.gif");
        let gif_res = call_tool(
            &mut server,
            11,
            "flipbook_export_gif",
            json!({ "path": gif_path.to_string_lossy() }),
        );
        assert_eq!(gif_res["exported"], true);
        let gif_bytes = fs::read(&gif_path).unwrap();
        assert!(gif_bytes.starts_with(b"GIF89a"));

        let _ = fs::remove_dir_all(&dir);
    }
}
