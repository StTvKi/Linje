use super::{model::*, tr, tr_format};
use crate::mermaid::Routing;
use eframe::egui::{self, TextEdit, Ui, vec2};

fn field(
    ui: &mut Ui,
    value: &mut String,
    rule: Field<'_>,
    name: &str,
    width: f32,
    select: bool,
) -> bool {
    let mut input = TextEdit::singleline(value)
        .hint_text(name)
        .desired_width(width.max(32.))
        .show(ui);
    let warning = if select || input.response.has_focus() {
        None
    } else {
        rule.warning(value)
    };
    if warning.is_some() {
        ui.painter().rect_stroke(
            input.response.rect,
            4,
            egui::Stroke::new(1.5, ui.visuals().error_fg_color),
            egui::StrokeKind::Inside,
        );
    }
    input
        .response
        .response
        .clone()
        .on_hover_text(warning.unwrap_or(name));
    if select && !ui.is_sizing_pass() {
        input.response.request_focus();
        input.response.scroll_to_me(None);
        crate::writing::set_selection(&mut input.state, 0..value.chars().count());
        input.state.store(ui.ctx(), input.response.id);
    }
    select || input.response.has_focus() || input.response.clicked()
}

fn choose(
    ui: &mut Ui,
    label: &str,
    value: &mut String,
    options: &[(&str, &str)],
    width: f32,
) -> bool {
    let selected = options
        .iter()
        .find(|(id, _)| *id == value)
        .map_or(value.as_str(), |p| p.1);
    let mut picked = false;
    let response = egui::ComboBox::from_id_salt(label)
        .width(width.max(45.))
        .truncate()
        .selected_text(selected.to_owned())
        .show_ui(ui, |ui| {
            for &(id, text) in options {
                picked |= ui.selectable_value(value, id.to_owned(), text).clicked();
            }
        })
        .response
        .on_hover_text(label);
    picked || response.clicked() || response.has_focus()
}

fn arrowhead(ui: &Ui, tip: egui::Pos2, stroke: egui::Stroke) {
    ui.painter()
        .line(vec![tip - vec2(4., 3.5), tip, tip - vec2(4., -3.5)], stroke);
}

fn route_icon(mode: Routing) -> egui::Atom<'static> {
    egui::Atom::paint(vec2(31., 19.), move |ui, args| {
        let center = args.rect.center();
        let pt = |x, y| center + vec2(x, y);
        let stroke = egui::Stroke::new(1.6, args.fallback_text_color);
        let start = pt(-14., -5.);
        let end = pt(14., 5.);
        let mut path = vec![start];
        match mode {
            Routing::Orthogonal => path.extend([pt(-2., -5.), pt(-2., 5.)]),
            Routing::Rounded => {
                for i in 0..=8 {
                    let (s, c) = (i as f32 * std::f32::consts::FRAC_PI_2 / 8.).sin_cos();
                    path.push(pt(-6. + 4. * s, -1. - 4. * c));
                }
                for i in 0..=8 {
                    let (s, c) = (i as f32 * std::f32::consts::FRAC_PI_2 / 8.).sin_cos();
                    path.push(pt(2. - 4. * c, 1. + 4. * s));
                }
            }
            Routing::Curved => {
                for i in 1..=20 {
                    let t = i as f32 / 20.;
                    path.push(pt(-14. + 23. * t, 10. * t * t * (3. - 2. * t) - 5.));
                }
            }
        }
        path.push(end);
        ui.painter().line(path, stroke);
        arrowhead(ui, end, stroke);
    })
}

fn routing(ui: &mut Ui, mode: &mut Routing) {
    let options = [
        (Routing::Orthogonal, tr("Orthogonal", "Rettvinklet")),
        (Routing::Rounded, tr("Rounded", "Avrundet")),
        (Routing::Curved, tr("Curved", "Buet")),
    ];
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.;
        let width = ((ui.available_width() - 8.) / 3.).floor();
        for (value, label) in options {
            let button =
                egui::Button::new((route_icon(value), egui::RichText::new(label).size(12.)))
                    .selected(*mode == value)
                    .corner_radius(5);
            if ui
                .add_sized(vec2(width, 30.), button)
                .on_hover_text(tr_format!(
                    "Line routing · {label}\nApplies to all bends in this flowchart. Straight connections stay straight.",
                    "Linjeføring · {label}\nGjelder alle svinger i flytskjemaet. Rette koblinger forblir rette."
                ))
                .clicked()
            {
                *mode = value;
            }
        }
    });
}

