use std::fs;

use crate::engine::comic_tools::{
    SpeechBubbleParams, SpeechBubbleStyle, SpeedLinesMode, SpeedLinesParams,
};
use crate::engine::file_io::{
    encode_bmp, encode_jpeg, encode_png, encode_psd_layered, encode_tiff_rgba,
    serialize_project_sfb,
};
use crate::engine::image_adjustments::{
    detect_border_background_colors, RemoveBackgroundParams, RemoveBgMode,
};
use crate::engine::updater::{
    detect_install_dir, open_url_in_browser, UpdateStatus, APP_VERSION, RELEASES_PAGE_URL,
};
use crate::state::{ActiveDialog, StudioState};
use crate::types::{
    BrushBaseType, ColorRgba, CursorMode, FxKind, FxLayerData, ImageAdjustParams, LagoonSide,
    ResampleFilter, TextAlign, TextLayerData, ALL_FX_KINDS, AUTO_SAVE_INTERVALS_MS,
    MAX_FLIPBOOK_FRAMES,
};
use crate::ui::layer_panel::show_fx_inspector_controls;
use crate::ui::plugin_panel::{render_plugin_manager_ui, PluginPanelState};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PrefsTab {
    #[default]
    General,
    StylusPen,
    FilesAutoSave,
    Lagoon,
    Hotkeys,
    Backup,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExportFormatChoice {
    #[default]
    Png,
    Jpeg,
    Bmp,
    Tiff,
    Psd,
    Sfb,
}

pub struct DialogState {
    pub last_dialog: ActiveDialog,

    // NewCanvas
    pub new_name: String,
    pub new_w: u32,
    pub new_h: u32,
    pub new_bg: ColorRgba,

    // CanvasSize
    pub canvas_w: u32,
    pub canvas_h: u32,
    pub anchor_x: f32,
    pub anchor_y: f32,

    // ImageSize
    pub img_w: u32,
    pub img_h: u32,
    pub img_lock_aspect: bool,
    pub img_aspect: f32,
    pub img_filter: ResampleFilter,

    // ImageAdjust
    pub adjust: ImageAdjustParams,

    // RemoveBackground
    pub remove_bg: RemoveBackgroundParams,

    // ComicTools
    pub comic_tab: u8,
    pub bubble: SpeechBubbleParams,
    pub speed_lines: SpeedLinesParams,

    // TextEditor
    pub text_data: TextLayerData,

    // DiyBrush
    pub diy_name: String,
    pub diy_base: BrushBaseType,

    // AddFxLayer
    pub fx_kind: FxKind,
    pub fx_name: String,
    pub fx_data: FxLayerData,

    // FlipBookProps
    pub fb_fps: u32,
    pub fb_frames: usize,

    // ExportImage
    pub export_fmt: ExportFormatChoice,
    pub jpeg_quality: u8,

    // Preferences
    pub prefs_tab: PrefsTab,
    pub scratch_strokes: Vec<Vec<(egui::Pos2, f32)>>,
}

impl Default for DialogState {
    fn default() -> Self {
        Self {
            last_dialog: ActiveDialog::None,
            new_name: "Untitled".to_string(),
            new_w: 1920,
            new_h: 1080,
            new_bg: ColorRgba::WHITE,
            canvas_w: 1280,
            canvas_h: 720,
            anchor_x: 0.5,
            anchor_y: 0.5,
            img_w: 1280,
            img_h: 720,
            img_lock_aspect: true,
            img_aspect: 1280.0 / 720.0,
            img_filter: ResampleFilter::Bilinear,
            adjust: ImageAdjustParams::default(),
            remove_bg: RemoveBackgroundParams::default(),
            comic_tab: 0,
            bubble: SpeechBubbleParams::default(),
            speed_lines: SpeedLinesParams::default(),
            text_data: TextLayerData {
                text: "SketchForge Studio".to_string(),
                font_size: 42.0,
                x: 80.0,
                y: 80.0,
                ..Default::default()
            },
            diy_name: "Custom Brush".to_string(),
            diy_base: BrushBaseType::Standard,
            fx_kind: FxKind::Glow,
            fx_name: "FX: Glow / Bloom".to_string(),
            fx_data: FxLayerData::default_for(FxKind::Glow),
            fb_fps: 24,
            fb_frames: 12,
            export_fmt: ExportFormatChoice::Png,
            jpeg_quality: 92,
            prefs_tab: PrefsTab::General,
            scratch_strokes: Vec::new(),
        }
    }
}

/// Renders whichever modal `ActiveDialog` is currently open.
pub fn show_dialogs(
    ctx: &egui::Context,
    state: &mut StudioState,
    dlg: &mut DialogState,
    plugin_ui: &mut PluginPanelState,
) {
    // Sync initial form state whenever a dialog opens
    if state.active_dialog != dlg.last_dialog {
        match state.active_dialog {
            ActiveDialog::CanvasSize => {
                dlg.canvas_w = state.doc.width;
                dlg.canvas_h = state.doc.height;
                dlg.anchor_x = 0.5;
                dlg.anchor_y = 0.5;
            }
            ActiveDialog::ImageSize => {
                dlg.img_w = state.doc.width;
                dlg.img_h = state.doc.height;
                dlg.img_aspect = state.doc.width.max(1) as f32 / state.doc.height.max(1) as f32;
            }
            ActiveDialog::ImageAdjust => {
                dlg.adjust = ImageAdjustParams::default();
                state.preview_adjust_params = Some(dlg.adjust.clone());
                state.composite_dirty = true;
            }
            ActiveDialog::RemoveBackground => {
                dlg.remove_bg = RemoveBackgroundParams::default();
                if let Some(buf) = state
                    .active_layer_index()
                    .and_then(|i| state.doc.layers.get(i))
                    .and_then(|l| l.buffer.as_ref())
                {
                    if let Some(&first) = detect_border_background_colors(buf).first() {
                        dlg.remove_bg.key_color = first;
                    }
                }
                state.preview_remove_bg_params = Some(dlg.remove_bg.clone());
                state.composite_dirty = true;
            }
            ActiveDialog::TextEditor => {
                dlg.text_data.color = state.active_color;
                dlg.text_data.x = (state.doc.width as f32 * 0.15).round();
                dlg.text_data.y = (state.doc.height as f32 * 0.25).round();
            }
            ActiveDialog::FlipBookProps => {
                dlg.fb_fps = state.flipbook.fps.clamp(1, 60);
                dlg.fb_frames = state.flipbook.frames.len().clamp(1, MAX_FLIPBOOK_FRAMES);
            }
            ActiveDialog::None => {
                if state.preview_adjust_params.is_some() || state.preview_remove_bg_params.is_some()
                {
                    state.preview_adjust_params = None;
                    state.preview_remove_bg_params = None;
                    state.composite_dirty = true;
                }
            }
            _ => {}
        }
        dlg.last_dialog = state.active_dialog;
    }

    match state.active_dialog {
        ActiveDialog::None => {}
        ActiveDialog::NewCanvas => show_new_canvas_dialog(ctx, state, dlg),
        ActiveDialog::CanvasSize => show_canvas_size_dialog(ctx, state, dlg),
        ActiveDialog::ImageSize => show_image_size_dialog(ctx, state, dlg),
        ActiveDialog::ImageAdjust => show_image_adjust_dialog(ctx, state, dlg),
        ActiveDialog::RemoveBackground => show_remove_background_dialog(ctx, state, dlg),
        ActiveDialog::TextEditor => show_text_editor_dialog(ctx, state, dlg),
        ActiveDialog::DiyBrush => show_diy_brush_dialog(ctx, state, dlg),
        ActiveDialog::AddFxLayer => show_add_fx_layer_dialog(ctx, state, dlg),
        ActiveDialog::PluginManager => show_plugin_manager_dialog(ctx, state, plugin_ui),
        ActiveDialog::McpServerInfo => show_mcp_server_info_dialog(ctx, state),
        ActiveDialog::FlipBookProps => show_flipbook_props_dialog(ctx, state, dlg),
        ActiveDialog::FlipBookExport => show_flipbook_export_dialog(ctx, state),
        ActiveDialog::ExportImage => show_export_image_dialog(ctx, state, dlg),
        ActiveDialog::Preferences => show_preferences_dialog(ctx, state, dlg),
        ActiveDialog::MacroLoop => show_macro_loop_dialog(ctx, state),
        ActiveDialog::Recovery => show_recovery_dialog(ctx, state),
        ActiveDialog::ComicTools => show_comic_tools_dialog(ctx, state, dlg),
        ActiveDialog::CheckForUpdates => show_check_for_updates_dialog(ctx, state),
        ActiveDialog::About => show_about_dialog(ctx, state),
    }
}

fn close_dialog(state: &mut StudioState) {
    state.active_dialog = ActiveDialog::None;
    if state.preview_adjust_params.is_some() || state.preview_remove_bg_params.is_some() {
        state.preview_adjust_params = None;
        state.preview_remove_bg_params = None;
        state.composite_dirty = true;
    }
}

fn show_new_canvas_dialog(ctx: &egui::Context, state: &mut StudioState, dlg: &mut DialogState) {
    let mut open = true;
    egui::Window::new("New Canvas")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Name:");
                ui.text_edit_singleline(&mut dlg.new_name);
            });
            ui.horizontal(|ui| {
                ui.label("Presets:");
                for (lbl, w, h) in [
                    ("HD 1080p", 1920, 1080),
                    ("720p", 1280, 720),
                    ("Square 2K", 2048, 2048),
                    ("4K UHD", 3840, 2160),
                    ("Comic Page", 1600, 2400),
                ] {
                    if ui.small_button(lbl).clicked() {
                        dlg.new_w = w;
                        dlg.new_h = h;
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label("Width:");
                ui.add(egui::DragValue::new(&mut dlg.new_w).range(16..=8192).suffix(" px"));
                ui.label("Height:");
                ui.add(egui::DragValue::new(&mut dlg.new_h).range(16..=8192).suffix(" px"));
            });
            ui.horizontal(|ui| {
                ui.label("Background:");
                let mut rgb = [dlg.new_bg.r, dlg.new_bg.g, dlg.new_bg.b];
                if ui.color_edit_button_srgb(&mut rgb).changed() {
                    dlg.new_bg = ColorRgba::rgb(rgb[0], rgb[1], rgb[2]);
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Create Canvas").clicked() {
                    let name = if dlg.new_name.trim().is_empty() {
                        "Untitled"
                    } else {
                        dlg.new_name.trim()
                    };
                    state.new_document(name, dlg.new_w, dlg.new_h, dlg.new_bg);
                    close_dialog(state);
                }
                if ui.button("Cancel").clicked() {
                    close_dialog(state);
                }
            });
        });
    if !open {
        close_dialog(state);
    }
}

