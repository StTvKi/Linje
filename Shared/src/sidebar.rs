//! Sidebar artwork in Linje Layout's coordinates. A 24-unit span is 20 points.
//! Most objects occupy 22 × 18 units. The lower right corner belongs to
//! the action mark, which cuts into the object instead of touching its lines.
use eframe::egui::{self, Color32, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, vec2};
mod symbols;

const SCALE: f32 = 20. / 24.;
const WEIGHT: f32 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Defaults,
    TextBox,
    Shapes,
    Geometry,
    Paint,
    Row,
    Layers,
    Columns,
    Divider,
    Type,
    TitlePage,
    Contents,
    PageBreak,
    Table,
    Math,
    Footnote,
    Diagram,
    Code,
    Task,
    Callout,
    Image,
    Link,
    Name,
    Sum,
    Total,
    Function,
    Power,
    Unit,
    Currency,
    Convert,
    ColumnNames,
    Search,
    Filter,
    Sort,
    Category,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    None,
    Add,
    Edit,
}

/// Geometry for icon-only rails. A full-height rail starts on the same
/// optical baseline as Linje Layout's first, captioned button. Compact windows
/// spend the gaps first and retain a single column of reachable tools.
fn rail_style(root: &egui::Ui) -> (egui::Frame, f32) {
    // Keep the original editor width when page layout leaves little room.
    let compact = root.available_rect_before_wrap().width() <= 690.;
    let frame = egui::Frame::new()
        .fill(root.visuals().panel_fill)
        .inner_margin(egui::Margin::symmetric(if compact { 4 } else { 5 }, 10));
    (frame, if compact { 38. } else { 48. })
}

pub fn rail(root: &mut egui::Ui, id: &'static str) -> egui::Panel {
    let (frame, width) = rail_style(root);
    egui::Panel::left(id)
        .exact_size(width)
        .resizable(false)
        .show_separator_line(true)
        .frame(frame)
}
pub fn editor_rail(root: &mut egui::Ui, id: &'static str) -> egui::Panel {
    let panel = rail(root, id);
    if root.available_width() >= 970. {
        panel.exact_size(150.)
    } else {
        panel
    }
}

pub fn resizable_rail<R>(
    root: &mut egui::Ui,
    id: &'static str,
    reserve: f32,
    draw: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    editor_tools(root, id, reserve, 970., draw)
}
pub fn editor_tools<R>(
    root: &mut egui::Ui,
    id: &'static str,
    reserve: f32,
    caption_width: f32,
    draw: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let (frame, min) = rail_style(root);
    let available = root.available_width();
    let preferred = if available >= 970. {
        150.
    } else if available >= caption_width {
        132.
    } else {
        min
    };
    let max = (available * 0.32)
        .min(208.)
        .min(available - reserve)
        .max(min);
    crate::chrome::Divider::Left.show(root, id, frame, preferred, min..=max, draw)
}

pub fn group(ui: &egui::Ui) {
    let y = ui.cursor().top() - ui.spacing().item_spacing.y * 0.5;
    ui.painter().hline(
        ui.max_rect().x_range(),
        y,
        ui.visuals().widgets.noninteractive.bg_stroke,
    );
}

pub fn rail_buttons(ui: &mut egui::Ui, count: usize) -> egui::Vec2 {
    let step = (ui.available_height() / count as f32)
        .floor()
        .clamp(22., 42.);
    let gap = (step - 32.).clamp(0., 4.);
    let height = step - gap;
    ui.spacing_mut().item_spacing.y = gap;
    ui.spacing_mut().interact_size.y = height.min(24.);
    vec2(ui.available_width(), height)
}

