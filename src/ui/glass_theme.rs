use egui::{Color32, Margin, Rounding, Stroke, Style, Visuals};

/// Semantic color & elevation tokens for SketchForge Studio's Spatial Glassmorphism UI.
#[derive(Debug, Clone, Copy)]
pub struct GlassTokens {
    pub dark: bool,
    pub glass_alpha: u8,
    pub window_fill: Color32,
    pub panel_fill: Color32,
    pub bar_fill: Color32,
    pub popup_fill: Color32,
    pub widget_bg: Color32,
    pub widget_hover: Color32,
    pub widget_active: Color32,
    pub border_hairline: Color32,
    pub border_specular: Color32,
    pub accent_cyan: Color32,
    pub accent_cyan_soft: Color32,
    pub accent_gold: Color32,
    pub text_primary: Color32,
    pub text_muted: Color32,
    pub canvas_surround: Color32,
}

impl GlassTokens {
    pub fn for_mode(dark: bool, glass_opacity: f32) -> Self {
        let op = glass_opacity.clamp(0.45, 0.98);
        let a_win = (op * 255.0).round() as u8;
        let a_bar = ((op + 0.06).min(0.96) * 255.0).round() as u8;
        let a_pop = ((op + 0.08).min(0.97) * 255.0).round() as u8;

        if dark {
            Self {
                dark: true,
                glass_alpha: a_win,
                window_fill: Color32::from_rgba_unmultiplied(15, 20, 30, a_win),
                panel_fill: Color32::from_rgba_unmultiplied(13, 17, 26, a_bar),
                bar_fill: Color32::from_rgba_unmultiplied(12, 16, 24, a_bar),
                popup_fill: Color32::from_rgba_unmultiplied(16, 22, 34, a_pop),
                widget_bg: Color32::from_rgba_unmultiplied(28, 36, 52, 185),
                widget_hover: Color32::from_rgba_unmultiplied(38, 52, 74, 215),
                widget_active: Color32::from_rgba_unmultiplied(22, 138, 164, 230),
                border_hairline: Color32::from_rgba_unmultiplied(145, 205, 245, 42),
                border_specular: Color32::from_rgba_unmultiplied(175, 235, 255, 76),
                accent_cyan: Color32::from_rgb(45, 212, 191),
                accent_cyan_soft: Color32::from_rgba_unmultiplied(45, 212, 191, 46),
                accent_gold: Color32::from_rgb(229, 192, 123),
                text_primary: Color32::from_rgb(232, 240, 248),
                text_muted: Color32::from_rgb(142, 160, 182),
                canvas_surround: Color32::from_rgb(10, 13, 20),
            }
        } else {
            Self {
                dark: false,
                glass_alpha: a_win,
                window_fill: Color32::from_rgba_unmultiplied(244, 248, 253, a_win),
                panel_fill: Color32::from_rgba_unmultiplied(238, 243, 250, a_bar),
                bar_fill: Color32::from_rgba_unmultiplied(242, 246, 252, a_bar),
                popup_fill: Color32::from_rgba_unmultiplied(248, 251, 255, a_pop),
                widget_bg: Color32::from_rgba_unmultiplied(222, 230, 242, 200),
                widget_hover: Color32::from_rgba_unmultiplied(206, 220, 238, 225),
                widget_active: Color32::from_rgba_unmultiplied(14, 148, 168, 230),
                border_hairline: Color32::from_rgba_unmultiplied(45, 75, 115, 42),
                border_specular: Color32::from_rgba_unmultiplied(255, 255, 255, 180),
                accent_cyan: Color32::from_rgb(14, 148, 168),
                accent_cyan_soft: Color32::from_rgba_unmultiplied(14, 148, 168, 36),
                accent_gold: Color32::from_rgb(184, 134, 58),
                text_primary: Color32::from_rgb(20, 28, 40),
                text_muted: Color32::from_rgb(88, 104, 126),
                canvas_surround: Color32::from_rgb(218, 224, 234),
            }
        }
    }
}