fn show_canvas_size_dialog(ctx: &egui::Context, state: &mut StudioState, dlg: &mut DialogState) {
    let mut open = true;
    egui::Window::new("Canvas Size")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Width:");
                ui.add(egui::DragValue::new(&mut dlg.canvas_w).range(16..=8192).suffix(" px"));
                ui.label("Height:");
                ui.add(egui::DragValue::new(&mut dlg.canvas_h).range(16..=8192).suffix(" px"));
            });
            ui.add_space(6.0);
            ui.label("Anchor (3×3):");
            let anchors = [0.0_f32, 0.5, 1.0];
            for &ay in &anchors {
                ui.horizontal(|ui| {
                    for &ax in &anchors {
                        let sel = (dlg.anchor_x - ax).abs() < 0.01 && (dlg.anchor_y - ay).abs() < 0.01;
                        let lbl = if sel { "●" } else { "○" };
                        if ui.selectable_label(sel, lbl).clicked() {
                            dlg.anchor_x = ax;
                            dlg.anchor_y = ay;
                        }
                    }
                });
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Apply").clicked() {
                    state.resize_canvas(dlg.canvas_w, dlg.canvas_h, dlg.anchor_x, dlg.anchor_y);
                    close_dialog(state);
                }
                if ui.button("Cancel").clicked() {
                    close_dialog(state);
                }
            });
        });
    if !open {
        close_dialog(state);
    }
}

fn show_image_size_dialog(ctx: &egui::Context, state: &mut StudioState, dlg: &mut DialogState) {
    let mut open = true;
    egui::Window::new("Image Size (Resample)")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Width:");
                if ui
                    .add(egui::DragValue::new(&mut dlg.img_w).range(16..=8192).suffix(" px"))
                    .changed()
                    && dlg.img_lock_aspect
                {
                    dlg.img_h = ((dlg.img_w as f32 / dlg.img_aspect).round() as u32).clamp(16, 8192);
                }
                ui.label("Height:");
                if ui
                    .add(egui::DragValue::new(&mut dlg.img_h).range(16..=8192).suffix(" px"))
                    .changed()
                    && dlg.img_lock_aspect
                {
                    dlg.img_w = ((dlg.img_h as f32 * dlg.img_aspect).round() as u32).clamp(16, 8192);
                }
            });
            ui.checkbox(&mut dlg.img_lock_aspect, "Lock Aspect Ratio");

            egui::ComboBox::from_label("Resampling Filter")
                .selected_text(format!("{:?}", dlg.img_filter))
                .show_ui(ui, |ui| {
                    for f in [
                        ResampleFilter::Nearest,
                        ResampleFilter::Bilinear,
                        ResampleFilter::Bicubic,
                        ResampleFilter::Lanczos,
                    ] {
                        ui.selectable_value(&mut dlg.img_filter, f, format!("{f:?}"));
                    }
                });

            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Resize Image").clicked() {
                    state.resize_image(dlg.img_w, dlg.img_h, dlg.img_filter);
                    close_dialog(state);
                }
                if ui.button("Cancel").clicked() {
                    close_dialog(state);
                }
            });
        });
    if !open {
        close_dialog(state);
    }
}

fn show_image_adjust_dialog(ctx: &egui::Context, state: &mut StudioState, dlg: &mut DialogState) {
    let mut open = true;
    let mut changed = false;
    egui::Window::new("Image Adjustments (Live Preview)")
        .open(&mut open)
        .collapsible(false)
        .default_pos(egui::pos2(80.0, 120.0))
        .default_width(310.0)
        .show(ctx, |ui| {
            changed |= ui.add(egui::Slider::new(&mut dlg.adjust.hue_shift, -180.0..=180.0).text("Hue (°)")).changed();
            changed |= ui.add(egui::Slider::new(&mut dlg.adjust.saturation, -1.0..=1.0).text("Saturation")).changed();
            changed |= ui.add(egui::Slider::new(&mut dlg.adjust.lightness, -1.0..=1.0).text("Lightness")).changed();
            ui.separator();
            changed |= ui.add(egui::Slider::new(&mut dlg.adjust.brightness, -1.0..=1.0).text("Brightness")).changed();
            changed |= ui.add(egui::Slider::new(&mut dlg.adjust.contrast, -1.0..=1.0).text("Contrast")).changed();
            ui.separator();
            changed |= ui.add(egui::Slider::new(&mut dlg.adjust.red_balance, -1.0..=1.0).text("Red")).changed();
            changed |= ui.add(egui::Slider::new(&mut dlg.adjust.green_balance, -1.0..=1.0).text("Green")).changed();
            changed |= ui.add(egui::Slider::new(&mut dlg.adjust.blue_balance, -1.0..=1.0).text("Blue")).changed();
            ui.separator();
            ui.horizontal(|ui| {
                changed |= ui.checkbox(&mut dlg.adjust.invert, "Invert").changed();
                changed |= ui.checkbox(&mut dlg.adjust.grayscale, "Grayscale").changed();
                changed |= ui.checkbox(&mut dlg.adjust.colorize, "Colorize").changed();
            });

            if changed {
                state.preview_adjust_params = Some(dlg.adjust.clone());
                state.composite_dirty = true;
            }

            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Apply").clicked() {
                    let params = dlg.adjust.clone();
                    state.apply_adjustments(&params);
                    close_dialog(state);
                }
                if ui.button("Reset").clicked() {
                    dlg.adjust = ImageAdjustParams::default();
                    state.preview_adjust_params = Some(dlg.adjust.clone());
                    state.composite_dirty = true;
                }
                if ui.button("Cancel").clicked() {
                    close_dialog(state);
                }
            });
        });
    if !open {
        close_dialog(state);
    }
}

