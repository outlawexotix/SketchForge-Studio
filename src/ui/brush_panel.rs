use std::collections::HashSet;

use crate::engine::brush_presets::factory_brushes;
use crate::engine::textures::PROCEDURAL_TEXTURE_IDS;
use crate::state::{ActiveDialog, StudioState};
use crate::types::{
    BlendMode, BrushBaseType, BrushPreset, BrushSetName, ToolId, ALL_BLEND_MODES, ALL_BRUSH_SETS,
};
use crate::ui::brush_icons::paint_brush_icon;

const MAX_RECENT_BRUSHES: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BrushEditorTab {
    #[default]
    Basic,
    Advanced,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BrushCollection {
    Set,
    Favorites,
    Recent,
}

pub struct BrushPanelState {
    pub selected_set: BrushSetName,
    pub search_query: String,
    pub favorites: HashSet<String>,
    pub editor_tab: BrushEditorTab,
    collection: BrushCollection,
    recent_brush_ids: Vec<String>,
}

impl Default for BrushPanelState {
    fn default() -> Self {
        let mut favorites = HashSet::new();
        for id in [
            "basic-pencil",
            "basic-airbrush",
            "basic-ink-pen",
            "basic-hard-eraser",
            "basic-soft-eraser",
            "markers-chisel",
            "glow-neon",
            "smudge-soft-blend",
        ] {
            favorites.insert(id.to_string());
        }
        Self {
            selected_set: BrushSetName::Basic,
            search_query: String::new(),
            favorites,
            editor_tab: BrushEditorTab::Basic,
            collection: BrushCollection::Set,
            recent_brush_ids: Vec::new(),
        }
    }
}

impl BrushPanelState {
    fn record_active_brush(&mut self, state: &StudioState) {
        let id = &state.active_brush_id;
        if self.recent_brush_ids.first() == Some(id) || !state.brushes.iter().any(|b| &b.id == id) {
            return;
        }
        self.recent_brush_ids.retain(|recent| recent != id);
        self.recent_brush_ids.insert(0, id.clone());
        self.recent_brush_ids.truncate(MAX_RECENT_BRUSHES);
    }

    fn select_collection(&mut self, collection: BrushCollection) {
        self.collection = collection;
        self.search_query.clear();
    }

    fn visible_brushes<'a>(
        &self,
        brushes: &'a [BrushPreset],
        set: BrushSetName,
        include_custom_in_set: bool,
    ) -> Vec<&'a BrushPreset> {
        let query = self.search_query.trim().to_lowercase();
        if !query.is_empty() {
            return brushes
                .iter()
                .filter(|brush| matches_brush_query(brush, &query))
                .collect();
        }

        match self.collection {
            BrushCollection::Recent => self
                .recent_brush_ids
                .iter()
                .filter_map(|id| brushes.iter().find(|brush| &brush.id == id))
                .collect(),
            BrushCollection::Favorites => brushes
                .iter()
                .filter(|brush| self.favorites.contains(&brush.id) || brush.is_custom)
                .collect(),
            BrushCollection::Set => brushes
                .iter()
                .filter(|brush| brush.set == set || (include_custom_in_set && brush.is_custom))
                .collect(),
        }
    }
}

fn matches_brush_query(brush: &BrushPreset, query: &str) -> bool {
    let searchable = format!(
        "{} {} {} {:?} {} {}",
        brush.name,
        brush.id,
        brush.set.display_name(),
        brush.base_type,
        brush_base_badge(brush.base_type),
        if brush.is_custom { "custom DIY" } else { "" },
    )
    .to_lowercase();
    query
        .split_whitespace()
        .all(|word| searchable.contains(word))
}

fn select_panel_brush(state: &mut StudioState, id: &str, base: BrushBaseType) {
    state.select_brush(id);
    state.active_tool = match base {
        BrushBaseType::Eraser => ToolId::Eraser,
        BrushBaseType::Smudge => ToolId::Smudge,
        _ => ToolId::Brush,
    };
}

/// Renders the floating Brush Palette, 17-set Brush Library, and Brush Properties Editor windows.
pub fn show_brush_panels(
    ctx: &egui::Context,
    state: &mut StudioState,
    ui_state: &mut BrushPanelState,
) {
    ui_state.record_active_brush(state);
    if state.ui_hidden || state.presentation_mode || state.auto_hiding_now {
        return;
    }

    if state.panels.brush_palette {
        show_brush_palette(ctx, state, ui_state);
    }
    if state.panels.brush_library {
        show_brush_library(ctx, state, ui_state);
    }
    if state.panels.brush_editor {
        show_brush_editor(ctx, state, ui_state);
    }
}

