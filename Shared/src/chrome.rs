use eframe::egui::{self, Color32, FontId, Stroke, TextStyle, vec2};

use crate::paper::{Ink, preview_color};

/// Palette shared by all applications. Loaded once from the bundled data.
pub fn color(name: &str, dark: bool) -> Color32 {
    use std::{collections::HashMap, sync::OnceLock};
    static COLORS: OnceLock<HashMap<String, [[u8; 3]; 2]>> = OnceLock::new();
    let colors = COLORS.get_or_init(|| {
        serde_json::from_str(include_str!("../palette.json")).expect("valid shared palette")
    });
    let [r, g, b] = colors[name][usize::from(dark)];
    Color32::from_rgb(r, g, b)
}
pub fn workspace_color(dark: bool) -> Color32 {
    color("workspace", dark)
}

pub fn apply_appearance(ctx: &egui::Context, dark: bool, system: bool) {
    if system {
        install(ctx, false);
        install(ctx, true);
        ctx.set_theme(egui::ThemePreference::System);
    } else {
        install(ctx, dark);
    }
}

pub fn install(ctx: &egui::Context, dark: bool) {
    // A command fired on release can move focus to a text field later in the same pass.
    ctx.options_mut(|options| {
        options.input_options.surrender_focus_on = egui::SurrenderFocusOn::Presses
    });
    let mut visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    let ink = |name| color(name, dark);
    let body = preview_color(dark, Ink::Body);
    let border = Stroke::new(1.0_f32, ink("line"));
    visuals.panel_fill = ink("panel");
    visuals.window_fill = ink("dialog");
    visuals.window_stroke = border;
    visuals.window_corner_radius = 9.into();
    visuals.menu_corner_radius = 5.into();
    visuals.extreme_bg_color = preview_color(dark, Ink::Paper);
    visuals.faint_bg_color = preview_color(dark, Ink::Code);
    visuals.code.bg_color = visuals.faint_bg_color;
    visuals.hyperlink_color = preview_color(dark, Ink::Accent);
    visuals.selection.bg_fill = ink("selected");
    visuals.selection.stroke = Stroke::new(1.0_f32, ink("focus"));
    visuals.widgets.noninteractive.bg_fill = ink("panel");
    visuals.widgets.noninteractive.bg_stroke = border;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, body);
    for (widget, fill) in [
        (&mut visuals.widgets.inactive, "button"),
        (&mut visuals.widgets.hovered, "over"),
        (&mut visuals.widgets.active, "pressed"),
        (&mut visuals.widgets.open, "over"),
    ] {
        widget.bg_fill = ink(fill);
        widget.weak_bg_fill = ink(fill);
        widget.bg_stroke = border;
        widget.fg_stroke = Stroke::new(1.0_f32, body);
        widget.expansion = 0.0;
        widget.corner_radius = 4.into();
    }
    visuals.widgets.active.bg_stroke.color = preview_color(dark, Ink::Accent);
    visuals.collapsing_header_frame = false;
    visuals.indent_has_left_vline = false;
    visuals.resize_corner_size = 13.0;

    let theme = if dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    };
    ctx.set_theme(theme);
    ctx.style_mut_of(theme, |style| {
        style.visuals = visuals;
        style.text_styles.insert(
            TextStyle::Heading,
            crate::fonts::writing_font(crate::document_style::Family::Arial, 14.0, true, false),
        );
        style
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(14.0));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::proportional(13.0));
        style.spacing.button_padding = vec2(9.0, 4.0);
        style.spacing.interact_size.y = 24.0;
        style.spacing.item_spacing = vec2(7.0, 5.0);
        style.spacing.combo_height = 240.0;
        style.spacing.menu_margin = egui::Margin::same(5);
    });
}

pub fn section(ui: &mut egui::Ui, label: &str) {
    ui.heading(label);
}

pub fn control(ui: &mut egui::Ui, selected: bool, label: &str) -> egui::Response {
    let response = ui.add(egui::Button::new(label).selected(selected).corner_radius(4));
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, label)
    });
    response
}

pub fn primary(label: &str) -> egui::Button<'_> {
    egui::Button::new(label).selected(true).corner_radius(4)
}

pub fn menu_row(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.scope(|ui| {
        let inactive = &mut ui.visuals_mut().widgets.inactive;
        inactive.weak_bg_fill = Color32::TRANSPARENT;
        inactive.bg_stroke = Stroke::NONE;
        ui.add(
            egui::Button::new(label)
                .wrap()
                .min_size(vec2(ui.available_width(), ui.spacing().interact_size.y)),
        )
    })
    .inner
}

pub const CONTROL_HEIGHT: f32 = 24.0;
pub fn setting_row(
    ui: &mut egui::Ui,
    label: impl Into<egui::WidgetText>,
    field: impl FnOnce(&mut egui::Ui) -> (egui::Response, bool),
) -> bool {
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), CONTROL_HEIGHT),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            // Reserve the control first and wrap translated labels in the remaining space.
            ui.spacing_mut().item_spacing.x = ui.spacing().item_spacing.x.max(12.);
            let (field, changed) = field(ui);
            let label = ui
                .with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(label).wrap())
                })
                .inner;
            field.labelled_by(label.id);
            changed
        },
    )
    .inner
}