/// Keep input handling and accessibility labels in the owning application.
pub fn paint_button(ui: &egui::Ui, response: &egui::Response, icon: Icon, mark: Mark, name: &str) {
    let visuals = ui.style().interact(response);
    let active = response.hovered() || response.has_focus() || response.is_pointer_button_down_on();
    let (ink, background) = if mark == Mark::Edit {
        (
            ui.visuals().selection.stroke.color,
            if active {
                visuals.bg_fill
            } else {
                ui.visuals().selection.bg_fill
            },
        )
    } else {
        (
            visuals.text_color(),
            if active {
                visuals.bg_fill
            } else {
                ui.visuals().panel_fill
            },
        )
    };
    if active || mark == Mark::Edit {
        ui.painter().rect_filled(response.rect, 6, background);
    }
    let mut center = response.rect.center();
    if response.rect.width() >= 100. {
        center.x = response.rect.left() + 18.;
        let mut label = egui::text::LayoutJob::simple(
            name.to_owned(),
            egui::TextStyle::Button.resolve(ui.style()),
            ink,
            response.rect.width() - 42.,
        );
        label.wrap.max_rows = 1;
        label.wrap.break_anywhere = true;
        let text = ui.painter().layout_job(label);
        ui.painter()
            .galley(center + vec2(20., -0.5 * text.size().y), text, ink);
    }
    icon.paint(ui.painter(), center, ink, mark, background);
}

struct Pen<'a> {
    p: &'a Painter,
    center: Pos2,
    stroke: Stroke,
}

impl Pen<'_> {
    fn at(&self, x: f32, y: f32) -> Pos2 {
        self.center + vec2(x, y) * SCALE
    }
    fn line(&self, x: f32, y: f32, u: f32, v: f32) {
        self.p
            .line_segment([self.at(x, y), self.at(u, v)], self.stroke);
    }
    fn path(&self, points: &[(f32, f32)]) {
        self.p.add(egui::Shape::line(
            points.iter().map(|&(x, y)| self.at(x, y)).collect(),
            self.stroke,
        ));
    }
    fn outline(&self, points: &[(f32, f32)]) {
        self.p.add(egui::Shape::closed_line(
            points.iter().map(|&(x, y)| self.at(x, y)).collect(),
            self.stroke,
        ));
    }
    fn frame(&self, x: f32, y: f32, u: f32, v: f32) {
        self.p.rect_stroke(
            Rect::from_min_max(self.at(x, y), self.at(u, v)),
            2,
            self.stroke,
            StrokeKind::Inside,
        );
    }
    fn dot(&self, x: f32, y: f32) {
        self.p.circle_filled(self.at(x, y), 1.05, self.stroke.color);
    }
    fn ring(&self, x: f32, y: f32, r: f32) {
        self.p.circle_stroke(self.at(x, y), r * SCALE, self.stroke);
    }
}