fn show_brush_palette(
    ctx: &egui::Context,
    state: &mut StudioState,
    ui_state: &mut BrushPanelState,
) {
    let mut open = state.panels.brush_palette;
    egui::Window::new("Brush Palette")
        .id(egui::Id::new(("sf_brush_palette", state.workspace_layout_rev)))
        .open(&mut open)
        .default_pos(egui::pos2(12.0, 96.0))
        .default_width(210.0)
        .constrain(true)
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .button("Library")
                    .on_hover_text("Open 18-set Brush Library")
                    .clicked()
                {
                    state.panels.brush_library = !state.panels.brush_library;
                }
                if ui
                    .button("Props")
                    .on_hover_text("Open Brush Properties Editor")
                    .clicked()
                {
                    state.panels.brush_editor = !state.panels.brush_editor;
                }
                if ui
                    .button("+ DIY")
                    .on_hover_text("Create Custom DIY Brush")
                    .clicked()
                {
                    state.active_dialog = ActiveDialog::DiyBrush;
                }
                if ui
                    .button("Last")
                    .on_hover_text("Toggle Last Brush (S)")
                    .clicked()
                {
                    state.toggle_last_brush();
                    ui_state.record_active_brush(state);
                }
            });

            ui.separator();

            // Active brush quick sliders
            let active = state.active_brush();
            ui.label(egui::RichText::new(format!("Active: {}", active.name)).strong());
            if let Some(b) = state.active_brush_mut() {
                ui.add(
                    egui::Slider::new(&mut b.size, 1.0..=300.0)
                        .text("Size")
                        .logarithmic(true),
                );
                ui.add(egui::Slider::new(&mut b.opacity, 0.01..=1.0).text("Opacity"));
            }

            ui.separator();

            ui.add(
                egui::TextEdit::singleline(&mut ui_state.search_query)
                    .hint_text("Search brushes")
                    .desired_width(190.0),
            );
            ui.horizontal_wrapped(|ui| {
                for (collection, label) in [
                    (BrushCollection::Favorites, "Favorites"),
                    (BrushCollection::Set, "Basic Set"),
                    (BrushCollection::Recent, "Recent"),
                ] {
                    let selected = ui_state.search_query.trim().is_empty()
                        && ui_state.collection == collection;
                    if ui.selectable_label(selected, label).clicked() {
                        ui_state.select_collection(collection);
                    }
                }
            });

            let mut clicked_brush: Option<(String, BrushBaseType)> = None;
            egui::ScrollArea::vertical()
                .id_salt("sf_brush_palette_scroll")
                .max_height(260.0)
                .show(ui, |ui| {
                    let brushes =
                        ui_state.visible_brushes(&state.brushes, BrushSetName::Basic, true);
                    if brushes.is_empty() {
                        ui.label("No brushes found.");
                    }
                    for b in brushes {
                        let selected = b.id == state.active_brush_id;
                        let badge = brush_base_badge(b.base_type);
                        let label = format!("[{badge}] {}", b.name);
                        ui.horizontal(|ui| {
                            paint_brush_icon(ui, b, 25.0);
                            if ui
                                .selectable_label(selected, label)
                                .on_hover_text(format!(
                                    "{} · {}",
                                    b.set.display_name(),
                                    format!("{:?}", b.base_type)
                                ))
                                .clicked()
                            {
                                clicked_brush = Some((b.id.clone(), b.base_type));
                            }
                        });
                    }
                });

            if let Some((id, base)) = clicked_brush {
                select_panel_brush(state, &id, base);
                ui_state.record_active_brush(state);
            }
        });
    state.panels.brush_palette = open;
}