fn show_text_editor_dialog(ctx: &egui::Context, state: &mut StudioState, dlg: &mut DialogState) {
    let mut open = true;
    egui::Window::new("Add Text Layer")
        .open(&mut open)
        .collapsible(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .default_width(340.0)
        .show(ctx, |ui| {
            ui.label("Text:");
            ui.text_edit_multiline(&mut dlg.text_data.text);
            ui.horizontal(|ui| {
                ui.add(egui::Slider::new(&mut dlg.text_data.font_size, 8.0..=240.0).text("Size"));
                ui.checkbox(&mut dlg.text_data.bold, "Bold");
                ui.checkbox(&mut dlg.text_data.italic, "Italic");
            });
            ui.horizontal(|ui| {
                ui.label("Align:");
                ui.selectable_value(&mut dlg.text_data.align, TextAlign::Left, "Left");
                ui.selectable_value(&mut dlg.text_data.align, TextAlign::Center, "Center");
                ui.selectable_value(&mut dlg.text_data.align, TextAlign::Right, "Right");
                let mut arr = [
                    dlg.text_data.color.r,
                    dlg.text_data.color.g,
                    dlg.text_data.color.b,
                    dlg.text_data.color.a,
                ];
                if ui.color_edit_button_srgba_unmultiplied(&mut arr).changed() {
                    dlg.text_data.color = ColorRgba::new(arr[0], arr[1], arr[2], arr[3]);
                }
            });
            ui.horizontal(|ui| {
                ui.label("X:");
                ui.add(egui::DragValue::new(&mut dlg.text_data.x).range(0.0..=8192.0));
                ui.label("Y:");
                ui.add(egui::DragValue::new(&mut dlg.text_data.y).range(0.0..=8192.0));
            });
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Add Text Layer").clicked() {
                    state.add_text_layer(dlg.text_data.clone());
                    close_dialog(state);
                }
                if ui.button("Cancel").clicked() {
                    close_dialog(state);
                }
            });
        });
    if !open {
        close_dialog(state);
    }
}

fn show_diy_brush_dialog(ctx: &egui::Context, state: &mut StudioState, dlg: &mut DialogState) {
    let mut open = true;
    egui::Window::new("Create Custom DIY Brush")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Brush Name:");
                ui.text_edit_singleline(&mut dlg.diy_name);
            });
            egui::ComboBox::from_label("Base Engine")
                .selected_text(format!("{:?}", dlg.diy_base))
                .show_ui(ui, |ui| {
                    for bt in [
                        BrushBaseType::Standard,
                        BrushBaseType::Marker,
                        BrushBaseType::Eraser,
                        BrushBaseType::Colorless,
                        BrushBaseType::NaturalBlend,
                        BrushBaseType::Smudge,
                        BrushBaseType::SyntheticPaint,
                        BrushBaseType::Glow,
                        BrushBaseType::Textured,
                    ] {
                        ui.selectable_value(&mut dlg.diy_base, bt, format!("{bt:?}"));
                    }
                });
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Create & Edit").clicked() {
                    let name = if dlg.diy_name.trim().is_empty() {
                        "Custom Brush"
                    } else {
                        dlg.diy_name.trim()
                    };
                    state.create_custom_brush(dlg.diy_base, name);
                    state.panels.brush_editor = true;
                    close_dialog(state);
                }
                if ui.button("Cancel").clicked() {
                    close_dialog(state);
                }
            });
        });
    if !open {
        close_dialog(state);
    }
}

fn show_add_fx_layer_dialog(ctx: &egui::Context, state: &mut StudioState, dlg: &mut DialogState) {
    let mut open = true;
    egui::Window::new("Add Non-Destructive Special FX Layer")
        .open(&mut open)
        .collapsible(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .default_width(380.0)
        .show(ctx, |ui| {
            ui.label("Choose Special FX Type (9 Live GPU/CPU Effects):");
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                for kind in ALL_FX_KINDS {
                    let sel = dlg.fx_kind == kind;
                    if ui.selectable_label(sel, kind.display_name()).clicked() {
                        dlg.fx_kind = kind;
                        dlg.fx_name = format!("FX: {}", kind.display_name());
                        dlg.fx_data = FxLayerData::default_for(kind);
                    }
                }
            });

            ui.separator();
            ui.horizontal(|ui| {
                ui.label("Layer Name:");
                ui.text_edit_singleline(&mut dlg.fx_name);
            });
            ui.add_space(4.0);
            show_fx_inspector_controls(ui, &mut dlg.fx_data);

            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Add FX Layer").clicked() {
                    let name = if dlg.fx_name.trim().is_empty() {
                        format!("FX: {}", dlg.fx_kind.display_name())
                    } else {
                        dlg.fx_name.trim().to_string()
                    };
                    state.add_fx_layer(name, dlg.fx_data.clone());
                    state.panels.layer_editor = true;
                    close_dialog(state);
                }
                if ui.button("Cancel").clicked() {
                    close_dialog(state);
                }
            });
        });
    if !open {
        close_dialog(state);
    }
}

fn show_plugin_manager_dialog(
    ctx: &egui::Context,
    state: &mut StudioState,
    plugin_ui: &mut PluginPanelState,
) {
    let mut open = true;
    egui::Window::new("Plugin Manager")
        .id(egui::Id::new("sf_plugin_manager_modal"))
        .open(&mut open)
        .collapsible(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .default_size(egui::vec2(540.0, 400.0))
        .show(ctx, |ui| {
            render_plugin_manager_ui(ui, state, plugin_ui);
            ui.separator();
            if ui.button("Close").clicked() {
                close_dialog(state);
            }
        });
    if !open {
        close_dialog(state);
    }
}

fn show_mcp_server_info_dialog(ctx: &egui::Context, state: &mut StudioState) {
    let mut open = true;
    let exe_path = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "sketchforge_native.exe".to_string());
    let escaped = exe_path.replace('\\', "\\\\");
    let config_snippet = format!(
        "{{\n  \"mcpServers\": {{\n    \"sketchforge\": {{\n      \"command\": \"{escaped}\",\n      \"args\": [\"--mcp\"]\n    }}\n  }}\n}}"
    );

    egui::Window::new("MCP Server Info (Model Context Protocol)")
        .open(&mut open)
        .collapsible(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .default_width(500.0)
        .show(ctx, |ui| {
            ui.label(
                "SketchForge Studio includes a built-in native MCP JSON-RPC 2.0 server over stdio.",
            );
            ui.label(
                egui::RichText::new(
                    "Launch this executable with `--mcp` to let AI assistants (Claude Desktop, Cursor, Windsurf, Antigravity) create canvases, paint brush strokes, manage layers & Special FX, run plugins, animate FlipBooks, and export PNG/PSD/GIF files.",
                )
                .small()
                .weak(),
            );
            ui.add_space(6.0);
            ui.label(egui::RichText::new("Client Configuration Snippet:").strong());
            let mut ro_snippet = config_snippet.clone();
            ui.add(
                egui::TextEdit::multiline(&mut ro_snippet)
                    .code_editor()
                    .desired_width(f32::INFINITY)
                    .desired_rows(9),
            );
            ui.horizontal(|ui| {
                if ui.button("Copy JSON Config").clicked() {
                    ctx.copy_text(config_snippet.clone());
                    state.show_toast("Copied MCP JSON config to clipboard");
                }
                if ui.button("Close").clicked() {
                    close_dialog(state);
                }
            });
        });
    if !open {
        close_dialog(state);
    }
}

fn show_flipbook_props_dialog(
    ctx: &egui::Context,
    state: &mut StudioState,
    dlg: &mut DialogState,
) {
    let mut open = true;
    egui::Window::new("FlipBook Properties")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.add(egui::Slider::new(&mut dlg.fb_fps, 1..=60).text("Frame Rate (FPS)"));
            ui.add(
                egui::Slider::new(&mut dlg.fb_frames, 1..=MAX_FLIPBOOK_FRAMES)
                    .text("Initial Frames")
                    .logarithmic(true),
            );
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Start New FlipBook").clicked() {
                    state.start_new_flipbook(dlg.fb_fps, dlg.fb_frames);
                    close_dialog(state);
                }
                if ui.button("Update FPS Only").clicked() {
                    state.flipbook.fps = dlg.fb_fps;
                    state.show_toast(format!("Set FlipBook FPS to {}", dlg.fb_fps));
                    close_dialog(state);
                }
                if ui.button("Cancel").clicked() {
                    close_dialog(state);
                }
            });
        });
    if !open {
        close_dialog(state);
    }
}

