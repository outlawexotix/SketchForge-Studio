use crate::engine::updater::UpdateStatus;
use crate::state::{ActiveDialog, StudioState};
use crate::types::{FxKind, FxLayerData, ImageAdjustParams, SelectionMask, ALL_FX_KINDS};
use crate::ui::glass_theme::{glass_bar_frame, WorkspaceLayoutPreset};

/// Renders the native top glass menu bar:
/// File, Edit, Image, Layer, FX, Plugins, View, Action, Window, Help.
pub fn show_menu_bar(ctx: &egui::Context, state: &mut StudioState) {
    if state.ui_hidden || state.presentation_mode || state.auto_hiding_now {
        return;
    }

    egui::TopBottomPanel::top("sketchforge_menu_bar")
        .exact_height(28.0)
        .frame(glass_bar_frame(
            state.preferences.theme_dark,
            state.preferences.glass_opacity,
        ))
        .show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                // ---- FILE ----
                ui.menu_button("File", |ui| {
                    if ui.button("New Canvas...  (Ctrl+N)").clicked() {
                        state.active_dialog = ActiveDialog::NewCanvas;
                        ui.close_menu();
                    }
                    if ui.button("New FlipBook...").clicked() {
                        state.active_dialog = ActiveDialog::FlipBookProps;
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Open...  (Ctrl+O)").clicked() {
                        state.open_file_dialog();
                        ui.close_menu();
                    }
                    if ui.button("Add Image as Layer...").clicked() {
                        state.import_image_as_layer_dialog();
                        ui.close_menu();
                    }
                    if ui.button("Remove Background from Layer...").clicked() {
                        state.active_dialog = ActiveDialog::RemoveBackground;
                        ui.close_menu();
                    }
                    if ui.button("Import Images as FlipBook Frames...").clicked() {
                        state.import_images_as_frames_dialog();
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Save  (Ctrl+S)").clicked() {
                        state.save_project_dialog();
                        ui.close_menu();
                    }
                    if ui.button("Save As...  (Ctrl+Shift+S)").clicked() {
                        state.save_project_as_dialog();
                        ui.close_menu();
                    }
                    if ui.button("Save Version Snapshot...").clicked() {
                        state.save_snapshot_dialog();
                        ui.close_menu();
                    }
                    if ui.button("Restore Snapshot...").clicked() {
                        state.restore_snapshot_dialog();
                        ui.close_menu();
                    }
                    ui.menu_button("Export Image", |ui| {
                        for (label, fmt) in [
                            ("PNG (Lossless RGBA)", "png"),
                            ("JPEG (92% Quality)", "jpg"),
                            ("BMP (24-bit)", "bmp"),
                            ("TIFF (Uncompressed RGBA)", "tiff"),
                            ("Photoshop PSD (Layered)", "psd"),
                            ("SketchForge Project (.sfb.json)", "sfb"),
                        ] {
                            if ui.button(label).clicked() {
                                state.export_image_dialog(fmt);
                                ui.close_menu();
                            }
                        }
                    });
                    ui.menu_button("Export FlipBook", |ui| {
                        if ui.button("Animated GIF (.gif)...").clicked() {
                            state.export_flipbook_gif_dialog();
                            ui.close_menu();
                        }
                        if ui.button("PNG Sequence (Folder)...").clicked() {
                            state.export_flipbook_png_seq_dialog();
                            ui.close_menu();
                        }
                        if ui.button("FlipBook Project (.skba.json)...").clicked() {
                            state.export_flipbook_skba_dialog();
                            ui.close_menu();
                        }
                    });
                    ui.separator();
                    if ui.button("Import Brush Pack...").clicked() {
                        state.import_brush_pack_dialog();
                        ui.close_menu();
                    }
                    if ui.button("Export Brush Pack...").clicked() {
                        state.export_brush_pack_dialog();
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Preferences...").clicked() {
                        state.active_dialog = ActiveDialog::Preferences;
                        ui.close_menu();
                    }
                    if ui.button("Validate Document").clicked() {
                        state.validate_document_and_toast();
                        ui.close_menu();
                    }
                });

                // ---- EDIT ----
                ui.menu_button("Edit", |ui| {
                    if ui
                        .add_enabled(
                            !state.undo_stack.is_empty(),
                            egui::Button::new("Undo  (Ctrl+Z)"),
                        )
                        .clicked()
                    {
                        state.undo();
                        ui.close_menu();
                    }
                    if ui
                        .add_enabled(
                            !state.redo_stack.is_empty(),
                            egui::Button::new("Redo  (Ctrl+Y)"),
                        )
                        .clicked()
                    {
                        state.redo();
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Cut  (Ctrl+X)").clicked() {
                        state.cut();
                        ui.close_menu();
                    }
                    if ui.button("Copy  (Ctrl+C)").clicked() {
                        state.copy();
                        ui.close_menu();
                    }
                    if ui.button("Copy Merged  (Ctrl+Shift+C)").clicked() {
                        state.copy_merged();
                        ui.close_menu();
                    }
                    if ui
                        .add_enabled(
                            state.clipboard.is_some(),
                            egui::Button::new("Paste  (Ctrl+V)"),
                        )
                        .clicked()
                    {
                        state.paste();
                        ui.close_menu();
                    }
                    if ui.button("Clear Layer  (Del)").clicked() {
                        state.clear_active_layer();
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Select All  (Ctrl+A)").clicked() {
                        state.selection_mask = Some(SelectionMask::new_filled(
                            state.doc.width,
                            state.doc.height,
                            255,
                        ));
                        ui.close_menu();
                    }
                    if ui.button("Deselect  (Ctrl+D)").clicked() {
                        state.selection_mask = None;
                        ui.close_menu();
                    }
                    if ui.button("Invert Selection").clicked() {
                        if let Some(ref mut mask) = state.selection_mask {
                            mask.invert();
                        }
                        ui.close_menu();
                    }
                    if ui
                        .add_enabled(state.selection_mask.is_some(), egui::Button::new("Save Selection to Project"))
                        .clicked()
                    {
                        state.save_current_selection();
                        ui.close_menu();
                    }
                    if !state.doc.saved_selections.is_empty() {
                        ui.menu_button("Saved Selections", |ui| {
                            let entries: Vec<(usize, String)> = state
                                .doc
                                .saved_selections
                                .iter()
                                .enumerate()
                                .map(|(index, saved)| (index, saved.name.clone()))
                                .collect();
                            let mut load = None;
                            let mut remove = None;
                            for (index, name) in entries {
                                ui.horizontal(|ui| {
                                    if ui.button(&name).clicked() {
                                        load = Some(index);
                                    }
                                    if ui.small_button("×").on_hover_text("Delete saved selection").clicked() {
                                        remove = Some(index);
                                    }
                                });
                            }
                            if let Some(index) = load {
                                state.restore_saved_selection(index);
                                ui.close_menu();
                            }
                            if let Some(index) = remove {
                                state.delete_saved_selection(index);
                                ui.close_menu();
                            }
                        });
                    }
                    ui.separator();
                    if ui.button("Free Transform  (Ctrl+T)").clicked() {
                        state.begin_transform_session();
                        ui.close_menu();
                    }
                    if ui.button("Perspective Warp (4-Corner)").clicked() {
                        state.begin_warp_session();
                        ui.close_menu();
                    }
                });

                // ---- IMAGE ----
                ui.menu_button("Image", |ui| {
                    if ui.button("Canvas Size...").clicked() {
                        state.active_dialog = ActiveDialog::CanvasSize;
                        ui.close_menu();
                    }
                    if ui.button("Image Size (Resample)...").clicked() {
                        state.active_dialog = ActiveDialog::ImageSize;
                        ui.close_menu();
                    }
                    if ui.button("Interactive Crop  (C)").clicked() {
                        state.begin_crop_session();
                        ui.close_menu();
                    }
                    if ui.button("Crop to Selection").clicked() {
                        if !state.crop_to_selection() {
                            state.show_toast("No active selection to crop");
                        }
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Rotate 90° CW").clicked() {
                        state.rotate_document_90(true);
                        ui.close_menu();
                    }
                    if ui.button("Rotate 90° CCW").clicked() {
                        state.rotate_document_90(false);
                        ui.close_menu();
                    }
                    if ui.button("Flip Canvas Horizontal").clicked() {
                        state.flip_document(true);
                        ui.close_menu();
                    }
                    if ui.button("Flip Canvas Vertical").clicked() {
                        state.flip_document(false);
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Color & Tonal Adjustments...").clicked() {
                        state.active_dialog = ActiveDialog::ImageAdjust;
                        ui.close_menu();
                    }
                    if ui.button("Remove Background...").clicked() {
                        state.active_dialog = ActiveDialog::RemoveBackground;
                        ui.close_menu();
                    }
                    if ui.button("Invert Active Layer Colors").clicked() {
                        let p = ImageAdjustParams {
                            invert: true,
                            ..Default::default()
                        };
                        state.apply_adjustments(&p);
                        ui.close_menu();
                    }
                    if ui.button("Desaturate (Grayscale)").clicked() {
                        let p = ImageAdjustParams {
                            grayscale: true,
                            ..Default::default()
                        };
                        state.apply_adjustments(&p);
                        ui.close_menu();
                    }
                });

                // ---- LAYER ----
                ui.menu_button("Layer", |ui| {
                    if ui.button("New Raster Layer").clicked() {
                        state.add_raster_layer(None);
                        ui.close_menu();
                    }
                    ui.menu_button("New Blending Layer", |ui| {
                        for (label, mode, opacity) in [
                            ("Multiply (Shadow)", crate::types::BlendMode::Multiply, 0.85),
                            ("Darken", crate::types::BlendMode::Darken, 0.85),
                            ("Color Burn (Deep Shadow)", crate::types::BlendMode::ColorBurn, 0.75),
                            ("Glow (Luminous)", crate::types::BlendMode::Glow, 0.90),
                            ("Add (Linear Dodge)", crate::types::BlendMode::Add, 0.85),
                            ("Screen (Highlight)", crate::types::BlendMode::Screen, 0.85),
                            ("Color Dodge (Specular)", crate::types::BlendMode::ColorDodge, 0.75),
                            ("Overlay (Contrast)", crate::types::BlendMode::Overlay, 0.75),
                            ("Soft Light", crate::types::BlendMode::SoftLight, 0.80),
                            ("Color (Tint / Recolor)", crate::types::BlendMode::Color, 0.85),
                        ] {
                            if ui.button(label).clicked() {
                                state.add_blending_layer(Some(label), mode, opacity, false);
                                ui.close_menu();
                            }
                        }
                    });
                    if ui.button("New Layer Group").clicked() {
                        state.add_layer_group(None);
                        ui.close_menu();
                    }
                    if ui.button("New Text Layer...").clicked() {
                        state.active_dialog = ActiveDialog::TextEditor;
                        ui.close_menu();
                    }
                    if ui.button("Comic Speech Bubble & Speed Lines...").clicked() {
                        state.active_dialog = ActiveDialog::ComicTools;
                        ui.close_menu();
                    }
                    if ui.button("Add Image as Layer...").clicked() {
                        state.import_image_as_layer_dialog();
                        ui.close_menu();
                    }
                    if ui.button("Remove Background from Layer...").clicked() {
                        state.active_dialog = ActiveDialog::RemoveBackground;
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Duplicate Active Layer").clicked() {
                        if let Some(idx) = state.active_layer_index() {
                            state.duplicate_layer(idx);
                        }
                        ui.close_menu();
                    }
                    if ui.button("Delete Active Layer").clicked() {
                        if let Some(idx) = state.active_layer_index() {
                            state.delete_layer(idx);
                        }
                        ui.close_menu();
                    }
                    if ui.button("Flip Active Layer Horizontal").clicked() {
                        state.flip_active_layer(true);
                        ui.close_menu();
                    }
                    if ui.button("Flip Active Layer Vertical").clicked() {
                        state.flip_active_layer(false);
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Merge Down").clicked() {
                        state.merge_down();
                        ui.close_menu();
                    }
                    if ui.button("Flatten All Layers").clicked() {
                        state.flatten_all();
                        ui.close_menu();
                    }
                    if ui.button("Rasterize Active FX Layer").clicked() {
                        state.rasterize_active_fx_layer();
                        ui.close_menu();
                    }
                });

                // ---- FX (Non-Destructive Special FX Layers) ----
                ui.menu_button("FX", |ui| {
                    for kind in ALL_FX_KINDS {
                        let label = match kind {
                            FxKind::ExtractOutline => "Extract Outline",
                            FxKind::Glow => "Glow / Bloom",
                            FxKind::Particles => "Particle FX",
                            FxKind::DropShadow => "Drop Shadow",
                            FxKind::ChromaticAberration => "Chromatic Aberration",
                            FxKind::Halftone => "Halftone",
                            FxKind::Blur => "Blur",
                            FxKind::Pixelate => "Pixelate",
                            FxKind::Emboss => "Emboss",
                            FxKind::GradientMap => "Gradient Map",
                            FxKind::Levels => "Levels / Tone Curve",
                        };
                        if ui.button(format!("+ {label}")).clicked() {
                            let fx = FxLayerData::default_for(kind);
                            state.add_fx_layer(label, fx);
                            ui.close_menu();
                        }
                    }
                    ui.separator();
                    if ui.button("Custom FX Layer Dialog...").clicked() {
                        state.active_dialog = ActiveDialog::AddFxLayer;
                        ui.close_menu();
                    }
                    if ui.button("Rasterize Active FX Layer").clicked() {
                        state.rasterize_active_fx_layer();
                        ui.close_menu();
                    }
                });

                // ---- PLUGINS ----
                ui.menu_button("Plugins", |ui| {
                    if ui.button("Plugin Manager...").clicked() {
                        state.active_dialog = ActiveDialog::PluginManager;
                        ui.close_menu();
                    }
                    if ui.button("Reload Plugin Directories").clicked() {
                        state.reload_plugins();
                        ui.close_menu();
                    }
                    ui.separator();
                    let quick_list: Vec<(String, String, bool)> = state
                        .plugins
                        .plugins
                        .iter()
                        .map(|p| (p.id.clone(), p.name.clone(), p.enabled))
                        .collect();
                    for (id, name, enabled) in quick_list {
                        if ui
                            .add_enabled(enabled, egui::Button::new(format!("Run: {name}")))
                            .clicked()
                        {
                            state.run_plugin(&id);
                            ui.close_menu();
                        }
                    }
                });

                // ---- VIEW ----
                ui.menu_button("View", |ui| {
                    if ui.button("Fit Canvas to Window  (Ctrl+0)").clicked() {
                        state.needs_initial_fit = true;
                        ui.close_menu();
                    }
                    if ui.button("Actual Pixels (100%)").clicked() {
                        state.viewport.zoom = 1.0;
                        state.viewport.pan_x = 0.0;
                        state.viewport.pan_y = 0.0;
                        ui.close_menu();
                    }
                    if ui.button("Reset View Rotation").clicked() {
                        state.viewport.rotation_rad = 0.0;
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui
                        .checkbox(&mut state.pixel_preview, "Pixel Preview (Nearest Filter)")
                        .changed()
                    {
                        state.composite_dirty = true;
                    }
                    if ui
                        .checkbox(&mut state.grayscale_proof, "Grayscale Value Check  (V)")
                        .changed()
                    {
                        state.composite_dirty = true;
                    }
                    ui.checkbox(&mut state.preferences.show_grid, "Show Pixel Grid");
                    ui.checkbox(&mut state.preferences.show_rulers, "Show Canvas Rulers");
                    ui.separator();
                    ui.checkbox(&mut state.auto_hide_ui, "Auto-Hide UI While Drawing");
                    ui.checkbox(&mut state.presentation_mode, "Presentation Mode");
                    if ui.button("Hide / Show All UI  (Tab)").clicked() {
                        state.ui_hidden = !state.ui_hidden;
                        ui.close_menu();
                    }
                });

                // ---- ACTION (Macros) ----
                ui.menu_button("Action", |ui| {
                    if !state.is_recording_macro {
                        if ui.button("Start Recording Macro").clicked() {
                            state.start_macro_recording();
                            ui.close_menu();
                        }
                    } else if ui.button("Stop Recording Macro").clicked() {
                        state.stop_macro_recording();
                        ui.close_menu();
                    }
                    if ui.button("Play Macro (1x)").clicked() {
                        state.play_macro(1);
                        ui.close_menu();
                    }
                    if ui.button("Play Macro Loop...").clicked() {
                        state.active_dialog = ActiveDialog::MacroLoop;
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Save Macro...").clicked() {
                        state.save_macro_dialog();
                        ui.close_menu();
                    }
                    if ui.button("Load Macro...").clicked() {
                        state.load_macro_dialog();
                        ui.close_menu();
                    }
                });

                // ---- WINDOW ----
                ui.menu_button("Window", |ui| {
                    ui.checkbox(&mut state.panels.toolbar, "Top Toolbar");
                    ui.checkbox(&mut state.panels.lagoon, "Corner Lagoon");
                    ui.checkbox(&mut state.panels.brush_puck, "Brush Puck");
                    ui.checkbox(&mut state.panels.color_puck, "Color Puck");
                    ui.separator();
                    ui.checkbox(&mut state.panels.brush_palette, "Brush Palette");
                    ui.checkbox(&mut state.panels.brush_library, "Brush Library");
                    ui.checkbox(&mut state.panels.brush_editor, "Brush Editor");
                    ui.checkbox(&mut state.panels.layer_editor, "Layer Editor");
                    ui.checkbox(&mut state.panels.color_editor, "Color Editor");
                    ui.checkbox(&mut state.panels.custom_colors, "Custom Colors & Reference");
                    ui.checkbox(&mut state.panels.flipbook, "FlipBook Timeline");
                    ui.checkbox(&mut state.panels.plugins, "Plugins Panel");
                    ui.separator();
                    ui.checkbox(&mut state.panels.reference_window, "Reference Pinboard");
                    ui.checkbox(&mut state.panels.navigator, "Navigator Minimap");
                    ui.checkbox(&mut state.panels.ai_assistant, "AI & MCP Studio Assistant");
                    ui.separator();
                    ui.menu_button("Workspace Layout", |ui| {
                        if ui.button("Default Studio").clicked() {
                            state.apply_workspace_layout(WorkspaceLayoutPreset::DefaultStudio);
                            ui.close_menu();
                        }
                        if ui.button("Minimalist Focus (Canvas Only)").clicked() {
                            state.apply_workspace_layout(WorkspaceLayoutPreset::MinimalistFocus);
                            ui.close_menu();
                        }
                        if ui.button("Illustration Pro (+ Ref & Nav)").clicked() {
                            state.apply_workspace_layout(WorkspaceLayoutPreset::IllustrationPro);
                            ui.close_menu();
                        }
                        if ui.button("Animation Suite (FlipBook)").clicked() {
                            state.apply_workspace_layout(WorkspaceLayoutPreset::AnimationSuite);
                            ui.close_menu();
                        }
                    });
                    ui.separator();
                    ui.add(
                        egui::Slider::new(&mut state.preferences.glass_opacity, 0.50..=0.98)
                            .text("Glass Opacity"),
                    );
                });

                // ---- HELP ----
                ui.menu_button("Help", |ui| {
                    if ui.button("MCP Server Setup (--mcp)...").clicked() {
                        state.active_dialog = ActiveDialog::McpServerInfo;
                        ui.close_menu();
                    }
                    if ui.button("DIY Brush Creator...").clicked() {
                        state.active_dialog = ActiveDialog::DiyBrush;
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Check for Updates...").clicked() {
                        state.active_dialog = ActiveDialog::CheckForUpdates;
                        if matches!(
                            state.updater.status(),
                            UpdateStatus::Idle | UpdateStatus::UpToDate { .. } | UpdateStatus::Error(_)
                        ) {
                            state.updater.check_for_updates(false);
                        }
                        ui.close_menu();
                    }
                    if ui.button("About SketchForge Native...").clicked() {
                        state.active_dialog = ActiveDialog::About;
                        ui.close_menu();
                    }
                });

                // Right-aligned document title, update badge & macro recording indicator
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let dirty_mark = if state.doc.dirty { " *" } else { "" };
                    ui.label(
                        egui::RichText::new(format!(
                            "{}{} ({}x{})",
                            state.doc.name, dirty_mark, state.doc.width, state.doc.height
                        ))
                        .small()
                        .color(egui::Color32::from_gray(175)),
                    );
                    if let UpdateStatus::UpdateAvailable(info) = state.updater.status() {
                        let btn = egui::Button::new(
                            egui::RichText::new(format!("⬇ Update {}", info.tag_name))
                                .small()
                                .strong()
                                .color(egui::Color32::WHITE),
                        )
                        .fill(egui::Color32::from_rgb(20, 145, 160));
                        if ui
                            .add(btn)
                            .on_hover_text("Click to download and install the latest SketchForge Studio release")
                            .clicked()
                        {
                            state.active_dialog = ActiveDialog::CheckForUpdates;
                        }
                    }
                    if state.is_recording_macro {
                        ui.label(
                            egui::RichText::new("● REC MACRO")
                                .small()
                                .strong()
                                .color(egui::Color32::from_rgb(245, 72, 72)),
                        );
                    }
                });
            });
        });
}
