//! Transient notebook tools. Only a confirmed, current draft reaches the source.
use super::*;
use crate::dialog;
use egui::{Ui, vec2};
use notebook::Plot;
use std::ops::Range;

#[derive(Clone, PartialEq)]
pub(super) enum Draft {
    Chart {
        plot: Plot,
        labels: Vec<String>,
    },
    Function {
        prefix: String,
        function: String,
        args: Vec<String>,
        raw: Option<String>,
    },
    Note {
        key: String,
        body: String,
        reference: Option<usize>,
    },
}
pub(super) struct Editor {
    revision: u64,
    range: Range<usize>,
    original: String,
    edit: bool,
    row: usize,
    draft: Draft,
    initial: Draft,
    candidate: Option<(String, Line)>,
    typing: dialog::PendingEdit,
}
fn line_span(s: &str, row: usize) -> Range<usize> {
    let a = s
        .split_inclusive('\n')
        .take(row)
        .map(str::len)
        .sum::<usize>();
    a..s[a..].find('\n').map_or(s.len(), |i| a + i)
}
fn label(p: Plot) -> &'static str {
    match p {
        Plot::Bars => "chart",
        Plot::Line => "line",
        Plot::Grouped => "grouped",
    }
}
fn plot(r: &Line) -> Option<(Plot, &str)> {
    let (name, values) = r.label.split_once(' ')?;
    if r.kind != "text" {
        return None;
    }
    Some((
        match name {
            "@chart" => Plot::Bars,
            "@line" => Plot::Line,
            "@grouped" => Plot::Grouped,
            _ => return None,
        },
        values,
    ))
}
fn chart_source(plot: Plot, labels: &[String]) -> String {
    format!("// @{} {}", label(plot), labels.join(", "))
}

// Read just a complete outer call. Nested expressions remain verbatim operands.
fn call(s: &str) -> Option<(&str, Vec<String>)> {
    let (name, inner) = s.trim().strip_suffix(')')?.split_once('(')?;
    let name = match name.trim().to_ascii_lowercase().as_str() {
        "convert" => "convert",
        "avg" => "average",
        name => engine::functions().into_iter().find(|(n, _)| *n == name)?.0,
    };
    let mut depth = 0u32;
    let mut args = vec![];
    let mut start = 0;
    for (i, c) in inner.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.checked_sub(1)?,
            ';' if depth == 0 => {
                args.push(inner[start..i].trim().into());
                start = i + 1;
            }
            _ => {}
        }
    }
    if depth != 0 {
        return None;
    }
    if !inner.is_empty() {
        args.push(inner[start..].trim().into());
    }
    Some((name, args))
}
fn formula_range(s: &str, span: Range<usize>, row: &Line) -> Range<usize> {
    if let Some(source) = &row.source {
        let range = &source.expression;
        return span.start + range.start..span.start + range.end;
    }
    let line = &s[span.clone()];
    let start = span.end - line.trim_start().len();
    start..start + line.trim().len()
}
fn selected(s: &str, ctx: &Context) -> Option<Range<usize>> {
    let [a, b] = TextEditState::load(ctx, editor_id())?
        .cursor
        .char_range()?
        .sorted_cursors();
    let byte = |i| s.char_indices().nth(i).map_or(s.len(), |(j, _)| j);
    let r = byte(a.index.0)..byte(b.index.0);
    (!r.is_empty() && !s[r.clone()].contains('\n')).then_some(r)
}
fn group(name: &str) -> bool {
    matches!(name, "sum" | "average" | "min" | "max")
}