fn show_brush_library(
    ctx: &egui::Context,
    state: &mut StudioState,
    ui_state: &mut BrushPanelState,
) {
    let mut open = state.panels.brush_library;
    egui::Window::new("Brush Library (18 Sets)")
        .id(egui::Id::new(("sf_brush_library", state.workspace_layout_rev)))
        .open(&mut open)
        .default_pos(egui::pos2(236.0, 96.0))
        .default_size(egui::vec2(460.0, 420.0))
        .constrain(true)
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut ui_state.search_query)
                        .hint_text("Search brushes")
                        .desired_width(150.0),
                );
                if ui.button("+ DIY Brush").clicked() {
                    state.active_dialog = ActiveDialog::DiyBrush;
                }
                if ui
                    .button("Import")
                    .on_hover_text("Import .skbrushes JSON pack")
                    .clicked()
                {
                    state.import_brush_pack_dialog();
                }
                if ui
                    .button("Export")
                    .on_hover_text("Export .skbrushes JSON pack")
                    .clicked()
                {
                    state.export_brush_pack_dialog();
                }
            });

            ui.separator();

            ui.columns(2, |cols| {
                // Left column: brush set and collection navigation.
                cols[0].heading("Brush Sets");
                egui::ScrollArea::vertical()
                    .id_salt("sf_brush_sets_scroll")
                    .max_height(330.0)
                    .show(&mut cols[0], |ui| {
                        for (collection, label) in [
                            (BrushCollection::Favorites, "★ Favorites"),
                            (BrushCollection::Recent, "Recent"),
                        ] {
                            let selected = ui_state.search_query.trim().is_empty()
                                && ui_state.collection == collection;
                            if ui.selectable_label(selected, label).clicked() {
                                ui_state.select_collection(collection);
                            }
                        }
                        ui.separator();
                        for set in ALL_BRUSH_SETS {
                            let count = state.brushes.iter().filter(|b| b.set == set).count();
                            let selected = ui_state.search_query.trim().is_empty()
                                && ui_state.collection == BrushCollection::Set
                                && ui_state.selected_set == set;
                            if ui
                                .selectable_label(
                                    selected,
                                    format!("{} ({count})", set.display_name()),
                                )
                                .clicked()
                            {
                                ui_state.select_collection(BrushCollection::Set);
                                ui_state.selected_set = set;
                            }
                        }
                    });

                cols[1].heading(if ui_state.search_query.trim().is_empty() {
                    match ui_state.collection {
                        BrushCollection::Favorites => "Favorite Brushes",
                        BrushCollection::Recent => "Recent Brushes",
                        BrushCollection::Set => ui_state.selected_set.display_name(),
                    }
                } else {
                    "Search Results"
                });

                let mut select_id: Option<(String, BrushBaseType)> = None;
                let mut toggle_fav_id: Option<String> = None;

                egui::ScrollArea::vertical()
                    .id_salt("sf_brush_items_scroll")
                    .max_height(330.0)
                    .show(&mut cols[1], |ui| {
                        let brushes =
                            ui_state.visible_brushes(&state.brushes, ui_state.selected_set, false);
                        if brushes.is_empty() {
                            ui.label("No brushes found.");
                        }
                        for b in brushes {
                            let is_fav = ui_state.favorites.contains(&b.id);
                            let selected = b.id == state.active_brush_id;

                            ui.horizontal(|ui| {
                                let star = if is_fav { "★" } else { "☆" };
                                if ui.small_button(star).clicked() {
                                    toggle_fav_id = Some(b.id.clone());
                                }
                                paint_brush_icon(ui, b, 32.0);
                                let tag = if b.is_custom {
                                    "DIY"
                                } else {
                                    brush_base_badge(b.base_type)
                                };
                                let label = format!("[{tag}] {} ({:.0}px)", b.name, b.size);
                                if ui
                                    .selectable_label(selected, label)
                                    .on_hover_text(b.set.display_name())
                                    .clicked()
                                {
                                    select_id = Some((b.id.clone(), b.base_type));
                                }
                            });
                        }
                    });

                if let Some(fid) = toggle_fav_id {
                    if !ui_state.favorites.remove(&fid) {
                        ui_state.favorites.insert(fid);
                    }
                }
                if let Some((bid, base)) = select_id {
                    select_panel_brush(state, &bid, base);
                    ui_state.record_active_brush(state);
                }
            });
        });
    state.panels.brush_library = open;
}

