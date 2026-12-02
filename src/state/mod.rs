use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::engine::blend_modes::{composite_buffer_over, CompositeOptions};
use crate::engine::brush_presets::{
    create_diy_brush, factory_brushes, parse_brush_pack, serialize_brush_pack,
};
use crate::engine::color_engine::{builtin_color_palettes, extract_palette_from_buffer};
use crate::engine::comic_tools::{
    render_speech_bubble, render_speed_lines, SpeechBubbleParams, SpeedLinesParams,
};
use crate::engine::compositor::{
    composite_document, flatten_layers, merge_layer_down, rasterize_fx_layer,
};
use crate::engine::document_validation::validate_document as validate_document_structure;
use crate::engine::file_io::{
    decode_image_bytes, decode_psd, deserialize_flipbook_skba, deserialize_project_sfb, encode_bmp,
    encode_flipbook_gif89a, encode_jpeg, encode_png, encode_psd_layered, encode_tiff_rgba,
    parse_action_macro, serialize_action_macro, serialize_flipbook_skba, serialize_project_sfb,
};
use crate::engine::fill_engine::{apply_gradient_fill, apply_solid_fill, default_gradient_presets};
use crate::engine::flipbook::{
    add_flipbook_frame, composite_flipbook_frame, create_flipbook, delete_flipbook_frame,
    duplicate_flipbook_frame, frame_duration, reorder_flipbook_frame,
};
use crate::engine::guides::create_default_guide_config;
use crate::engine::image_adjustments::{
    apply_image_adjustments, remove_background, RemoveBackgroundParams,
};
use crate::engine::liquify::LiquifyMode;
use crate::engine::persistence::{
    clear_autosave_snapshot, default_autosave_dir, ensure_sfb_filename, export_preferences_backup,
    import_preferences_backup, load_autosave_snapshot, save_autosave_snapshot,
};
use crate::engine::plugins::PluginRegistry;
use crate::engine::selection_warp::{
    get_selection_bounds, has_selection, transform_pixel_buffer, warp_pixel_buffer_quad,
};
use crate::engine::updater::UpdaterController;
use crate::platform::{LivePenState, StylusCalibration};
use crate::types::{
    ActionMacro, ActionMacroEvent, BlendMode, BrushBaseType, BrushPreset, ColorPalette, ColorRgba,
    DocumentState, DrawStyle, FlipBookState, FlipBookTrack, FxLayerData, GradientPreset,
    GradientStop, GuideConfig, ImageAdjustParams, LayerKind, LayerNode, PixelBuffer, Point2D,
    ResampleFilter, SavedSelection, SelectionMask, SelectionMode, SymmetryConfig, TextLayerData,
    ToolId, UserPreferences,
};

pub const MAX_UNDO_STACK: usize = 40;

fn map_layer_tree_buffers<F>(layers: &mut [LayerNode], map: &F)
where
    F: Fn(&PixelBuffer) -> PixelBuffer,
{
    for layer in layers {
        if let Some(buffer) = layer.buffer.as_ref() {
            layer.buffer = Some(map(buffer));
        }
        if let Some(mask) = layer.mask.as_ref() {
            layer.mask = Some(map(mask));
        }
        map_layer_tree_buffers(&mut layer.children, map);
    }
}