fn line_sample(token: &str) -> egui::Atom<'static> {
    let dashed = token == "-.->";
    let arrow = token != "---";
    let thick = token == "==>";
    egui::Atom::paint(vec2(29., 16.), move |ui, args| {
        let stroke = egui::Stroke::new(if thick { 2.9 } else { 1.35 }, args.fallback_text_color);
        let center = args.rect.center();
        let start = center - vec2(13., 0.);
        let end = center + vec2(13., 0.);
        if dashed {
            for i in 0..4 {
                let a = start + vec2(7. * i as f32, 0.);
                ui.painter().line_segment([a, a + vec2(5., 0.)], stroke);
            }
        } else {
            ui.painter().line_segment([start, end], stroke);
        }
        if arrow {
            arrowhead(ui, end, stroke);
        }
    })
}

fn role_sample(role: &str) -> egui::Atom<'static> {
    let actor = role == "actor";
    egui::Atom::paint(vec2(19., 18.), move |ui, args| {
        let p = ui.painter();
        let center = args.rect.center();
        let pt = |x, y| center + vec2(x, y);
        let stroke = egui::Stroke::new(1.35, args.fallback_text_color);
        if actor {
            p.circle_stroke(pt(0., -5.5), 2.5, stroke);
            p.line_segment([pt(0., -3.), pt(0., 3.)], stroke);
            p.line_segment([pt(-5., -1.), pt(5., -1.)], stroke);
            p.line(vec![pt(-4., 8.), pt(0., 3.), pt(4., 8.)], stroke);
        } else {
            p.rect_stroke(
                egui::Rect::from_center_size(center, vec2(17., 12.)),
                3.,
                stroke,
                egui::StrokeKind::Inside,
            );
        }
    })
}

fn choose_with_sample(
    ui: &mut Ui,
    label: &str,
    value: &mut String,
    options: &[(&str, &str)],
    width: f32,
    sample: fn(&str) -> egui::Atom<'static>,
) -> bool {
    let &(token, name) = options.iter().find(|o| o.0 == value).unwrap();
    let mut picked = false;
    let response = egui::ComboBox::from_id_salt(label)
        .width(width)
        .truncate()
        .selected_text((sample(token), name))
        .show_ui(ui, |ui| {
            for &(id, text) in options {
                picked |= ui
                    .selectable_value(value, id.to_owned(), (sample(id), text))
                    .clicked();
            }
        })
        .response
        .on_hover_text(label);
    picked || response.clicked() || response.has_focus()
}

#[derive(Clone, Copy)]
enum Move {
    Up,
    Down,
    Delete,
}

fn controls(ui: &mut Ui, i: usize, len: usize, remove: bool) -> Option<Move> {
    let mut action = None;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 2.;
        for (a, enabled, key, hint) in [
            (Move::Up, i > 0, "↑", tr("Move up", "Flytt opp")),
            (Move::Down, i + 1 < len, "↓", tr("Move down", "Flytt ned")),
            (Move::Delete, remove, "×", tr("Remove", "Fjern")),
        ] {
            if ui
                .add_enabled(enabled, egui::Button::new(key).min_size(vec2(22., 22.)))
                .on_hover_text(hint)
                .on_disabled_hover_text(if matches!(a, Move::Delete) {
                    tr(
                        "Keep at least one row and remove its connections first.",
                        "Behold minst én rad og fjern koblingene først.",
                    )
                } else {
                    hint
                })
                .clicked()
            {
                action = Some(a)
            }
        }
    });
    action
}

// Apply after drawing the row, so its fields keep stable IDs for this frame.
fn rows<T>(
    ui: &mut Ui,
    list: &mut Vec<T>,
    mut row: impl FnMut(&mut Ui, usize, &mut T, usize) -> Option<Move>,
) {
    let len = list.len();
    for (i, item) in list.iter_mut().enumerate() {
        if let Some(action) = ui.push_id(i, |ui| row(ui, i, item, len)).inner {
            match action {
                Move::Up => list.swap(i, i - 1),
                Move::Down => list.swap(i, i + 1),
                Move::Delete => {
                    list.remove(i);
                }
            }
            ui.ctx().request_repaint();
            break;
        }
    }
}

