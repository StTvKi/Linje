//! Measure the editable fields independently from the paper preview. The
//! paint order may differ from keyboard order (e.g. upper and lower bounds).
use super::fields::{Fields, Kind, Piece, Row, Span, edge_label};
use eframe::egui::{self, Align2, FontId, Rect, Ui, Vec2, vec2};

pub(super) const EDGE_WIDTH: f32 = 80.;

#[derive(Default)]
pub(super) struct Plan {
    size: Vec2,
    pub inputs: Vec<(usize, Rect)>,
    marks: Vec<(Vec2, Mark)>,
    highlight: Option<Rect>,
}

enum Mark {
    Glyph(String, f32),
    Line(Vec2),
}

pub(super) fn insertion_point(ui: &Ui, rect: Rect, hovered: bool) {
    let ink = |name| crate::chrome::ink(ui, name);
    let r = Rect::from_center_size(rect.center(), vec2(12., 18.));
    if hovered {
        ui.painter().rect(
            r.expand(1.),
            3,
            ink("over"),
            (1., ink("accent")),
            egui::StrokeKind::Inside,
        );
    } else {
        ui.painter().extend(egui::Shape::dashed_line(
            &[
                r.left_top(),
                r.right_top(),
                r.right_bottom(),
                r.left_bottom(),
                r.left_top(),
            ],
            (1., ink("secondary").gamma_multiply(0.65)),
            3.,
            3.,
        ));
    }
}

impl Plan {
    fn add(&mut self, other: Self, offset: Vec2) {
        self.size = self.size.max(other.size + offset);
        if let Some(rect) = other.highlight {
            let rect = rect.translate(offset);
            self.highlight = Some(self.highlight.map_or(rect, |r| r.union(rect)));
        }
        self.inputs.extend(
            other
                .inputs
                .into_iter()
                .map(|(id, r)| (id, r.translate(offset))),
        );
        self.marks
            .extend(other.marks.into_iter().map(|(p, m)| (p + offset, m)));
    }
    fn line(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.marks.push((vec2(x, y), Mark::Line(vec2(w, h))));
    }
    fn glyph(s: &str, width: f32, height: f32, font: f32) -> Self {
        let size = vec2(width, height);
        Self {
            size,
            marks: vec![(size * 0.5, Mark::Glyph(s.into(), font))],
            ..Default::default()
        }
    }
    fn horizontal(items: Vec<Self>) -> Self {
        let h = items.iter().map(|p| p.size.y).fold(0., f32::max);
        let mut out = Self::default();
        for item in items {
            let y = (h - item.size.y) * 0.5;
            out.add(item, vec2(out.size.x, y));
        }
        out
    }
    fn vertical(items: Vec<Self>, gap: f32) -> Self {
        let w = items.iter().map(|p| p.size.x).fold(0., f32::max);
        let mut out = Self::default();
        for (i, item) in items.into_iter().enumerate() {
            let x = (w - item.size.x) * 0.5;
            out.add(item, vec2(x, out.size.y + if i == 0 { 0. } else { gap }));
        }
        out
    }
    fn group(kind: Kind, mut children: Vec<Self>) -> Self {
        use Kind::*;
        let mut out = Self::default();
        match kind {
            Fraction => {
                let y = children[0].size.y + 5.;
                out = Self::vertical(children, 10.);
                out.line(0., y, out.size.x, 0.);
            }
            NthRoot => {
                let degree = children.remove(0);
                let root = Self::group(Root, children);
                let offset = vec2(degree.size.x - 5., degree.size.y * 0.55);
                out.add(degree, Vec2::ZERO);
                out.add(root, offset);
            }
            Root => {
                let h = children[0].size.y + 6.;
                out.add(children.remove(0), vec2(23., 6.));
                out.line(2., h * 0.55, 5., -2.);
                out.line(7., h * 0.55 - 2., 6., h * 0.45);
                out.line(13., h - 2., 7., -(h - 4.));
                out.line(20., 2., out.size.x - 20., 0.);
            }
            Power | Index => {
                let script = children.pop().unwrap();
                let base = children.pop().unwrap();
                let dy = script.size.y.min(base.size.y) * 0.45;
                let x = base.size.x;
                out.add(
                    base,
                    vec2(
                        0.,
                        if kind == Power {
                            script.size.y - dy
                        } else {
                            0.
                        },
                    ),
                );
                out.add(
                    script,
                    vec2(x, if kind == Index { out.size.y - dy } else { 0. }),
                );
            }
            Scripts { upper_first } => {
                let base = children.remove(0);
                if !upper_first {
                    children.reverse();
                }
                out = Self::horizontal(vec![base, Self::vertical(children, 4.)]);
            }
            Fence(left, right) => {
                let body = children.remove(0);
                let h = body.size.y;
                let delimiter = |ch: char| {
                    if ch == '.' {
                        Self::default()
                    } else {
                        Self::glyph(&ch.to_string(), 22., h, h.min(46.))
                    }
                };
                out = Self::horizontal(vec![delimiter(left), body, delimiter(right)]);
            }
            Braces => out = children.remove(0),
            Styled(_) => {
                let label = kind.name();
                let tag = Self::glyph(label, 8. * label.chars().count() as f32, 15., 11.);
                out = Self::vertical(vec![tag, children.remove(0)], 1.);
            }
            Sum | Integral => {
                let low = children.remove(0);
                let high = children.remove(0);
                let op = Self::glyph(if kind == Sum { "∑" } else { "∫" }, 36., 30., 27.);
                let limits = Self::vertical(vec![high, op, low], 1.);
                if kind == Integral {
                    children.insert(1, Self::glyph("d", 16., 24., 17.));
                }
                children.insert(0, limits);
                out = Self::horizontal(children);
            }
            Limit => {
                let below = children.remove(0);
                let limits = Self::vertical(vec![Self::glyph("lim", 38., 24., 18.), below], 2.);
                out = Self::horizontal(vec![limits, children.remove(0)]);
            }
            Matrix(r, c) => {
                let mut widths = vec![0f32; c];
                let mut heights = vec![0f32; r];
                for (i, cell) in children.iter().enumerate() {
                    widths[i % c] = widths[i % c].max(cell.size.x);
                    heights[i / c] = heights[i / c].max(cell.size.y);
                }
                let mut y = 3.;
                let mut cells = children.into_iter();
                for h in heights {
                    let mut x = 9.;
                    for w in &widths {
                        let cell = cells.next().unwrap();
                        let offset = vec2(x, y) + (vec2(*w, h) - cell.size) * 0.5;
                        out.add(cell, offset);
                        x += w + 4.;
                    }
                    y += h + 3.;
                    out.size = vec2(x + 5., y);
                }
            }
            Vector | Bar | Hat | Dot | DoubleDot | Tilde => {
                out.add(children.remove(0), vec2(0., 11.));
                let x = out.size.x * 0.5;
                if matches!(kind, Vector | Bar) {
                    out.line(4., 6., out.size.x - 8., 0.);
                    if kind == Vector {
                        for dy in [-4., 4.] {
                            out.line(out.size.x - 4., 6., -6., dy);
                        }
                    }
                } else {
                    let sign = match kind {
                        Hat => "^",
                        Dot => "·",
                        DoubleDot => "··",
                        _ => "~",
                    };
                    out.marks.push((
                        vec2(x, if kind == Hat { 10. } else { 5. }),
                        Mark::Glyph(sign.into(), 19.),
                    ));
                }
            }
        }
        out
    }