fn show_flipbook_export_dialog(ctx: &egui::Context, state: &mut StudioState) {
    let mut open = true;
    egui::Window::new("Export FlipBook Animation")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.label(format!(
                "Frames: {}  |  FPS: {}  |  Loop: {}",
                state.flipbook.frames.len(),
                state.flipbook.fps,
                if state.flipbook.loop_playback { "Yes" } else { "No" }
            ));
            ui.add_space(6.0);
            if ui.button("Export Animated GIF (.gif)...").clicked() {
                state.export_flipbook_gif_dialog();
                close_dialog(state);
            }
            if ui.button("Export PNG Image Sequence (Folder)...").clicked() {
                state.export_flipbook_png_seq_dialog();
                close_dialog(state);
            }
            if ui.button("Save FlipBook Project (.skba.json)...").clicked() {
                state.export_flipbook_skba_dialog();
                close_dialog(state);
            }
            ui.separator();
            if ui.button("Close").clicked() {
                close_dialog(state);
            }
        });
    if !open {
        close_dialog(state);
    }
}

fn show_export_image_dialog(ctx: &egui::Context, state: &mut StudioState, dlg: &mut DialogState) {
    let mut open = true;
    egui::Window::new("Export Image / Project")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.label(format!("Canvas: {} × {} px", state.doc.width, state.doc.height));
            ui.separator();
            ui.radio_value(&mut dlg.export_fmt, ExportFormatChoice::Png, "PNG (Lossless RGBA)");
            ui.radio_value(&mut dlg.export_fmt, ExportFormatChoice::Jpeg, "JPEG (Lossy RGB)");
            if dlg.export_fmt == ExportFormatChoice::Jpeg {
                ui.add(egui::Slider::new(&mut dlg.jpeg_quality, 10..=100).text("JPEG Quality"));
            }
            ui.radio_value(&mut dlg.export_fmt, ExportFormatChoice::Bmp, "BMP (24-bit Uncompressed)");
            ui.radio_value(&mut dlg.export_fmt, ExportFormatChoice::Tiff, "TIFF (Uncompressed RGBA)");
            ui.radio_value(&mut dlg.export_fmt, ExportFormatChoice::Psd, "Photoshop PSD (Layered)");
            ui.radio_value(&mut dlg.export_fmt, ExportFormatChoice::Sfb, "SketchForge Project (.sfb.json)");

            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Export...").clicked() {
                    state.rebuild_composite();
                    let (ext, filter_name) = match dlg.export_fmt {
                        ExportFormatChoice::Png => ("png", "PNG"),
                        ExportFormatChoice::Jpeg => ("jpg", "JPEG"),
                        ExportFormatChoice::Bmp => ("bmp", "BMP"),
                        ExportFormatChoice::Tiff => ("tiff", "TIFF"),
                        ExportFormatChoice::Psd => ("psd", "Photoshop PSD"),
                        ExportFormatChoice::Sfb => ("sfb.json", "SketchForge Project"),
                    };
                    let fname = format!("{}.{ext}", state.doc.name);
                    if let Some(path) = rfd::FileDialog::new()
                        .set_file_name(&fname)
                        .add_filter(filter_name, &[if ext == "sfb.json" { "json" } else { ext }])
                        .save_file()
                    {
                        let res = match dlg.export_fmt {
                            ExportFormatChoice::Png => encode_png(&state.composite),
                            ExportFormatChoice::Jpeg => {
                                encode_jpeg(&state.composite, dlg.jpeg_quality)
                            }
                            ExportFormatChoice::Bmp => encode_bmp(&state.composite),
                            ExportFormatChoice::Tiff => encode_tiff_rgba(&state.composite),
                            ExportFormatChoice::Psd => {
                                encode_psd_layered(&state.doc.layers, state.doc.width, state.doc.height)
                            }
                            ExportFormatChoice::Sfb => {
                                serialize_project_sfb(&state.doc).map(|s| s.into_bytes())
                            }
                        };
                        match res.and_then(|b| fs::write(&path, b).map_err(|e| e.to_string())) {
                            Ok(()) => state.show_toast(format!("Exported {filter_name}")),
                            Err(e) => state.show_toast(format!("Export failed: {e}")),
                        }
                    }
                    close_dialog(state);
                }
                if ui.button("Cancel").clicked() {
                    close_dialog(state);
                }
            });
        });
    if !open {
        close_dialog(state);
    }
}

fn show_preferences_dialog(ctx: &egui::Context, state: &mut StudioState, dlg: &mut DialogState) {
    let mut open = true;
    egui::Window::new("Preferences")
        .open(&mut open)
        .collapsible(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .default_size(egui::vec2(580.0, 470.0))
        .show(ctx, |ui| {
            // Tabs
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut dlg.prefs_tab, PrefsTab::General, "General");
                ui.selectable_value(&mut dlg.prefs_tab, PrefsTab::StylusPen, "Stylus & Pen");
                ui.selectable_value(&mut dlg.prefs_tab, PrefsTab::FilesAutoSave, "Files & Auto-Save");
                ui.selectable_value(&mut dlg.prefs_tab, PrefsTab::Lagoon, "Lagoon");
                ui.selectable_value(&mut dlg.prefs_tab, PrefsTab::Hotkeys, "Hotkeys");
                ui.selectable_value(&mut dlg.prefs_tab, PrefsTab::Backup, "Backup");
            });
            ui.separator();

            match dlg.prefs_tab {
                PrefsTab::General => {
                    ui.checkbox(&mut state.preferences.theme_dark, "Dark Spatial Glass Theme");
                    ui.add(
                        egui::Slider::new(&mut state.preferences.glass_opacity, 0.50..=0.98)
                            .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                            .text("Window Glass Opacity"),
                    );
                    egui::ComboBox::from_label("Canvas Cursor Mode")
                        .selected_text(format!("{:?}", state.preferences.cursor_mode))
                        .show_ui(ui, |ui| {
                            for m in [
                                CursorMode::BrushOutline,
                                CursorMode::Crosshair,
                                CursorMode::Dot,
                                CursorMode::SystemDefault,
                            ] {
                                ui.selectable_value(&mut state.preferences.cursor_mode, m, format!("{m:?}"));
                            }
                        });
                    ui.add(
                        egui::Slider::new(&mut state.preferences.max_undo_steps, 5..=40)
                            .text("Max Undo Steps"),
                    );
                    ui.checkbox(&mut state.preferences.show_rulers, "Show Canvas Rulers");
                    ui.checkbox(&mut state.preferences.show_grid, "Show Pixel Grid Overlay");
                    ui.separator();
                    ui.checkbox(
                        &mut state.preferences.auto_check_updates,
                        "Automatically check for updates on startup",
                    );
                }
                PrefsTab::StylusPen => {
                    show_stylus_pen_preferences(ui, state, dlg);
                }
                PrefsTab::FilesAutoSave => {
                    ui.label("Idle Auto-Save Snapshot Interval:");
                    ui.horizontal(|ui| {
                        for &ms in &AUTO_SAVE_INTERVALS_MS {
                            let lbl = if ms < 1000 {
                                format!("{ms}ms")
                            } else {
                                format!("{}s", ms / 1000)
                            };
                            ui.selectable_value(
                                &mut state.preferences.auto_save_interval_ms,
                                ms,
                                lbl,
                            );
                        }
                    });
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(
                            "Crash-recovery snapshots are automatically saved to your local app data folder when the canvas has unsaved edits.",
                        )
                        .small()
                        .weak(),
                    );
                }
                PrefsTab::Lagoon => {
                    ui.checkbox(
                        &mut state.preferences.lagoon_enabled,
                        "Enable Corner Lagoon Radial Marking Menu",
                    );
                    egui::ComboBox::from_label("Lagoon Corner Position")
                        .selected_text(format!("{:?}", state.preferences.lagoon_side))
                        .show_ui(ui, |ui| {
                            for side in [
                                LagoonSide::BottomLeft,
                                LagoonSide::BottomRight,
                                LagoonSide::TopLeft,
                                LagoonSide::TopRight,
                            ] {
                                ui.selectable_value(
                                    &mut state.preferences.lagoon_side,
                                    side,
                                    format!("{side:?}"),
                                );
                            }
                        });
                }
                PrefsTab::Hotkeys => {
                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        egui::Grid::new("sf_hotkeys_grid").striped(true).show(ui, |ui| {
                            ui.strong("Action");
                            ui.strong("Shortcut");
                            ui.end_row();
                            for (act, key) in [
                                ("Undo / Redo", "Ctrl+Z / Ctrl+Y"),
                                ("New / Open / Save", "Ctrl+N / Ctrl+O / Ctrl+S"),
                                ("Cut / Copy / Paste", "Ctrl+X / Ctrl+C / Ctrl+V"),
                                ("Copy Merged", "Ctrl+Shift+C"),
                                ("Select All / Deselect", "Ctrl+A / Ctrl+D"),
                                ("Fit Canvas to Screen", "Ctrl+0"),
                                ("Free Transform", "Ctrl+T"),
                                ("Brush / Eraser / Eyedropper", "B / E / I"),
                                ("Fill / Marquee / Lasso / Wand", "G / M / L / W"),
                                ("Text / Crop / Pan / Zoom", "T / C / H / Z"),
                                ("Toggle Last Brush", "S"),
                                ("Toggle Transparent Color", "X"),
                                ("Decrease / Increase Brush Size", "[ / ]"),
                                ("Hide / Show Studio UI", "Tab"),
                                ("Clear Layer / Selection", "Delete / Backspace"),
                                ("Commit / Cancel Active Session", "Enter / Esc"),
                            ] {
                                ui.label(act);
                                ui.monospace(key);
                                ui.end_row();
                            }
                        });
                    });
                }
                PrefsTab::Backup => {
                    ui.label("Backup or restore your SketchForge Studio preferences JSON:");
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button("Export Preferences...").clicked() {
                            state.export_preferences_dialog();
                        }
                        if ui.button("Import Preferences...").clicked() {
                            state.import_preferences_dialog();
                        }
                        if ui.button("Reset to Defaults").clicked() {
                            state.reset_preferences();
                        }
                    });
                }
            }

            ui.separator();
            if ui.button("Done").clicked() {
                close_dialog(state);
            }
        });
    if !open {
        close_dialog(state);
    }
}

