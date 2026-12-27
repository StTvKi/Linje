use super::{
    fields::{ACCENTS, Kind},
    tr,
};
use eframe::egui::{self, Align2, FontId, RichText, Ui, vec2};

#[derive(Clone, Copy, PartialEq)]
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

#[derive(Default)]
pub(super) struct Palette {
    menu: Option<Menu>,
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
    fn button(&self, ui: &mut Ui, width: f32, selected: bool) -> bool {
        use Kind::*;
        let name = self.name();
        let r = ui.add_sized(
            vec2(width, 54.),
            egui::Button::new("").selected(selected).corner_radius(5),
        );
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
        let painter = ui.painter();
        let ink = ui.style().interact(&r).text_color();
        let center = r.rect.center_top() + vec2(0., 17.);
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
        text(0., 23., 12., name);
        if matches!(self, Self::More(_)) {
            let p = r.rect.right_top() + vec2(-10., 10.);
            painter.add(egui::Shape::convex_polygon(
                vec![p + vec2(-3., -2.), p + vec2(3., -2.), p + vec2(0., 2.)],
                ink,
                egui::Stroke::NONE,
            ));
        }
        r.clicked()
    }
}

impl Palette {
    pub fn close(&mut self) -> bool {
        self.menu.take().is_some()
    }
    pub fn show(&mut self, ui: &mut Ui) -> Option<Insert> {
        use Icon::*;
        use Kind::*;
        use Menu as M;
        let mut insert = None;
        let keys = [
            Part(Fraction),
            Part(Root),
            Part(Power),
            Part(Index),
            Part(Sum),
            Part(Integral),
            Part(Limit),
            Part(NthRoot),
            Part(Vector),
            More(M::Matrix),
            More(M::Accents),
            More(M::Greek),
            More(M::Relations),
            More(M::Signs),
        ];
        let columns = if ui.available_width() >= 524. {
            7
        } else if ui.available_width() >= 445. {
            6
        } else {
            4
        };
        let width = ((ui.available_width() - 4. * (columns - 1) as f32) / columns as f32).floor();
        for row in keys.chunks(columns) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.;
                for key in row {
                    let selected = matches!(key,More(m) if Some(*m)==self.menu);
                    if key.button(ui, width, selected) {
                        match key {
                            Part(kind) => insert = Some(Insert::Shape(*kind)),
                            More(menu) => self.menu = (!selected).then_some(*menu),
                        }
                    }
                }
            });
        }
        if let Some(menu) = self.menu {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4., 4.);
                match menu {
                    M::Matrix => {
                        ui.label(tr("Rows × columns", "Rader × kolonner"));
                        for r in 1..=4 {
                            for c in 1..=4 {
                                if ui.button(format!("{r}×{c}")).clicked() {
                                    insert = Some(Insert::Shape(Matrix(r, c)));
                                }
                            }
                        }
                    }
                    M::Accents => {
                        for (kind, s) in ACCENTS.into_iter().zip(["ā", "â", "ȧ", "ä", "ã"]) {
                            if ui.button(format!("{s}  {}", kind.name())).clicked() {
                                insert = Some(Insert::Shape(kind));
                            }
                        }
                    }
                    _ => {
                        let chars = match menu {
                            M::Greek => "αβγδεζηθικλμνξοπρστυφχψωΓΔΘΛΞΠΣΥΦΨΩ",
                            M::Relations => "=≠≈≡<>≤≥→←⇒∈∉",
                            _ => "±∓×·÷∞∂∇∀∃∏°%()[]",
                        };
                        for ch in chars.chars() {
                            if ui
                                .add_sized(
                                    vec2(30., 29.),
                                    egui::Button::new(RichText::new(ch.to_string()).size(17.)),
                                )
                                .clicked()
                            {
                                insert = Some(Insert::Symbol(ch));
                            }
                        }
                    }
                }
            });
        }
        if insert.is_some() {
            self.close();
        }
        insert
    }
}