impl Icon {
    pub fn paint(self, p: &Painter, center: Pos2, color: Color32, mark: Mark, background: Color32) {
        let pen = Pen {
            p,
            center,
            stroke: Stroke::new(WEIGHT, color),
        };
        let line = |x, y, u, v| pen.line(x, y, u, v);
        let frame = |x, y, u, v| pen.frame(x, y, u, v);
        match self {
            Self::TextBox => {
                frame(-11., -9., 11., 9.);
                line(-5., -4., 5., -4.);
                line(0., -4., 0., 5.);
                line(-2., 5., 2., 5.);
            }
            Self::Shapes => {
                pen.ring(-5., -4., 5.5);
                line(-1., 7., 5., -5.);
                line(5., -5., 11., 7.);
                line(11., 7., -1., 7.);
            }
            Self::Geometry => {
                frame(-6., -3., 10., 9.);
                line(-6., -8., 10., -8.);
                for x in [-6., 10.] {
                    line(x, -10., x, -6.);
                }
                line(-11., -3., -11., 9.);
                for y in [-3., 9.] {
                    line(-13., y, -9., y);
                }
            }
            Self::Paint => {
                pen.ring(0., 0., 10.);
                for (x, y) in [(-5., -1.), (-2., -5.), (3., -4.), (5., 1.)] {
                    pen.ring(x, y, 1.);
                }
                pen.ring(-2., 4., 2.);
            }
            Self::Layers => {
                for y in [-5., 0., 5.] {
                    line(-11., y, 0., y + 5.);
                    line(0., y + 5., 11., y);
                }
                line(-11., -5., 0., -10.);
                line(0., -10., 11., -5.);
            }
            Self::Row => {
                for x in [-12., -3., 6.] {
                    frame(x, -9., x + 6., 9.);
                }
            }
            Self::Columns => {
                for x in [-11., 2.] {
                    for y in [-7.5, -2.5, 2.5, 7.5] {
                        line(x, y, x + if y == 7.5 { 6. } else { 9. }, y);
                    }
                }
            }
            Self::Divider => {
                line(-12., -3., 12., -3.);
                for x in [-12., -5., 2., 9.] {
                    line(x, 2., x + 3., 2.);
                }
            }
            Self::Type => {
                p.text(
                    center,
                    egui::Align2::CENTER_CENTER,
                    "Aa",
                    FontId::proportional(17.),
                    color,
                );
            }
            Self::Defaults => {
                for (y, x) in [(-7., -4.), (0., 5.), (7., -2.)] {
                    line(-10., y, x - 2.5, y);
                    line(x + 2.5, y, 10., y);
                    pen.ring(x, y, 2.5);
                }
            }
            Self::TitlePage => {
                frame(-8., -10., 8., 10.);
                line(-4., -4., 4., -4.);
                line(-4., -4., -4., -2.);
                line(4., -4., 4., -2.);
                line(0., -4., 0., 2.);
                line(-2., 2., 2., 2.);
                line(-4., 6., 4., 6.);
            }
            Self::Contents => {
                for (y, x) in [(-7., -10.), (0., -6.), (7., -6.)] {
                    line(x, y, 1., y);
                    pen.dot(4., y);
                    line(8., y, 10., y);
                }
            }
            Self::PageBreak => {
                for d in [-1., 1.] {
                    pen.path(&[
                        (-8., 4. * d),
                        (-8., 6.5 * d),
                        (-7.5, 7.6 * d),
                        (-6.5, 8. * d),
                        (6.5, 8. * d),
                        (7.5, 7.6 * d),
                        (8., 6.5 * d),
                        (8., 4. * d),
                    ]);
                }
                for x in [-12., -5., 2., 9.] {
                    line(x, 0., x + 3., 0.);
                }
            }
            Self::Table => {
                frame(-11., -9., 11., 9.);
                line(-10., -2.5, 10., -2.5);
                line(-3., -2.5, -3., 8.);
                line(-10., 3., 10., 3.);
            }
            Self::Math => {
                pen.path(&[(-12., 0.), (-9., -1.), (-6., 7.), (-2., -9.), (10., -9.)]);
                line(0., -4., 5., 2.);
                line(6., -4., -1., 2.);
            }
            Self::Footnote => {
                line(-11., -6., 0., -6.);
                line(-11., 0., 1., 0.);
                line(-11., 7., 6., 7.);
                pen.path(&[(4., -6.), (7., -9.), (7., 0.)]);
                line(4., 0., 10., 0.);
            }
            Self::Diagram => {
                // Keep both nodes clear of the action mark.
                frame(0., -10., 11., -1.);
                frame(-11., 1., 0., 10.);
                pen.path(&[(-6., 2.), (-6., -5.5), (1., -5.5)]);
            }
            Self::Code => {
                for d in [-1., 1.] {
                    pen.path(&[(6. * d, -6.), (11.5 * d, 0.), (6. * d, 6.)]);
                }
                line(2.5, -9., -2.5, 9.);
            }
            Self::Task => {
                frame(-10., -9., 10., 9.);
                pen.path(&[(-5., 0.), (-1.5, 3.5), (5., -3.5)]);
            }
            Self::Callout => {
                pen.outline(&[
                    (-7., 4.),
                    (-8.5, 4.),
                    (-9.6, 3.5),
                    (-10., 2.5),
                    (-10., -7.5),
                    (-9.6, -8.5),
                    (-8.5, -9.),
                    (8.5, -9.),
                    (9.6, -8.5),
                    (10., -7.5),
                    (10., 2.5),
                    (9.6, 3.5),
                    (8.5, 4.),
                    (-0.5, 4.),
                    (-7., 9.),
                ]);
                line(0., -7., 0., -3.);
                pen.dot(0., 0.5);
            }
            Self::Image => {
                frame(-11., -9., 11., 9.);
                pen.path(&[(-10., 5.), (-3., -1.), (0., 2.), (4., -2.), (10., 4.)]);
                pen.dot(-6., -4.);
            }
            Self::Link => {
                // Two open links, reflected through the centre, clear of the add mark.
                for d in [-1., 1.] {
                    pen.path(&[
                        (0., -4. * d),
                        (4.5 * d, -8.5 * d),
                        (6.5 * d, -9.4 * d),
                        (8.5 * d, -9. * d),
                        (10. * d, -7.5 * d),
                        (10.4 * d, -5.5 * d),
                        (9.5 * d, -3.5 * d),
                        (5. * d, 1. * d),
                        (3. * d, 1.8 * d),
                        (1.5 * d, 1.5 * d),
                    ]);
                }
                line(-4., 4., 4., -4.);
            }
            Self::Search => {
                pen.ring(-2., -2., 7.);
                line(3., 3., 10., 10.);
            }
            Self::Sort => {
                for (y, end) in [(-7., 11.), (0., 8.), (7., 5.)] {
                    line(-1., y, end, y);
                }
                line(-7., -8., -7., 8.);
                pen.path(&[(-11., 4.), (-7., 8.), (-3., 4.)]);
            }
            Self::Filter => {
                pen.outline(&[
                    (-9., -7.),
                    (9., -7.),
                    (10., -6.),
                    (10., -4.5),
                    (2., 2.5),
                    (2., 8.),
                    (-2., 10.),
                    (-2., 2.5),
                    (-10., -4.5),
                    (-10., -6.),
                ]);
            }
            Self::Category => {
                pen.outline(&[
                    (-3., -8.),
                    (8., -8.),
                    (9., -7.),
                    (9., 7.),
                    (8., 8.),
                    (-3., 8.),
                    (-11., 0.),
                ]);
                pen.ring(-4., 0., 1.8);
            }
            Self::Name => pen.name(),
            Self::Sum => pen.sum(),
            Self::Total => pen.total(),
            Self::Function => pen.function(),
            Self::Power => pen.power(),
            Self::Unit => pen.unit(),
            Self::Currency => pen.currency(),
            Self::Convert => pen.convert(),
            Self::ColumnNames => pen.column_names(),
        }
        if mark != Mark::None {
            badge(p, pen.at(12., 7.), mark == Mark::Edit, color, background);
        }
    }
}

