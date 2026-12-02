use crate::engine::plugins::{PluginKind, PluginRegistry};
use crate::state::StudioState;
use crate::types::DocumentState;
use std::hash::Hasher;
use std::io::{self, Write};

struct PluginPreview {
    plugin_id: String,
    summary: String,
    capabilities: Vec<String>,
    document: DocumentState,
    source_fingerprint: u64,
}

#[derive(Default)]
pub struct PluginPanelState {
    pub selected_plugin_id: Option<String>,
    pending_preview: Option<PluginPreview>,
}

/// Renders the floating Plugin Manager panel when `state.panels.plugins` is true.
pub fn show_plugin_panel(
    ctx: &egui::Context,
    state: &mut StudioState,
    ui_state: &mut PluginPanelState,
) {
    if state.panels.plugins && !state.ui_hidden && !state.presentation_mode && !state.auto_hiding_now
    {
        let mut open = state.panels.plugins;
        egui::Window::new("Plugin Manager")
            .id(egui::Id::new(("sf_plugin_panel", state.workspace_layout_rev)))
            .open(&mut open)
            .constrain(true)
            .default_pos(egui::pos2(480.0, 140.0))
            .default_size(egui::vec2(520.0, 380.0))
            .resizable(true)
            .show(ctx, |ui| {
                render_plugin_manager_ui(ui, state, ui_state);
            });
        state.panels.plugins = open;
    }

    render_plugin_preview_dialog(ctx, state, ui_state);
}

/// Reusable Plugin Manager body rendered in both the floating panel and the modal dialog.
pub fn render_plugin_manager_ui(
    ui: &mut egui::Ui,
    state: &mut StudioState,
    ui_state: &mut PluginPanelState,
) {
    ui.horizontal(|ui| {
        if ui
            .button("↻ Reload Plugins")
            .on_hover_text("Rescan ./plugins and %LOCALAPPDATA%\\SketchForgeNative\\plugins")
            .clicked()
        {
            state.reload_plugins();
        }
        ui.label(
            egui::RichText::new(format!("{} plugins loaded", state.plugins.plugins.len()))
                .small()
                .weak(),
        );
    });

    // Discovery paths info
    let dirs = PluginRegistry::default_plugin_dirs();
    let dir_list: Vec<String> = dirs.iter().map(|d| d.display().to_string()).collect();
    ui.label(
        egui::RichText::new(format!("Discovery paths: {}", dir_list.join("  |  ")))
            .small()
            .weak(),
    );

    if !state.plugin_errors.is_empty() {
        ui.add_space(4.0);
        egui::CollapsingHeader::new(
            egui::RichText::new(format!("⚠ {} plugin load warning(s)", state.plugin_errors.len()))
                .color(egui::Color32::from_rgb(245, 190, 90)),
        )
        .show(ui, |ui| {
            for err in &state.plugin_errors {
                ui.label(egui::RichText::new(err).small());
            }
        });
    }

    ui.separator();

    let mut run_id: Option<String> = None;

    ui.columns(2, |cols| {
        // Left: Plugin list
        cols[0].heading("Installed Plugins");
        egui::ScrollArea::vertical()
            .id_salt("sf_plugins_list_scroll")
            .max_height(260.0)
            .show(&mut cols[0], |ui| {
                for plugin in &mut state.plugins.plugins {
                    let selected = ui_state.selected_plugin_id.as_deref() == Some(plugin.id.as_str());
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut plugin.enabled, "");
                        let badge = plugin_kind_badge(plugin.kind);
                        let lbl = format!("[{badge}] {}", plugin.name);
                        if ui.selectable_label(selected, lbl).clicked() {
                            ui_state.selected_plugin_id = Some(plugin.id.clone());
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add_enabled(plugin.enabled, egui::Button::new("Run").small())
                                .clicked()
                            {
                                run_id = Some(plugin.id.clone());
                            }
                        });
                    });
                }
            });

        // Right: Selected plugin manifest details
        cols[1].heading("Manifest Details");
        let sel_id = ui_state
            .selected_plugin_id
            .clone()
            .or_else(|| state.plugins.plugins.first().map(|p| p.id.clone()));

        if let Some(ref sid) = sel_id {
            if let Some(p) = state.plugins.get(sid).cloned() {
                cols[1].label(egui::RichText::new(&p.name).strong().size(15.0));
                cols[1].label(
                    egui::RichText::new(format!("v{}  •  by {}  •  {:?}", p.version, p.author, p.kind))
                        .small()
                        .weak(),
                );
                cols[1].add_space(4.0);
                cols[1].label(&p.description);
                cols[1].add_space(6.0);
                cols[1].label(egui::RichText::new("Capabilities").strong());
                if let Some(capabilities) = state.plugins.capability_summary(&p.id) {
                    for capability in capabilities {
                        let host_access = capability.contains("without an operating-system sandbox");
                        cols[1].label(
                            egui::RichText::new(format!("• {capability}"))
                                .small()
                                .color(if host_access {
                                    egui::Color32::from_rgb(239, 164, 100)
                                } else {
                                    cols[1].visuals().text_color()
                                }),
                        );
                    }
                }
                if state.plugins.has_external_process(&p.id) {
                    let mut approved = state.plugins.external_process_approved(&p.id);
                    if cols[1]
                        .checkbox(&mut approved, "Allow command to run as my user for this session")
                        .on_hover_text(
                            "External commands are not sandboxed and can access files and network available to SketchForge.",
                        )
                        .changed()
                    {
                        state.plugins.set_external_process_approved(&p.id, approved);
                    }
                }
                cols[1].add_space(6.0);
                cols[1].label(
                    egui::RichText::new(format!(
                        "Actions: {}   |   Brushes: {}   |   Palettes: {}",
                        p.actions.len(),
                        p.brushes.len(),
                        p.palettes.len()
                    ))
                    .small(),
                );
                let src = p.source_path.as_deref().unwrap_or("Built-in Studio Plugin");
                cols[1].label(egui::RichText::new(format!("Source: {src}")).small().weak());
                cols[1].add_space(8.0);
                let external_approved = !state.plugins.has_external_process(&p.id)
                    || state.plugins.external_process_approved(&p.id);
                if cols[1]
                    .add_enabled(
                        p.enabled && external_approved,
                        egui::Button::new("▶ Preview Plugin Output"),
                    )
                    .clicked()
                {
                    run_id = Some(p.id.clone());
                }
            }
        } else {
            cols[1].label("Select a plugin to inspect its manifest.");
        }
    });

    if let Some(id) = run_id {
        let capabilities = state.plugins.capability_summary(&id).unwrap_or_default();
        match state.plugins.execute_plugin_preview(
            &id,
            &state.doc,
            state.flipbook.current_frame,
        ) {
            Ok((document, summary)) => {
                ui_state.pending_preview = Some(PluginPreview {
                    plugin_id: id,
                    summary,
                    capabilities,
                    document,
                    source_fingerprint: document_fingerprint(&state.doc),
                });
            }
            Err(error) => state.show_toast(format!("Plugin error: {error}")),
        }
    }
}

