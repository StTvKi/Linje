use eframe::egui::{self, Color32, FontId, Stroke, TextStyle, vec2};
use serde::{Deserialize, Serialize};

// Layout persists these integer values in FolioAppearance.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum Theme {
    System = 0,
    #[default]
    Light = 1,
    Dark = 2,
    HighContrast = 3,
    Midnight = 4,
    Office = 5,
}

// The theme belongs to the same context as egui's visuals. Writer swaps
// the widget data for each macOS window, including when the first closes.
impl egui::Plugin for Theme {
    fn debug_name(&self) -> &'static str {
        "Linje appearance"
    }
}

impl Theme {
    pub const ALL: [Self; 6] = [
        Self::System,
        Self::Light,
        Self::Dark,
        Self::HighContrast,
        Self::Midnight,
        Self::Office,
    ];

    pub fn dark(self) -> bool {
        matches!(self, Self::Dark | Self::HighContrast | Self::Midnight)
    }

    pub fn source_font(self, size: f32) -> FontId {
        if self == Self::Office {
            FontId::proportional(size)
        } else {
            FontId::monospace(size)
        }
    }

    pub fn apply(self, ctx: &egui::Context) {
        *ctx.plugin_or_default::<Theme>().lock() = self;
        if self == Self::System {
            // Restore both styles after an explicit theme overrode either one.
            install_style(ctx, Self::Light);
            install_style(ctx, Self::Dark);
            ctx.set_theme(egui::ThemePreference::System);
        } else {
            install_style(ctx, self);
            ctx.set_theme(if self.dark() {
                egui::Theme::Dark
            } else {
                egui::Theme::Light
            });
        }
        ctx.request_repaint();
    }

    /// Each row of palette.json holds light, dark, high contrast, midnight and office.
    pub fn color(self, name: &str) -> Color32 {
        use std::{collections::HashMap, sync::OnceLock};
        static COLORS: OnceLock<HashMap<String, [[u8; 3]; 5]>> = OnceLock::new();
        let colors = COLORS.get_or_init(|| {
            serde_json::from_str(include_str!("../palette.json")).expect("valid shared palette")
        });
        let column = match self {
            Self::Light => 0,
            Self::Dark => 1,
            Self::HighContrast => 2,
            Self::Midnight => 3,
            Self::Office => 4,
            Self::System => unreachable!("resolve the system theme before selecting colors"),
        };
        let [r, g, b] = colors[name][column];
        Color32::from_rgb(r, g, b)
    }
}

impl From<bool> for Theme {
    fn from(dark: bool) -> Self {
        if dark { Self::Dark } else { Self::Light }
    }
}

/// Resolve System against this frame. No process-wide theme or cached OS preference.
pub fn theme(ui: &egui::Ui) -> Theme {
    match ui.ctx().with_plugin(|theme: &mut Theme| *theme) {
        Some(Theme::System) | None => Theme::from(ui.visuals().dark_mode),
        Some(theme) => theme,
    }
}

pub fn ink(ui: &egui::Ui, name: &str) -> Color32 {
    theme(ui).color(name)
}

/// Fixed backgrounds such as white paper are independent of the window.
pub fn color(name: &str, dark: bool) -> Color32 {
    Theme::from(dark).color(name)
}

pub fn install(ctx: &egui::Context, dark: bool) {
    Theme::from(dark).apply(ctx);
}

fn install_style(ctx: &egui::Context, palette: Theme) {
    let dark = palette.dark();
    // A command fired on release can move focus to a text field later in the same pass.
    ctx.options_mut(|options| {
        options.input_options.surrender_focus_on = egui::SurrenderFocusOn::Presses
    });
    let mut visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    let ink = |name| palette.color(name);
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
    if matches!(
        palette,
        Theme::HighContrast | Theme::Midnight | Theme::Office
    ) {
        visuals.weak_text_color = Some(ink("secondary"));
        visuals.warn_fg_color = ink("match");
        visuals.error_fg_color = ink("error");
        visuals.text_cursor.stroke.color = ink("focus");
        visuals.widgets.hovered.bg_stroke.color = ink("focus");
    }
    if palette == Theme::HighContrast {
        visuals.disabled_alpha = 0.7;
        visuals.widgets.active.fg_stroke.color = ink("focus");
    }
    visuals.collapsing_header_frame = false;
    visuals.indent_has_left_vline = false;
    visuals.resize_corner_size = 13.0;

    let theme = if dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    };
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