fn map_flipbook_buffers<F>(flipbook: &mut FlipBookState, map: &F)
where
    F: Fn(&PixelBuffer) -> PixelBuffer,
{
    for frame in &mut flipbook.frames {
        for buffer in [
            &mut frame.background,
            &mut frame.midground,
            &mut frame.foreground,
        ] {
            if let Some(source) = buffer.as_ref() {
                *buffer = Some(map(source));
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActiveDialog {
    #[default]
    None,
    NewCanvas,
    CanvasSize,
    ImageSize,
    ImageAdjust,
    RemoveBackground,
    TextEditor,
    DiyBrush,
    AddFxLayer,
    PluginManager,
    McpServerInfo,
    FlipBookProps,
    FlipBookExport,
    ExportImage,
    Preferences,
    MacroLoop,
    Recovery,
    ComicTools,
    CheckForUpdates,
    About,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelVisibility {
    pub toolbar: bool,
    pub lagoon: bool,
    pub brush_puck: bool,
    pub color_puck: bool,
    pub brush_palette: bool,
    pub brush_library: bool,
    pub brush_editor: bool,
    pub layer_editor: bool,
    pub color_editor: bool,
    pub custom_colors: bool,
    pub flipbook: bool,
    pub plugins: bool,
    pub reference_window: bool,
    pub navigator: bool,
    pub ai_assistant: bool,
}

impl Default for PanelVisibility {
    fn default() -> Self {
        Self {
            toolbar: true,
            lagoon: true,
            brush_puck: true,
            color_puck: true,
            brush_palette: true,
            brush_library: false,
            brush_editor: false,
            layer_editor: true,
            color_editor: true,
            custom_colors: false,
            flipbook: false,
            plugins: false,
            reference_window: false,
            navigator: false,
            ai_assistant: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewportTransform {
    pub pan_x: f32,
    pub pan_y: f32,
    pub zoom: f32,
    pub rotation_rad: f32,
}

impl Default for ViewportTransform {
    fn default() -> Self {
        Self {
            pan_x: 0.0,
            pan_y: 0.0,
            zoom: 1.0,
            rotation_rad: 0.0,
        }
    }
}

impl ViewportTransform {
    /// Convert a screen-space position (relative to viewport center) to canvas pixel coordinates.
    pub fn screen_to_canvas(
        &self,
        screen_pos: egui::Pos2,
        viewport_center: egui::Pos2,
        doc_w: u32,
        doc_h: u32,
    ) -> Point2D {
        let z = self.zoom.max(0.05);
        let vx = screen_pos.x - viewport_center.x - self.pan_x;
        let vy = screen_pos.y - viewport_center.y - self.pan_y;
        let cos_r = (-self.rotation_rad).cos();
        let sin_r = (-self.rotation_rad).sin();
        let rx = vx * cos_r - vy * sin_r;
        let ry = vx * sin_r + vy * cos_r;
        Point2D::new(rx / z + doc_w as f32 * 0.5, ry / z + doc_h as f32 * 0.5)
    }

    /// Convert canvas pixel coordinates to screen-space coordinates.
    pub fn canvas_to_screen(
        &self,
        pt: Point2D,
        viewport_center: egui::Pos2,
        doc_w: u32,
        doc_h: u32,
    ) -> egui::Pos2 {
        let z = self.zoom.max(0.05);
        let cx = (pt.x - doc_w as f32 * 0.5) * z;
        let cy = (pt.y - doc_h as f32 * 0.5) * z;
        let cos_r = self.rotation_rad.cos();
        let sin_r = self.rotation_rad.sin();
        let rx = cx * cos_r - cy * sin_r;
        let ry = cx * sin_r + cy * cos_r;
        egui::pos2(
            viewport_center.x + self.pan_x + rx,
            viewport_center.y + self.pan_y + ry,
        )
    }

    /// Fit document cleanly inside the given viewport rect with comfortable padding.
    pub fn fit_to_rect(&mut self, rect: egui::Rect, doc_w: u32, doc_h: u32) {
        let w = (doc_w as f32).max(1.0);
        let h = (doc_h as f32).max(1.0);
        let avail_w = (rect.width() - 64.0).max(64.0);
        let avail_h = (rect.height() - 64.0).max(64.0);
        self.zoom = (avail_w / w).min(avail_h / h).clamp(0.05, 16.0);
        self.pan_x = 0.0;
        self.pan_y = 0.0;
        self.rotation_rad = 0.0;
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[derive(Debug, Clone)]
pub struct TransformToolSession {
    pub source_buffer: PixelBuffer,
    pub dx: f32,
    pub dy: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub rotation_rad: f32,
    pub flip_x: bool,
    pub flip_y: bool,
    pub active_handle: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct WarpToolSession {
    pub source_buffer: PixelBuffer,
    pub quad: [Point2D; 4],
    pub active_corner: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct CropToolSession {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub active_handle: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct GradientToolSession {
    pub radial: bool,
    pub start: Point2D,
    pub end: Point2D,
    pub dragging_end: bool,
}

pub struct StudioState {
    // Document & GPU composite cache
    pub doc: DocumentState,
    pub composite: PixelBuffer,
    pub composite_dirty: bool,
    pub texture: Option<egui::TextureHandle>,
    pub pixel_preview: bool,
    pub current_file_path: Option<PathBuf>,

    // Undo / Redo (bounded 40 steps)
    pub undo_stack: Vec<DocumentState>,
    pub redo_stack: Vec<DocumentState>,

    // Clipboard
    pub clipboard: Option<PixelBuffer>,

    // Active tool & stroke options
    pub active_tool: ToolId,
    pub draw_style: DrawStyle,
    pub steady_stroke: f32,
    pub predictive_level: f32,
    pub lazy_rope_radius: f32,
    pub quick_shape_enabled: bool,
    pub liquify_mode: LiquifyMode,
    pub liquify_radius: f32,
    pub liquify_strength: f32,
    pub editing_layer_mask: bool,
    pub grayscale_proof: bool,
    pub remove_bg_brush_mode: u8,
    pub remove_bg_brush_radius: f32,
    pub transparent_color: bool,
    pub flood_tolerance: u8,
    pub flood_sample_all: bool,
    pub selection_mode: SelectionMode,
    pub selection_mask: Option<SelectionMask>,
    pub magic_wand_tolerance: u8,
    pub lasso_fill_mode: bool,
    pub gradient_radial: bool,

    // Native Stylus / Pen
    pub stylus_calibration: StylusCalibration,
    pub live_pen: LivePenState,

    // Brushes
    pub brushes: Vec<BrushPreset>,
    pub active_brush_id: String,
    pub last_brush_id: Option<String>,

    // Colors, Palettes & Gradients
    pub active_color: ColorRgba,
    pub color_history: Vec<ColorRgba>,
    pub custom_palettes: Vec<ColorPalette>,
    pub gradient_presets: Vec<GradientPreset>,
    pub active_gradient_stops: Vec<GradientStop>,
    pub reference_image: Option<PixelBuffer>,
    pub extracted_colors: Vec<ColorRgba>,

    // Interactive sessions & live adjustment preview
    pub preview_adjust_params: Option<ImageAdjustParams>,
    pub preview_remove_bg_params: Option<RemoveBackgroundParams>,
    pub transform_tool: Option<TransformToolSession>,
    pub warp_tool: Option<WarpToolSession>,
    pub crop_tool: Option<CropToolSession>,
    pub gradient_tool: Option<GradientToolSession>,

    // Guides & Symmetry
    pub symmetry: SymmetryConfig,
    pub guides: GuideConfig,

    // FlipBook 2D Animation
    pub flipbook: FlipBookState,
    pub is_playing_flipbook: bool,
    pub last_frame_time: Instant,

    // Plugins
    pub plugins: PluginRegistry,
    pub plugin_errors: Vec<String>,

    // Action Macros
    pub is_recording_macro: bool,
    pub active_macro: ActionMacro,
    pub macro_loop_count: u32,
    pub macro_speed: f32,

    // Autosave / Recovery
    pub last_autosave_time: Instant,
    pub recovery_doc: Option<DocumentState>,

    // Software Updater
    pub updater: UpdaterController,
    pub startup_update_checked: bool,
    pub update_toast_shown: bool,

    // Workspace & UI
    pub viewport: ViewportTransform,
    pub panels: PanelVisibility,
    pub preferences: UserPreferences,
    pub active_dialog: ActiveDialog,
    pub ui_hidden: bool,
    pub presentation_mode: bool,
    pub auto_hide_ui: bool,
    pub auto_hiding_now: bool,
    pub toast: Option<(String, Instant)>,

    // Floating puck positions & layer ID counter
    pub brush_puck_pos: egui::Pos2,
    pub color_puck_pos: egui::Pos2,
    pub workspace_layout_rev: u32,
    next_layer_seq: u64,
    pub needs_initial_fit: bool,
}

impl Default for StudioState {
    fn default() -> Self {
        Self::new()
    }
}

impl StudioState {
    pub fn new() -> Self {
        let width = 1280;
        let height = 720;
        let doc = Self::make_blank_document("Untitled", width, height, ColorRgba::WHITE);
        let composite = composite_document(
            &doc.layers,
            width,
            height,
            doc.background_color,
            doc.background_visible,
            0,
        );

        let brushes = factory_brushes();
        let active_brush_id = brushes
            .first()
            .map(|b| b.id.clone())
            .unwrap_or_else(|| "basic-pencil".to_string());

        let gradient_presets = default_gradient_presets();
        let active_gradient_stops = gradient_presets
            .first()
            .map(|g| g.stops.clone())
            .unwrap_or_else(|| {
                vec![
                    GradientStop {
                        position: 0.0,
                        color: ColorRgba::BLACK,
                    },
                    GradientStop {
                        position: 1.0,
                        color: ColorRgba::WHITE,
                    },
                ]
            });

        let mut plugins = PluginRegistry::new_with_builtins();
        let plugin_errors = plugins.reload_defaults();

        let recovery_doc = load_autosave_snapshot(None).ok().flatten();
        let active_dialog = if recovery_doc.is_some() {
            ActiveDialog::Recovery
        } else {
            ActiveDialog::None
        };

        let guides = create_default_guide_config(width, height);
        // New documents begin in ordinary layer painting mode. A timeline is created only
        // when the user explicitly enables animation.
        let flipbook = FlipBookState::default();

        Self {
            doc,
            composite,
            composite_dirty: true,
            texture: None,
            pixel_preview: false,
            current_file_path: None,

            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            clipboard: None,

            active_tool: ToolId::Brush,
            draw_style: DrawStyle::Freehand,
            steady_stroke: 0.0,
            predictive_level: 0.0,
            lazy_rope_radius: 0.0,
            quick_shape_enabled: true,
            liquify_mode: LiquifyMode::Push,
            liquify_radius: 56.0,
            liquify_strength: 0.55,
            editing_layer_mask: false,
            grayscale_proof: false,
            remove_bg_brush_mode: 0,
            remove_bg_brush_radius: 22.0,
            transparent_color: false,
            flood_tolerance: 24,
            flood_sample_all: false,
            selection_mode: SelectionMode::Replace,
            selection_mask: None,
            magic_wand_tolerance: 24,
            lasso_fill_mode: false,
            gradient_radial: false,

            stylus_calibration: StylusCalibration::default(),
            live_pen: LivePenState::default(),

            brushes,
            active_brush_id,
            last_brush_id: None,

            active_color: ColorRgba::rgb(28, 30, 36),
            color_history: vec![
                ColorRgba::rgb(28, 30, 36),
                ColorRgba::rgb(235, 64, 52),
                ColorRgba::rgb(46, 134, 222),
                ColorRgba::rgb(255, 195, 18),
                ColorRgba::WHITE,
            ],
            custom_palettes: builtin_color_palettes(),
            gradient_presets,
            active_gradient_stops,
            reference_image: None,
            extracted_colors: Vec::new(),

            preview_adjust_params: None,
            preview_remove_bg_params: None,
            transform_tool: None,
            warp_tool: None,
            crop_tool: None,
            gradient_tool: None,

            symmetry: SymmetryConfig::default(),
            guides,

            flipbook,
            is_playing_flipbook: false,
            last_frame_time: Instant::now(),

            plugins,
            plugin_errors,

            is_recording_macro: false,
            active_macro: ActionMacro {
                id: "macro-1".to_string(),
                name: "Studio Macro".to_string(),
                events: Vec::new(),
            },
            macro_loop_count: 1,
            macro_speed: 1.0,

            last_autosave_time: Instant::now(),
            recovery_doc,

            updater: UpdaterController::new(),
            startup_update_checked: false,
            update_toast_shown: false,

            viewport: ViewportTransform::default(),
            panels: PanelVisibility::default(),
            preferences: UserPreferences::default(),
            active_dialog,
            ui_hidden: false,
            presentation_mode: false,
            auto_hide_ui: false,
            auto_hiding_now: false,
            toast: None,

            brush_puck_pos: egui::pos2(24.0, 220.0),
            color_puck_pos: egui::pos2(24.0, 310.0),
            workspace_layout_rev: 0,
            next_layer_seq: 2,
            needs_initial_fit: true,
        }
    }

    fn make_blank_document(name: &str, width: u32, height: u32, bg: ColorRgba) -> DocumentState {
        let w = width.max(1);
        let h = height.max(1);
        let layer1 = LayerNode {
            id: "layer-1".to_string(),
            name: "Layer 1".to_string(),
            kind: LayerKind::Raster,
            buffer: Some(PixelBuffer::new(w, h)),
            ..Default::default()
        };
        DocumentState {
            id: "doc-1".to_string(),
            name: name.to_string(),
            width: w,
            height: h,
            dpi: 300,
            background_color: bg,
            background_visible: true,
            layers: vec![layer1],
            active_layer_id: Some("layer-1".to_string()),
            saved_selections: Vec::new(),
            symmetry: SymmetryConfig::default(),
            guides: create_default_guide_config(w, h),
            draw_style: DrawStyle::Freehand,
            active_tool: ToolId::Brush,
            active_color: ColorRgba::rgb(28, 30, 36),
            secondary_color: ColorRgba::WHITE,
            flipbook: None,
            dirty: false,
        }
    }

    fn next_layer_id(&mut self, prefix: &str) -> String {
        let id = format!("{prefix}-{}", self.next_layer_seq);
        self.next_layer_seq += 1;
        id
    }

    pub fn show_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    // -------------------------------------------------------------------------
    // Undo / Redo (bounded 40 steps)
    // -------------------------------------------------------------------------

    pub fn push_undo(&mut self) {
        let mut snap = self.doc.clone();
        if self.flipbook.enabled {
            snap.flipbook = Some(self.flipbook.clone());
        }
        self.undo_stack.push(snap);
        let limit = self.preferences.max_undo_steps.clamp(1, MAX_UNDO_STACK);
        if self.undo_stack.len() > limit {
            let excess = self.undo_stack.len() - limit;
            self.undo_stack.drain(0..excess);
        }
        self.redo_stack.clear();
        self.doc.dirty = true;
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            let mut cur = self.doc.clone();
            if self.flipbook.enabled {
                cur.flipbook = Some(self.flipbook.clone());
            }
            self.redo_stack.push(cur);
            if let Some(fb) = prev.flipbook.clone() {
                self.flipbook = fb;
            }
            self.doc = prev;
            self.clear_interactive_sessions();
            self.composite_dirty = true;
            self.show_toast("Undo");
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            let mut cur = self.doc.clone();
            if self.flipbook.enabled {
                cur.flipbook = Some(self.flipbook.clone());
            }
            self.undo_stack.push(cur);
            if let Some(fb) = next.flipbook.clone() {
                self.flipbook = fb;
            }
            self.doc = next;
            self.clear_interactive_sessions();
            self.composite_dirty = true;
            self.show_toast("Redo");
            true
        } else {
            false
        }
    }

    // -------------------------------------------------------------------------
    // Active Layer & Drawing Target Helpers
    // -------------------------------------------------------------------------

    pub fn active_layer_index(&self) -> Option<usize> {
        if let Some(ref id) = self.doc.active_layer_id {
            if let Some(idx) = self.doc.layers.iter().position(|l| &l.id == id) {
                return Some(idx);
            }
        }
        if !self.doc.layers.is_empty() {
            Some(self.doc.layers.len() - 1)
        } else {
            None
        }
    }

    pub fn active_layer_preserve_alpha(&self) -> bool {
        if self.flipbook.enabled {
            return false;
        }
        self.active_layer_index()
            .and_then(|i| self.doc.layers.get(i))
            .map(|l| l.preserve_alpha)
            .unwrap_or(false)
    }

    pub fn active_layer_locked(&self) -> bool {
        if self.flipbook.enabled {
            return false;
        }
        self.active_layer_index()
            .and_then(|i| self.doc.layers.get(i))
            .map(|l| l.locked || l.kind != LayerKind::Raster)
            .unwrap_or(true)
    }

    /// Mutable access to the currently editable pixel buffer (either active FlipBook track or active Raster layer).
    pub fn active_drawable_buffer_mut(&mut self) -> Option<&mut PixelBuffer> {
        let w = self.doc.width;
        let h = self.doc.height;
        if self.flipbook.enabled {
            let idx = self.flipbook.current_frame;
            let track = self.flipbook.active_track;
            let frame = self.flipbook.frames.get_mut(idx)?;
            let slot = match track {
                FlipBookTrack::Background => &mut frame.background,
                FlipBookTrack::Midground => &mut frame.midground,
                FlipBookTrack::Foreground => &mut frame.foreground,
            };
            if slot.is_none() {
                *slot = Some(PixelBuffer::new(w, h));
            }
            return slot.as_mut();
        }

        let idx = self.active_layer_index()?;
        let layer = self.doc.layers.get_mut(idx)?;
        if layer.locked {
            return None;
        }
        if self.editing_layer_mask {
            if layer.mask.is_none() {
                layer.mask = Some(PixelBuffer::new_filled(w, h, ColorRgba::WHITE));
            }
            return layer.mask.as_mut();
        }
        if layer.kind != LayerKind::Raster {
            return None;
        }
        if layer.buffer.is_none() {
            layer.buffer = Some(PixelBuffer::new(w, h));
        }
        layer.buffer.as_mut()
    }

    /// Composites only layers marked `is_reference == true` for Reference-Layer Auto-Fill.
    pub fn reference_layers_composite(&self) -> Option<PixelBuffer> {
        let ref_layers: Vec<LayerNode> = self
            .doc
            .layers
            .iter()
            .filter(|l| l.visible && l.is_reference)
            .cloned()
            .collect();
        if ref_layers.is_empty() {
            return None;
        }
        Some(composite_document(
            &ref_layers,
            self.doc.width,
            self.doc.height,
            ColorRgba::TRANSPARENT,
            false,
            self.flipbook.current_frame,
        ))
    }

    pub fn add_speech_bubble_layer(&mut self, params: &SpeechBubbleParams) {
        self.push_undo();
        let buf = render_speech_bubble(self.doc.width, self.doc.height, params);
        let id = self.next_layer_id("bubble");
        let node = LayerNode {
            id: id.clone(),
            name: format!("Bubble: {}", params.style.display_name()),
            kind: LayerKind::Raster,
            buffer: Some(buf),
            ..Default::default()
        };
        let insert_at = self
            .active_layer_index()
            .map(|i| i + 1)
            .unwrap_or(self.doc.layers.len());
        self.doc.layers.insert(insert_at, node);
        self.doc.active_layer_id = Some(id);
        self.doc.dirty = true;
        self.composite_dirty = true;
        self.show_toast("Added comic speech bubble layer");
    }

    pub fn add_speed_lines_layer(&mut self, params: &SpeedLinesParams) {
        self.push_undo();
        let buf = render_speed_lines(self.doc.width, self.doc.height, params);
        let id = self.next_layer_id("speedlines");
        let node = LayerNode {
            id: id.clone(),
            name: format!("Speed Lines ({})", params.mode.display_name()),
            kind: LayerKind::Raster,
            buffer: Some(buf),
            ..Default::default()
        };
        let insert_at = self
            .active_layer_index()
            .map(|i| i + 1)
            .unwrap_or(self.doc.layers.len());
        self.doc.layers.insert(insert_at, node);
        self.doc.active_layer_id = Some(id);
        self.doc.dirty = true;
        self.composite_dirty = true;
        self.show_toast("Added manga speed lines layer");
    }

    pub fn add_image_buffer_as_layer(&mut self, name: &str, decoded: PixelBuffer) {
        self.push_undo();
        self.flipbook.enabled = false;
        self.is_playing_flipbook = false;
        self.clear_interactive_sessions();

        let w = self.doc.width;
        let h = self.doc.height;
        let placed = if decoded.width == w && decoded.height == h {
            decoded
        } else {
            let scale = (w as f32 / decoded.width.max(1) as f32)
                .min(h as f32 / decoded.height.max(1) as f32)
                .min(1.0);
            let rw = ((decoded.width as f32 * scale).round() as u32).clamp(1, w);
            let rh = ((decoded.height as f32 * scale).round() as u32).clamp(1, h);
            let resized = if rw == decoded.width && rh == decoded.height {
                decoded
            } else {
                decoded.resample(rw, rh, ResampleFilter::Bilinear)
            };
            let mut canvas_buf = PixelBuffer::new(w, h);
            let ox = ((w as i32 - rw as i32) / 2).max(0);
            let oy = ((h as i32 - rh as i32) / 2).max(0);
            for y in 0..rh as i32 {
                for x in 0..rw as i32 {
                    canvas_buf.set_pixel(ox + x, oy + y, resized.get_pixel(x, y));
                }
            }
            canvas_buf
        };

        let id = self.next_layer_id("ai");
        let node = LayerNode {
            id: id.clone(),
            name: name.to_string(),
            kind: LayerKind::Raster,
            buffer: Some(placed),
            ..Default::default()
        };
        let insert_at = self
            .active_layer_index()
            .map(|i| i + 1)
            .unwrap_or(self.doc.layers.len());
        self.doc.layers.insert(insert_at, node);
        self.doc.active_layer_id = Some(id);
        self.doc.dirty = true;
        self.composite_dirty = true;
        self.show_toast(format!("Added layer '{name}'"));
    }

    // -------------------------------------------------------------------------
    // Clipboard Operations
    // -------------------------------------------------------------------------

    pub fn copy(&mut self) {
        let buf = if self.flipbook.enabled {
            self.flipbook
                .frames
                .get(self.flipbook.current_frame)
                .and_then(|f| match self.flipbook.active_track {
                    FlipBookTrack::Background => f.background.clone(),
                    FlipBookTrack::Midground => f.midground.clone(),
                    FlipBookTrack::Foreground => f.foreground.clone(),
                })
        } else {
            self.active_layer_index()
                .and_then(|i| self.doc.layers.get(i))
                .and_then(|l| l.buffer.clone())
        };

        if let Some(mut src) = buf {
            if let Some(ref mask) = self.selection_mask {
                if has_selection(Some(mask)) {
                    for y in 0..src.height as i32 {
                        for x in 0..src.width as i32 {
                            if mask.get(x, y) == 0 {
                                src.set_pixel(x, y, ColorRgba::TRANSPARENT);
                            }
                        }
                    }
                    if let Some(b) = get_selection_bounds(mask) {
                        src = src.crop(b.x, b.y, b.width, b.height);
                    }
                }
            }
            self.clipboard = Some(src);
            self.show_toast("Copied to clipboard");
        }
    }

    pub fn copy_merged(&mut self) {
        self.rebuild_composite();
        let mut src = self.composite.clone();
        if let Some(ref mask) = self.selection_mask {
            if has_selection(Some(mask)) {
                if let Some(b) = get_selection_bounds(mask) {
                    src = src.crop(b.x, b.y, b.width, b.height);
                }
            }
        }
        self.clipboard = Some(src);
        self.show_toast("Copied merged to clipboard");
    }

    pub fn cut(&mut self) {
        self.copy();
        self.clear_active_layer();
        self.show_toast("Cut to clipboard");
    }

    pub fn paste(&mut self) {
        let Some(clip) = self.clipboard.clone() else {
            return;
        };
        self.push_undo();
        let w = self.doc.width;
        let h = self.doc.height;
        let mut pasted = PixelBuffer::new(w, h);
        let ox = ((w as i32 - clip.width as i32) / 2).max(0);
        let oy = ((h as i32 - clip.height as i32) / 2).max(0);
        for y in 0..clip.height as i32 {
            for x in 0..clip.width as i32 {
                pasted.set_pixel(ox + x, oy + y, clip.get_pixel(x, y));
            }
        }

        if self.flipbook.enabled {
            if let Some(dst) = self.active_drawable_buffer_mut() {
                composite_buffer_over(dst, &pasted, &CompositeOptions::default());
            }
        } else {
            let id = self.next_layer_id("layer");
            let node = LayerNode {
                id: id.clone(),
                name: "Pasted Layer".to_string(),
                kind: LayerKind::Raster,
                buffer: Some(pasted),
                ..Default::default()
            };
            self.doc.layers.push(node);
            self.doc.active_layer_id = Some(id);
        }
        self.composite_dirty = true;
        self.show_toast("Pasted");
    }

    pub fn clear_active_layer(&mut self) {
        self.push_undo();
        let mask_clone = self.selection_mask.clone();
        if let Some(buf) = self.active_drawable_buffer_mut() {
            if let Some(ref mask) = mask_clone {
                if has_selection(Some(mask)) {
                    for y in 0..buf.height as i32 {
                        for x in 0..buf.width as i32 {
                            if mask.get(x, y) > 0 {
                                buf.set_pixel(x, y, ColorRgba::TRANSPARENT);
                            }
                        }
                    }
                } else {
                    buf.clear();
                }
            } else {
                buf.clear();
            }
            self.record_macro_event(ActionMacroEvent::ClearLayer);
            self.composite_dirty = true;
        }
    }

    // -------------------------------------------------------------------------
    // Brushes
    // -------------------------------------------------------------------------

    pub fn active_brush(&self) -> BrushPreset {
        self.brushes
            .iter()
            .find(|b| b.id == self.active_brush_id)
            .cloned()
            .unwrap_or_default()
    }

    pub fn active_brush_mut(&mut self) -> Option<&mut BrushPreset> {
        let id = self.active_brush_id.clone();
        self.brushes.iter_mut().find(|b| b.id == id)
    }

    pub fn select_brush(&mut self, id: &str) {
        if self.active_brush_id != id && self.brushes.iter().any(|b| b.id == id) {
            self.last_brush_id = Some(self.active_brush_id.clone());
            self.active_brush_id = id.to_string();
        }
    }

    pub fn toggle_last_brush(&mut self) {
        if let Some(prev) = self.last_brush_id.clone() {
            self.select_brush(&prev);
            self.show_toast("Switched to last brush");
        }
    }

    pub fn create_custom_brush(&mut self, base_type: BrushBaseType, name: &str) -> BrushPreset {
        let src = self.active_brush();
        let mut custom = create_diy_brush(base_type, name, Some(&src));
        // Ensure unique ID
        let mut suffix = 1usize;
        let base_id = custom.id.clone();
        while self.brushes.iter().any(|b| b.id == custom.id) {
            custom.id = format!("{base_id}-{suffix}");
            suffix += 1;
        }
        let id = custom.id.clone();
        self.brushes.push(custom.clone());
        self.select_brush(&id);
        self.show_toast(format!("Created brush '{}'", custom.name));
        custom
    }

    pub fn import_brush_pack_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("SketchForge Brush Pack", &["json", "sfbrushes"])
            .pick_file()
        {
            match fs::read_to_string(&path).and_then(|s| {
                parse_brush_pack(&s)
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
            }) {
                Ok(imported) => {
                    let count = imported.len();
                    for b in imported {
                        if let Some(existing) = self.brushes.iter_mut().find(|x| x.id == b.id) {
                            *existing = b;
                        } else {
                            self.brushes.push(b);
                        }
                    }
                    self.show_toast(format!("Imported {count} brushes"));
                }
                Err(e) => self.show_toast(format!("Brush import failed: {e}")),
            }
        }
    }

    pub fn export_brush_pack_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name("sketchforge-brushes.sfbrushes.json")
            .add_filter("SketchForge Brush Pack", &["json"])
            .save_file()
        {
            let custom: Vec<BrushPreset> = self
                .brushes
                .iter()
                .filter(|b| b.is_custom)
                .cloned()
                .collect();
            let list = if custom.is_empty() {
                &self.brushes
            } else {
                &custom
            };
            match serialize_brush_pack(list, "SketchForge Brush Pack") {
                Ok(json) => match fs::write(&path, json) {
                    Ok(()) => self.show_toast(format!("Exported {} brushes", list.len())),
                    Err(e) => self.show_toast(format!("Export failed: {e}")),
                },
                Err(e) => self.show_toast(format!("Export failed: {e}")),
            }
        }
    }

    // -------------------------------------------------------------------------
    // Colors
    // -------------------------------------------------------------------------

    pub fn set_active_color(&mut self, color: ColorRgba) {
        self.active_color = color;
        self.doc.active_color = color;
        self.transparent_color = false;
        if self.color_history.first().copied() != Some(color) {
            self.color_history.retain(|&c| c != color);
            self.color_history.insert(0, color);
            self.color_history.truncate(24);
        }
    }

    pub fn pick_color_at(&mut self, x: i32, y: i32) -> ColorRgba {
        self.rebuild_composite();
        let c = self.composite.get_pixel(x, y);
        self.set_active_color(c);
        c
    }

    pub fn load_reference_image_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter(
                "Images",
                &["png", "jpg", "jpeg", "bmp", "gif", "tiff", "tif"],
            )
            .pick_file()
        {
            match fs::read(&path)
                .map_err(|e| e.to_string())
                .and_then(|bytes| decode_image_bytes(&bytes))
            {
                Ok(buf) => {
                    self.extracted_colors = extract_palette_from_buffer(&buf, 8);
                    self.reference_image = Some(buf);
                    self.show_toast("Loaded reference image & extracted palette");
                }
                Err(e) => self.show_toast(format!("Reference load failed: {e}")),
            }
        }
    }

    // -------------------------------------------------------------------------
    // Layers
    // -------------------------------------------------------------------------

    pub fn add_raster_layer(&mut self, name: Option<&str>) {
        self.push_undo();
        let id = self.next_layer_id("layer");
        let label = name
            .map(str::to_string)
            .unwrap_or_else(|| format!("Layer {}", self.doc.layers.len() + 1));
        let node = LayerNode {
            id: id.clone(),
            name: label,
            kind: LayerKind::Raster,
            buffer: Some(PixelBuffer::new(self.doc.width, self.doc.height)),
            ..Default::default()
        };
        let insert_at = self
            .active_layer_index()
            .map(|i| i + 1)
            .unwrap_or(self.doc.layers.len());
        self.doc.layers.insert(insert_at, node);
        self.doc.active_layer_id = Some(id);
        self.composite_dirty = true;
    }

    /// Creates a dedicated functional Blending Layer pre-configured with a BlendMode,
    /// opacity, and optional clipping mask to the layer below.
    pub fn add_blending_layer(
        &mut self,
        name: Option<&str>,
        mode: BlendMode,
        opacity: f32,
        clipped: bool,
    ) {
        self.push_undo();
        let id = self.next_layer_id("blend");
        let label = name
            .map(str::to_string)
            .unwrap_or_else(|| format!("{} Layer", mode.display_name()));
        let color_label = match mode {
            BlendMode::Multiply | BlendMode::Darken | BlendMode::ColorBurn | BlendMode::LinearBurn => {
                crate::types::LayerColorLabel::Purple
            }
            BlendMode::Glow | BlendMode::SoftGlow | BlendMode::Add | BlendMode::Screen | BlendMode::ColorDodge | BlendMode::Lighten => {
                crate::types::LayerColorLabel::Yellow
            }
            BlendMode::Overlay | BlendMode::SoftLight | BlendMode::HardLight | BlendMode::VividLight | BlendMode::LinearLight | BlendMode::PinLight | BlendMode::HardMix => {
                crate::types::LayerColorLabel::Orange
            }
            BlendMode::Color | BlendMode::Hue | BlendMode::Saturation | BlendMode::Luminosity => {
                crate::types::LayerColorLabel::Blue
            }
            _ => crate::types::LayerColorLabel::Green,
        };
        let node = LayerNode {
            id: id.clone(),
            name: label.clone(),
            kind: LayerKind::Raster,
            blend_mode: mode,
            opacity: opacity.clamp(0.0, 1.0),
            clipping_mask: clipped,
            color_label,
            buffer: Some(PixelBuffer::new(self.doc.width, self.doc.height)),
            ..Default::default()
        };
        let insert_at = self
            .active_layer_index()
            .map(|i| i + 1)
            .unwrap_or(self.doc.layers.len());
        self.doc.layers.insert(insert_at, node);
        self.doc.active_layer_id = Some(id);
        self.composite_dirty = true;
        self.show_toast(format!("Added {} blending layer", mode.display_name()));
    }

    pub fn add_layer_group(&mut self, name: Option<&str>) {
        self.push_undo();
        let id = self.next_layer_id("group");
        let label = name
            .map(str::to_string)
            .unwrap_or_else(|| format!("Group {}", self.doc.layers.len() + 1));
        let node = LayerNode {
            id: id.clone(),
            name: label,
            kind: LayerKind::Group,
            buffer: None,
            ..Default::default()
        };
        self.doc.layers.push(node);
        self.doc.active_layer_id = Some(id);
        self.composite_dirty = true;
    }

    pub fn add_text_layer(&mut self, text_data: TextLayerData) {
        self.push_undo();
        let id = self.next_layer_id("text");
        let title = if text_data.text.trim().is_empty() {
            "Text Layer".to_string()
        } else {
            let trimmed = text_data.text.trim();
            let preview: String = trimmed.chars().take(18).collect();
            format!("T: {preview}")
        };
        let node = LayerNode {
            id: id.clone(),
            name: title,
            kind: LayerKind::Text,
            text_data: Some(text_data),
            ..Default::default()
        };
        self.doc.layers.push(node);
        self.doc.active_layer_id = Some(id);
        self.composite_dirty = true;
        self.show_toast("Added text layer");
    }

    pub fn add_fx_layer(&mut self, name: impl Into<String>, fx: FxLayerData) {
        self.push_undo();
        let id = self.next_layer_id("fx");
        let title = name.into();
        let node = LayerNode {
            id: id.clone(),
            name: title.clone(),
            kind: LayerKind::Effect,
            fx_data: Some(fx),
            ..Default::default()
        };
        let insert_at = self
            .active_layer_index()
            .map(|i| i + 1)
            .unwrap_or(self.doc.layers.len());
        self.doc.layers.insert(insert_at, node);
        self.doc.active_layer_id = Some(id);
        self.composite_dirty = true;
        self.show_toast(format!("Added FX Layer: {title}"));
    }

    pub fn rasterize_active_fx_layer(&mut self) -> bool {
        let Some(idx) = self.active_layer_index() else {
            return false;
        };
        if let Some(baked) = rasterize_fx_layer(
            &self.doc.layers,
            idx,
            self.doc.width,
            self.doc.height,
            self.doc.background_color,
            self.doc.background_visible,
            self.flipbook.current_frame,
        ) {
            self.push_undo();
            self.doc.layers[idx] = baked;
            self.composite_dirty = true;
            self.show_toast("Rasterized FX layer");
            true
        } else {
            false
        }
    }

    pub fn duplicate_layer(&mut self, idx: usize) {
        if idx >= self.doc.layers.len() {
            return;
        }
        self.push_undo();
        let mut copy = self.doc.layers[idx].clone();
        let id = self.next_layer_id("layer");
        copy.id = id.clone();
        copy.name = format!("{} Copy", copy.name);
        self.doc.layers.insert(idx + 1, copy);
        self.doc.active_layer_id = Some(id);
        self.composite_dirty = true;
    }

    pub fn delete_layer(&mut self, idx: usize) {
        if idx >= self.doc.layers.len() || self.doc.layers.len() <= 1 {
            return;
        }
        self.push_undo();
        self.doc.layers.remove(idx);
        let new_idx = idx.min(self.doc.layers.len() - 1);
        self.doc.active_layer_id = self.doc.layers.get(new_idx).map(|l| l.id.clone());
        self.composite_dirty = true;
    }

    pub fn select_layer(&mut self, id: &str) {
        if self.doc.layers.iter().any(|l| l.id == id) {
            self.doc.active_layer_id = Some(id.to_string());
        }
    }

    pub fn reorder_layer(&mut self, from: usize, to: usize) {
        if from >= self.doc.layers.len() || to >= self.doc.layers.len() || from == to {
            return;
        }
        self.push_undo();
        let item = self.doc.layers.remove(from);
        self.doc.layers.insert(to, item);
        self.composite_dirty = true;
    }

    pub fn merge_down(&mut self) -> bool {
        let Some(idx) = self.active_layer_index() else {
            return false;
        };
        if idx == 0 {
            return false;
        }
        self.push_undo();
        let ok = merge_layer_down(
            &mut self.doc.layers,
            idx,
            self.doc.width,
            self.doc.height,
            self.flipbook.current_frame,
        );
        if ok {
            self.doc.active_layer_id = self.doc.layers.get(idx - 1).map(|l| l.id.clone());
            self.composite_dirty = true;
            self.show_toast("Merged layer down");
        }
        ok
    }

    pub fn flatten_all(&mut self) {
        self.push_undo();
        let flat = flatten_layers(
            &self.doc.layers,
            self.doc.width,
            self.doc.height,
            self.doc.background_color,
            self.doc.background_visible,
            self.flipbook.current_frame,
        );
        let id = flat.id.clone();
        self.doc.layers = vec![flat];
        self.doc.active_layer_id = Some(id);
        self.composite_dirty = true;
        self.show_toast("Flattened all layers");
    }

    pub fn import_image_as_layer_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter(
                "Images",
                &["png", "jpg", "jpeg", "bmp", "gif", "tiff", "tif", "psd"],
            )
            .add_filter("All Files", &["*"])
            .pick_file()
        {
            self.import_image_as_layer_from_path(&path);
        }
    }

    pub fn import_image_as_layer_from_path(&mut self, path: &Path) -> bool {
        let bytes = match fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                self.show_toast(format!("Failed to read image: {e}"));
                return false;
            }
        };
        let img = match decode_image_bytes(&bytes) {
            Ok(b) => b,
            Err(e) => {
                self.show_toast(format!("Failed to decode image: {e}"));
                return false;
            }
        };
        self.clear_interactive_sessions();
        self.preview_adjust_params = None;
        if self.flipbook.enabled {
            self.flipbook.enabled = false;
        }
        self.push_undo();
        let w = self.doc.width;
        let h = self.doc.height;
        let fitted = if img.width == w && img.height == h {
            img
        } else {
            // Fit centered inside canvas while preserving aspect ratio if larger than canvas
            let scale = (w as f32 / img.width.max(1) as f32)
                .min(h as f32 / img.height.max(1) as f32)
                .min(1.0);
            let rw = ((img.width as f32 * scale).round() as u32).max(1);
            let rh = ((img.height as f32 * scale).round() as u32).max(1);
            let resized = if rw == img.width && rh == img.height {
                img
            } else {
                img.resample(rw, rh, ResampleFilter::Bilinear)
            };
            let mut canvas_buf = PixelBuffer::new(w, h);
            let ox = (w as i32 - rw as i32) / 2;
            let oy = (h as i32 - rh as i32) / 2;
            for y in 0..rh as i32 {
                for x in 0..rw as i32 {
                    canvas_buf.set_pixel(ox + x, oy + y, resized.get_pixel(x, y));
                }
            }
            canvas_buf
        };

        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Imported Image")
            .to_string();
        let id = self.next_layer_id("img");
        let node = LayerNode {
            id: id.clone(),
            name: name.clone(),
            kind: LayerKind::Raster,
            visible: true,
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            buffer: Some(fitted),
            ..Default::default()
        };
        self.doc.layers.push(node);
        self.doc.active_layer_id = Some(id);
        self.composite_dirty = true;
        self.rebuild_composite();
        self.composite_dirty = true; // ensure GPU texture re-uploads on next viewport pass
        self.show_toast(format!("Added image layer '{name}'"));
        true
    }

    // -------------------------------------------------------------------------
    // Canvas & Image Operations
    // -------------------------------------------------------------------------

    pub fn new_document(&mut self, name: &str, width: u32, height: u32, bg: ColorRgba) {
        self.doc = Self::make_blank_document(name, width, height, bg);
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.selection_mask = None;
        self.guides = create_default_guide_config(self.doc.width, self.doc.height);
        self.symmetry = SymmetryConfig::default();
        self.flipbook = FlipBookState::default();
        self.current_file_path = None;
        self.clear_interactive_sessions();
        self.composite_dirty = true;
        self.needs_initial_fit = true;
        self.show_toast(format!("New canvas {}x{}", self.doc.width, self.doc.height));
    }

    pub fn resize_canvas(&mut self, new_w: u32, new_h: u32, anchor_x: f32, anchor_y: f32) {
        let w = new_w.clamp(1, 8192);
        let h = new_h.clamp(1, 8192);
        self.push_undo();
        self.doc.width = w;
        self.doc.height = h;
        let resize = |buf: &PixelBuffer| buf.resize_canvas(w, h, anchor_x, anchor_y);
        map_layer_tree_buffers(&mut self.doc.layers, &resize);
        map_flipbook_buffers(&mut self.flipbook, &resize);
        self.selection_mask = None;
        self.guides = create_default_guide_config(w, h);
        self.composite_dirty = true;
        self.show_toast(format!("Resized canvas to {w}x{h}"));
    }

    pub fn resize_image(&mut self, new_w: u32, new_h: u32, filter: ResampleFilter) {
        let w = new_w.clamp(1, 8192);
        let h = new_h.clamp(1, 8192);
        self.push_undo();
        self.doc.width = w;
        self.doc.height = h;
        let resample = |buf: &PixelBuffer| buf.resample(w, h, filter);
        map_layer_tree_buffers(&mut self.doc.layers, &resample);
        map_flipbook_buffers(&mut self.flipbook, &resample);
        self.selection_mask = None;
        self.guides = create_default_guide_config(w, h);
        self.composite_dirty = true;
        self.show_toast(format!("Resized image to {w}x{h}"));
    }

    pub fn crop_document(&mut self, x: i32, y: i32, w: i32, h: i32) {
        let cw = w.max(1);
        let ch = h.max(1);
        self.push_undo();
        self.doc.width = cw as u32;
        self.doc.height = ch as u32;
        let crop = |buf: &PixelBuffer| buf.crop(x, y, cw, ch);
        map_layer_tree_buffers(&mut self.doc.layers, &crop);
        map_flipbook_buffers(&mut self.flipbook, &crop);
        self.selection_mask = None;
        self.guides = create_default_guide_config(self.doc.width, self.doc.height);
        self.composite_dirty = true;
        self.show_toast(format!("Cropped to {cw}x{ch}"));
    }

    pub fn crop_to_selection(&mut self) -> bool {
        if let Some(ref mask) = self.selection_mask {
            if let Some(b) = get_selection_bounds(mask) {
                self.crop_document(b.x, b.y, b.width, b.height);
                return true;
            }
        }
        false
    }

    pub fn save_current_selection(&mut self) {
        let Some(mask) = self.selection_mask.clone() else {
            self.show_toast("Select an area before saving a selection");
            return;
        };
        if mask.width != self.doc.width || mask.height != self.doc.height {
            self.show_toast("Selection size does not match the current canvas");
            return;
        }
        let name = format!("Selection {}", self.doc.saved_selections.len() + 1);
        self.doc.saved_selections.push(SavedSelection { name: name.clone(), mask });
        self.doc.dirty = true;
        self.show_toast(format!("Saved {name} to this project"));
    }

    pub fn restore_saved_selection(&mut self, index: usize) -> bool {
        let Some(saved) = self.doc.saved_selections.get(index) else {
            return false;
        };
        if saved.mask.width != self.doc.width
            || saved.mask.height != self.doc.height
            || saved.mask.data.len() != (saved.mask.width as usize).saturating_mul(saved.mask.height as usize)
        {
            self.show_toast("Saved selection dimensions no longer match this canvas");
            return false;
        }
        self.selection_mask = Some(saved.mask.clone());
        self.composite_dirty = true;
        self.show_toast(format!("Loaded {}", saved.name));
        true
    }

    pub fn delete_saved_selection(&mut self, index: usize) -> bool {
        if index >= self.doc.saved_selections.len() {
            return false;
        }
        let deleted = self.doc.saved_selections.remove(index);
        self.doc.dirty = true;
        self.show_toast(format!("Deleted {}", deleted.name));
        true
    }

    pub fn rotate_document_90(&mut self, clockwise: bool) {
        self.push_undo();
        let old_w = self.doc.width;
        self.doc.width = self.doc.height;
        self.doc.height = old_w;
        let rotate = |buf: &PixelBuffer| buf.rotate90(clockwise);
        map_layer_tree_buffers(&mut self.doc.layers, &rotate);
        map_flipbook_buffers(&mut self.flipbook, &rotate);
        self.selection_mask = None;
        self.guides = create_default_guide_config(self.doc.width, self.doc.height);
        self.record_macro_event(if clockwise {
            ActionMacroEvent::Rotate90Cw
        } else {
            ActionMacroEvent::Rotate90Ccw
        });
        self.composite_dirty = true;
        self.show_toast(if clockwise {
            "Rotated 90° CW"
        } else {
            "Rotated 90° CCW"
        });
    }

    pub fn flip_document(&mut self, horizontal: bool) {
        self.push_undo();
        for layer in &mut self.doc.layers {
            if let Some(ref buf) = layer.buffer {
                layer.buffer = Some(buf.flip(horizontal));
            }
            if let Some(ref m) = layer.mask {
                layer.mask = Some(m.flip(horizontal));
            }
        }
        self.record_macro_event(if horizontal {
            ActionMacroEvent::FlipHorizontal
        } else {
            ActionMacroEvent::FlipVertical
        });
        self.composite_dirty = true;
        self.show_toast(if horizontal {
            "Flipped canvas horizontally"
        } else {
            "Flipped canvas vertically"
        });
    }

    pub fn flip_active_layer(&mut self, horizontal: bool) {
        self.push_undo();
        if let Some(buf) = self.active_drawable_buffer_mut() {
            *buf = buf.flip(horizontal);
            self.record_macro_event(if horizontal {
                ActionMacroEvent::FlipHorizontal
            } else {
                ActionMacroEvent::FlipVertical
            });
            self.composite_dirty = true;
        }
    }

    pub fn apply_adjustments(&mut self, params: &ImageAdjustParams) {
        self.push_undo();
        let mask_clone = self.selection_mask.clone();
        if let Some(buf) = self.active_drawable_buffer_mut() {
            let adjusted = apply_image_adjustments(buf, params, mask_clone.as_ref());
            *buf = adjusted;
            self.record_macro_event(ActionMacroEvent::ImageAdjust(params.clone()));
            self.composite_dirty = true;
            self.show_toast("Applied image adjustments");
        }
        self.preview_adjust_params = None;
    }

    // -------------------------------------------------------------------------
    // Interactive Sessions (Transform / Warp / Crop / Gradient)
    // -------------------------------------------------------------------------

    pub fn clear_interactive_sessions(&mut self) {
        self.transform_tool = None;
        self.warp_tool = None;
        self.crop_tool = None;
        self.gradient_tool = None;
        self.preview_adjust_params = None;
    }

    pub fn begin_transform_session(&mut self) {
        self.clear_interactive_sessions();
        if let Some(buf) = self.active_drawable_buffer_mut().map(|b| b.clone()) {
            self.transform_tool = Some(TransformToolSession {
                source_buffer: buf,
                dx: 0.0,
                dy: 0.0,
                scale_x: 1.0,
                scale_y: 1.0,
                rotation_rad: 0.0,
                flip_x: false,
                flip_y: false,
                active_handle: None,
            });
            self.active_tool = ToolId::Transform;
        }
    }

    pub fn commit_transform_session(&mut self) {
        let Some(sess) = self.transform_tool.take() else {
            return;
        };
        self.push_undo();
        let w = self.doc.width;
        let h = self.doc.height;
        let transformed = transform_pixel_buffer(
            &sess.source_buffer,
            sess.dx,
            sess.dy,
            sess.scale_x,
            sess.scale_y,
            sess.rotation_rad,
            sess.flip_x,
            sess.flip_y,
            w,
            h,
        );
        if let Some(buf) = self.active_drawable_buffer_mut() {
            *buf = transformed;
            self.composite_dirty = true;
            self.show_toast("Applied Free Transform");
        }
    }

    pub fn begin_warp_session(&mut self) {
        self.clear_interactive_sessions();
        let w = self.doc.width as f32;
        let h = self.doc.height as f32;
        if let Some(buf) = self.active_drawable_buffer_mut().map(|b| b.clone()) {
            self.warp_tool = Some(WarpToolSession {
                source_buffer: buf,
                quad: [
                    Point2D::new(0.0, 0.0),
                    Point2D::new(w, 0.0),
                    Point2D::new(w, h),
                    Point2D::new(0.0, h),
                ],
                active_corner: None,
            });
            self.active_tool = ToolId::Transform;
        }
    }

    pub fn commit_warp_session(&mut self) {
        let Some(sess) = self.warp_tool.take() else {
            return;
        };
        self.push_undo();
        let w = self.doc.width;
        let h = self.doc.height;
        let warped = warp_pixel_buffer_quad(&sess.source_buffer, sess.quad, w, h);
        if let Some(buf) = self.active_drawable_buffer_mut() {
            *buf = warped;
            self.composite_dirty = true;
            self.show_toast("Applied Perspective Warp");
        }
    }

    pub fn begin_crop_session(&mut self) {
        self.clear_interactive_sessions();
        self.crop_tool = Some(CropToolSession {
            x: 0,
            y: 0,
            width: self.doc.width as i32,
            height: self.doc.height as i32,
            active_handle: None,
        });
        self.active_tool = ToolId::Crop;
    }

    pub fn commit_crop_session(&mut self) {
        let Some(sess) = self.crop_tool.take() else {
            return;
        };
        self.crop_document(sess.x, sess.y, sess.width, sess.height);
    }

    pub fn commit_gradient_session(&mut self) {
        let Some(sess) = self.gradient_tool.take() else {
            return;
        };
        self.push_undo();
        let preserve_alpha = self.active_layer_preserve_alpha();
        let mask = self.selection_mask.clone();
        let stops = self.active_gradient_stops.clone();
        if let Some(buf) = self.active_drawable_buffer_mut() {
            apply_gradient_fill(
                buf,
                sess.radial,
                sess.start,
                sess.end,
                &stops,
                1.0,
                preserve_alpha,
                mask.as_ref(),
            );
            self.composite_dirty = true;
            self.show_toast("Applied gradient");
        }
    }

    // -------------------------------------------------------------------------
    // FlipBook 2D Animation
    // -------------------------------------------------------------------------

    pub fn start_new_flipbook(&mut self, fps: u32, frames: usize) {
        self.flipbook = create_flipbook(self.doc.width, self.doc.height, fps, frames);
        self.flipbook.enabled = true;
        self.panels.flipbook = true;
        self.is_playing_flipbook = false;
        self.composite_dirty = true;
        self.show_toast(format!("Started FlipBook ({fps} FPS, {frames} frames)"));
    }

    pub fn toggle_flipbook(&mut self) {
        self.flipbook.enabled = !self.flipbook.enabled;
        if self.flipbook.enabled {
            if self.flipbook.frames.is_empty() {
                self.flipbook = create_flipbook(self.doc.width, self.doc.height, 24, 1);
                self.flipbook.enabled = true;
            }
            self.panels.flipbook = true;
        } else {
            self.is_playing_flipbook = false;
        }
        self.composite_dirty = true;
    }

    pub fn set_flipbook_frame(&mut self, index: usize) {
        if !self.flipbook.frames.is_empty() {
            self.flipbook.current_frame = index.min(self.flipbook.frames.len() - 1);
            self.composite_dirty = true;
        }
    }

    pub fn add_frame(&mut self) {
        self.push_undo();
        let cur = self.flipbook.current_frame;
        if let Ok(idx) = add_flipbook_frame(
            &mut self.flipbook,
            self.doc.width,
            self.doc.height,
            Some(cur),
        ) {
            self.flipbook.current_frame = idx;
            self.composite_dirty = true;
        }
    }

    pub fn duplicate_frame(&mut self) {
        self.push_undo();
        let cur = self.flipbook.current_frame;
        if let Ok(idx) = duplicate_flipbook_frame(&mut self.flipbook, cur) {
            self.flipbook.current_frame = idx;
            self.composite_dirty = true;
        }
    }

    pub fn delete_frame(&mut self) {
        if self.flipbook.frames.len() <= 1 {
            return;
        }
        self.push_undo();
        let cur = self.flipbook.current_frame;
        if delete_flipbook_frame(&mut self.flipbook, cur).is_ok() {
            self.composite_dirty = true;
        }
    }

    pub fn reorder_frame(&mut self, from: usize, to: usize) {
        self.push_undo();
        if reorder_flipbook_frame(&mut self.flipbook, from, to).is_ok() {
            self.composite_dirty = true;
        }
    }

    pub fn tick_flipbook_playback(&mut self) {
        if !self.flipbook.enabled || !self.is_playing_flipbook || self.flipbook.frames.is_empty() {
            return;
        }
        let mut changed = false;
        loop {
            let frame_dur = frame_duration(&self.flipbook, self.flipbook.current_frame);
            if self.last_frame_time.elapsed() < frame_dur {
                break;
            }
            self.last_frame_time += frame_dur;
            let last = self.flipbook.frames.len() - 1;
            if self.flipbook.playback_reverse {
                if self.flipbook.current_frame > 0 {
                    self.flipbook.current_frame -= 1;
                } else if self.flipbook.ping_pong_playback && last > 0 {
                    self.flipbook.playback_reverse = false;
                    self.flipbook.current_frame = 1;
                } else if self.flipbook.loop_playback {
                    self.flipbook.current_frame = last;
                } else {
                    self.is_playing_flipbook = false;
                    changed = true;
                    break;
                }
            } else if self.flipbook.current_frame < last {
                self.flipbook.current_frame += 1;
            } else if self.flipbook.ping_pong_playback && last > 0 {
                self.flipbook.playback_reverse = true;
                self.flipbook.current_frame = last - 1;
            } else if self.flipbook.loop_playback {
                self.flipbook.current_frame = 0;
            } else {
                self.is_playing_flipbook = false;
                changed = true;
                break;
            }
            changed = true;
        }
        if changed {
            self.composite_dirty = true;
        }
    }

    pub fn import_images_as_frames_dialog(&mut self) {
        if let Some(paths) = rfd::FileDialog::new()
            .add_filter(
                "Images",
                &["png", "jpg", "jpeg", "bmp", "gif", "tiff", "tif"],
            )
            .pick_files()
        {
            self.push_undo();
            let mut imported = 0usize;
            for path in paths {
                if let Ok(bytes) = fs::read(&path) {
                    if let Ok(buf) = decode_image_bytes(&bytes) {
                        let resized = if buf.width == self.doc.width
                            && buf.height == self.doc.height
                        {
                            buf
                        } else {
                            buf.resample(self.doc.width, self.doc.height, ResampleFilter::Bilinear)
                        };
                        if let Ok(idx) = add_flipbook_frame(
                            &mut self.flipbook,
                            self.doc.width,
                            self.doc.height,
                            None,
                        ) {
                            if let Some(frame) = self.flipbook.frames.get_mut(idx) {
                                frame.foreground = Some(resized);
                                imported += 1;
                            }
                        }
                    }
                }
            }
            if imported > 0 {
                self.flipbook.enabled = true;
                self.panels.flipbook = true;
                self.composite_dirty = true;
                self.show_toast(format!("Imported {imported} FlipBook frames"));
            }
        }
    }

    pub fn export_flipbook_gif_dialog(&mut self) {
        if self.flipbook.frames.is_empty() {
            return;
        }
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name("animation.gif")
            .add_filter("Animated GIF", &["gif"])
            .save_file()
        {
            let bytes = encode_flipbook_gif89a(
                &self.flipbook,
                self.doc.width,
                self.doc.height,
                self.doc.background_color,
                self.doc.background_visible,
            );
            match fs::write(&path, bytes) {
                Ok(()) => self.show_toast("Exported FlipBook GIF"),
                Err(e) => self.show_toast(format!("GIF export failed: {e}")),
            }
        }
    }

    pub fn export_flipbook_png_seq_dialog(&mut self) {
        if self.flipbook.frames.is_empty() {
            return;
        }
        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
            let prev_onion = self.flipbook.onion_skin_enabled;
            self.flipbook.onion_skin_enabled = false;
            let mut ok_count = 0usize;
            for i in 0..self.flipbook.frames.len() {
                let frame_buf = composite_flipbook_frame(
                    &self.flipbook,
                    i,
                    self.doc.width,
                    self.doc.height,
                    self.doc.background_color,
                    self.doc.background_visible,
                );
                if let Ok(png) = encode_png(&frame_buf) {
                    let out_path = dir.join(format!("frame_{:04}.png", i + 1));
                    if fs::write(out_path, png).is_ok() {
                        ok_count += 1;
                    }
                }
            }
            self.flipbook.onion_skin_enabled = prev_onion;
            self.show_toast(format!("Exported {ok_count} PNG frames"));
        }
    }

    pub fn export_flipbook_skba_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name("animation.skba.json")
            .add_filter("SketchForge FlipBook", &["skba", "json"])
            .save_file()
        {
            match serialize_flipbook_skba(&self.flipbook) {
                Ok(json) => match fs::write(&path, json) {
                    Ok(()) => self.show_toast("Saved FlipBook .skba"),
                    Err(e) => self.show_toast(format!("Save failed: {e}")),
                },
                Err(e) => self.show_toast(format!("Serialize failed: {e}")),
            }
        }
    }

    // -------------------------------------------------------------------------
    // Native File I/O & Autosave / Recovery
    // -------------------------------------------------------------------------

    pub fn save_project_dialog(&mut self) {
        if let Some(path) = self.current_file_path.clone() {
            self.save_project_to_path(&path);
        } else {
            self.save_project_as_dialog();
        }
    }

    pub fn save_project_as_dialog(&mut self) {
        let default_name = ensure_sfb_filename(&self.doc.name);
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter("SketchForge Project", &["json", "sfb"])
            .save_file()
        {
            self.save_project_to_path(&path);
        }
    }

    /// Save a named recovery point without changing the active project's Save destination.
    pub fn save_snapshot_dialog(&mut self) {
        let snapshot_dir = default_autosave_dir().join("Snapshots");
        if let Err(error) = fs::create_dir_all(&snapshot_dir) {
            self.show_toast(format!("Snapshot folder unavailable: {error}"));
            return;
        }
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let stem = ensure_sfb_filename(&self.doc.name);
        let default_name = format!("{}-snapshot-{timestamp}.sfb", stem.trim_end_matches(".sfb"));
        let Some(path) = rfd::FileDialog::new()
            .set_directory(&snapshot_dir)
            .set_file_name(&default_name)
            .add_filter("SketchForge Snapshot", &["sfb"])
            .save_file()
        else {
            return;
        };

        let mut snapshot = self.doc.clone();
        if self.flipbook.enabled {
            snapshot.flipbook = Some(self.flipbook.clone());
        }
        match serialize_project_sfb(&snapshot)
            .map_err(|error| error.to_string())
            .and_then(|json| fs::write(&path, json).map_err(|error| error.to_string()))
        {
            Ok(()) => self.show_toast(format!("Saved snapshot {}", path.display())),
            Err(error) => self.show_toast(format!("Snapshot save failed: {error}")),
        }
    }

    pub fn restore_snapshot_dialog(&mut self) {
        let snapshot_dir = default_autosave_dir().join("Snapshots");
        if let Some(path) = rfd::FileDialog::new()
            .set_directory(snapshot_dir)
            .add_filter("SketchForge Snapshot", &["sfb", "json"])
            .pick_file()
        {
            self.open_file_path(&path);
        }
    }

    pub fn validate_document(&self) -> Vec<String> {
        validate_document_structure(&self.doc, Some(&self.flipbook))
    }

    pub fn validate_document_and_toast(&mut self) {
        let issues = self.validate_document();
        if issues.is_empty() {
            self.show_toast("Document validation passed");
        } else {
            let summary = issues
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join("; ");
            let remainder = issues.len().saturating_sub(3);
            let suffix = if remainder > 0 {
                format!("; and {remainder} more")
            } else {
                String::new()
            };
            self.show_toast(format!("{} issue(s): {summary}{suffix}", issues.len()));
        }
    }

    fn save_project_to_path(&mut self, path: &Path) {
        let mut to_save = self.doc.clone();
        if self.flipbook.enabled {
            to_save.flipbook = Some(self.flipbook.clone());
        }
        match serialize_project_sfb(&to_save) {
            Ok(json) => match fs::write(path, json) {
                Ok(()) => {
                    self.current_file_path = Some(path.to_path_buf());
                    self.doc.dirty = false;
                    let _ = clear_autosave_snapshot(None);
                    self.show_toast(format!(
                        "Saved {}",
                        path.file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("project")
                    ));
                }
                Err(e) => self.show_toast(format!("Save failed: {e}")),
            },
            Err(e) => self.show_toast(format!("Serialize failed: {e}")),
        }
    }

    pub fn open_file_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter(
                "SketchForge & Images",
                &[
                    "json", "sfb", "skba", "psd", "png", "jpg", "jpeg", "bmp", "gif", "tiff", "tif",
                ],
            )
            .pick_file()
        {
            self.open_file_path(&path);
        }
    }

    pub fn open_file_path(&mut self, path: &Path) -> bool {
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();

        if file_name.ends_with(".skba.json") || ext == "skba" {
            match fs::read_to_string(path)
                .map_err(|e| e.to_string())
                .and_then(|s| deserialize_flipbook_skba(&s))
            {
                Ok(fb) => {
                    self.flipbook = fb;
                    self.flipbook.enabled = true;
                    self.panels.flipbook = true;
                    self.composite_dirty = true;
                    self.show_toast("Opened FlipBook animation");
                    return true;
                }
                Err(e) => {
                    self.show_toast(format!("Open FlipBook failed: {e}"));
                    return false;
                }
            }
        }

        if file_name.ends_with(".sfb.json") || ext == "sfb" || ext == "json" {
            match fs::read_to_string(path)
                .map_err(|e| e.to_string())
                .and_then(|s| deserialize_project_sfb(&s))
            {
                Ok(doc) => {
                    if let Some(fb) = doc.flipbook.clone() {
                        self.flipbook = fb;
                    } else {
                        self.flipbook = FlipBookState::default();
                    }
                    self.guides = doc.guides.clone();
                    self.symmetry = doc.symmetry.clone();
                    self.doc = doc;
                    self.current_file_path = Some(path.to_path_buf());
                    self.undo_stack.clear();
                    self.redo_stack.clear();
                    self.selection_mask = None;
                    self.clear_interactive_sessions();
                    self.composite_dirty = true;
                    self.needs_initial_fit = true;
                    self.show_toast("Opened SketchForge project");
                    return true;
                }
                Err(e) => {
                    self.show_toast(format!("Open project failed: {e}"));
                    return false;
                }
            }
        }

        if ext == "psd" {
            match fs::read(path)
                .map_err(|e| e.to_string())
                .and_then(|bytes| decode_psd(&bytes))
            {
                Ok((w, h, layers)) => {
                    let name = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("PSD Document")
                        .to_string();
                    let active = layers.last().map(|l| l.id.clone());
                    self.doc = DocumentState {
                        id: "doc-psd".to_string(),
                        name,
                        width: w,
                        height: h,
                        layers,
                        active_layer_id: active,
                        ..Default::default()
                    };
                    self.flipbook = FlipBookState::default();
                    self.panels.flipbook = false;
                    self.current_file_path = None;
                    self.guides = create_default_guide_config(w, h);
                    self.undo_stack.clear();
                    self.redo_stack.clear();
                    self.selection_mask = None;
                    self.clear_interactive_sessions();
                    self.composite_dirty = true;
                    self.needs_initial_fit = true;
                    self.show_toast(format!("Opened PSD ({w}x{h})"));
                    return true;
                }
                Err(e) => {
                    self.show_toast(format!("PSD open failed: {e}"));
                    return false;
                }
            }
        }

        // Raster image -> open as new document with image layer
        match fs::read(path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| decode_image_bytes(&bytes))
        {
            Ok(buf) => {
                let name = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Image")
                    .to_string();
                let w = buf.width;
                let h = buf.height;
                let layer = LayerNode {
                    id: "layer-1".to_string(),
                    name: name.clone(),
                    kind: LayerKind::Raster,
                    buffer: Some(buf),
                    ..Default::default()
                };
                self.doc = DocumentState {
                    id: "doc-img".to_string(),
                    name,
                    width: w,
                    height: h,
                    layers: vec![layer],
                    active_layer_id: Some("layer-1".to_string()),
                    ..Default::default()
                };
                self.flipbook = FlipBookState::default();
                self.panels.flipbook = false;
                self.current_file_path = None;
                self.guides = create_default_guide_config(w, h);
                self.undo_stack.clear();
                self.redo_stack.clear();
                self.selection_mask = None;
                self.clear_interactive_sessions();
                self.composite_dirty = true;
                self.needs_initial_fit = true;
                self.show_toast(format!("Opened image ({w}x{h})"));
                true
            }
            Err(e) => {
                self.show_toast(format!("Open failed: {e}"));
                false
            }
        }
    }

    pub fn export_image_dialog(&mut self, format: &str) {
        self.rebuild_composite();
        let ext = format.to_ascii_lowercase();
        let default_name = format!(
            "{}.{}",
            self.doc.name,
            if ext == "sfb" { "sfb.json" } else { &ext }
        );
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name(&default_name)
            .add_filter(&ext.to_ascii_uppercase(), &[ext.as_str()])
            .save_file()
        {
            let res: Result<Vec<u8>, String> = match ext.as_str() {
                "png" => encode_png(&self.composite),
                "jpg" | "jpeg" => encode_jpeg(&self.composite, 92),
                "bmp" => encode_bmp(&self.composite),
                "tiff" | "tif" => encode_tiff_rgba(&self.composite),
                "psd" => encode_psd_layered(&self.doc.layers, self.doc.width, self.doc.height),
                "sfb" => serialize_project_sfb(&self.doc).map(|s| s.into_bytes()),
                _ => encode_png(&self.composite),
            };
            match res.and_then(|bytes| fs::write(&path, bytes).map_err(|e| e.to_string())) {
                Ok(()) => self.show_toast(format!("Exported {}", ext.to_ascii_uppercase())),
                Err(e) => self.show_toast(format!("Export failed: {e}")),
            }
        }
    }

    pub fn autosave_check_and_tick(&mut self) -> Option<Duration> {
        if !self.doc.dirty {
            return None;
        }
        let interval = Duration::from_millis(self.preferences.auto_save_interval_ms.max(500));
        let elapsed = self.last_autosave_time.elapsed();
        if elapsed >= interval {
            self.last_autosave_time = Instant::now();
            let mut snap = self.doc.clone();
            if self.flipbook.enabled {
                snap.flipbook = Some(self.flipbook.clone());
            }
            if let Err(error) = save_autosave_snapshot(&snap, None) {
                self.show_toast(format!("Auto-save failed: {error}"));
            }
            Some(interval)
        } else {
            Some(
                interval
                    .saturating_sub(elapsed)
                    .max(Duration::from_millis(1)),
            )
        }
    }

    pub fn restore_recovery(&mut self) {
        if let Some(doc) = self.recovery_doc.take() {
            if let Some(fb) = doc.flipbook.clone() {
                self.flipbook = fb;
            }
            self.guides = doc.guides.clone();
            self.symmetry = doc.symmetry.clone();
            self.doc = doc;
            self.composite_dirty = true;
            self.needs_initial_fit = true;
            self.active_dialog = ActiveDialog::None;
            self.show_toast("Recovered autosaved session");
        }
    }

    pub fn dismiss_recovery(&mut self) {
        self.recovery_doc = None;
        let _ = clear_autosave_snapshot(None);
        if self.active_dialog == ActiveDialog::Recovery {
            self.active_dialog = ActiveDialog::None;
        }
    }

    pub fn export_preferences_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name("sketchforge-prefs.json")
            .add_filter("JSON", &["json"])
            .save_file()
        {
            match export_preferences_backup(&self.preferences)
                .and_then(|s| fs::write(&path, s).map_err(|e| e.to_string()))
            {
                Ok(()) => self.show_toast("Exported preferences"),
                Err(e) => self.show_toast(format!("Export failed: {e}")),
            }
        }
    }

    pub fn import_preferences_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("JSON", &["json"])
            .pick_file()
        {
            match fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|s| import_preferences_backup(&s))
            {
                Ok(prefs) => {
                    self.preferences = prefs;
                    self.show_toast("Imported preferences");
                }
                Err(e) => self.show_toast(format!("Import failed: {e}")),
            }
        }
    }

    pub fn reset_preferences(&mut self) {
        self.preferences = UserPreferences::default();
        self.stylus_calibration = StylusCalibration::default();
        self.show_toast("Reset preferences to defaults");
    }

    // -------------------------------------------------------------------------
    // Plugins
    // -------------------------------------------------------------------------

    pub fn reload_plugins(&mut self) {
        self.plugin_errors = self.plugins.reload_defaults();
        self.show_toast(format!("Loaded {} plugins", self.plugins.plugins.len()));
    }

    pub fn run_plugin(&mut self, id: &str) {
        self.push_undo();
        match self
            .plugins
            .execute_plugin(id, &mut self.doc, self.flipbook.current_frame)
        {
            Ok(summary) => {
                self.composite_dirty = true;
                self.show_toast(summary);
            }
            Err(e) => {
                self.show_toast(format!("Plugin error: {e}"));
            }
        }
    }

    // -------------------------------------------------------------------------
    // Action Macros
    // -------------------------------------------------------------------------

    pub fn start_macro_recording(&mut self) {
        self.is_recording_macro = true;
        self.active_macro.events.clear();
        self.show_toast("Recording macro...");
    }

    pub fn stop_macro_recording(&mut self) {
        self.is_recording_macro = false;
        self.show_toast(format!(
            "Stopped macro ({} actions)",
            self.active_macro.events.len()
        ));
    }

    pub fn record_macro_event(&mut self, ev: ActionMacroEvent) {
        if self.is_recording_macro {
            self.active_macro.events.push(ev);
        }
    }

    pub fn play_macro(&mut self, loops: u32) {
        let events = self.active_macro.events.clone();
        if events.is_empty() {
            self.show_toast("Macro is empty");
            return;
        }
        let was_rec = self.is_recording_macro;
        self.is_recording_macro = false;
        let count = loops.clamp(1, 50);
        for _ in 0..count {
            for ev in &events {
                match ev {
                    ActionMacroEvent::ClearLayer => self.clear_active_layer(),
                    ActionMacroEvent::FlipHorizontal => self.flip_active_layer(true),
                    ActionMacroEvent::FlipVertical => self.flip_active_layer(false),
                    ActionMacroEvent::Rotate90Cw => self.rotate_document_90(true),
                    ActionMacroEvent::Rotate90Ccw => self.rotate_document_90(false),
                    ActionMacroEvent::FillColor(c) => {
                        self.push_undo();
                        let pa = self.active_layer_preserve_alpha();
                        let mask = self.selection_mask.clone();
                        if let Some(buf) = self.active_drawable_buffer_mut() {
                            apply_solid_fill(buf, *c, 1.0, pa, mask.as_ref());
                            self.composite_dirty = true;
                        }
                    }
                    ActionMacroEvent::InvertColors => {
                        let p = ImageAdjustParams {
                            invert: true,
                            ..Default::default()
                        };
                        self.apply_adjustments(&p);
                    }
                    ActionMacroEvent::Desaturate => {
                        let p = ImageAdjustParams {
                            grayscale: true,
                            ..Default::default()
                        };
                        self.apply_adjustments(&p);
                    }
                    ActionMacroEvent::ImageAdjust(p) => self.apply_adjustments(p),
                    ActionMacroEvent::SetBlendMode(m) => {
                        if let Some(idx) = self.active_layer_index() {
                            if let Some(l) = self.doc.layers.get_mut(idx) {
                                l.blend_mode = *m;
                                self.composite_dirty = true;
                            }
                        }
                    }
                    ActionMacroEvent::SetLayerOpacity(op) => {
                        if let Some(idx) = self.active_layer_index() {
                            if let Some(l) = self.doc.layers.get_mut(idx) {
                                l.opacity = op.clamp(0.0, 1.0);
                                self.composite_dirty = true;
                            }
                        }
                    }
                }
            }
        }
        self.is_recording_macro = was_rec;
        self.show_toast(format!("Played macro x{count}"));
    }

    pub fn save_macro_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name("studio-macro.json")
            .add_filter("JSON", &["json"])
            .save_file()
        {
            match serialize_action_macro(&self.active_macro)
                .and_then(|s| fs::write(&path, s).map_err(|e| e.to_string()))
            {
                Ok(()) => self.show_toast("Saved macro"),
                Err(e) => self.show_toast(format!("Save macro failed: {e}")),
            }
        }
    }

    pub fn load_macro_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("JSON", &["json"])
            .pick_file()
        {
            match fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|s| parse_action_macro(&s))
            {
                Ok(mac) => {
                    self.active_macro = mac;
                    self.show_toast("Loaded macro");
                }
                Err(e) => self.show_toast(format!("Load macro failed: {e}")),
            }
        }
    }

    // -------------------------------------------------------------------------
    // Compositing & GPU Texture Upload
    // -------------------------------------------------------------------------

    pub fn rebuild_composite(&mut self) {
        if self.flipbook.enabled {
            self.composite = composite_flipbook_frame(
                &self.flipbook,
                self.flipbook.current_frame,
                self.doc.width,
                self.doc.height,
                self.doc.background_color,
                self.doc.background_visible,
            );
        } else {
            // If an interactive Transform/Warp or live ImageAdjust preview is active,
            // substitute the active layer's buffer during compositing without mutating the document.
            let active_idx = self.active_layer_index();
            let preview_buf = if let Some(ref tr) = self.transform_tool {
                Some(transform_pixel_buffer(
                    &tr.source_buffer,
                    tr.dx,
                    tr.dy,
                    tr.scale_x,
                    tr.scale_y,
                    tr.rotation_rad,
                    tr.flip_x,
                    tr.flip_y,
                    self.doc.width,
                    self.doc.height,
                ))
            } else if let Some(ref wp) = self.warp_tool {
                Some(warp_pixel_buffer_quad(
                    &wp.source_buffer,
                    wp.quad,
                    self.doc.width,
                    self.doc.height,
                ))
            } else if let Some(ref adj) = self.preview_adjust_params {
                active_idx
                    .and_then(|i| self.doc.layers.get(i))
                    .and_then(|l| l.buffer.as_ref())
                    .map(|b| apply_image_adjustments(b, adj, self.selection_mask.as_ref()))
            } else if let Some(ref rbg) = self.preview_remove_bg_params {
                active_idx
                    .and_then(|i| self.doc.layers.get(i))
                    .and_then(|l| l.buffer.as_ref())
                    .map(|b| remove_background(b, rbg))
            } else {
                None
            };

            if let (Some(idx), Some(pbuf)) = (active_idx, preview_buf) {
                let mut temp_layers = self.doc.layers.clone();
                if let Some(l) = temp_layers.get_mut(idx) {
                    l.buffer = Some(pbuf);
                }
                self.composite = composite_document(
                    &temp_layers,
                    self.doc.width,
                    self.doc.height,
                    self.doc.background_color,
                    self.doc.background_visible,
                    self.flipbook.current_frame,
                );
            } else {
                self.composite = composite_document(
                    &self.doc.layers,
                    self.doc.width,
                    self.doc.height,
                    self.doc.background_color,
                    self.doc.background_visible,
                    self.flipbook.current_frame,
                );
            }
        }
        self.composite_dirty = false;
    }

    /// Re-composites if dirty and uploads the RGBA `PixelBuffer` into an `egui::TextureHandle`,
    /// honoring `pixel_preview` (Nearest vs Linear filtering).
    pub fn ensure_composite_and_texture(&mut self, ctx: &egui::Context) {
        if !self.composite_dirty && self.texture.is_some() {
            return;
        }
        self.rebuild_composite();
        let size = [
            self.composite.width as usize,
            self.composite.height as usize,
        ];
        let color_img = if self.grayscale_proof {
            let mut gray = Vec::with_capacity(self.composite.data.len());
            for px in self.composite.data.chunks_exact(4) {
                let y = (0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                gray.extend_from_slice(&[y, y, y, px[3]]);
            }
            egui::ColorImage::from_rgba_unmultiplied(size, &gray)
        } else {
            egui::ColorImage::from_rgba_unmultiplied(size, &self.composite.data)
        };
        let opts = if self.pixel_preview {
            egui::TextureOptions::NEAREST
        } else {
            egui::TextureOptions::LINEAR
        };

        if let Some(ref mut tex) = self.texture {
            tex.set(color_img, opts);
        } else {
            self.texture = Some(ctx.load_texture("sketchforge_canvas", color_img, opts));
        }
    }

    // -------------------------------------------------------------------------
    // Global Studio Hotkeys
    // -------------------------------------------------------------------------

    pub fn handle_hotkeys(&mut self, ctx: &egui::Context) {
        // Don't hijack typing inside text fields
        if ctx.wants_keyboard_input() {
            return;
        }

        let input = ctx.input(|i| i.clone());
        let ctrl = input.modifiers.command || input.modifiers.ctrl;
        let shift = input.modifiers.shift;

        if ctrl && input.key_pressed(egui::Key::Z) {
            if shift {
                self.redo();
            } else {
                self.undo();
            }
            return;
        }
        if ctrl && input.key_pressed(egui::Key::Y) {
            self.redo();
            return;
        }
        if ctrl && input.key_pressed(egui::Key::S) {
            if shift {
                self.save_project_as_dialog();
            } else {
                self.save_project_dialog();
            }
            return;
        }
        if ctrl && input.key_pressed(egui::Key::O) {
            self.open_file_dialog();
            return;
        }
        if ctrl && input.key_pressed(egui::Key::N) {
            self.active_dialog = ActiveDialog::NewCanvas;
            return;
        }
        if ctrl && input.key_pressed(egui::Key::C) {
            if shift {
                self.copy_merged();
            } else {
                self.copy();
            }
            return;
        }
        if ctrl && input.key_pressed(egui::Key::X) {
            self.cut();
            return;
        }
        if ctrl && input.key_pressed(egui::Key::V) {
            self.paste();
            return;
        }
        if ctrl && input.key_pressed(egui::Key::A) {
            self.selection_mask = Some(SelectionMask::new_filled(
                self.doc.width,
                self.doc.height,
                255,
            ));
            self.show_toast("Selected all");
            return;
        }
        if ctrl && input.key_pressed(egui::Key::D) {
            self.selection_mask = None;
            self.show_toast("Deselected");
            return;
        }
        if ctrl && input.key_pressed(egui::Key::Num0) {
            self.needs_initial_fit = true;
            return;
        }
        if ctrl && input.key_pressed(egui::Key::T) {
            self.begin_transform_session();
            return;
        }

        if !ctrl {
            if input.key_pressed(egui::Key::B) {
                self.active_tool = ToolId::Brush;
            } else if input.key_pressed(egui::Key::E) {
                self.active_tool = ToolId::Eraser;
            } else if input.key_pressed(egui::Key::I) {
                self.active_tool = ToolId::Eyedropper;
            } else if input.key_pressed(egui::Key::G) {
                self.active_tool = ToolId::Fill;
            } else if input.key_pressed(egui::Key::M) {
                self.active_tool = ToolId::SelectRect;
            } else if input.key_pressed(egui::Key::L) {
                self.active_tool = ToolId::SelectLasso;
            } else if input.key_pressed(egui::Key::W) {
                self.active_tool = ToolId::SelectMagicWand;
            } else if input.key_pressed(egui::Key::T) {
                self.active_tool = ToolId::Text;
            } else if input.key_pressed(egui::Key::Q) {
                self.active_tool = ToolId::Liquify;
            } else if input.key_pressed(egui::Key::V) {
                self.grayscale_proof = !self.grayscale_proof;
                self.composite_dirty = true;
                self.show_toast(if self.grayscale_proof {
                    "Grayscale Value Check ON"
                } else {
                    "Grayscale Value Check OFF"
                });
            } else if input.key_pressed(egui::Key::C) {
                self.begin_crop_session();
            } else if input.key_pressed(egui::Key::H) {
                self.active_tool = ToolId::Pan;
            } else if input.key_pressed(egui::Key::Z) {
                self.active_tool = ToolId::Zoom;
            } else if input.key_pressed(egui::Key::S) {
                self.toggle_last_brush();
            } else if input.key_pressed(egui::Key::X) {
                self.transparent_color = !self.transparent_color;
                self.show_toast(if self.transparent_color {
                    "Transparent Color ON"
                } else {
                    "Transparent Color OFF"
                });
            } else if input.key_pressed(egui::Key::OpenBracket) {
                if let Some(b) = self.active_brush_mut() {
                    b.size = (b.size * 0.85).max(1.0);
                }
            } else if input.key_pressed(egui::Key::CloseBracket) {
                if let Some(b) = self.active_brush_mut() {
                    b.size = (b.size * 1.15).min(500.0);
                }
            } else if input.key_pressed(egui::Key::Tab) {
                self.ui_hidden = !self.ui_hidden;
            } else if input.key_pressed(egui::Key::Delete)
                || input.key_pressed(egui::Key::Backspace)
            {
                self.clear_active_layer();
            } else if input.key_pressed(egui::Key::Enter) {
                if self.transform_tool.is_some() {
                    self.commit_transform_session();
                } else if self.warp_tool.is_some() {
                    self.commit_warp_session();
                } else if self.crop_tool.is_some() {
                    self.commit_crop_session();
                } else if self.gradient_tool.is_some() {
                    self.commit_gradient_session();
                }
            } else if input.key_pressed(egui::Key::Escape) {
                self.clear_interactive_sessions();
                self.active_dialog = ActiveDialog::None;
                self.composite_dirty = true;
            }
        }
    }

    pub fn set_active_layer_blend_mode(&mut self, mode: BlendMode) {
        if let Some(idx) = self.active_layer_index() {
            if let Some(l) = self.doc.layers.get_mut(idx) {
                l.blend_mode = mode;
                self.record_macro_event(ActionMacroEvent::SetBlendMode(mode));
                self.composite_dirty = true;
            }
        }
    }

    /// Arranges all floating glass windows into a curated studio layout preset and resets
    /// their positions cleanly so nothing overlaps.
    pub fn apply_workspace_layout(&mut self, preset: crate::ui::glass_theme::WorkspaceLayoutPreset) {
        use crate::ui::glass_theme::WorkspaceLayoutPreset;
        self.workspace_layout_rev = self.workspace_layout_rev.wrapping_add(1);
        match preset {
            WorkspaceLayoutPreset::DefaultStudio => {
                self.panels = PanelVisibility::default();
                self.brush_puck_pos = egui::pos2(96.0, 520.0);
                self.color_puck_pos = egui::pos2(96.0, 610.0);
                self.show_toast("Workspace: Default Studio");
            }
            WorkspaceLayoutPreset::MinimalistFocus => {
                self.panels = PanelVisibility {
                    toolbar: true,
                    lagoon: true,
                    brush_puck: true,
                    color_puck: true,
                    brush_palette: false,
                    brush_library: false,
                    brush_editor: false,
                    layer_editor: false,
                    color_editor: false,
                    custom_colors: false,
                    flipbook: false,
                    plugins: false,
                    reference_window: false,
                    navigator: false,
                    ai_assistant: false,
                };
                self.show_toast("Workspace: Minimalist Focus");
            }
            WorkspaceLayoutPreset::IllustrationPro => {
                self.panels = PanelVisibility {
                    toolbar: true,
                    lagoon: true,
                    brush_puck: true,
                    color_puck: true,
                    brush_palette: true,
                    brush_library: false,
                    brush_editor: false,
                    layer_editor: true,
                    color_editor: true,
                    custom_colors: false,
                    flipbook: false,
                    plugins: false,
                    reference_window: true,
                    navigator: true,
                    ai_assistant: false,
                };
                self.show_toast("Workspace: Illustration Pro");
            }
            WorkspaceLayoutPreset::AnimationSuite => {
                self.panels = PanelVisibility {
                    toolbar: true,
                    lagoon: true,
                    brush_puck: true,
                    color_puck: true,
                    brush_palette: true,
                    brush_library: false,
                    brush_editor: false,
                    layer_editor: true,
                    color_editor: false,
                    custom_colors: false,
                    flipbook: true,
                    plugins: false,
                    reference_window: false,
                    navigator: true,
                    ai_assistant: false,
                };
                self.show_toast("Workspace: Animation Suite");
            }
        }
    }

    /// Applies background removal to the active raster layer (either in-place or as a new
    /// non-destructive Cutout layer above the original).
    pub fn apply_remove_background(
        &mut self,
        params: &RemoveBackgroundParams,
        as_new_layer: bool,
    ) -> bool {
        let Some(idx) = self.active_layer_index() else {
            return false;
        };
        let Some(src) = self
            .doc
            .layers
            .get(idx)
            .and_then(|l| l.buffer.as_ref())
            .cloned()
        else {
            self.show_toast("Select a Raster / Image layer to remove background");
            return false;
        };

        self.push_undo();
        let cutout = remove_background(&src, params);
        if as_new_layer {
            let orig_name = self.doc.layers[idx].name.clone();
            self.doc.layers[idx].visible = false;
            let id = self.next_layer_id("cutout");
            let node = LayerNode {
                id: id.clone(),
                name: format!("{orig_name} (Cutout)"),
                kind: LayerKind::Raster,
                buffer: Some(cutout),
                ..Default::default()
            };
            self.doc.layers.insert(idx + 1, node);
            self.doc.active_layer_id = Some(id);
            self.show_toast("Created background-removed Cutout layer");
        } else {
            self.doc.layers[idx].buffer = Some(cutout);
            self.show_toast("Removed background from active layer");
        }
        self.preview_remove_bg_params = None;
        self.doc.dirty = true;
        self.composite_dirty = true;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_image_as_layer_is_immediately_visible_even_from_flipbook_or_transform() {
        let mut state = StudioState::new();
        state.new_document("Test", 64, 64, ColorRgba::WHITE);
        state.flipbook.enabled = true;
        state.begin_transform_session();

        let img = PixelBuffer::new_filled(128, 64, ColorRgba::new(220, 30, 40, 255));
        let png = encode_png(&img).expect("encode test png");
        let tmp = std::env::temp_dir().join("sketchforge_import_vis_test.png");
        fs::write(&tmp, &png).expect("write temp png");

        let ok = state.import_image_as_layer_from_path(&tmp);
        let _ = fs::remove_file(&tmp);

        assert!(ok);
        assert!(!state.flipbook.enabled);
        assert!(state.transform_tool.is_none());
        let center = state.composite.get_pixel(32, 32);
        assert!(center.r > 200 && center.g < 50 && center.b < 60 && center.a == 255);
    }

    #[test]
    fn blending_layers_multiply_and_glow_composite_functionally() {
        let mut state = StudioState::new();
        state.new_document("BlendTest", 16, 16, ColorRgba::rgb(120, 120, 120));

        // Add Multiply blending layer with 50% gray -> should darken 120 -> ~60
        state.add_blending_layer(Some("Shadow"), BlendMode::Multiply, 1.0, false);
        if let Some(buf) = state.active_drawable_buffer_mut() {
            buf.fill(ColorRgba::rgb(128, 128, 128));
        }
        let comp1 = composite_document(
            &state.doc.layers,
            state.doc.width,
            state.doc.height,
            state.doc.background_color,
            state.doc.background_visible,
            0,
        );
        let darkened = comp1.get_pixel(8, 8);
        assert!(darkened.r < 75, "Multiply should darken base: got {:?}", darkened);

        // Add Glow blending layer with bright cyan -> should significantly brighten green & blue
        state.add_blending_layer(Some("Neon"), BlendMode::Glow, 1.0, false);
        if let Some(buf) = state.active_drawable_buffer_mut() {
            buf.fill(ColorRgba::rgb(0, 180, 220));
        }
        let comp2 = composite_document(
            &state.doc.layers,
            state.doc.width,
            state.doc.height,
            state.doc.background_color,
            state.doc.background_visible,
            0,
        );
        let glowing = comp2.get_pixel(8, 8);
        assert!(
            glowing.b > 220 && glowing.g > 180,
            "Glow layer should brightly illuminate base: got {:?}",
            glowing
        );
    }

    #[test]
    fn special_fx_brush_set_contains_glow_and_darken_and_transforms_pixels() {
        use crate::engine::brush_engine::{begin_stroke, end_stroke, StrokeOptions, StrokePoint};
        use crate::types::BrushSetName;

        let brushes = factory_brushes();
        let sfx: Vec<&BrushPreset> = brushes
            .iter()
            .filter(|b| b.set == BrushSetName::SpecialFx)
            .collect();
        assert!(sfx.len() >= 10, "Expected at least 10 Special FX brushes");

        let glow = sfx.iter().find(|b| b.id == "sfx-neon-glow").expect("Neon Glow Brush");
        let darken = sfx.iter().find(|b| b.id == "sfx-darken").expect("Darken Brush");

        let mut buf = PixelBuffer::new_filled(64, 64, ColorRgba::rgb(120, 120, 120));
        let mut s1 = begin_stroke(
            &mut buf,
            glow,
            ColorRgba::rgb(40, 210, 255),
            StrokePoint { x: 20.0, y: 32.0, pressure: 1.0, tilt_x: 0.0, tilt_y: 0.0 },
            &StrokeOptions::default(),
        );
        end_stroke(&mut s1);
        let glow_px = buf.get_pixel(20, 32);
        assert!(glow_px.b > 200 && glow_px.g > 180, "Neon Glow should brighten: {:?}", glow_px);

        let mut s2 = begin_stroke(
            &mut buf,
            darken,
            ColorRgba::rgb(20, 20, 20),
            StrokePoint { x: 44.0, y: 32.0, pressure: 1.0, tilt_x: 0.0, tilt_y: 0.0 },
            &StrokeOptions::default(),
        );
        end_stroke(&mut s2);
        let dark_px = buf.get_pixel(44, 32);
        assert!(dark_px.r < 90 && dark_px.g < 90, "Darken brush should darken: {:?}", dark_px);
    }

    #[test]
    fn layer_opacity_and_lock_alpha_composite_accurately() {
        let mut state = StudioState::new();
        state.new_document("OpacityTest", 8, 8, ColorRgba::WHITE);
        state.doc.background_visible = false; // transparent canvas
        if let Some(l) = state.doc.layers.get_mut(0) {
            l.preserve_alpha = true; // Lock Alpha must NOT hide layer on transparent bg
            l.opacity = 0.5;
            if let Some(ref mut buf) = l.buffer {
                buf.fill(ColorRgba::rgb(200, 40, 40));
            }
        }
        let half = composite_document(
            &state.doc.layers,
            8,
            8,
            ColorRgba::WHITE,
            false,
            0,
        );
        let px = half.get_pixel(4, 4);
        assert!((px.a as i32 - 128).abs() <= 2, "Expected ~50% alpha, got {:?}", px);
        assert_eq!(px.r, 200);

        state.doc.layers[0].opacity = 0.0;
        let zero = composite_document(&state.doc.layers, 8, 8, ColorRgba::WHITE, false, 0);
        assert_eq!(zero.get_pixel(4, 4).a, 0, "0% opacity must be invisible");
    }
}