    pub fn measure(ui: &Ui, fields: &Fields, active: usize, selected: Option<&Span>) -> Self {
        let mut build = |i: usize| {
            let f = &fields.slots[i];
            let text = f.input.value.as_str();
            let width = if fields.compact(i, active) {
                20.
            } else if fields.edge(i) && !f.required && text.is_empty() {
                EDGE_WIDTH
            } else {
                let label = if text.is_empty() { &f.label } else { text };
                let size = ui
                    .painter()
                    .layout_no_wrap(
                        label.into(),
                        FontId::proportional(if text.is_empty() { 13. } else { 16. }),
                        ui.visuals().text_color(),
                    )
                    .size();
                (size.x + 28.).clamp(
                    if f.depth == 0 && f.required {
                        260.
                    } else {
                        68.
                    },
                    320.,
                )
            };
            let size = vec2(width, 34.);
            Self {
                size,
                inputs: vec![(
                    i,
                    Rect::from_min_size(egui::pos2(2., 1.), size - vec2(4., 2.)),
                )],
                highlight: selected
                    .filter(|s| s.slots.contains(&i) && !text.is_empty())
                    .map(|_| Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            }
        };
        fn row(r: &Row, build: &mut impl FnMut(usize) -> Plan, selected: Option<&Span>) -> Plan {
            Plan::horizontal(
                r.0.iter()
                    .map(|piece| match piece {
                        Piece::Text(i) => build(*i),
                        Piece::Group(kind, items, span) => {
                            let mut plan = Plan::group(
                                *kind,
                                items.iter().map(|r| row(r, build, selected)).collect(),
                            );
                            // Enclose the radical, fraction bar and other marks only
                            // when the complete structure belongs to the selection.
                            if selected.is_some_and(|s| s.contains(span)) {
                                plan.highlight =
                                    Some(Rect::from_min_size(egui::Pos2::ZERO, plan.size));
                            }
                            plan
                        }
                    })
                    .collect(),
            )
        }
        let mut plan = row(&fields.row, &mut build, selected);
        plan.inputs.sort_by_key(|(index, _)| *index);
        plan
    }

    // Use the same layout as the real expression. The user can choose a
    // position by sight, even in a matrix or an operator with several limits.
    pub fn placement(ui: &mut Ui, kind: Kind) -> Option<usize> {
        let (source, _) = kind.wrap("");
        let mut view = Fields::read(&source).expect("palette template");
        for (index, field) in view.slots.iter_mut().filter(|f| f.required).enumerate() {
            use super::tr;
            match kind {
                Kind::Fraction => {
                    field.label = if index == 0 {
                        tr("Above the line", "Over streken")
                    } else {
                        tr("Below the line", "Under streken")
                    }
                    .into()
                }
                Kind::Matrix(_, cols) => {
                    field.label = format!("{}, {}", index / cols + 1, index % cols + 1)
                }
                _ => {}
            }
        }
        let plan = Self::measure(ui, &view, 0, None);
        let (area, _) = ui.allocate_exact_size(
            vec2(ui.available_width(), plan.size.y.max(74.)),
            egui::Sense::hover(),
        );
        let origin = area.center() - plan.size * 0.5;
        plan.paint(ui, origin);
        let mut chosen = None;
        for (index, (id, rect)) in plan
            .inputs
            .iter()
            .filter(|(id, _)| view.slots[*id].required)
            .enumerate()
        {
            let button = egui::Button::new(egui::RichText::new(&view.slots[*id].label).size(13.));
            if ui.place(rect.translate(origin.to_vec2()), button).clicked() {
                chosen = Some(index);
            }
        }
        chosen
    }

    // An empty outer field already carries its label. Once it has text, keep
    // the same control beside it as a shortcut into the existing field.
    pub fn canvas(&self, ui: &mut Ui, fields: &Fields, height: f32) -> (egui::Pos2, Option<usize>) {
        let first = &fields.slots[0];
        let last = fields.slots.last().unwrap();
        let before = !first.input.value.is_empty();
        let after = !last.input.value.is_empty();
        let left = if before { EDGE_WIDTH } else { 0. };
        let right = if after { EDGE_WIDTH } else { 0. };
        let size = vec2(ui.available_width(), height).max(self.size + vec2(left + right + 16., 0.));
        let (canvas, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let origin = canvas.center() - self.size * 0.5 + vec2((left - right) * 0.5, 0.);
        let mut jump = None;
        let muted = crate::chrome::ink(ui, "secondary");
        ui.visuals_mut().widgets.inactive.weak_bg_fill = crate::chrome::ink(ui, "code");
        for (show, start, x, offset) in [
            (before, true, origin.x - left, first.bytes.start),
            (after, false, origin.x + self.size.x, last.bytes.end),
        ] {
            if show {
                let rect = Rect::from_min_size(
                    egui::pos2(x + 2., canvas.center().y - 16.),
                    vec2(EDGE_WIDTH - 4., 32.),
                );
                let label = egui::RichText::new(edge_label(start))
                    .size(13.)
                    .color(muted);
                if ui.put(rect, egui::Button::new(label)).clicked() {
                    jump = Some(offset);
                }
            }
        }
        (origin, jump)
    }

    pub fn paint(&self, ui: &Ui, origin: egui::Pos2) {
        if let Some(rect) = self.highlight {
            ui.painter().rect(
                rect.translate(origin.to_vec2()).expand(2.),
                5,
                crate::chrome::ink(ui, "selected"),
                (1.5, crate::chrome::ink(ui, "focus")),
                egui::StrokeKind::Inside,
            );
        }
        let ink = ui.visuals().text_color();
        for (offset, mark) in &self.marks {
            let p = origin + *offset;
            match mark {
                Mark::Line(d) => {
                    ui.painter().line_segment([p, p + *d], (1.4, ink));
                }
                Mark::Glyph(s, size) => {
                    ui.painter().text(
                        p,
                        Align2::CENTER_CENTER,
                        s,
                        FontId::proportional(*size),
                        ink,
                    );
                }
            }
        }
    }
}