#[derive(Default)]
pub struct Forms {
    grid: Option<crate::table_editor::CellGrid>,
    active: Option<Active>,
    focus: Option<(&'static str, usize)>,
}

impl Forms {
    fn track(&mut self, ui: &Ui, row: Active, used: bool, action: Option<Move>) {
        if let Some(m) = action {
            let i = match row {
                Active::Step(i) | Active::Link(i) => i,
            };
            let index = match m {
                Move::Delete => {
                    self.active = None;
                    return;
                }
                Move::Up => i - 1,
                Move::Down => i + 1,
            };
            self.active = Some(match row {
                Active::Step(_) => Active::Step(index),
                Active::Link(_) => Active::Link(index),
            });
        } else if used {
            self.active = Some(row);
        }
        if self.active == Some(row) {
            let rect = ui.min_rect();
            ui.painter().vline(
                rect.left() - 2.,
                rect.y_range(),
                egui::Stroke::new(2., ui.visuals().strong_text_color()),
            );
        }
    }

    fn select(&mut self, ui: &Ui, group: &'static str, index: usize) -> bool {
        if self.focus == Some((group, index)) && !ui.is_sizing_pass() {
            self.focus = None;
            true
        } else {
            false
        }
    }

    pub fn grid_message(&self) -> Option<&str> {
        self.grid.as_ref()?.message()
    }

    pub fn show(&mut self, ui: &mut Ui, model: &mut Model, height: f32, creating: bool) {
        ui.spacing_mut().item_spacing = vec2(5., 6.);
        match model {
            Model::Flow(g) => self.graph(ui, g, true),
            Model::Sequence(g) => self.graph(ui, g, false),
            Model::Pie(p) => self.pie(ui, p),
            Model::Gantt(p) => self.gantt(ui, p),
            Model::XY(data) => data.show(ui, &mut self.grid, height, creating),
        }
    }

    // Keep both insertion commands reachable while scrolling a long flow.
    pub fn flow_actions(&mut self, ui: &mut Ui, g: &mut Graph) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            let label = tr("Direction", "Retning");
            ui.label(label);
            let top = if g.direction == "TB" { "TB" } else { "TD" };
            choose(
                ui,
                label,
                &mut g.direction,
                &[
                    (top, tr("Top to bottom", "Ovenfra og ned")),
                    ("BT", tr("Bottom to top", "Nedenfra og opp")),
                    ("LR", tr("Left to right", "Venstre mot høyre")),
                    ("RL", tr("Right to left", "Høyre mot venstre")),
                ],
                (ui.available_width() - 178.).clamp(116., 160.),
            );