fn show_brush_editor(ctx: &egui::Context, state: &mut StudioState, ui_state: &mut BrushPanelState) {
    let mut open = state.panels.brush_editor;
    egui::Window::new("Brush Properties")
        .id(egui::Id::new(("sf_brush_editor", state.workspace_layout_rev)))
        .open(&mut open)
        .default_pos(egui::pos2(236.0, 530.0))
        .default_width(320.0)
        .constrain(true)
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut ui_state.editor_tab, BrushEditorTab::Basic, "Basic");
                ui.selectable_value(
                    &mut ui_state.editor_tab,
                    BrushEditorTab::Advanced,
                    "Advanced",
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .button("Reset")
                        .on_hover_text("Reset active brush to factory defaults")
                        .clicked()
                    {
                        let active_id = state.active_brush_id.clone();
                        if let Some(factory) =
                            factory_brushes().into_iter().find(|b| b.id == active_id)
                        {
                            if let Some(cur) = state.active_brush_mut() {
                                *cur = factory;
                            }
                            state.show_toast("Reset brush to factory defaults");
                        }
                    }
                });
            });

            ui.separator();

            let Some(b) = state.active_brush_mut() else {
                ui.label("No active brush selected.");
                return;
            };

            match ui_state.editor_tab {
                BrushEditorTab::Basic => {
                    ui.horizontal(|ui| {
                        ui.label("Name:");
                        ui.text_edit_singleline(&mut b.name);
                    });

                    egui::ComboBox::from_label("Base Type")
                        .selected_text(format!("{:?}", b.base_type))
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
                                ui.selectable_value(&mut b.base_type, bt, format!("{bt:?}"));
                            }
                        });

                    egui::ComboBox::from_label("Blend Mode")
                        .selected_text(b.blend_mode.display_name())
                        .show_ui(ui, |ui| {
                            for m in ALL_BLEND_MODES {
                                ui.selectable_value(&mut b.blend_mode, m, m.display_name());
                            }
                        });

                    ui.add(
                        egui::Slider::new(&mut b.size, 1.0..=500.0)
                            .text("Size (px)")
                            .logarithmic(true),
                    );
                    ui.add(egui::Slider::new(&mut b.min_size, 0.5..=200.0).text("Min Size"));
                    ui.add(egui::Slider::new(&mut b.max_size, 1.0..=500.0).text("Max Size"));
                    ui.add(egui::Slider::new(&mut b.opacity, 0.01..=1.0).text("Opacity"));
                    ui.add(egui::Slider::new(&mut b.flow, 0.01..=1.0).text("Flow"));
                    ui.add(egui::Slider::new(&mut b.hardness, 0.0..=1.0).text("Hardness"));
                    ui.add(egui::Slider::new(&mut b.spacing, 0.02..=2.0).text("Spacing"));
                    ui.add(egui::Slider::new(&mut b.roundness, 0.1..=1.0).text("Roundness"));
                    ui.add(egui::Slider::new(&mut b.angle, -180.0..=180.0).text("Angle (°)"));

                    ui.separator();
                    ui.checkbox(&mut b.pressure_size, "Pressure controls Size");
                    ui.checkbox(&mut b.pressure_opacity, "Pressure controls Opacity");
                }
                BrushEditorTab::Advanced => {
                    ui.add(egui::Slider::new(&mut b.scatter, 0.0..=3.0).text("Scatter"));
                    ui.add(egui::Slider::new(&mut b.size_jitter, 0.0..=1.0).text("Size Jitter"));
                    ui.add(
                        egui::Slider::new(&mut b.opacity_jitter, 0.0..=1.0).text("Opacity Jitter"),
                    );
                    ui.add(egui::Slider::new(&mut b.angle_jitter, 0.0..=1.0).text("Angle Jitter"));
                    ui.separator();
                    ui.add(
                        egui::Slider::new(&mut b.smudge_strength, 0.0..=1.0)
                            .text("Smudge Strength"),
                    );
                    ui.add(egui::Slider::new(&mut b.paint_load, 0.0..=1.0).text("Paint Load"));
                    ui.add(egui::Slider::new(&mut b.color_mix, 0.0..=1.0).text("Color Mix"));
                    ui.add(
                        egui::Slider::new(&mut b.glow_intensity, 0.0..=2.0).text("Glow Intensity"),
                    );
                    ui.separator();

                    // Nib texture selector
                    let nib_label = b.nib_texture_id.as_deref().unwrap_or("None (Round)");
                    egui::ComboBox::from_label("Nib Shape Texture")
                        .selected_text(nib_label)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(b.nib_texture_id.is_none(), "None (Round)")
                                .clicked()
                            {
                                b.nib_texture_id = None;
                            }
                            for tid in PROCEDURAL_TEXTURE_IDS {
                                let sel = b.nib_texture_id.as_deref() == Some(tid);
                                if ui.selectable_label(sel, tid).clicked() {
                                    b.nib_texture_id = Some(tid.to_string());
                                }
                            }
                        });

                    // Grain texture selector
                    let grain_label = b.grain_texture_id.as_deref().unwrap_or("None");
                    egui::ComboBox::from_label("Paper / Grain Texture")
                        .selected_text(grain_label)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(b.grain_texture_id.is_none(), "None")
                                .clicked()
                            {
                                b.grain_texture_id = None;
                            }
                            for tid in PROCEDURAL_TEXTURE_IDS {
                                let sel = b.grain_texture_id.as_deref() == Some(tid);
                                if ui.selectable_label(sel, tid).clicked() {
                                    b.grain_texture_id = Some(tid.to_string());
                                }
                            }
                        });

                    ui.add(egui::Slider::new(&mut b.grain_scale, 0.25..=4.0).text("Grain Scale"));
                    ui.add(egui::Slider::new(&mut b.grain_depth, 0.0..=1.0).text("Grain Depth"));
                    let _ = BlendMode::Normal;
                }
            }
        });
    state.panels.brush_editor = open;
}

fn brush_base_badge(base: BrushBaseType) -> &'static str {
    match base {
        BrushBaseType::Standard => "STD",
        BrushBaseType::Marker => "MRK",
        BrushBaseType::Eraser => "ERS",
        BrushBaseType::Colorless => "CLR",
        BrushBaseType::NaturalBlend => "BLD",
        BrushBaseType::Smudge => "SMG",
        BrushBaseType::SyntheticPaint => "SYN",
        BrushBaseType::Glow => "GLW",
        BrushBaseType::Textured => "TEX",
    }
}