fn render_plugin_preview_dialog(
    ctx: &egui::Context,
    state: &mut StudioState,
    ui_state: &mut PluginPanelState,
) {
    let Some(preview) = ui_state.pending_preview.as_ref() else {
        return;
    };
    let mut accept = false;
    let mut discard = false;
    egui::Window::new("Review Plugin Output")
        .id(egui::Id::new("sf_plugin_output_review"))
        .collapsible(false)
        .resizable(false)
        .default_width(380.0)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.label(egui::RichText::new(&preview.plugin_id).strong());
            ui.label("Plugin output is staged in a temporary document copy. Nothing has been applied yet.");
            ui.separator();
            for capability in &preview.capabilities {
                ui.label(egui::RichText::new(format!("• {capability}")).small());
            }
            ui.separator();
            ui.label(&preview.summary);
            ui.horizontal(|ui| {
                if ui.button("Apply Output").clicked() {
                    accept = true;
                }
                if ui.button("Discard").clicked() {
                    discard = true;
                }
            });
        });

    if accept {
        if let Some(preview) = ui_state.pending_preview.take() {
            if document_fingerprint(&state.doc) == preview.source_fingerprint {
                state.push_undo();
                state.doc = preview.document;
                state.composite_dirty = true;
                state.show_toast(format!("Applied plugin output: {}", preview.plugin_id));
            } else {
                state.show_toast(format!(
                    "Discarded stale plugin preview for {}; the document changed while it was open",
                    preview.plugin_id
                ));
            }
        }
    } else if discard {
        if let Some(preview) = ui_state.pending_preview.take() {
            state.show_toast(format!("Discarded output from {}", preview.plugin_id));
        }
    }
}

struct DocumentFingerprintWriter(std::collections::hash_map::DefaultHasher);

impl Write for DocumentFingerprintWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.write(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn document_fingerprint(document: &DocumentState) -> u64 {
    let mut writer = DocumentFingerprintWriter(std::collections::hash_map::DefaultHasher::new());
    let _ = serde_json::to_writer(&mut writer, document);
    writer.0.finish()
}

fn plugin_kind_badge(kind: PluginKind) -> &'static str {
    match kind {
        PluginKind::FilterChain => "FLT",
        PluginKind::Generator => "GEN",
        PluginKind::BrushPack => "BRS",
        PluginKind::ColorPalette => "PAL",
        PluginKind::ExternalCommand => "EXT",
    }
}