fn show_stylus_pen_preferences(
    ui: &mut egui::Ui,
    state: &mut StudioState,
    dlg: &mut DialogState,
) {
    ui.columns(2, |cols| {
        // Left column: calibration sliders & toggles
        {
            let ui = &mut cols[0];
            let cal = &mut state.stylus_calibration;
            ui.label(egui::RichText::new("Win32 WM_POINTER Pen Calibration").strong());
            ui.add(
                egui::Slider::new(&mut cal.pressure_offset, -0.5..=0.5).text("Pressure Offset"),
            );
            ui.add(
                egui::Slider::new(&mut cal.stylus_responsiveness, -1.0..=1.0)
                    .text("Curve (Firm ↔ Soft)"),
            );
            ui.add(
                egui::Slider::new(&mut cal.pressure_min, 0.0..=0.9).text("Min Pressure Clamp"),
            );
            ui.add(
                egui::Slider::new(&mut cal.pressure_max, 0.1..=1.0).text("Max Pressure Clamp"),
            );
            if cal.pressure_max < cal.pressure_min.max(0.1) {
                cal.pressure_max = cal.pressure_min.max(0.1);
            }
            ui.add(
                egui::Slider::new(&mut cal.tilt_sensitivity, 0.0..=2.0).text("Tilt Sensitivity"),
            );
            ui.checkbox(
                &mut cal.auto_eraser_on_invert,
                "Auto-Eraser on Inverted Pen Tail",
            );
            ui.checkbox(
                &mut cal.simulate_mouse_pressure,
                "Simulate Velocity Pressure for Mouse",
            );
            ui.add_space(4.0);
            if ui.small_button("Reset Calibration").clicked() {
                *cal = crate::platform::StylusCalibration::default();
            }

            ui.separator();
            // Live Win32 pen readout
            let pen = state.live_pen;
            let mapped = state.stylus_calibration.map_pressure(pen.pressure);
            ui.label(egui::RichText::new("Live Hardware Telemetry").strong().small());
            ui.monospace(format!(
                "Device: {}  |  Contact: {}",
                if pen.is_pen { "Win32 Pen" } else { "Mouse" },
                if pen.in_contact { "DOWN" } else { "Hover/Up" }
            ));
            ui.monospace(format!(
                "Raw P: {:.2} -> Mapped P: {:.2}",
                pen.pressure, mapped
            ));
            ui.monospace(format!(
                "Tilt X: {:.1}°  Y: {:.1}°  Rot: {:.0}°",
                pen.tilt_x, pen.tilt_y, pen.rotation
            ));
            ui.monospace(format!(
                "Inverted Eraser: {}  |  Barrel: {}",
                pen.is_inverted_eraser, pen.barrel_button
            ));
        }

        // Right column: Interactive Pressure Curve Graph + Live Test Scratch Pad
        {
            let ui = &mut cols[1];
            ui.label(egui::RichText::new("Pressure Response Curve").strong().small());
            let (graph_rect, graph_resp) =
                ui.allocate_exact_size(egui::vec2(240.0, 125.0), egui::Sense::click_and_drag());
            let p = ui.painter();
            p.rect_filled(graph_rect, 4.0, egui::Color32::from_rgb(24, 27, 33));
            p.rect_stroke(
                graph_rect,
                4.0,
                egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(76, 84, 98)),
            );

            // Grid diagonal (linear reference)
            p.line_segment(
                [graph_rect.left_bottom(), graph_rect.right_top()],
                egui::Stroke::new(1.0_f32, egui::Color32::from_rgba_unmultiplied(120, 130, 145, 70)),
            );

            // Drag graph vertically to adjust responsiveness directly
            if graph_resp.dragged() {
                let dy = -graph_resp.drag_delta().y * 0.01;
                state.stylus_calibration.stylus_responsiveness =
                    (state.stylus_calibration.stylus_responsiveness + dy).clamp(-1.0, 1.0);
            }

            // Plot curve
            let samples = 48usize;
            let mut pts = Vec::with_capacity(samples + 1);
            for i in 0..=samples {
                let raw = i as f32 / samples as f32;
                let mapped = state.stylus_calibration.map_pressure(raw);
                pts.push(egui::pos2(
                    graph_rect.left() + raw * graph_rect.width(),
                    graph_rect.bottom() - mapped * graph_rect.height(),
                ));
            }
            p.add(egui::Shape::line(
                pts,
                egui::Stroke::new(2.2_f32, egui::Color32::from_rgb(90, 190, 255)),
            ));

            // Live pen dot on curve
            if state.live_pen.is_pen || state.live_pen.pressure > 0.0 {
                let raw = state.live_pen.pressure.clamp(0.0, 1.0);
                let mapped = state.stylus_calibration.map_pressure(raw);
                let dot = egui::pos2(
                    graph_rect.left() + raw * graph_rect.width(),
                    graph_rect.bottom() - mapped * graph_rect.height(),
                );
                p.circle_filled(dot, 4.5, egui::Color32::from_rgb(255, 195, 65));
            }

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Live Test Scratch Pad").strong().small());
                if ui.small_button("Clear").clicked() {
                    dlg.scratch_strokes.clear();
                }
            });
            let (pad_rect, pad_resp) =
                ui.allocate_exact_size(egui::vec2(240.0, 125.0), egui::Sense::click_and_drag());
            let pad_p = ui.painter_at(pad_rect);
            pad_p.rect_filled(pad_rect, 4.0, egui::Color32::from_rgb(245, 246, 248));
            pad_p.rect_stroke(
                pad_rect,
                4.0,
                egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(90, 96, 110)),
            );

            if pad_resp.drag_started() {
                dlg.scratch_strokes.push(Vec::new());
            }
            if pad_resp.dragged() {
                if let Some(pos) = pad_resp.interact_pointer_pos() {
                    let local = egui::pos2(pos.x - pad_rect.left(), pos.y - pad_rect.top());
                    let pressure = if state.live_pen.is_pen {
                        state.stylus_calibration.map_pressure(state.live_pen.pressure)
                    } else {
                        let delta = pad_resp.drag_delta().length();
                        state
                            .stylus_calibration
                            .mouse_velocity_pressure(delta, 0.016)
                    };
                    if let Some(last) = dlg.scratch_strokes.last_mut() {
                        last.push((local, pressure));
                    }
                }
            }

            for stroke in &dlg.scratch_strokes {
                for seg in stroke.windows(2) {
                    let a = pad_rect.left_top() + seg[0].0.to_vec2();
                    let b = pad_rect.left_top() + seg[1].0.to_vec2();
                    let w = (1.0 + seg[1].1 * 9.0).clamp(1.0, 12.0);
                    pad_p.line_segment(
                        [a, b],
                        egui::Stroke::new(w, egui::Color32::from_rgb(28, 34, 46)),
                    );
                }
            }
        }
    });
}

