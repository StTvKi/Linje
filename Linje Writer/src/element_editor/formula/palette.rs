use super::{
    fields::{ACCENTS, Kind},
    tr,
};
use eframe::egui::{self, Align2, FontId, Popup, RichText, Ui, vec2};

#[derive(Clone, Copy, Debug, Hash)]
enum Menu {
    Greek,
    Signs,
    Relations,
    Accents,
    Matrix,
}

#[derive(Clone, Copy)]
pub(super) enum Insert {
    Shape(Kind),
    Symbol(char),
}

enum Icon {
    Part(Kind),
    More(Menu),
}

impl Icon {
    fn name(&self) -> &'static str {
        match self {
            Self::Part(k) => k.name(),
            Self::More(menu) => match menu {
                Menu::Greek => tr("Greek", "Gresk"),
                Menu::Signs => tr("Symbols", "Symboler"),
                Menu::Relations => tr("Relations", "Relasjoner"),
                Menu::Matrix => tr("Matrix", "Matrise"),
                Menu::Accents => tr("Accents", "Aksenter"),
            },
        }
    }

    fn button(&self, ui: &mut Ui, width: f32, icons: bool, compact: bool) -> Option<Insert> {
        let name = self.name();
        let menu = match self {
            Self::Part(kind) => {
                let r = ui
                    .add_sized(
                        vec2(width, if compact { 46. } else { 54. }),
                        egui::Button::new("").corner_radius(5),
                    )
                    .accessible_name(name);
                let ink = ui.style().interact(&r).text_color();
                self.paint(
                    ui,
                    r.rect.center_top() + vec2(0., if compact { 15. } else { 17. }),
                    ink,
                );
                ui.painter().text(
                    r.rect.center_bottom() - vec2(0., if compact { 9. } else { 14. }),
                    Align2::CENTER_CENTER,
                    name,
                    FontId::proportional(12.),
                    ink,
                );
                return r.clicked().then_some(Insert::Shape(*kind));
            }
            Self::More(menu) => menu,
        };
        let popup = ui.make_persistent_id(("math-menu", menu));
        let open = Popup::is_id_open(ui.ctx(), popup);
        let r = ui
            .add_sized(
                vec2(width, if compact { 28. } else { 34. }),
                egui::Button::new("").selected(open).corner_radius(5),
            )
            .accessible_name(name);
        ui.ctx().accesskit_node_builder(r.id, |node| {
            node.set_has_popup(egui::accesskit::HasPopup::Menu);
            node.set_expanded(open);
        });
        let painter = ui.painter();
        let ink = ui.style().interact(&r).text_color();
        let center = r.rect.center();
        if icons {
            self.paint(ui, r.rect.left_center() + vec2(24., 0.), ink);
        }
        painter.text(
            center + vec2(if icons { 6. } else { -8. }, 0.),
            Align2::CENTER_CENTER,
            name,
            FontId::proportional(13.),
            ink,
        );
        let p = r.rect.right_center() - vec2(14., 0.);
        let dy = if open { -2. } else { 2. };
        painter.add(egui::Shape::line(
            vec![p + vec2(-4., -dy), p + vec2(0., dy), p + vec2(4., -dy)],
            (1.5, ink),
        ));
        Popup::menu(&r)
            .id(popup)
            .accessible_name(name)
            .gap(4.)
            .width(menu.width())
            .show(|ui| menu.choices(ui))
            .and_then(|response| response.inner)
    }

    fn paint(&self, ui: &Ui, center: egui::Pos2, ink: egui::Color32) {
        use Kind::*;
        let painter = ui.painter();
        let text = |x, y, size, s: &str| {
            painter.text(
                center + vec2(x, y),
                Align2::CENTER_CENTER,
                s,
                FontId::proportional(size),
                ink,
            );
        };
        let line = |x, y, dx, dy| {
            let p = center + vec2(x, y);
            painter.line_segment([p, p + vec2(dx, dy)], (1.3, ink));
        };
        match self {
            Self::Part(Fraction) => {
                text(0., -8., 13., "a");
                line(-8., 0., 16., 0.);
                text(0., 7., 13., "b");
            }
            Self::Part(Root | NthRoot) => {
                if matches!(self, Self::Part(NthRoot)) {
                    text(-10., -7., 10., "n");
                }
                line(-12., 0., 4., 7.);
                line(-8., 7., 5., -16.);
                line(-3., -9., 14., 0.);
                text(4., 1., 17., "x");
            }
            Self::Part(Power | Index) => {
                text(-4., 0., 20., "x");
                if matches!(self, Self::Part(Power)) {
                    text(5., -7., 13., "n");
                } else {
                    text(5., 7., 13., "i");
                }
            }
            Self::Part(Vector) => {
                line(-7., -8., 14., 0.);
                line(7., -8., -4., -3.);
                line(7., -8., -4., 3.);
                text(0., 2., 18., "x");
            }
            Self::More(Menu::Accents) => {
                line(-5., -6., 5., -4.);
                line(0., -10., 5., 4.);
                text(0., 2., 18., "a");
            }
            Self::More(Menu::Matrix) => {
                for (x, dx) in [(-13., 4.), (13., -4.)] {
                    line(x, -10., 0., 20.);
                    line(x, -10., dx, 0.);
                    line(x, 10., dx, 0.);
                    for y in [-4., 4.] {
                        painter.circle_filled(center + vec2(x * 0.34, y), 1.7, ink);
                    }
                }
            }
            Self::More(Menu::Greek) => text(0., 0., 22., "α"),
            Self::More(Menu::Relations) => text(0., 0., 21., "≠"),
            Self::More(Menu::Signs) => text(0., 0., 23., "∞"),
            Self::Part(Sum) => text(0., 0., 22., "∑"),
            Self::Part(Integral) => text(0., 0., 23., "∫"),
            Self::Part(Limit) => text(0., 0., 17., "lim"),
            _ => unreachable!(),
        }
    }
}