            if ui
                .add_enabled(
                    g.nodes.len() < 40,
                    egui::Button::new(tr("+ Step", "+ Trinn")),
                )
                .on_hover_text(tr(
                    "Insert after the selected step or split the selected connection.",
                    "Sett inn etter valgt trinn eller del den valgte koblingen.",
                ))
                .clicked()
            {
                let pos = g.insert_step(self.active, tr("Step", "Trinn"));
                self.focus = Some(("node", pos));
                self.active = Some(Active::Step(pos));
            }
            if ui
                .button(tr("+ Connection", "+ Kobling"))
                .on_hover_text(tr(
                    "Insert below the selected connection or start from the selected step.",
                    "Sett inn under valgt kobling eller start fra valgt trinn.",
                ))
                .clicked()
            {
                let pos = g.insert_link(self.active);
                self.focus = Some(("link", pos));
                self.active = Some(Active::Link(pos));
            }
        });
        routing(ui, &mut g.routing);
        ui.separator();
    }

    fn graph(&mut self, ui: &mut Ui, g: &mut Graph, flow: bool) {
        if !flow {
            ui.checkbox(&mut g.numbers, tr("Number messages", "Nummerer meldinger"));
            ui.separator();
        }
        let decision = tr("Decision", "Beslutning");
        let person = tr("Participant", "Deltaker");
        let shapes: &[(&str, &str)] = if flow {
            &[
                ("[", tr("Rectangle", "Rektangel")),
                ("(", tr("Rounded", "Avrundet")),
                ("{", decision),
                ("([", tr("Start / End", "Start / slutt")),
                ("((", tr("Circle", "Sirkel")),
            ]
        } else {
            &[("participant", person), ("actor", tr("Actor", "Aktør"))]
        };
        ui.horizontal_wrapped(|ui| {
            ui.strong(if flow {
                tr("Steps", "Trinn")
            } else {
                tr("Participants", "Deltakere")
            });
            if !flow
                && ui
                    .add_enabled(
                        g.nodes.len() < 12,
                        egui::Button::new(tr("+ Participant", "+ Deltaker")),
                    )
                    .clicked()
            {
                let pos = g.nodes.len();
                let id = unique(g.nodes.iter().map(|n| n.id.as_str()));
                g.nodes.push(Node {
                    id,
                    name: format!("{person} {}", pos + 1),
                    shape: "participant".into(),
                });
                self.focus = Some(("node", pos));
            }
        });
        ui.push_id("nodes", |ui| {
            let type_width = if flow { 115. } else { 132. };
            rows(ui, &mut g.nodes, |ui, i, n, len| {
                let mut used = false;
                let action = ui
                    .horizontal(|ui| {
                        used |= field(
                            ui,
                            &mut n.name,
                            if flow {
                                Field::Step(&n.shape)
                            } else {
                                Field::Participant
                            },
                            tr("Name", "Navn"),
                            ui.available_width() - 91. - type_width,
                            self.select(ui, "node", i),
                        );
                        used |= if flow {
                            choose(ui, tr("Type", "Type"), &mut n.shape, shapes, type_width)
                        } else {
                            choose_with_sample(
                                ui,
                                tr("Role", "Rolle"),
                                &mut n.shape,
                                shapes,
                                type_width,
                                role_sample,
                            )
                        };
                        controls(
                            ui,
                            i,
                            len,
                            len > 1 && !g.links.iter().any(|l| l.from == n.id || l.to == n.id),
                        )
                    })
                    .inner;
                if flow {
                    self.track(ui, Active::Step(i), used, action);
                }
                action
            })
        });
        ui.separator();
        let arrows = if flow { FLOW } else { SEQUENCE };
        let styles = [
            (arrows[0], tr("Arrow", "Pil")),
            (arrows[1], tr("Dashed", "Stiplet")),
            (
                arrows[2],
                if flow {
                    tr("Thick", "Tykk")
                } else {
                    tr("Line", "Linje")
                },
            ),
            (
                arrows[3],
                if flow {
                    tr("Line", "Linje")
                } else {
                    tr("Dashed line", "Stiplet linje")
                },
            ),
        ];
        let msg = tr("Message", "Melding");
        ui.horizontal(|ui| {
            ui.strong(if flow {
                tr("Connections", "Koblinger")
            } else {
                tr("Messages", "Meldinger")
            });
            if !flow && ui.button(tr("+ Message", "+ Melding")).clicked() {
                let n = g.nodes.len();
                self.focus = Some(("link", g.links.len()));
                g.links.push(Link {
                    from: g.nodes[n.saturating_sub(2)].id.clone(),
                    to: g.nodes[n - 1].id.clone(),
                    arrow: arrows[0].into(),
                    label: msg.into(),
                });
            }
        });
        let names: Vec<_> = g
            .nodes
            .iter()
            .map(|n| {
                if g.nodes.iter().filter(|m| m.name == n.name).count() > 1 {
                    format!("{} ({})", n.name, n.id)
                } else {
                    n.name.clone()
                }
            })
            .collect();
        let options: Vec<_> = g
            .nodes
            .iter()
            .zip(&names)
            .map(|(n, s)| (n.id.as_str(), s.as_str()))
            .collect();
        ui.push_id("links", |ui| {
            rows(ui, &mut g.links, |ui, i, l, len| {
                let mut used = false;
                let width = (ui.available_width() - 85.) / 2.;
                let action = ui
                    .horizontal(|ui| {
                        used |= choose(ui, tr("From", "Fra"), &mut l.from, &options, width);
                        ui.label("→");
                        used |= choose(ui, tr("To", "Til"), &mut l.to, &options, width - 24.);
                        controls(ui, i, len, true)
                    })
                    .inner;
                ui.horizontal(|ui| {
                    used |= field(
                        ui,
                        &mut l.label,
                        if flow {
                            Field::Connection
                        } else {
                            Field::Optional
                        },
                        if flow {
                            tr("Label (optional)", "Tekst (valgfri)")
                        } else {
                            msg
                        },
                        ui.available_width() - 134.,
                        self.select(ui, "link", i),
                    );
                    used |= if flow {
                        choose_with_sample(
                            ui,
                            tr("Line style", "Linjetype"),
                            &mut l.arrow,
                            &styles,
                            125.,
                            line_sample,
                        )
                    } else {
                        choose(
                            ui,
                            tr("Line style", "Linjetype"),
                            &mut l.arrow,
                            &styles,
                            125.,
                        )
                    };
                });
                if i + 1 < len {
                    ui.add_space(3.);
                }
                if flow {
                    self.track(ui, Active::Link(i), used, action);
                }
                action
            })
        });
    }

    fn pie(&mut self, ui: &mut Ui, p: &mut Pie) {
        let title = tr("Title", "Tittel");
        ui.horizontal(|ui| {
            ui.label(title);
            field(
                ui,
                &mut p.title,
                Field::Optional,
                tr("Optional", "Valgfritt"),
                ui.available_width(),
                false,
            );
        });
        let category = tr("Category", "Kategori");
        let value = tr("Value", "Verdi");
        if ui
            .horizontal(|ui| {
                ui.checkbox(&mut p.values, tr("Show values", "Vis verdier"));
                ui.add_enabled(
                    p.slices.len() < 20,
                    egui::Button::new(tr("+ Slice", "+ Sektor")),
                )
                .clicked()
            })
            .inner
        {
            self.focus = Some(("slice", p.slices.len()));
            p.slices
                .push((format!("{category} {}", p.slices.len() + 1), "1".into()))
        }
        ui.separator();
        let name_w = ui.available_width() - 230.;
        ui.horizontal(|ui| {
            for (w, name) in [
                (name_w, category),
                (72., value),
                (58., tr("Share", "Andel")),
            ] {
                ui.allocate_ui(vec2(w, 18.), |ui| {
                    ui.set_width(w);
                    ui.strong(name);
                });
            }
        });
        let total: Option<f64> = p.slices.iter().map(|(_, v)| Pie::value(v)).sum();
        rows(ui, &mut p.slices, |ui, i, (name, v), len| {
            ui.horizontal(|ui| {
                field(
                    ui,
                    name,
                    Field::Category,
                    category,
                    name_w,
                    self.select(ui, "slice", i),
                );
                field(ui, v, Field::Value, value, 72., false);
                let share = total.zip(Pie::value(v)).map_or_else(
                    || "–".to_owned(),
                    |(sum, n)| format!("{:.1}%", n / sum * 100.),
                );
                ui.allocate_ui(vec2(58., 20.), |ui| {
                    ui.set_width(58.);
                    ui.label(share);
                });
                controls(ui, i, len, len > 1)
            })
            .inner
        });
    }

    fn gantt(&mut self, ui: &mut Ui, plan: &mut Plan) {
        let title = tr("Title", "Tittel");
        let pattern = date_pattern(&plan.dates);
        ui.horizontal(|ui| {
            ui.label(title);
            field(
                ui,
                &mut plan.title,
                Field::Optional,
                tr("Optional", "Valgfritt"),
                ui.available_width(),
                false,
            );
        });
        let mut earlier = Vec::<(String, String)>::new();
        let task = tr("Task", "Oppgave");
        let section = tr("Section", "Seksjon");
        let date = tr("Date", "Dato");

        if ui
            .horizontal(|ui| {
                ui.strong(tr("Tasks", "Oppgaver"));
                let add = ui.button(tr("+ Task", "+ Oppgave")).clicked();
                ui.weak(pattern);
                add
            })
            .inner
        {
            self.focus = Some(("task", plan.tasks.len()));
            let mut t = Task {
                name: format!("{task} {}", plan.tasks.len() + 1),
                duration: "1".into(),
                unit: "d".into(),
                ..Default::default()
            };
            if let Some(prev) = plan.tasks.last() {
                t.id = unique(plan.tasks.iter().map(|p| p.id.as_str()));
                t.after.push(prev.id.clone());
            }
            plan.tasks.push(t)
        }
        let linked: Vec<_> = plan
            .tasks
            .iter()
            .flat_map(|t| t.after.iter().cloned())
            .collect();

        rows(ui, &mut plan.tasks, |ui, i, t, len| {
            ui.separator();
            if let Some(heading) = &mut t.section {
                let remove = ui
                    .horizontal(|ui| {
                        ui.label(section);
                        field(
                            ui,
                            heading,
                            Field::Section,
                            tr("Section name", "Seksjonsnavn"),
                            ui.available_width() - 36.,
                            self.select(ui, "section", i),
                        );
                        ui.button("×")
                            .on_hover_text(tr("Remove section heading", "Fjern seksjonsoverskrift"))
                            .clicked()
                    })
                    .inner;
                if remove {
                    t.section = None;
                }
            }
            let action = ui
                .horizontal(|ui| {
                    field(
                        ui,
                        &mut t.name,
                        Field::Task,
                        task,
                        ui.available_width() - 87.,
                        self.select(ui, "task", i),
                    );
                    controls(ui, i, len, len > 1 && !linked.contains(&t.id))
                })
                .inner;
            ui.horizontal(|ui| {
                let label = tr("Start", "Start");
                ui.label(label);
                let trigger = if !t.after.is_empty() {
                    let names = t
                        .after
                        .iter()
                        .map(|id| {
                            earlier
                                .iter()
                                .find(|(key, _)| key == id)
                                .map_or(id.as_str(), |(_, s)| s.as_str())
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    tr_format!("After {names}", "Etter {names}")
                } else {
                    date.into()
                };
                egui::ComboBox::from_id_salt("start")
                    .width(if t.date.is_empty() && !t.after.is_empty() {
                        ui.available_width() - 5.
                    } else {
                        150.
                    })
                    .truncate()
                    .selected_text(trigger)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(t.after.is_empty() && !t.date.is_empty(), date)
                            .clicked()
                        {
                            t.after.clear();
                            if t.date.is_empty() {
                                t.date = today(pattern);
                            }
                        }
                        for (key, name) in &earlier {
                            let after = tr_format!("After {name}", "Etter {name}");
                            if ui.selectable_label(t.after.contains(key), after).clicked() {
                                t.date.clear();
                                t.after = vec![key.clone()];
                            }
                        }
                    });
                if t.after.is_empty() {
                    field(
                        ui,
                        &mut t.date,
                        Field::Date(pattern),
                        pattern,
                        ui.available_width(),
                        false,
                    );
                }
            });
            ui.horizontal(|ui| {
                ui.label(tr("Duration", "Varighet"));
                ui.add_enabled_ui(!t.milestone, |ui| {
                    field(
                        ui,
                        &mut t.duration,
                        if t.unit.is_empty() {
                            Field::Date(pattern)
                        } else {
                            Field::Duration
                        },
                        if t.unit.is_empty() {
                            pattern
                        } else {
                            tr("Number", "Antall")
                        },
                        125.,
                        false,
                    );
                    choose(
                        ui,
                        tr("Unit", "Enhet"),
                        &mut t.unit,
                        &[
                            ("d", tr("Days", "Dager")),
                            ("w", tr("Weeks", "Uker")),
                            ("", tr("End date", "Sluttdato")),
                        ],
                        116.,
                    );
                });
            });
            ui.horizontal_wrapped(|ui| {
                choose(
                    ui,
                    tr("Status", "Status"),
                    &mut t.status,
                    &[
                        ("", tr("Planned", "Planlagt")),
                        ("active", tr("Active", "Pågår")),
                        ("done", tr("Done", "Ferdig")),
                    ],
                    105.,
                );
                ui.checkbox(&mut t.critical, tr("Critical", "Kritisk"));
                if ui
                    .checkbox(&mut t.milestone, tr("Milestone", "Milepæl"))
                    .changed()
                {
                    t.duration = if t.milestone { "0" } else { "1" }.into();
                    t.unit = "d".into();
                }
                if t.section.is_none() && ui.small_button(tr("+ Section", "+ Seksjon")).clicked() {
                    t.section = Some(section.into());
                    self.focus = Some(("section", i));
                }
            });
            if !t.id.is_empty() {
                earlier.push((t.id.clone(), t.name.clone()));
            }
            action
        });
    }
}

fn today(pattern: &str) -> String {
    let iso = crate::native::local_date();
    let sep = match pattern {
        "DD.MM.YYYY" => ".",
        "DD-MM-YYYY" => "-",
        _ => return iso,
    };
    iso.split('-').rev().collect::<Vec<_>>().join(sep)
}