fn show_macro_loop_dialog(ctx: &egui::Context, state: &mut StudioState) {
    let mut open = true;
    egui::Window::new("Action Macro Recorder & Player")
        .open(&mut open)
        .collapsible(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .default_width(360.0)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Macro Name:");
                ui.text_edit_singleline(&mut state.active_macro.name);
            });
            ui.horizontal(|ui| {
                if state.is_recording_macro {
                    if ui.button("⏹ Stop Recording").clicked() {
                        state.stop_macro_recording();
                    }
                } else if ui.button("⏺ Start Recording").clicked() {
                    state.start_macro_recording();
                }
                if ui.button("▶ Play").clicked() {
                    let loops = state.macro_loop_count;
                    state.play_macro(loops);
                }
                if ui.button("Save...").clicked() {
                    state.save_macro_dialog();
                }
                if ui.button("Load...").clicked() {
                    state.load_macro_dialog();
                }
            });
            ui.add(egui::Slider::new(&mut state.macro_loop_count, 1..=50).text("Loop Count"));
            ui.add(egui::Slider::new(&mut state.macro_speed, 0.25..=4.0).text("Speed"));
            ui.separator();
            ui.label(format!("Recorded Events ({}):", state.active_macro.events.len()));
            egui::ScrollArea::vertical().max_height(140.0).show(ui, |ui| {
                for (i, ev) in state.active_macro.events.iter().enumerate() {
                    ui.monospace(format!("{}. {:?}", i + 1, ev));
                }
            });
            ui.separator();
            if ui.button("Close").clicked() {
                close_dialog(state);
            }
        });
    if !open {
        close_dialog(state);
    }
}

fn show_recovery_dialog(ctx: &egui::Context, state: &mut StudioState) {
    let mut open = true;
    egui::Window::new("Recover Unsaved Session")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.label("An autosaved SketchForge Studio session was found.");
            if let Some(ref doc) = state.recovery_doc {
                ui.label(
                    egui::RichText::new(format!(
                        "Document: '{}' ({}×{}, {} layers)",
                        doc.name,
                        doc.width,
                        doc.height,
                        doc.layers.len()
                    ))
                    .weak(),
                );
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Restore Session").clicked() {
                    state.restore_recovery();
                }
                if ui.button("Discard Snapshot").clicked() {
                    state.dismiss_recovery();
                }
            });
        });
    if !open {
        state.dismiss_recovery();
    }
}

fn show_check_for_updates_dialog(ctx: &egui::Context, state: &mut StudioState) {
    let mut open = true;
    let status = state.updater.status();
    let install_dir = detect_install_dir();

    egui::Window::new("Check for Updates")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .default_width(500.0)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading(format!("SketchForge Studio v{APP_VERSION}"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .small_button("GitHub Releases ↗")
                        .on_hover_text(RELEASES_PAGE_URL)
                        .clicked()
                    {
                        if let Err(err) = open_url_in_browser(RELEASES_PAGE_URL) {
                            state.show_toast(err);
                        }
                    }
                });
            });
            ui.label(
                egui::RichText::new(format!("Install target: {}", install_dir.display()))
                    .small()
                    .weak(),
            );
            ui.separator();

            match status {
                UpdateStatus::Idle => {
                    ui.label("Click \"Check Now\" to check GitHub for a newer SketchForge Studio release.");
                }
                UpdateStatus::Checking => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Checking GitHub Releases for updates...");
                    });
                }
                UpdateStatus::UpToDate {
                    current_version,
                    latest_tag,
                    checked_at,
                } => {
                    ui.label(
                        egui::RichText::new("✓ You are up to date!")
                            .strong()
                            .size(15.0)
                            .color(egui::Color32::from_rgb(90, 225, 165)),
                    );
                    ui.add_space(4.0);
                    ui.label(format!(
                        "Installed version v{current_version} matches the latest GitHub release ({latest_tag})."
                    ));
                    ui.label(
                        egui::RichText::new(format!("Last checked: {checked_at}"))
                            .small()
                            .weak(),
                    );
                }
                UpdateStatus::UpdateAvailable(info) => {
                    ui.label(
                        egui::RichText::new(format!(
                            "⬇ New Version Available: {} (current: v{})",
                            info.tag_name, info.current_version
                        ))
                        .strong()
                        .size(15.0)
                        .color(egui::Color32::from_rgb(90, 210, 235)),
                    );
                    if !info.published_at.is_empty() {
                        ui.label(
                            egui::RichText::new(format!("Published: {}", info.published_at))
                                .small()
                                .weak(),
                        );
                    }
                    if let Some(ref asset_name) = info.installer_asset_name {
                        let size_text = info
                            .installer_size_bytes
                            .map(|b| format!(" ({:.1} MB)", b as f64 / (1024.0 * 1024.0)))
                            .unwrap_or_default();
                        ui.label(
                            egui::RichText::new(format!("Package: {asset_name}{size_text}"))
                                .small(),
                        );
                    }
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("Release Notes:").strong());
                    egui::ScrollArea::vertical()
                        .max_height(180.0)
                        .show(ui, |ui| {
                            let notes = if info.release_notes.trim().is_empty() {
                                "No release notes provided."
                            } else {
                                info.release_notes.trim()
                            };
                            ui.label(notes);
                        });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let has_installer = info.installer_download_url.is_some();
                        let auto_btn = egui::Button::new(
                            egui::RichText::new("⬇ Download & Install Automatically")
                                .strong()
                                .color(egui::Color32::WHITE),
                        )
                        .fill(egui::Color32::from_rgb(20, 150, 165));
                        if ui
                            .add_enabled(has_installer, auto_btn)
                            .on_hover_text(
                                "Downloads the installer, updates SketchForge Studio silently, and relaunches automatically",
                            )
                            .clicked()
                        {
                            state.updater.download_update(info.clone(), true);
                        }
                        if ui
                            .add_enabled(has_installer, egui::Button::new("Download Only"))
                            .clicked()
                        {
                            state.updater.download_update(info.clone(), false);
                        }
                        if ui.button("Open Release Page").clicked() {
                            if let Err(err) = open_url_in_browser(&info.release_url) {
                                state.show_toast(err);
                            }
                        }
                    });
                }
                UpdateStatus::Downloading {
                    bytes_downloaded,
                    total_bytes,
                    status_text,
                    ..
                } => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(egui::RichText::new(&status_text).strong());
                    });
                    ui.add_space(6.0);
                    let fraction = match total_bytes {
                        Some(total) if total > 0 => {
                            (bytes_downloaded as f32 / total as f32).clamp(0.0, 1.0)
                        }
                        _ => 0.0,
                    };
                    ui.add(
                        egui::ProgressBar::new(fraction)
                            .show_percentage()
                            .animate(true),
                    );
                    ui.label(
                        egui::RichText::new(
                            "SketchForge Studio will automatically install and relaunch once the download completes.",
                        )
                        .small()
                        .weak(),
                    );
                }
                UpdateStatus::ReadyToInstall {
                    info,
                    installer_path,
                } => {
                    ui.label(
                        egui::RichText::new(format!(
                            "✓ Downloaded {} successfully!",
                            info.tag_name
                        ))
                        .strong()
                        .size(15.0)
                        .color(egui::Color32::from_rgb(90, 225, 165)),
                    );
                    ui.label(
                        egui::RichText::new(format!("Installer: {}", installer_path.display()))
                            .small()
                            .weak(),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let install_btn = egui::Button::new(
                            egui::RichText::new("Install & Relaunch Now")
                                .strong()
                                .color(egui::Color32::WHITE),
                        )
                        .fill(egui::Color32::from_rgb(20, 150, 165));
                        if ui.add(install_btn).clicked() {
                            if let Err(err) = state
                                .updater
                                .install_downloaded_update(&installer_path, true)
                            {
                                state.show_toast(err);
                            }
                        }
                        if ui.button("Run Setup Wizard").clicked() {
                            if let Err(err) = state
                                .updater
                                .install_downloaded_update(&installer_path, false)
                            {
                                state.show_toast(err);
                            }
                        }
                    });
                }
                UpdateStatus::Installing { status_text, .. } => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(egui::RichText::new(status_text).strong());
                    });
                }
                UpdateStatus::Error(err) => {
                    ui.label(
                        egui::RichText::new("⚠ Update Check Failed")
                            .strong()
                            .color(egui::Color32::from_rgb(255, 120, 110)),
                    );
                    ui.add_space(4.0);
                    ui.label(err);
                }
            }

            ui.add_space(6.0);
            ui.separator();
            ui.horizontal(|ui| {
                ui.checkbox(
                    &mut state.preferences.auto_check_updates,
                    "Check automatically on startup",
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Close").clicked() {
                        close_dialog(state);
                    }
                    let busy = state.updater.status().is_busy();
                    if ui
                        .add_enabled(!busy, egui::Button::new("Check Now"))
                        .clicked()
                    {
                        state.updater.check_for_updates(false);
                    }
                });
            });
        });

    if !open {
        close_dialog(state);
    }
}