/// Standalone version of the pencil on editable sidebar tools.
pub fn edit_mark(ui: &mut egui::Ui, hint: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(23., 25.), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), hint));
    let style = ui.style().interact(&response);
    if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect, 4., style.weak_bg_fill);
    }
    badge(
        ui.painter(),
        rect.center(),
        true,
        style.fg_stroke.color,
        Color32::TRANSPARENT,
    );
    response.on_hover_text(hint)
}

fn badge(p: &egui::Painter, c: egui::Pos2, edit: bool, ink: Color32, bg: Color32) {
    p.circle_filled(c, 6., bg);
    if edit {
        p.line_segment(
            [c + vec2(-2., 2.) * SCALE, c + vec2(3., -3.) * SCALE],
            (2.5, ink),
        );
        p.circle_filled(c + vec2(-3.5, 3.5) * SCALE, 0.9, ink);
        p.line_segment(
            [c + vec2(3.8, -3.8) * SCALE, c + vec2(4.7, -4.7) * SCALE],
            (2.5, ink),
        );
    } else {
        p.hline(c.x - 3.5..=c.x + 3.5, c.y, (1.5, ink));
        p.vline(c.x, c.y - 3.5..=c.y + 3.5, (1.5, ink));
    }
}

pub const COMPACT_WIDTH: f32 = 830.;

pub fn navigator(root: &mut egui::Ui, layout_open: bool, draw: impl FnOnce(&mut egui::Ui)) {
    let ctx = root.ctx().clone();
    let available = root.available_width();
    let width = if layout_open && available < 460. {
        (available * 0.24).max(90.)
    } else {
        (available * 0.30).clamp(162., 218.)
    };
    let min = (available * 0.24).clamp(90., 136.);
    let max = (available * 0.44).min(420.).min(available - 252.).max(min);
    crate::chrome::Divider::Left.show(
        root,
        "heading-outline",
        egui::Frame::side_top_panel(&ctx.global_style())
            .inner_margin(egui::Margin::symmetric(8, 12)),
        width,
        min..=max,
        draw,
    );
}
