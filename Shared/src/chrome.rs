use eframe::egui::{self, Color32, FontId, Stroke, TextStyle, vec2};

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
    let body = ink("text");
    let border = Stroke::new(1.0_f32, ink("line"));
    visuals.panel_fill = ink("panel");
    visuals.window_fill = ink("dialog");
    visuals.window_stroke = border;
    visuals.window_corner_radius = 9.into();
    visuals.menu_corner_radius = 5.into();
    visuals.extreme_bg_color = ink("paper");
    visuals.faint_bg_color = ink("code");
    visuals.code.bg_color = visuals.faint_bg_color;
    visuals.hyperlink_color = ink("accent");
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
    visuals.widgets.active.bg_stroke.color = ink("accent");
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

/// Keep a window's preferred sidebar widths in points and the split as a
/// fraction of the space left after the sidebars have been laid out.
#[derive(Clone, Copy)]
pub enum Divider {
    Left,
    Right,
    Split,
}

impl Divider {
    pub fn show<R>(
        self,
        root: &mut egui::Ui,
        name: &'static str,
        frame: egui::Frame,
        default: f32,
        limits: std::ops::RangeInclusive<f32>,
        draw: impl FnOnce(&mut egui::Ui) -> R,
    ) -> R {
        use egui::containers::panel::PanelState;
        let id = root.scope_id().with(name);
        let available = root.available_width();
        let scale = match self {
            Self::Split => available.max(1.),
            _ => 1.,
        };
        let left = matches!(self, Self::Left);
        let reset = root.input(|i| {
            i.pointer
                .button_double_clicked(egui::PointerButton::Primary)
        }) && PanelState::load(root.ctx(), id).is_some_and(|state| {
            let rect = state.outer_rect;
            let edge = if left { rect.right() } else { rect.left() };
            let handle = egui::Rect::from_x_y_ranges(edge..=edge, rect.y_range())
                .expand2(vec2(root.style().interaction.resize_grab_radius_side, 0.));
            root.rect_contains_pointer(handle)
        });

        // egui persists even a temporary clamp. Start each pass from the
        // user's choice so a narrow window cannot overwrite it.
        let preferred = root
            .data_mut(|data| {
                data.remove::<PanelState>(id);
                if reset {
                    data.remove::<f32>(id);
                }
                data.get_temp::<f32>(id).map_or(default, |v| v * scale)
            })
            .clamp(*limits.start(), *limits.end());
        let panel = if left {
            egui::Panel::left(name)
        } else {
            egui::Panel::right(name)
        };
        let result = panel
            .default_size(preferred)
            .size_range(limits)
            .resizable(true)
            .frame(frame)
            .show(root, |ui| {
                ui.take_available_width();
                draw(ui)
            });
        let actual = available - root.available_width();
        if (actual - preferred).abs() > 0.75 {
            root.data_mut(|data| data.insert_temp(id, actual / scale));
        }
        result.inner
    }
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

#[test]
fn source_colors_remain_readable_on_plain_and_selected_text() {
    fn luminance(c: Color32) -> f32 {
        let [r, g, b, _] = egui::Rgba::from(c).to_array();
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }
    for dark in [false, true] {
        assert_ne!(color("source", dark), color("panel", dark));
        assert_ne!(color("directive", dark), color("text", dark));
        for background in ["source", "selected"] {
            let bg = luminance(color(background, dark));
            for key in [
                "text",
                "directive",
                "definition",
                "keyword",
                "property",
                "number",
                "reference",
                "muted",
                "error",
                "value",
                "focus",
            ] {
                let fg = luminance(color(key, dark));
                let ratio = (bg.max(fg) + 0.05) / (bg.min(fg) + 0.05);
                assert!(
                    ratio >= 4.5,
                    "{key} on {background}, dark={dark}, contrast={ratio}"
                );
            }
        }
    }
}