fn show_remove_background_dialog(
    ctx: &egui::Context,
    state: &mut StudioState,
    dlg: &mut DialogState,
) {
    let mut open = true;
    let mut changed = false;
    egui::Window::new("Remove Background")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::RIGHT_CENTER, egui::vec2(-24.0, 0.0))
        .default_width(370.0)
        .show(ctx, |ui| {
            ui.label(
                egui::RichText::new("Live preview updates directly on the canvas.")
                    .small()
                    .weak(),
            );
            // Helpful toggle to hide solid paper background so transparency checkerboard is visible
            let mut show_checker = !state.doc.background_visible;
            if ui
                .checkbox(
                    &mut show_checker,
                    "Hide Paper Background (Show Transparency Checkerboard)",
                )
                .changed()
            {
                state.doc.background_visible = !show_checker;
                state.composite_dirty = true;
            }
            ui.separator();

            egui::ComboBox::from_label("Detection Mode")
                .selected_text(dlg.remove_bg.mode.display_name())
                .show_ui(ui, |ui| {
                    for m in RemoveBgMode::ALL {
                        changed |= ui
                            .selectable_value(&mut dlg.remove_bg.mode, m, m.display_name())
                            .changed();
                    }
                });

            if dlg.remove_bg.mode != RemoveBgMode::WhitePaper {
                changed |= ui
                    .checkbox(
                        &mut dlg.remove_bg.auto_detect_border,
                        "Auto-Detect Upper Border Background Colors",
                    )
                    .on_hover_text(
                        "Samples the upper corners & perimeter of the opaque image (avoids bottom-touching subjects)",
                    )
                    .changed();

                if dlg.remove_bg.auto_detect_border {
                    if let Some(buf) = state
                        .active_layer_index()
                        .and_then(|i| state.doc.layers.get(i))
                        .and_then(|l| l.buffer.as_ref())
                    {
                        let detected = detect_border_background_colors(buf);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Detected BG:").small().weak());
                            for c in detected {
                                let (rect, resp) = ui.allocate_exact_size(
                                    egui::vec2(18.0, 14.0),
                                    egui::Sense::click(),
                                );
                                ui.painter().rect_filled(
                                    rect,
                                    3.0,
                                    egui::Color32::from_rgb(c.r, c.g, c.b),
                                );
                                ui.painter().rect_stroke(
                                    rect,
                                    3.0,
                                    egui::Stroke::new(1.0_f32, egui::Color32::from_gray(140)),
                                );
                                if resp
                                    .on_hover_text(format!(
                                        "Click to lock key color RGB({}, {}, {})",
                                        c.r, c.g, c.b
                                    ))
                                    .clicked()
                                {
                                    dlg.remove_bg.auto_detect_border = false;
                                    dlg.remove_bg.key_color = c;
                                    changed = true;
                                }
                            }
                        });
                    }
                } else {
                    ui.horizontal(|ui| {
                        ui.label("Key Color:");
                        let mut rgb = [
                            dlg.remove_bg.key_color.r,
                            dlg.remove_bg.key_color.g,
                            dlg.remove_bg.key_color.b,
                        ];
                        if ui.color_edit_button_srgb(&mut rgb).changed() {
                            dlg.remove_bg.key_color = ColorRgba::rgb(rgb[0], rgb[1], rgb[2]);
                            changed = true;
                        }
                        if ui.small_button("White").clicked() {
                            dlg.remove_bg.key_color = ColorRgba::WHITE;
                            changed = true;
                        }
                        if ui.small_button("Black").clicked() {
                            dlg.remove_bg.key_color = ColorRgba::BLACK;
                            changed = true;
                        }
                        if ui.small_button("Green").clicked() {
                            dlg.remove_bg.key_color = ColorRgba::rgb(0, 220, 40);
                            changed = true;
                        }
                        if ui.small_button("Use Active Color").clicked() {
                            dlg.remove_bg.key_color = state.active_color;
                            changed = true;
                        }
                    });
                }
            }

            ui.add_space(4.0);
            changed |= ui
                .add(
                    egui::Slider::new(&mut dlg.remove_bg.tolerance, 1.0..=140.0)
                        .text("Tolerance"),
                )
                .on_hover_text("Lower keeps more of the subject; higher removes more backdrop variation")
                .changed();
            changed |= ui
                .add(
                    egui::Slider::new(&mut dlg.remove_bg.softness, 0.0..=64.0)
                        .text("Edge Softness"),
                )
                .on_hover_text("Smooth alpha feathering around the cutout boundary")
                .changed();
            changed |= ui
                .add(
                    egui::Slider::new(&mut dlg.remove_bg.choke, -4..=4)
                        .text("Edge Choke (px)"),
                )
                .on_hover_text("Positive trims stubborn 1–2px halo fringes; negative expands")
                .changed();
            changed |= ui
                .add(
                    egui::Slider::new(&mut dlg.remove_bg.defringe, 0.0..=1.0)
                        .text("De-Fringe"),
                )
                .on_hover_text("Strips background color bleed from semi-transparent edges")
                .changed();
            changed |= ui
                .checkbox(
                    &mut dlg.remove_bg.invert_mask,
                    "Invert Mask (Swap Subject / Background)",
                )
                .changed();

            ui.separator();
            ui.label(
                egui::RichText::new("Interactive Canvas Brush Refinement")
                    .strong()
                    .small()
                    .color(egui::Color32::from_rgb(130, 225, 195)),
            );
            ui.horizontal(|ui| {
                ui.selectable_value(&mut state.remove_bg_brush_mode, 0, "Pan/Normal");
                ui.selectable_value(
                    &mut state.remove_bg_brush_mode,
                    1,
                    egui::RichText::new("● Keep (Green)").color(egui::Color32::from_rgb(90, 230, 130)),
                );
                ui.selectable_value(
                    &mut state.remove_bg_brush_mode,
                    2,
                    egui::RichText::new("● Remove (Red)").color(egui::Color32::from_rgb(245, 105, 105)),
                );
            });
            if state.remove_bg_brush_mode != 0 {
                ui.add(
                    egui::Slider::new(&mut state.remove_bg_brush_radius, 4.0..=80.0)
                        .text("Guide Brush Size"),
                );
            }
            // Keep dialog's guide_strokes synced with live viewport scribbles
            if let Some(ref prev) = state.preview_remove_bg_params {
                if prev.guide_strokes.len() == (state.doc.width as usize * state.doc.height as usize)
                    && dlg.remove_bg.guide_strokes != prev.guide_strokes
                {
                    dlg.remove_bg.guide_strokes = prev.guide_strokes.clone();
                }
            }
            if !dlg.remove_bg.guide_strokes.is_empty() && ui.small_button("Clear Guide Strokes").clicked() {
                dlg.remove_bg.guide_strokes.clear();
                changed = true;
            }

            if changed {
                state.preview_remove_bg_params = Some(dlg.remove_bg.clone());
                state.composite_dirty = true;
            }

            ui.separator();
            ui.horizontal(|ui| {
                let apply_btn = egui::Button::new(
                    egui::RichText::new("Apply to Layer")
                        .strong()
                        .color(egui::Color32::WHITE),
                )
                .fill(egui::Color32::from_rgb(20, 150, 165));
                if ui.add(apply_btn).clicked() {
                    let params = dlg.remove_bg.clone();
                    state.apply_remove_background(&params, false);
                    close_dialog(state);
                }
                if ui
                    .button("New Cutout Layer")
                    .on_hover_text("Keeps original layer hidden and creates a clean Cutout layer above it")
                    .clicked()
                {
                    let params = dlg.remove_bg.clone();
                    state.apply_remove_background(&params, true);
                    close_dialog(state);
                }
                if ui.button("Reset").clicked() {
                    dlg.remove_bg = RemoveBackgroundParams::default();
                    state.preview_remove_bg_params = Some(dlg.remove_bg.clone());
                    state.composite_dirty = true;
                }
                if ui.button("Cancel").clicked() {
                    close_dialog(state);
                }
            });
        });
    if !open {
        close_dialog(state);
    }
}

