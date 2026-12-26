// Small, font-independent toolbar symbols in logical points.
use super::*;
use crate::locale::pick as tr;
use egui::{Color32, Pos2, Response, Shape, Stroke};

#[derive(Clone, Copy)]
pub(super) enum Icon {
    Folder,
    Down,
    Refresh,
    Settings,
    Add,
    Filter,
    Sort,
    Search,
    Export,
}

impl Icon {
    pub(super) fn draw(self, ui: &Ui, center: Pos2, ink: Color32) {
        let p = ui.painter();
        use ark_desktop::sidebar::{Icon as Side, Mark};
        let stroke = Stroke::new(1.4_f32, ink);
        let offset = |x, y| center + vec2(x, y);
        let sidebar = |icon: Side, mark| icon.paint(p, center, ink, mark, ui.visuals().panel_fill);
        let path = |points: &[(f32, f32)]| {
            p.add(Shape::line(
                points.iter().map(|&(x, y)| offset(x, y)).collect(),
                stroke,
            ));
        };
        match self {
            Self::Folder => path(&[
                (-7., 5.5),
                (-7., -5.5),
                (-2., -5.5),
                (0., -3.5),
                (7., -3.5),
                (7., 5.5),
                (-7.6, 5.5),
            ]),
            Self::Down => path(&[(-4., -2.), (0., 2.), (4., -2.)]),
            Self::Refresh => {
                let arc = (0..=30)
                    .map(|i| {
                        let a = 0.12 + i as f32 * 0.18;
                        offset(a.cos() * 6., a.sin() * 6.)
                    })
                    .collect();
                p.add(Shape::line(arc, stroke));
                path(&[(5., -8.), (5., -3.5), (0.5, -3.5)]);
            }
            Self::Settings => {
                let gear = (0..32)
                    .map(|i| {
                        let a = (i as f32 - 0.5) * std::f32::consts::TAU / 32.;
                        let r = if i % 4 < 2 { 7.8 } else { 5.9 };
                        offset(a.cos() * r, a.sin() * r)
                    })
                    .collect();
                p.add(Shape::closed_line(gear, stroke));
                p.circle_stroke(center, 2.5, stroke);
            }
            Self::Add => sidebar(Side::Category, Mark::Add),
            Self::Sort => sidebar(Side::Sort, Mark::None),
            Self::Search => sidebar(Side::Search, Mark::None),
            Self::Filter => sidebar(Side::Filter, Mark::None),
            Self::Export => {
                path(&[(0., 2.), (0., -7.)]);
                path(&[(-3.5, -3.5), (0., -7.), (3.5, -3.5)]);
                path(&[(-6., 1.), (-6., 6.), (6., 6.), (6., 1.)]);
            }
        }
    }
}

pub(super) fn utility(ui: &mut Ui, icon: Icon, label: &str) -> Response {
    let r = ui.add(icon_button());
    decorate(ui, r, icon, label)
}

fn icon_button() -> Button<'static> {
    Button::new("").frame(false).min_size(vec2(27., 27.))
}

fn decorate(ui: &Ui, r: Response, icon: Icon, label: &str) -> Response {
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, r.enabled(), label));
    let ink = ui.style().interact(&r);
    if r.hovered() || r.has_focus() || r.is_pointer_button_down_on() {
        ui.painter().rect_filled(r.rect, 3., ink.weak_bg_fill);
    }
    icon.draw(ui, r.rect.center(), ink.text_color());
    r.on_hover_text(label)
}

pub(super) fn icon_menu(ui: &mut Ui, icon: Icon, label: &str, menu: impl FnOnce(&mut Ui)) {
    let response = ark_desktop::toolbar::menu_button(ui, icon_button(), menu).response;
    decorate(ui, response, icon, label);
}

pub(super) fn external(label: &str) -> Button<'_> {
    Button::new(label)
        .shortcut_text("↗")
        .min_size(vec2(0., 27.))
}

pub(super) fn menu_style(ui: &mut Ui, width: f32) {
    ui.set_min_width(width);
    ui.spacing_mut().button_padding = vec2(8., 4.);
    ui.spacing_mut().item_spacing.y = 2.;
    ui.spacing_mut().interact_size.y = 27.;
}

pub(super) fn menu_item(ui: &mut Ui, label: &str, enabled: bool, hint: &str) -> bool {
    let response = ui.add_enabled(enabled, Button::new(label));
    let clicked = response.clicked();
    if !hint.is_empty() {
        response.on_hover_text(hint).on_disabled_hover_text(hint);
    }
    if clicked {
        ui.close();
    }
    clicked
}

pub(super) fn project_menu(
    ui: &mut Ui,
    name: &str,
    width: f32,
    menu: impl FnOnce(&mut Ui),
) -> Response {
    ui.scope(|ui| {
        let compact = width < 92.;
        ui.set_max_width(width.max(46.));
        ui.spacing_mut().button_padding.x = if compact { 0. } else { 26. };
        ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE;
        let caption = if compact { "" } else { name };
        let button = Button::new(RichText::new(caption).heading().size(15.))
            .truncate()
            .min_size(vec2(46., ark_desktop::toolbar::BUTTON_HEIGHT));
        let r = ark_desktop::toolbar::menu_button(ui, button, |ui| {
            if compact {
                ui.set_max_width(260.);
                line(ui, RichText::new(name).strong()).on_hover_text(name);
                ui.separator();
            }
            menu(ui);
        })
        .response;
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, r.enabled(), name));
        let ink = ui.style().interact(&r).text_color();
        Icon::Folder.draw(ui, r.rect.left_center() + vec2(12., 0.), ink);
        Icon::Down.draw(ui, r.rect.right_center() - vec2(12., 0.), ink);
        r
    })
    .inner
}

pub(super) fn export_menu(ui: &mut Ui, menu: impl FnOnce(&mut Ui)) {
    let button = chrome::primary(tr("Export", "Eksporter"))
        .min_size(vec2(113., ark_desktop::toolbar::BUTTON_HEIGHT));
    let r = ark_desktop::toolbar::menu_button(ui, button, menu).response;
    let ink = ui.style().interact_selectable(&r, true).text_color();
    Icon::Export.draw(ui, r.rect.left_center() + vec2(17., 0.), ink);
    Icon::Down.draw(ui, r.rect.right_center() - vec2(16., 0.), ink);
}