#[derive(Default, Clone, Copy)]
pub(super) struct Active {
    pub chart: bool,
    pub function: bool,
    pub convert: bool,
    pub note: bool,
    pub result: bool,
}
impl Workspace {
    pub(super) fn active_tools(&self, ctx: &Context) -> Active {
        let i = self.current_row(ctx);
        let Some(r) = self.rows.get(i) else {
            return Active::default();
        };
        let f = call(engine::expression(&r.formula)).map(|(n, _)| n);
        Active {
            chart: plot(r).is_some(),
            function: f.is_some_and(|n| n != "convert"),
            convert: f == Some("convert"),
            note: r.note_key.is_some() || !r.references.is_empty(),
            result: r.calculation(),
        }
    }
    pub(super) fn begin_visual(&mut self, ctx: &Context, t: Tool) {
        let row = self.current_row(ctx);
        let s = &self.note.text;
        let Some(current) = self.rows.get(row) else {
            return;
        };
        let mut range = line_span(s, row);
        let mut edit = false;
        let draft = match t {
            Tool::Chart(_) => {
                let (kind, names) = if let Some((kind, values)) =
                    plot(current).filter(|_| s[range.clone()].trim_start().starts_with("//"))
                {
                    edit = true;
                    (kind, values.to_string())
                } else {
                    range = s.len()..s.len();
                    (
                        Plot::Bars,
                        notebook::chart_group(&self.rows, row).unwrap_or_default(),
                    )
                };
                Draft::Chart {
                    plot: kind,
                    labels: names
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .collect(),
                }
            }
            Tool::Footnote => {
                if current.note_key.is_none()
                    && !current.calculation()
                    && current.references.is_empty()
                {
                    self.message = Some(
                        tr(
                            "Choose a calculation for this note.",
                            "Velg en beregning for fotnoten.",
                        )
                        .into(),
                    );
                    return;
                }
                let mut reference = None;
                let (body, key) = if let Some(key) = current
                    .note_key
                    .as_ref()
                    .or_else(|| current.references.first())
                {
                    if current.references.len() > 1 {
                        self.message = Some(
                            tr("Choose the note in Navigator.", "Velg noten i Oversikt.").into(),
                        );
                        return;
                    }
                    let mut notes = self
                        .rows
                        .iter()
                        .enumerate()
                        .filter(|(_, r)| r.note_key.as_ref() == Some(key));
                    if let Some((i, r)) = notes.next() {
                        if notes.next().is_some() {
                            self.select_line(ctx, i);
                            return;
                        }
                        range = line_span(s, i);
                        range.start += s[range.clone()].find("]:").unwrap() + 2;
                        edit = true;
                        (r.label.clone(), key.clone())
                    } else {
                        range = s.len()..s.len();
                        (String::new(), key.clone())
                    }
                } else {
                    let id = (1..).find(|i| !s.contains(&format!("[^{i}]"))).unwrap();
                    reference = Some(range.end);
                    range = s.len()..s.len();
                    (String::new(), id.to_string())
                };
                Draft::Note {
                    body,
                    key,
                    reference,
                }
            }
            Tool::Function(_) | Tool::Convert => {
                let convert = matches!(t, Tool::Convert);
                let expression = formula_range(s, range.clone(), current);
                let selection = selected(s, ctx)
                    .filter(|r| r.start >= expression.start && r.end <= expression.end)
                    .map(|r| {
                        let start = range.start;
                        let whole = current.whole_operands(r.start - start..r.end - start);
                        start + whole.start..start + whole.end
                    });
                range = selection.clone().unwrap_or_else(|| expression.clone());
                if !current.calculation() && !s[range.clone()].is_empty() && selection.is_none() {
                    self.message = Some(
                        tr(
                            "Place the cursor on a calculation or a blank line.",
                            "Plasser markøren i en beregning eller på en tom linje.",
                        )
                        .into(),
                    );
                    return;
                }
                let old =
                    call(&s[range.clone()]).filter(|(name, _)| (*name == "convert") == convert);
                let (function, args): (String, Vec<String>) = if let Some((n, v)) = old {
                    edit = true;
                    (n.into(), v)
                } else {
                    let value = s[range.clone()].to_owned();
                    if convert {
                        (
                            "convert".into(),
                            vec![
                                if value.is_empty() {
                                    self.conversion[0].clone()
                                } else {
                                    value
                                },
                                self.conversion[1].clone(),
                                self.conversion[2].clone(),
                            ],
                        )
                    } else {
                        ("round".into(), vec![value, "2".into()])
                    }
                };
                // A compact price needs an assignment before the whole price,
                // even when only a part is selected as the function argument.
                let prefix = if current.source.as_ref().is_some_and(|s| s.compact_expense) {
                    let before = &s[expression.start..range.start];
                    range.start = expression.start;
                    format!("= {before}")
                } else {
                    String::new()
                };
                Draft::Function {
                    prefix,
                    function,
                    args,
                    raw: None,
                }
            }
            _ => return,
        };
        self.visual = Some(visual::Editor {
            revision: self.revision,
            original: s[range.clone()].into(),
            range,
            row,
            initial: draft.clone(),
            draft,
            edit,
            candidate: None,
            typing: Default::default(),
        });
        self.dialog = Some(Dialog::Visual);
    }
    pub(super) fn show_visual(&mut self, ctx: &Context) {
        let Some(mut d) = self.visual.take() else {
            self.dialog = None;
            return;
        };
        let mut close = !egui::Popup::is_any_open(ctx)
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let mut apply = false;
        let mut change = None;
        let title = match &d.draft {
            Draft::Chart { .. } => tr("Charts", "Diagrammer"),
            Draft::Note { .. } => tr("Footnote", "Fotnote"),
            Draft::Function { function, .. } if function == "convert" => {
                tr("Convert Units", "Regn om enheter")
            }
            _ => tr("Functions", "Funksjoner"),
        };
        let (size, action) = match (&d.draft, d.edit) {
            (Draft::Note { .. }, edit) => (
                dialog::Size::Small,
                if edit {
                    tr("Update Note", "Oppdater note")
                } else {
                    tr("Insert Note", "Sett inn note")
                },
            ),
            (Draft::Chart { .. }, edit) => (
                dialog::Size::Large,
                if edit {
                    tr("Update Chart", "Oppdater diagram")
                } else {
                    tr("Insert Chart", "Sett inn diagram")
                },
            ),
            (Draft::Function { .. }, edit) => (
                dialog::Size::Small,
                if edit {
                    tr("Update Formula", "Oppdater formel")
                } else {
                    tr("Insert Formula", "Sett inn formel")
                },
            ),
        };
        dialog::editor(ctx, title, size, |ui| {
            dialog::editor_title(ui, title, "");
            let stale = self.revision != d.revision
                || self.note.text.get(d.range.clone()) != Some(d.original.as_str());
            let mut hint = "";
            let mut error = None;
            let mut body = dialog::editor_body(ui);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(&mut body, |ui| {
                    if stale {
                        error = Some(
                            tr(
                                "Notebook changed. Reopen the tool.",
                                "Notatet er endret. Åpne verktøyet på nytt.",
                            )
                            .to_owned(),
                        );
                        return;
                    }
                    change = match &mut d.draft {
                        Draft::Chart { plot, labels } => chart(
                            ui,
                            &self.rows,
                            &self.note.layout.page,
                            plot,
                            labels,
                            &mut hint,
                        )
                        .unwrap_or_else(|reason| {
                            error = Some(reason.to_owned());
                            None
                        }),
                        Draft::Note { key, body, .. } => {
                            ui.label(format!("[^{key}]   {}", self.rows[d.row].label));
                            ui.add(
                                egui::TextEdit::singleline(body)
                                    .desired_width(f32::INFINITY)
                                    .hint_text(tr("Note text", "Notetekst")),
                            );
                            if body.trim().is_empty() || body.contains(['\n', '\r']) {
                                hint =
                                    tr("Enter the note on one line.", "Skriv noten på én linje.");
                                None
                            } else {
                                Some(format!(" {}", body.trim()))
                            }
                        }
                        Draft::Function {
                            prefix,
                            function,
                            args,
                            raw,
                        } => {
                            let (mut formula, changed) =
                                function_fields(ui, function, args, raw, &self.rows[..d.row]);
                            formula.insert_str(0, prefix);
                            let editing = d.typing.active(ctx, changed);
                            ui.separator();
                            ui.label(
                                egui::RichText::new(tr("Preview", "Forhåndsvisning"))
                                    .weak()
                                    .size(12.),
                            );
                            ui.monospace(&formula);
                            if raw.is_none() && args.iter().any(|s| s.trim().is_empty()) {
                                hint = tr(
                                    "Enter a value or choose an earlier result.",
                                    "Skriv inn en verdi eller velg et tidligere resultat.",
                                );
                                ui.heading("—");
                                return;
                            }
                            if d.candidate.as_ref().is_none_or(|(f, _)| f != &formula) {
                                // Footnotes may be defined below the formula. Include them
                                // when validating a preview that refers to one.
                                let span = line_span(&self.note.text, d.row);
                                let end = if self.rows[d.row].references.is_empty() {
                                    span.end
                                } else {
                                    self.note.text.len()
                                };
                                let mut text = self.note.text[..end].to_owned();
                                text.replace_range(d.range.clone(), &formula);
                                d.candidate = notebook::calculate(&text, self.note.layout.digits)
                                    .into_iter()
                                    .nth(d.row)
                                    .map(|r| (formula.clone(), r));
                            }
                            if !formula.contains(['\r', '\n'])
                                && let Some((_, r)) = &d.candidate
                                && r.calculation()
                                && r.problem.is_empty()
                            {
                                ui.heading(r.display_result());
                                Some(formula)
                            } else {
                                ui.heading("—");
                                if editing {
                                    hint = tr("Editing…", "Redigerer…");
                                } else {
                                    error = Some(
                                        d.candidate
                                            .as_ref()
                                            .map(|(_, r)| r.problem.as_str())
                                            .filter(|s| !s.is_empty())
                                            .unwrap_or(tr(
                                                "Check the expression.",
                                                "Kontroller uttrykket.",
                                            ))
                                            .to_owned(),
                                    );
                                }
                                None
                            }
                        }
                    };
                });
            if let Some(confirmed) = dialog::editor_actions_with_status(
                ui,
                action,
                change.is_some(),
                error.as_deref().unwrap_or(hint),
                error.is_some(),
            ) {
                apply = confirmed;
                close |= !confirmed;
            }
        });
        if apply
            && !close
            && let Some(mut value) = change
        {
            if d.edit && d.draft == d.initial {
                self.dialog = None;
                ctx.memory_mut(|m| m.request_focus(editor_id()));
                return;
            }
            let mut text = self.note.text.clone();
            if let Draft::Function { function, args, .. } = &d.draft
                && function == "convert"
                && let Ok(values) = args.clone().try_into()
            {
                self.conversion = values;
            }
            match &d.draft {
                Draft::Note { key, reference, .. } if !d.edit => {
                    if let Some(&at) = reference.as_ref() {
                        text.insert_str(at, &format!("[^{key}]"));
                    }
                    value = format!(
                        "{}[^{key}]:{value}",
                        if text.is_empty() || text.ends_with('\n') {
                            ""
                        } else {
                            "\n"
                        }
                    );
                    d.range = text.len()..text.len();
                }
                Draft::Chart { .. } if !d.edit && !text.is_empty() && !text.ends_with('\n') => {
                    value.insert(0, '\n')
                }
                _ => {}
            }
            let at = if matches!(d.draft, Draft::Note { .. }) {
                self.rows[d.row].source_start
            } else {
                text[..d.range.start].chars().count()
            };
            text.replace_range(d.range.clone(), &value);
            if text != self.note.text {
                writing::edit_with_undo(ctx, editor_id(), &mut self.note.text, |s, _| {
                    *s = text;
                    writing::cursors(at..at)
                });
                self.changed(ctx);
            }
            close = true;
        }
        if close {
            self.dialog = None;
            ctx.memory_mut(|m| m.request_focus(editor_id()));
        } else {
            self.visual = Some(d);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum NavigatorMode {
    #[default]
    All,
    Headings,
    Values,
    Charts,
    Notes,
}
impl NavigatorMode {
    const ALL: [Self; 5] = [
        Self::All,
        Self::Headings,
        Self::Values,
        Self::Charts,
        Self::Notes,
    ];
    fn title(self) -> &'static str {
        match self {
            Self::All => tr("All", "Alle"),
            Self::Headings => tr("Headings", "Overskrifter"),
            Self::Values => tr("Named values", "Navngitte verdier"),
            Self::Charts => tr("Charts", "Diagrammer"),
            Self::Notes => tr("Notes", "Noter"),
        }
    }
    fn of(row: &Line) -> Option<Self> {
        match row.kind {
            "title" | "section" => Some(Self::Headings),
            "footnote" => Some(Self::Notes),
            _ if row.calculation() && !row.label.is_empty() => Some(Self::Values),
            _ if plot(row).is_some() => Some(Self::Charts),
            _ => None,
        }
    }
}

mod fields;
use fields::{chart, function_fields};
impl Workspace {
    pub(super) fn navigator(&mut self, root: &mut Ui) {
        let ctx = root.ctx().clone();
        let mut selected = None;
        let mut reference = None;
        let current = self.current_row(&ctx);
        crate::sidebar::navigator(root, self.panel, |ui| {
            let mut counts = [0usize; 5];
            for row in &self.rows {
                if let Some(mode) = NavigatorMode::of(row) {
                    counts[0] += 1;
                    counts[mode as usize] += 1;
                }
            }
            let label =
                |mode: NavigatorMode| format!("{} ({})", mode.title(), counts[mode as usize]);
            egui::ComboBox::from_id_salt("navigator-mode")
                .width(ui.available_width())
                .truncate()
                .selected_text(label(self.navigator_mode))
                .show_ui(ui, |ui| {
                    for mode in NavigatorMode::ALL {
                        ui.selectable_value(&mut self.navigator_mode, mode, label(mode));
                    }
                })
                .response
                .on_hover_text(tr("Show in Navigator", "Vis i Oversikt"));
            ui.add_space(6.);
            ui.add(
                egui::TextEdit::singleline(&mut self.search_names)
                    .desired_width(ui.available_width())
                    .hint_text(tr("Search", "Søk")),
            );
            let q = engine::key(&self.search_names);
            egui::ScrollArea::vertical().show(ui, |ui| {
                for (i, r) in self.rows.iter().enumerate() {
                    let Some(mode) = NavigatorMode::of(r) else {
                        continue;
                    };
                    if (self.navigator_mode != NavigatorMode::All && mode != self.navigator_mode)
                        || !engine::key(&r.label).contains(&q)
                    {
                        continue;
                    }
                    ui.push_id(i, |ui| {
                        let title = if r.calculation() {
                            format!("{}   {}", r.label, r.display_result())
                        } else {
                            r.label.clone()
                        };
                        if ui.selectable_label(i == current, title).clicked() {
                            selected = Some(i);
                        }
                        if r.calculation() && r.problem.is_empty() {
                            ui.horizontal_wrapped(|ui| {
                                if ui
                                    .add_enabled(
                                        i < current,
                                        egui::Button::new(tr("Reference", "Referanse")).small(),
                                    )
                                    .on_hover_text(tr("Insert reference", "Sett inn referanse"))
                                    .clicked()
                                {
                                    reference = Some(r.label.clone());
                                }
                                if ui.small_button(tr("Copy value", "Kopier verdi")).clicked() {
                                    ctx.copy_text(r.display_result().into());
                                }
                            });
                        }
                    });
                }
            });
        });
        if let Some(i) = selected {
            self.select_line(&ctx, i);
        }
        if let Some(s) = reference {
            self.insert(&ctx, Tool::Reference, &s);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn incomplete_operand_keeps_focus_until_return_then_reports_in_the_footer() {
        let ctx = Context::default();
        let mut app = Workspace::new(None);
        let source = "A = round(5; 2)";
        app.note.text = source.into();
        app.changed(&ctx);
        app.select(&ctx, 0..0);
        app.begin_visual(&ctx, Tool::Function(""));
        let frame = |app: &mut Workspace, events| {
            ark_desktop::desktop::test_frame(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(710., 460.),
                    )),
                    events,
                    ..Default::default()
                },
                |_| app.show_visual(&ctx),
            )
        };
        let pos = |output: &egui::FullOutput, text: &str| {
            output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == text => Some(t.pos),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("Missing {text}"))
        };
        frame(&mut app, vec![]);
        frame(&mut app, vec![]);
        let valid = frame(&mut app, vec![]);
        let operand = pos(&valid, "5");
        let action = pos(&valid, "Update Formula");
        let pointer = operand + vec2(10., 5.);
        for pressed in [true, false] {
            frame(
                &mut app,
                vec![
                    egui::Event::PointerMoved(pointer),
                    egui::Event::PointerButton {
                        pos: pointer,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
        let focus = ctx.memory(|m| m.focused().unwrap());
        frame(&mut app, vec![egui::Event::Text("+".into())]);
        let partial = frame(&mut app, vec![]);
        assert_eq!(ctx.memory(|m| m.focused()), Some(focus));
        assert_eq!(pos(&partial, "5+"), operand);
        assert_eq!(pos(&partial, "Update Formula"), action);
        assert!((pos(&partial, "Editing…").y - action.y).abs() < 4.);
        let problem = &app
            .visual
            .as_ref()
            .unwrap()
            .candidate
            .as_ref()
            .unwrap()
            .1
            .problem;
        let problem = if problem.is_empty() {
            "Check the expression.".to_owned()
        } else {
            problem.clone()
        };
        let reported = frame(
            &mut app,
            vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert_eq!(pos(&reported, "5+"), operand);
        assert_eq!(pos(&reported, "Update Formula"), action);
        assert!((pos(&reported, &problem).y - action.y).abs() < 4.);
        assert_eq!(app.note.text, source);
    }

    #[test]
    fn tool_buttons_fit_entirely_inside_the_window() {
        for (size, scale) in [(vec2(690., 460.), 1.), (vec2(1280., 880.), 2.)] {
            for (tool, title, action) in [
                (Tool::Function(""), "Functions", "Update Formula"),
                (Tool::Convert, "Convert Units", "Insert Formula"),
                (Tool::Chart(""), "Charts", "Insert Chart"),
                (Tool::Footnote, "Footnote", "Insert Note"),
            ] {
                let ctx = Context::default();
                crate::chrome::install(&ctx, scale > 1.);
                crate::fonts::install_fonts(&ctx);
                let mut input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    ..Default::default()
                };
                input
                    .viewports
                    .get_mut(&egui::ViewportId::ROOT)
                    .unwrap()
                    .native_pixels_per_point = Some(scale);
                let mut app = Workspace::new(None);
                app.note.text = "A = round(5; 2)\nB = A * 3".into();
                app.changed(&ctx);
                app.select(&ctx, 0..0);
                app.begin_visual(&ctx, tool);
                let mut render = || {
                    ark_desktop::desktop::test_frame(&ctx, input.clone(), |_| app.show_visual(&ctx))
                };
                render();
                render();
                let output = render();
                let window = ctx
                    .memory(|m| m.area_rect(egui::Id::unique(title)))
                    .unwrap();
                for name in [action, "Cancel"] {
                    let text = output
                        .shapes
                        .iter()
                        .find_map(|s| match &s.shape {
                            egui::Shape::Text(t) if t.galley.text() == name => {
                                Some(egui::Rect::from_min_size(t.pos, t.galley.size()))
                            }
                            _ => None,
                        })
                        .unwrap_or_else(|| panic!("{title}: missing {name}"));
                    assert!(
                        output.shapes.iter().any(|s| {
                            matches!(&s.shape, egui::Shape::Rect(r) if r.rect.contains_rect(text)
                            && r.rect.height() < 40.
                            && s.clip_rect.contains_rect(r.rect)
                            && window.shrink(10.).contains_rect(r.rect))
                        }),
                        "{title} {name} {window:?} {text:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn compact_chart_shows_values_on_both_sides_of_zero_before_confirmation() {
        let ctx = Context::default();
        let mut app = Workspace::new(None);
        app.note.text = "North = 120 kr\nSouth = -35 kr\nEast = 40 kr\nWest = 50 kr\nA = 3 kr\nB = 5 kr\nC = 7 kr\nTotal = North + South".into();
        app.changed(&ctx);
        app.select(&ctx, 0..0);
        app.begin_visual(&ctx, Tool::Chart(""));
        for pass in 0..4 {
            if pass == 3 {
                app.visual.as_mut().unwrap().draft = Draft::Chart {
                    plot: Plot::Grouped,
                    labels: vec!["North".into(), "South".into(), "East".into()],
                };
            }
            let out = ark_desktop::desktop::test_frame(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(710., 465.),
                    )),
                    ..Default::default()
                },
                |_| app.show_visual(&ctx),
            );
            if pass == 2 {
                for name in ["North", "South", "Total"] {
                    assert!(out.shapes.iter().any(|s| {
                        matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == name
                            && t.pos.y > 240. && s.clip_rect.contains_rect(t.visual_bounding_rect()))
                    }), "Hidden chart caption {name}");
                }
            } else if pass == 3 {
                let y = |label| {
                    out.shapes
                        .iter()
                        .find_map(|s| match &s.shape {
                            egui::Shape::Text(t) if t.galley.text() == label => Some(t.pos.y),
                            _ => None,
                        })
                        .unwrap()
                };
                assert!((y("Group bars in pairs.") - y("Insert Chart")).abs() < 4.);
            }
        }
    }
    #[test]
    fn chart_roundtrip_keeps_group_results_and_order() {
        let s = "Nord = 20 kr\nSør = 30 kr\nTotal = sum()";
        let before = notebook::calculate(s, None);
        let line = chart_source(Plot::Bars, &["Sør".into(), "Nord".into()]);
        let after = notebook::calculate(&format!("{s}\n{line}"), None);
        assert_eq!(before[2].result, after[2].result);
        assert_eq!(after[3].bars.len(), 2);
        assert_eq!(plot(&after[3]), Some((Plot::Bars, "Sør, Nord")));
    }
    #[test]
    fn reopen_visual_tools_and_cancel_without_side_effects() {
        let ctx = Context::default();
        let mut app = Workspace::new(None);
        let source = "A = convert(10; km; mi)\nB = round(5; 2)[^n]\n// @chart B\n[^n]: Note";
        app.note.text = source.into();
        app.changed(&ctx);
        for (i, t) in [
            (0, Tool::Convert),
            (1, Tool::Function("")),
            (1, Tool::Footnote),
            (2, Tool::Chart("chart")),
        ] {
            let at = app.rows[i].source_start;
            app.select(&ctx, at..at);
            app.begin_visual(&ctx, t);
            assert!(app.visual.as_ref().unwrap().edit);
            let input = egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                }],
                ..Default::default()
            };
            let _ = ark_desktop::desktop::test_frame(&ctx, input, |_| app.show_visual(&ctx));
            assert!(app.visual.is_none() && app.dialog.is_none());
            assert_eq!(app.note.text, source);
        }
    }
    #[test]
    fn visual_formula_uses_the_engine_range_and_keeps_footnotes() {
        for input in [
            "Pris: sqrt(9)",
            "Pris er sqrt(9)",
            "Price is sqrt(9)",
            " ! Øst[^n] = sqrt(9)[^n] ",
            "Hva er sqrt(9)?",
        ] {
            let ctx = Context::default();
            let mut app = Workspace::new(None);
            let source = format!("{input}\n[^n]: Note");
            app.note.text = source.clone();
            app.changed(&ctx);
            app.select(&ctx, 0..0);
            assert!(app.active_tools(&ctx).function, "{input}");
            app.begin_visual(&ctx, Tool::Function(""));
            let editor = app.visual.as_mut().unwrap();
            assert!(editor.edit, "{input}");
            assert_eq!(editor.original, "sqrt(9)");
            let Draft::Function { args, .. } = &mut editor.draft else {
                panic!()
            };
            args[0] = "16".into();
            let _ = ark_desktop::desktop::test_frame(&ctx, Default::default(), |_| {
                app.show_visual(&ctx)
            });
            let editor = app.visual.as_ref().unwrap();
            let (replacement, row) = editor.candidate.as_ref().unwrap();
            assert!(row.problem.is_empty(), "{input}: {}", row.problem);
            let mut changed = source.clone();
            changed.replace_range(editor.range.clone(), replacement);
            assert_eq!(changed, source.replace("sqrt(9)", "sqrt(16)"));
            assert_eq!(app.note.text, source);
        }
    }

    #[test]
    fn partial_price_selection_keeps_the_expense_name_and_surrounding_source() {
        for (source, name, selection, expected) in [
            ("Kaffe 40 kr", "Kaffe", "0", "Kaffe = round(40; 2) kr"),
            ("  Øl[^n] -40 kr", "Øl", "40", "  Øl[^n] = -round(40; 2) kr"),
            (
                "Mat 1 234,50 kr",
                "Mat",
                "34",
                "Mat = round(1 234,50; 2) kr",
            ),
            (
                "Food = 1,234.50 USD",
                "Food",
                "50",
                "Food = round(1,234.50; 2) USD",
            ),
        ] {
            let ctx = Context::default();
            let mut app = Workspace::new(None);
            app.note.text = format!("{source}\nTotal = {name}\n[^n]: Note");
            app.changed(&ctx);
            let start = source[..source.find(selection).unwrap()].chars().count();
            app.select(&ctx, start..start + selection.chars().count());
            app.begin_visual(&ctx, Tool::Function(""));
            let _ = ark_desktop::desktop::test_frame(&ctx, Default::default(), |_| {
                app.show_visual(&ctx)
            });
            let editor = app.visual.as_ref().unwrap();
            let (replacement, row) = editor.candidate.as_ref().unwrap();
            assert_eq!(row.label, name, "{source}");
            assert!(row.problem.is_empty(), "{source}: {}", row.problem);
            assert_eq!(row.result, app.rows[0].result, "{source}");
            let mut changed = app.note.text.clone();
            changed.replace_range(editor.range.clone(), replacement);
            assert_eq!(changed, format!("{expected}\nTotal = {name}\n[^n]: Note"));
            let after = notebook::calculate(&changed, app.note.layout.digits);
            assert!(after.iter().all(|r| r.problem.is_empty()));
            assert_eq!(after[1].result, app.rows[1].result);
        }
    }

    #[test]
    fn partial_selection_uses_parsed_names_and_keeps_ambiguous_prices_invalid() {
        for (source, expected) in [
            ("Kaffe 1,250 kr", "1,250 kr"),
            ("Sum = Pris 250 + 1", "Pris 250"),
            ("Sum = 1 + 1,250", "1,250"),
            ("Sum = 250e-2 + 1", "250e-2"),
        ] {
            for tool in [Tool::Function(""), Tool::Convert] {
                let ctx = Context::default();
                let mut app = Workspace::new(None);
                app.note.text = format!("Pris 250 = 4\n{source}");
                app.changed(&ctx);
                let start = app.note.text.rfind("50").unwrap();
                app.select(&ctx, start..start + 2);
                app.begin_visual(&ctx, tool);
                let editor = app.visual.as_ref().unwrap();
                let Draft::Function { args, .. } = &editor.draft else {
                    panic!()
                };
                assert_eq!(args[0], expected, "{source}");
                if matches!(tool, Tool::Function(_)) {
                    let _ = ark_desktop::desktop::test_frame(&ctx, Default::default(), |_| {
                        app.show_visual(&ctx)
                    });
                    let (_, row) = app.visual.as_ref().unwrap().candidate.as_ref().unwrap();
                    assert_eq!(row.result, app.rows[1].result, "{source}");
                    assert_eq!(!row.problem.is_empty(), source.ends_with("kr"));
                }
            }
        }
    }

    #[test]
    fn preserve_nested_arguments_and_notes() {
        let s = "Øst = round(sum(A; 3); 2)[^1]";
        let r = formula_range(s, 0..s.len(), &notebook::calculate(s, None)[0]);
        let (_, args) = call(&s[r]).unwrap();
        assert_eq!(args, ["sum(A; 3)", "2"]);
        assert!(call("round(2; 2) + sqrt(3)").is_none());
    }
}