fn show_comic_tools_dialog(
    ctx: &egui::Context,
    state: &mut StudioState,
    dlg: &mut DialogState,
) {
    let mut open = true;
    egui::Window::new("Comic Speech Bubbles & Speed Lines")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .default_width(380.0)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut dlg.comic_tab, 0, "Speech Bubble");
                ui.selectable_value(&mut dlg.comic_tab, 1, "Manga Speed Lines");
            });
            ui.separator();

            if dlg.comic_tab == 0 {
                egui::ComboBox::from_label("Bubble Style")
                    .selected_text(dlg.bubble.style.display_name())
                    .show_ui(ui, |ui| {
                        for st in SpeechBubbleStyle::ALL {
                            ui.selectable_value(&mut dlg.bubble.style, st, st.display_name());
                        }
                    });
                ui.horizontal(|ui| {
                    ui.label("Caption:");
                    ui.text_edit_singleline(&mut dlg.bubble.text);
                });
                ui.add(egui::Slider::new(&mut dlg.bubble.text_size, 12.0..=96.0).text("Text Size"));
                ui.add(egui::Slider::new(&mut dlg.bubble.width, 80.0..=900.0).text("Width"));
                ui.add(egui::Slider::new(&mut dlg.bubble.height, 60.0..=600.0).text("Height"));
                ui.add(egui::Slider::new(&mut dlg.bubble.center_x, 0.1..=0.9).text("Pos X"));
                ui.add(egui::Slider::new(&mut dlg.bubble.center_y, 0.1..=0.9).text("Pos Y"));
                ui.add(egui::Slider::new(&mut dlg.bubble.tail_angle_deg, 0.0..=360.0).text("Tail Angle (°)"));
                ui.add(egui::Slider::new(&mut dlg.bubble.tail_length, 0.0..=220.0).text("Tail Length"));
                ui.add(egui::Slider::new(&mut dlg.bubble.stroke_width, 1.0..=14.0).text("Outline Width"));
                ui.horizontal(|ui| {
                    ui.label("Fill:");
                    let mut fc = [dlg.bubble.fill_color.r, dlg.bubble.fill_color.g, dlg.bubble.fill_color.b];
                    if ui.color_edit_button_srgb(&mut fc).changed() {
                        dlg.bubble.fill_color = ColorRgba::rgb(fc[0], fc[1], fc[2]);
                    }
                    ui.label("Ink:");
                    let mut sc = [dlg.bubble.stroke_color.r, dlg.bubble.stroke_color.g, dlg.bubble.stroke_color.b];
                    if ui.color_edit_button_srgb(&mut sc).changed() {
                        dlg.bubble.stroke_color = ColorRgba::rgb(sc[0], sc[1], sc[2]);
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Add Speech Bubble Layer").clicked() {
                        let p = dlg.bubble.clone();
                        state.add_speech_bubble_layer(&p);
                        close_dialog(state);
                    }
                    if ui.button("Cancel").clicked() {
                        close_dialog(state);
                    }
                });
            } else {
                egui::ComboBox::from_label("Pattern")
                    .selected_text(dlg.speed_lines.mode.display_name())
                    .show_ui(ui, |ui| {
                        for m in SpeedLinesMode::ALL {
                            ui.selectable_value(&mut dlg.speed_lines.mode, m, m.display_name());
                        }
                    });
                ui.add(egui::Slider::new(&mut dlg.speed_lines.line_count, 20..=320).text("Line Count"));
                ui.add(egui::Slider::new(&mut dlg.speed_lines.thickness, 1.0..=10.0).text("Thickness"));
                if dlg.speed_lines.mode == SpeedLinesMode::RadialFocus {
                    ui.add(egui::Slider::new(&mut dlg.speed_lines.inner_clear_radius, 0.05..=0.65).text("Clear Center"));
                    ui.add(egui::Slider::new(&mut dlg.speed_lines.center_x, 0.0..=1.0).text("Focus X"));
                    ui.add(egui::Slider::new(&mut dlg.speed_lines.center_y, 0.0..=1.0).text("Focus Y"));
                }
                ui.horizontal(|ui| {
                    ui.label("Ink Color:");
                    let mut c = [dlg.speed_lines.color.r, dlg.speed_lines.color.g, dlg.speed_lines.color.b];
                    if ui.color_edit_button_srgb(&mut c).changed() {
                        dlg.speed_lines.color = ColorRgba::rgb(c[0], c[1], c[2]);
                    }
                    if ui.small_button("Randomize Seed").clicked() {
                        dlg.speed_lines.seed = dlg.speed_lines.seed.wrapping_add(1337);
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Add Speed Lines Layer").clicked() {
                        let p = dlg.speed_lines.clone();
                        state.add_speed_lines_layer(&p);
                        close_dialog(state);
                    }
                    if ui.button("Cancel").clicked() {
                        close_dialog(state);
                    }
                });
            }
        });
    if !open {
        close_dialog(state);
    }
}

fn show_about_dialog(ctx: &egui::Context, state: &mut StudioState) {
    let mut open = true;
    egui::Window::new("About SketchForge Studio")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.heading(format!("SketchForge Studio Native v{APP_VERSION}"));
            ui.label("Clean-room Rust GPU-accelerated digital illustration & 2D FlipBook animation studio.");
            ui.add_space(6.0);
            ui.label("• 17 Brush Sets + DIY Brush Creator & Procedural Nib/Grain Textures");
            ui.label("• 25 Blend Modes + 9 Non-Destructive Special FX Layers");
            ui.label("• Native Win32 WM_POINTER Pen Pressure, Tilt & Auto-Eraser");
            ui.label("• 2D FlipBook Animation Timeline (up to 1,000 frames, GIF/PNG/SKBA)");
            ui.label("• Extensible JSON/External Plugin Architecture + Built-in MCP Server (--mcp)");
            ui.label("• Built-in GitHub Release Auto-Updater (Check, Download & Install)");
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Check for Updates...").clicked() {
                    state.active_dialog = ActiveDialog::CheckForUpdates;
                    state.updater.check_for_updates(false);
                }
                if ui.button("Close").clicked() {
                    close_dialog(state);
                }
            });
        });
    if !open {
        close_dialog(state);
    }
}