/// Applies the full Spatial Glassmorphism theme to the global `egui::Context`
/// so all windows, popups, dropdown menus, sliders, and controls share one cohesive design language.
pub fn apply_glass_studio_visuals(ctx: &egui::Context, dark: bool, glass_opacity: f32) {
    let t = GlassTokens::for_mode(dark, glass_opacity);
    let mut style: Style = (*ctx.style()).clone();

    // Generous, crisp studio spacing & smooth pill/rounded geometry
    style.spacing.item_spacing = egui::vec2(6.0, 6.0);
    style.spacing.button_padding = egui::vec2(8.0, 4.5);
    style.spacing.menu_margin = Margin::same(8.0);
    style.spacing.window_margin = Margin::same(11.0);
    style.spacing.indent = 16.0;
    style.spacing.slider_rail_height = 6.0;
    style.spacing.interact_size = egui::vec2(34.0, 22.0);
    style.animation_time = 0.14;

    let mut v = if dark { Visuals::dark() } else { Visuals::light() };
    v.window_fill = t.window_fill;
    v.panel_fill = t.panel_fill;
    v.faint_bg_color = if dark {
        Color32::from_rgba_unmultiplied(26, 34, 48, 160)
    } else {
        Color32::from_rgba_unmultiplied(230, 236, 246, 180)
    };
    v.extreme_bg_color = if dark {
        Color32::from_rgba_unmultiplied(9, 13, 20, 225)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 235)
    };
    v.window_rounding = Rounding::same(12.0);
    v.menu_rounding = Rounding::same(10.0);
    v.window_stroke = Stroke::new(1.0_f32, t.border_specular);
    v.window_shadow = egui::epaint::Shadow {
        offset: egui::vec2(0.0, 12.0),
        blur: 28.0,
        spread: 1.0,
        color: Color32::from_black_alpha(if dark { 145 } else { 55 }),
    };
    v.popup_shadow = egui::epaint::Shadow {
        offset: egui::vec2(0.0, 10.0),
        blur: 24.0,
        spread: 1.0,
        color: Color32::from_black_alpha(if dark { 165 } else { 65 }),
    };
    v.selection.bg_fill = t.accent_cyan_soft;
    v.selection.stroke = Stroke::new(1.2_f32, t.accent_cyan);

    // Noninteractive (labels, separators)
    v.widgets.noninteractive.bg_fill = Color32::TRANSPARENT;
    v.widgets.noninteractive.weak_bg_fill = Color32::TRANSPARENT;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, t.border_hairline);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, t.text_primary);
    v.widgets.noninteractive.rounding = Rounding::same(7.0);

    // Inactive widgets (buttons, checkboxes, combo boxes)
    v.widgets.inactive.bg_fill = t.widget_bg;
    v.widgets.inactive.weak_bg_fill = Color32::from_rgba_unmultiplied(
        t.widget_bg.r(),
        t.widget_bg.g(),
        t.widget_bg.b(),
        if dark { 135 } else { 155 },
    );
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, t.border_hairline);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, t.text_primary);
    v.widgets.inactive.rounding = Rounding::same(7.0);

    // Hovered widgets — crisp luminous cyan glass border + subtle lift
    v.widgets.hovered.bg_fill = t.widget_hover;
    v.widgets.hovered.weak_bg_fill = t.widget_hover;
    v.widgets.hovered.bg_stroke = Stroke::new(1.15_f32, t.accent_cyan);
    v.widgets.hovered.fg_stroke = Stroke::new(1.2_f32, if dark { Color32::WHITE } else { t.text_primary });
    v.widgets.hovered.rounding = Rounding::same(7.0);
    v.widgets.hovered.expansion = 0.5;

    // Active / pressed widgets
    v.widgets.active.bg_fill = t.widget_active;
    v.widgets.active.weak_bg_fill = t.widget_active;
    v.widgets.active.bg_stroke = Stroke::new(1.3_f32, t.accent_cyan);
    v.widgets.active.fg_stroke = Stroke::new(1.3_f32, Color32::WHITE);
    v.widgets.active.rounding = Rounding::same(7.0);
    v.widgets.active.expansion = 0.5;

    // Open menus / popups
    v.widgets.open.bg_fill = t.popup_fill;
    v.widgets.open.weak_bg_fill = t.popup_fill;
    v.widgets.open.bg_stroke = Stroke::new(1.2_f32, t.accent_cyan);
    v.widgets.open.fg_stroke = Stroke::new(1.0_f32, t.text_primary);
    v.widgets.open.rounding = Rounding::same(8.0);

    style.visuals = v;
    ctx.set_style(style);
}

/// Translucent smoked-glass frame for top/bottom studio bars (Menu Bar, Toolbar, Timeline).
pub fn glass_bar_frame(dark: bool, glass_opacity: f32) -> egui::Frame {
    let t = GlassTokens::for_mode(dark, glass_opacity);
    egui::Frame::none()
        .fill(t.bar_fill)
        .stroke(Stroke::new(1.0_f32, t.border_hairline))
        .inner_margin(Margin::symmetric(10.0, 4.0))
}

/// Translucent glass pill frame for floating HUD badges, toasts, and floating pucks.
pub fn glass_hud_frame(dark: bool, glass_opacity: f32) -> egui::Frame {
    let t = GlassTokens::for_mode(dark, glass_opacity);
    egui::Frame::none()
        .fill(t.popup_fill)
        .stroke(Stroke::new(1.0_f32, t.border_specular))
        .rounding(Rounding::same(10.0))
        .shadow(egui::epaint::Shadow {
            offset: egui::vec2(0.0, 6.0),
            blur: 16.0,
            spread: 0.0,
            color: Color32::from_black_alpha(if dark { 120 } else { 45 }),
        })
        .inner_margin(Margin::symmetric(12.0, 6.0))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceLayoutPreset {
    DefaultStudio,
    MinimalistFocus,
    IllustrationPro,
    AnimationSuite,
}
