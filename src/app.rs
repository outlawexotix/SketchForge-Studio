use std::time::Duration;

use crate::engine::flipbook::frame_duration;
use crate::engine::updater::UpdateStatus;
use crate::platform::win_pen::install_pen_hook_for_active_window;
use crate::state::StudioState;
use crate::ui::ai_mcp_panel::{show_ai_mcp_panel, AiMcpPanelState};
use crate::ui::brush_panel::{show_brush_panels, BrushPanelState};
use crate::ui::canvas_viewport::CanvasViewport;
use crate::ui::color_panel::{show_color_panels, ColorPanelState};
use crate::ui::dialogs::{show_dialogs, DialogState};
use crate::ui::flipbook_panel::show_flipbook_panel;
use crate::ui::lagoon_pucks::show_lagoon_and_pucks;
use crate::ui::layer_panel::{show_layer_panel, LayerPanelState};
use crate::ui::menu_bar::show_menu_bar;
use crate::ui::plugin_panel::{show_plugin_panel, PluginPanelState};
use crate::ui::reference_panel::{show_reference_and_navigator, ReferencePanelState};
use crate::ui::top_toolbar::show_top_toolbar;

pub struct SketchForgeApp {
    pub state: StudioState,
    pub viewport: CanvasViewport,
    pub brush_ui: BrushPanelState,
    pub layer_ui: LayerPanelState,
    pub color_ui: ColorPanelState,
    pub plugin_ui: PluginPanelState,
    pub dialog_ui: DialogState,
    pub reference_ui: ReferencePanelState,
    pub ai_mcp_ui: AiMcpPanelState,
    pen_hook_installed: bool,
    applied_dark_theme: Option<bool>,
}

impl SketchForgeApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        apply_studio_visuals(&cc.egui_ctx, true);
        Self {
            state: StudioState::new(),
            viewport: CanvasViewport::new(),
            brush_ui: BrushPanelState::default(),
            layer_ui: LayerPanelState::default(),
            color_ui: ColorPanelState::default(),
            plugin_ui: PluginPanelState::default(),
            dialog_ui: DialogState::default(),
            reference_ui: ReferencePanelState::default(),
            ai_mcp_ui: AiMcpPanelState::default(),
            pen_hook_installed: false,
            applied_dark_theme: Some(true),
        }
    }
}