impl Menu {
    fn width(self) -> f32 {
        match self {
            Self::Matrix => 204.,
            Self::Accents => 150.,
            Self::Greek => 444.,
            Self::Relations => 300.,
            Self::Signs => 228.,
        }
    }

    fn choices(self, ui: &mut Ui) -> Option<Insert> {
        ui.spacing_mut().item_spacing = vec2(4., 4.);
        let mut insert = None;
        match self {
            Self::Matrix => {
                ui.label(tr("Rows × columns", "Rader × kolonner"));
                for r in 1..=4 {
                    ui.horizontal(|ui| {
                        for c in 1..=4 {
                            if ui
                                .add_sized(vec2(44., 28.), egui::Button::new(format!("{r}×{c}")))
                                .clicked()
                            {
                                insert = Some(Insert::Shape(Kind::Matrix(r, c)));
                            }
                        }
                    });
                }
            }
            Self::Accents => {
                for (kind, s) in ACCENTS.into_iter().zip(["ā", "â", "ȧ", "ä", "ã"]) {
                    if ui.button(format!("{s}  {}", kind.name())).clicked() {
                        insert = Some(Insert::Shape(kind));
                    }
                }
            }
            _ => {
                let rows: &[&str] = match self {
                    Self::Greek => &["αβγδεζηθικλμ", "νξοπρστυφχψω", "ΓΔΘΛΞΠΣΥΦΨΩ"],
                    Self::Relations => &["=≠≈≡<>≤≥", "→←⇒∈∉"],
                    _ => &["±∓×·÷∞", "∂∇∀∃∏", "°%()[]"],
                };
                for row in rows {
                    ui.horizontal(|ui| {
                        for ch in row.chars() {
                            if ui
                                .add_sized(
                                    vec2(32., 29.),
                                    egui::Button::new(RichText::new(ch.to_string()).size(17.)),
                                )
                                .clicked()
                            {
                                insert = Some(Insert::Symbol(ch));
                            }
                        }
                    });
                }
            }
        }
        if insert.is_some() {
            ui.close();
        }
        insert
    }
}

fn row<const N: usize>(ui: &mut Ui, keys: [Icon; N], compact: bool) -> Option<Insert> {
    let gap = 4.;
    let menus = matches!(keys[0], Icon::More(_));
    // Keep the labels in narrow windows. Drop the menu icons before wrapping.
    let widths = keys.each_ref().map(|key| {
        let size = if menus { 13. } else { 12. };
        let text = ui.painter().layout_no_wrap(
            key.name().into(),
            FontId::proportional(size),
            ui.visuals().text_color(),
        );
        text.size().x.ceil() + if menus { 34. } else { 12. }
    });
    let full = ui.available_width();
    let icons = menus
        && widths
            .iter()
            .all(|width| (width + 40. + gap) * N as f32 <= full);
    let natural = widths.iter().sum::<f32>() + gap * (keys.len() - 1) as f32;
    let columns = if natural <= full {
        keys.len()
    } else {
        keys.len().div_ceil(2)
    };
    let mut insert = None;
    for (row, sizes) in keys.chunks(columns).zip(widths.chunks(columns)) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            if menus {
                let fill = crate::chrome::ink(ui, "paper");
                ui.visuals_mut().widgets.inactive.weak_bg_fill = fill;
            }
            let available = full - gap * (row.len() - 1) as f32;
            let equal = (available / row.len() as f32).floor();
            let extra = (available - sizes.iter().sum::<f32>()) / row.len() as f32;
            let fits = sizes.iter().all(|width| *width <= equal);
            for (key, min) in row.iter().zip(sizes) {
                let width = if fits { equal } else { (min + extra).floor() };
                if let Some(value) = key.button(ui, width, icons, compact) {
                    insert = Some(value);
                }
            }
        });
    }
    insert
}

pub(super) fn show(ui: &mut Ui, compact: bool) -> Option<Insert> {
    use Icon::*;
    use Kind::*;
    let parts = [
        Part(Fraction),
        Part(Root),
        Part(NthRoot),
        Part(Power),
        Part(Index),
        Part(Vector),
        Part(Sum),
        Part(Integral),
        Part(Limit),
    ];
    let menus = [
        More(Menu::Matrix),
        More(Menu::Accents),
        More(Menu::Greek),
        More(Menu::Relations),
        More(Menu::Signs),
    ];
    let part = row(ui, parts, compact);
    if !compact {
        ui.add_space(2.);
    }
    let menu = row(ui, menus, compact);
    part.or(menu)
}