// egui draws slider rails with the checkbox fill. Scope the higher contrast
// to the rail and its handle, keeping other controls and their IDs intact.
pub(crate) fn slider(ui: &mut egui::Ui, slider: egui::Slider<'_>) -> egui::Response {
    let rail = ink(ui, "rail");
    let previous = std::mem::replace(&mut ui.visuals_mut().widgets.inactive.bg_fill, rail);
    let response = ui.add(slider);
    ui.visuals_mut().widgets.inactive.bg_fill = previous;
    response
}

pub fn primary(label: &str) -> egui::Button<'_> {
    egui::Button::new(label).selected(true).corner_radius(4)
}

pub fn search_field(ui: &mut egui::Ui, query: &mut String, label: &str) -> egui::Response {
    let response = ui
        .add(
            egui::TextEdit::singleline(query)
                .hint_text(label)
                .desired_width(180.),
        )
        .accessible_name(label);
    if response.changed() {
        ui.ctx().request_repaint();
    }
    response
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
    for theme in Theme::ALL.into_iter().filter(|t| *t != Theme::System) {
        let contrast = |key, background| {
            let bg = luminance(theme.color(background));
            let fg = luminance(theme.color(key));
            (bg.max(fg) + 0.05) / (bg.min(fg) + 0.05)
        };
        assert_ne!(theme.color("source"), theme.color("panel"));
        assert_ne!(theme.color("directive"), theme.color("text"));
        let high = theme == Theme::HighContrast;
        let mut backgrounds = vec!["source", "selected"];
        if high {
            backgrounds.extend(["button", "panel", "dialog", "paper", "over", "pressed"]);
            for background in ["dialog", "panel", "text"] {
                assert!(contrast("rail", background) >= 3.);
            }
        }
        for background in backgrounds {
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
                let ratio = contrast(key, background);
                assert!(
                    ratio >= if high { 7. } else { 4.5 },
                    "{key} on {background}, {theme:?}, contrast={ratio}"
                );
            }
            if high {
                for key in ["secondary", "accent", "cell_error", "match"] {
                    assert!(contrast(key, background) >= 7., "{key} on {background}");
                }
                assert!(contrast("line", background) >= 3.);
            }
        }
    }
}

#[test]
fn switching_themes_preserves_control_metrics_and_restores_system_colors() {
    let ctx = egui::Context::default();
    Theme::Light.apply(&ctx);
    let original = ctx.global_style();
    for choice in [
        Theme::HighContrast,
        Theme::Midnight,
        Theme::Office,
        Theme::System,
    ] {
        choice.apply(&ctx);
        ctx.data_mut(|widgets| *widgets = Default::default());
        for system in [egui::Theme::Light, egui::Theme::Dark] {
            let expected = if choice == Theme::System {
                Theme::from(system == egui::Theme::Dark)
            } else {
                choice
            };
            let _ = crate::desktop::test_frame(
                &ctx,
                egui::RawInput {
                    system_theme: Some(system),
                    ..Default::default()
                },
                |ui| {
                    assert_eq!(theme(ui), expected);
                    assert_eq!(ui.visuals().panel_fill, expected.color("panel"));
                    assert_eq!(ui.visuals().dark_mode, expected.dark());
                    assert_eq!(ui.style().spacing, original.spacing);
                    assert_eq!(ui.style().text_styles, original.text_styles);
                    assert_eq!(
                        theme(ui).source_font(17.),
                        if choice == Theme::Office {
                            FontId::proportional(17.)
                        } else {
                            FontId::monospace(17.)
                        }
                    );
                },
            );
        }
    }
}