impl eframe::App for SketchForgeApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Install native Win32 WM_POINTER pen hook once the native window is active
        if !self.pen_hook_installed {
            self.pen_hook_installed = install_pen_hook_for_active_window();
            if self.pen_hook_installed {
                self.viewport.pen_hook_installed = true;
            }
        }

        // Sync dark/light studio theme
        let want_dark = self.state.preferences.theme_dark;
        if self.applied_dark_theme != Some(want_dark) {
            apply_studio_visuals(ctx, want_dark);
            self.applied_dark_theme = Some(want_dark);
        }

        // One-time silent startup update check (when enabled in Preferences)
        if !self.state.startup_update_checked {
            self.state.startup_update_checked = true;
            if self.state.preferences.auto_check_updates {
                self.state.updater.check_for_updates(true);
            }
        }

        // Poll updater state: repaint smoothly during network operations, trigger auto-install,
        // notify once on background update discovery, and exit cleanly when installer takes over.
        let update_status = self.state.updater.status();
        if update_status.is_busy() {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
        if let UpdateStatus::UpdateAvailable(ref info) = update_status {
            if self.state.updater.is_silent_background_check() && !self.state.update_toast_shown {
                self.state.update_toast_shown = true;
                self.state.updater.clear_silent_background_check();
                self.state.show_toast(format!(
                    "Update {} available — open Help → Check for Updates",
                    info.tag_name
                ));
            }
        }
        if self.state.updater.take_pending_auto_install() {
            if let UpdateStatus::ReadyToInstall { installer_path, .. } = self.state.updater.status()
            {
                if let Err(err) = self
                    .state
                    .updater
                    .install_downloaded_update(&installer_path, true)
                {
                    self.state
                        .show_toast(format!("Auto-install failed: {err}"));
                }
            }
        }
        if self.state.updater.take_pending_app_close() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        // Global shortcuts, FlipBook playback tick, and idle Auto-Save
        self.state.handle_hotkeys(ctx);
        self.state.tick_flipbook_playback();
        if let Some(delay) = self.state.autosave_check_and_tick() {
            ctx.request_repaint_after(delay);
        }

        if self.state.is_playing_flipbook && self.state.flipbook.enabled {
            let duration = frame_duration(&self.state.flipbook, self.state.flipbook.current_frame);
            let remaining = duration
                .saturating_sub(self.state.last_frame_time.elapsed())
                .max(Duration::from_millis(1));
            ctx.request_repaint_after(remaining);
        }

        // Top Menu Bar & Studio Toolbar
        show_menu_bar(ctx, &mut self.state);
        show_top_toolbar(ctx, &mut self.state);

        // Docked Bottom FlipBook Timeline
        show_flipbook_panel(ctx, &mut self.state);

        // Central GPU-accelerated Canvas Viewport
        self.viewport.show(ctx, &mut self.state);

        // Corner Lagoon Marking Menu + Brush & Color Pucks
        show_lagoon_and_pucks(ctx, &mut self.state);

        // Floating Studio Panels
        show_brush_panels(ctx, &mut self.state, &mut self.brush_ui);
        show_layer_panel(ctx, &mut self.state, &mut self.layer_ui);
        show_color_panels(ctx, &mut self.state, &mut self.color_ui);
        show_plugin_panel(ctx, &mut self.state, &mut self.plugin_ui);
        show_reference_and_navigator(ctx, &mut self.state, &mut self.reference_ui);
        show_ai_mcp_panel(ctx, &mut self.state, &mut self.ai_mcp_ui);

        // Modal Dialogs
        show_dialogs(
            ctx,
            &mut self.state,
            &mut self.dialog_ui,
            &mut self.plugin_ui,
        );

        // If any panel or dialog dirtied the canvas after viewport.show(), upload immediately and repaint
        if self.state.composite_dirty {
            self.state.ensure_composite_and_texture(ctx);
            ctx.request_repaint();
        }

        // Floating Toast Banner
        show_toast_banner(ctx, &mut self.state);
    }
}

fn apply_studio_visuals(ctx: &egui::Context, dark: bool) {
    let mut visuals = if dark {
        let mut v = egui::Visuals::dark();
        v.window_fill = egui::Color32::from_rgb(28, 31, 37);
        v.panel_fill = egui::Color32::from_rgb(24, 27, 32);
        v.faint_bg_color = egui::Color32::from_rgb(34, 38, 46);
        v.extreme_bg_color = egui::Color32::from_rgb(18, 20, 24);
        v.selection.bg_fill = egui::Color32::from_rgb(56, 118, 212);
        v.selection.stroke = egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(130, 185, 255));
        v.window_rounding = egui::Rounding::same(6.0);
        v
    } else {
        let mut v = egui::Visuals::light();
        v.window_rounding = egui::Rounding::same(6.0);
        v
    };
    visuals.window_shadow = egui::epaint::Shadow {
        offset: egui::vec2(0.0, 4.0),
        blur: 12.0,
        spread: 0.0,
        color: egui::Color32::from_black_alpha(90),
    };
    ctx.set_visuals(visuals);
}

fn show_toast_banner(ctx: &egui::Context, state: &mut StudioState) {
    let Some((msg, shown_at)) = state.toast.clone() else {
        return;
    };
    let elapsed = shown_at.elapsed();
    if elapsed >= Duration::from_secs(3) {
        state.toast = None;
        return;
    }

    let screen = ctx.screen_rect();
    let pos = egui::pos2(screen.center().x - 160.0, screen.bottom() - 48.0);
    egui::Area::new(egui::Id::new("sf_toast_banner"))
        .fixed_pos(pos)
        .order(egui::Order::Tooltip)
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::none()
                .fill(egui::Color32::from_rgba_unmultiplied(24, 28, 36, 235))
                .stroke(egui::Stroke::new(
                    1.0_f32,
                    egui::Color32::from_rgb(80, 145, 230),
                ))
                .rounding(6.0)
                .inner_margin(egui::Margin::symmetric(14.0, 7.0))
                .show(ui, |ui| {
                    ui.set_min_width(280.0);
                    ui.label(egui::RichText::new(msg).color(egui::Color32::WHITE));
                });
        });

    ctx.request_repaint_after(Duration::from_millis(250));
}
