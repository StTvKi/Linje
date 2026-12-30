//! One draft per starter, with an independent local undo timeline. The
//! document receives only the visible draft, on Insert or Update.
use super::{Draft, Insertion, Settings, dialog, tr, tr_format};
use crate::{history::History, toolbar};
use eframe::egui::{self, Id, Key, Modifiers, RichText, Ui, vec2};
use model::Model;

mod data;
mod forms;
mod model;

struct Sheet {
    model: Option<Model>,
    visual: bool,
    history: History<Option<Model>>,
    forms: forms::Forms,
    error: Option<String>,
    last_valid: Option<egui::TextureHandle>,
}

impl Sheet {
    fn new(body: &str) -> Self {
        let model = Model::read(body);
        Self {
            visual: model.is_some(),
            history: History::new(body, model.clone()),
            model,
            forms: Default::default(),
            error: None,
            last_valid: None,
        }
    }

    fn validate(&mut self, draft: &mut Draft) {
        self.error = self
            .model
            .as_ref()
            .filter(|m| m.write() == draft.body)
            .and_then(|m| m.error(&draft.body));
        // Retain the existing texture only while the visual draft is invalid.
        let previous = draft.preview.take();
        if self.error.is_none() {
            self.last_valid = None;
        } else if let Some(Ok(texture)) = previous {
            self.last_valid = Some(texture);
        }
        draft.preview = self.error.clone().map(Err);
    }

    fn input(&mut self, ctx: &egui::Context, draft: &mut Draft) {
        let id = ctx
            .memory(|m| m.focused())
            .unwrap_or(Id::unique("diagram-source"));
        if let Some(snapshot) = self.history.input(ctx, id, &mut draft.body) {
            if self.model.as_ref().map(std::mem::discriminant)
                != snapshot.as_ref().map(std::mem::discriminant)
            {
                draft.preview = None;
                self.last_valid = None;
            }
            self.model = snapshot;
            self.visual &= self.model.is_some();
            self.forms = Default::default();
            self.validate(draft);
        }
    }

    fn fields(&mut self, ui: &mut Ui, draft: &mut Draft, h: f32) {
        let old = self.model.clone();
        let body = draft.body.clone();
        if self.visual
            && let Some(model) = &mut self.model
        {
            egui::Frame::new()
                .fill(ui.visuals().extreme_bg_color)
                .stroke(ui.visuals().window_stroke)
                .corner_radius(6)
                .inner_margin(10)
                .show(ui, |ui| {
                    let top = ui.cursor().top();
                    if let Model::Flow(g) = model {
                        self.forms.flow_actions(ui, g);
                    }
                    let header = ui.cursor().top() - top;
                    egui::ScrollArea::vertical()
                        .id_salt("diagram-fields")
                        .auto_shrink([false, false])
                        .max_height((h - 22. - header).max(30.))
                        .show(ui, |ui| {
                            self.forms.show(ui, model, h);
                        });
                });
            if old != self.model {
                draft.body = self.model.as_ref().unwrap().write();
                self.validate(draft);
            }
        } else {
            let id = Id::unique("diagram-source");
            ui.horizontal(|ui| {
                ui.set_min_height(24.);
                ui.weak("Mermaid");
                draft.diagram_tools(ui, id);
            });
            draft.source(ui, (h - 32.).max(48.), id);
            if body != draft.body {
                self.forms = Default::default();
                self.model = Model::read(&draft.body);
                self.error = None;
                // A source edit can replace the entire diagram, even its type.
                self.last_valid = None;
                draft.preview = None;
            }
        }
        let changed = body != draft.body || old != self.model;
        if changed {
            self.history
                .source_with_format(ui.ctx(), &draft.body, self.model.clone());
            ui.ctx().request_repaint();
        }
        if let Some(id) = ui.ctx().memory(|m| m.focused()) {
            self.history.selection(ui.ctx(), id, changed);
        }
    }

    fn preview(&self, ui: &mut Ui, draft: &mut Draft, h: f32, settings: &Settings) {
        let fallback = self.last_valid.as_ref().filter(|_| self.visual);
        let caption = if fallback.is_some() {
            tr(
                "Preview · last valid version",
                "Forhåndsvisning · siste gyldige versjon",
            )
        } else {
            tr("Preview", "Forhåndsvisning")
        };
        ui.label(RichText::new(caption).weak().size(12.));
        draft.show_preview(ui, h, settings, fallback);
    }
}

struct Output {
    back: bool,
    partial: bool,
    formulas: bool,
    replace: bool,
    confirm: bool,
    changed: bool,
}

pub(super) fn from_table(
    table: &crate::table_editor::TableEditor,
    back: bool,
) -> Result<Draft, &'static str> {
    let (sheet, (a, b)) = table.selection();
    if sheet.rows[0].iter().all(|v| v.trim().is_empty()) {
        return Err(tr(
            "Enter at least one column heading.",
            "Skriv inn minst én kolonneoverskrift.",
        ));
    }
    let data = data::Data::table(table)?;
    let body = data.write();
    let mut draft = Draft::new(
        crate::markdown::Element::Diagram,
        &format!("```mermaid\n{body}\n```"),
        None,
        None,
    )?;
    let mut tools = draft.diagram.take().unwrap();
    tools.index = 5;
    tools.output = Some(Output {
        back,
        partial: a != b
            && !(a.0 <= 1 && a.1 == 0 && b == (sheet.rows.len() - 1, sheet.align.len() - 1)),
        formulas: sheet
            .rows
            .iter()
            .skip(1)
            .flatten()
            .any(|s| s.trim_start().starts_with('=')),
        replace: false,
        confirm: false,
        changed: table.changed(),
    });
    tools.sheet.model = Some(Model::XY(data));
    tools.sheet.history = History::new(&body, tools.sheet.model.clone());
    tools.sheet.visual = true;
    tools.sheet.validate(&mut draft);
    draft.diagram = Some(tools);
    Ok(draft)
}

pub(super) struct Tools {
    output: Option<Output>,
    index: usize,
    sheet: Sheet,
    saved: [Option<(Sheet, String)>; 5],
}

impl Tools {
    pub fn new(body: &str) -> Self {
        let index = kind(body).unwrap_or_default();
        Self {
            index,
            sheet: Sheet::new(body),
            saved: Default::default(),
            output: None,
        }
    }

    pub(super) fn return_to_table(&self) -> bool {
        self.output.as_ref().is_some_and(|o| o.back)
    }
    pub(super) fn replace_table(&self) -> Option<bool> {
        let o = self.output.as_ref()?;
        (!o.replace || !o.partial && (!o.formulas || o.confirm)).then_some(o.replace)
    }
    fn switch(&mut self, draft: &mut Draft, next: usize) {
        let (sheet, source) = self.saved[next.min(4)].take().unwrap_or_else(|| {
            let Insertion::Block(start, value, end) = toolbar::diagrams()[next].1 else {
                unreachable!()
            };
            let text = format!("{start}{value}{end}");
            let mut body = text
                .split_once('\n')
                .unwrap()
                .1
                .rsplit_once('\n')
                .unwrap()
                .0
                .to_owned();
            if next == 3 {
                body = body.replace("2026-01-05", &crate::native::local_date());
            }
            (Sheet::new(&body), body)
        });
        // Both XY starters share the same dataset and undo history.
        let slot = self.index.min(4);
        self.saved[slot] = Some((
            std::mem::replace(&mut self.sheet, sheet),
            std::mem::replace(&mut draft.body, source),
        ));
        self.index = next;
        draft.initial = None;
        draft.preview = self.sheet.error.clone().map(Err);
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        draft: &mut Draft,
        settings: &Settings,
    ) -> Option<bool> {
        if !egui::Popup::is_any_open(ctx)
            && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            return Some(false);
        }
        self.sheet.input(ctx, draft);
        let title = tr("Diagram Editor", "Diagramredigering");
        let mut done = None;
        dialog::editor(ctx, title, dialog::Size::Large, |ui| {
            dialog::editor_title(ui, title, "");
            ui.horizontal(|ui| {
                let sheet = &mut self.sheet;
                let old = sheet.visual;
                ui.add_enabled_ui(sheet.model.is_some(), |ui| {
                    ui.selectable_value(&mut sheet.visual, true, tr("Visual", "Visuell"));
                })
                .response
                .on_disabled_hover_text(tr(
                    "This diagram uses source editing.",
                    "Dette diagrammet redigeres i Kilde.",
                ));
                ui.add_enabled_ui(
                    sheet.error.is_none() || !matches!(sheet.model, Some(Model::XY(_))),
                    |ui| {
                        ui.selectable_value(&mut sheet.visual, false, tr("Source", "Kilde"));
                    },
                );
                if let Some(out) = &mut self.output {
                    ui.separator();
                    ui.add_enabled_ui(!out.partial, |ui| {
                        if ui
                            .checkbox(&mut out.replace, tr("Replace table", "Erstatt tabell"))
                            .changed()
                        {
                            out.confirm = false;
                        }
                    })
                    .response
                    .on_disabled_hover_text(tr(
                        "Select the whole table to replace it.",
                        "Velg hele tabellen for å erstatte den.",
                    ));
                }
                if old != sheet.visual {
                    sheet.history.boundary();
                    if !sheet.visual {
                        draft.initial = Some(0..0);
                    }
                }
            });
            ui.add_space(3.);
            if let Some(out) = &mut self.output {
                if out.replace && out.formulas {
                    ui.checkbox(
                        &mut out.confirm,
                        tr(
                            "I understand that the table formulas will be lost.",
                            "Jeg forstår at formlene i tabellen går tapt.",
                        ),
                    );
                } else {
                    ui.weak(if out.replace {
                        tr(
                            "Only the chart and its fixed values will remain.",
                            "Bare diagrammet med faste verdier blir beholdt.",
                        )
                    } else if out.changed {
                        tr(
                            "Apply the table edits and add a separate chart below.",
                            "Bruk tabellendringene og sett inn et eget diagram under.",
                        )
                    } else {
                        tr(
                            "A separate chart with fixed values will go below the table.",
                            "Et eget diagram med faste verdier settes inn under tabellen.",
                        )
                    });
                }
            }
            let locked = draft.range.is_some() || self.output.is_some();
            let xy = self.sheet.visual && matches!(self.sheet.model, Some(Model::XY(_)));
            let selected = match &self.sheet.model {
                Some(Model::XY(data)) => data.uniform_type().map(|bars| if bars { 5 } else { 4 }),
                _ if locked => kind(&draft.body),
                _ => Some(self.index),
            };
            let columns = if ui.available_width() < 355. {
                2
            } else if ui.available_width() < 720. {
                3
            } else {
                6
            };
            for (row, tiles) in toolbar::diagrams().chunks(columns).enumerate() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.;
                    let w = ((ui.available_width() + 5.) / columns as f32 - 5.).floor();
                    for (i, &(label, _)) in tiles.iter().enumerate() {
                        let i = row * columns + i;
                        let active = selected == Some(i);
                        let convert = xy && i >= 4;
                        let same_slot = i.min(4) == self.index.min(4);
                        if tile(ui, i, label, w, active, (locked || same_slot) && !convert)
                            && !active
                        {
                            if !convert {
                                self.switch(draft, i);
                            }
                            // Restore a mixed chart as-is when returning from another starter.
                            if i >= 4
                                && self.sheet.visual
                                && let Some(Model::XY(data)) = &mut self.sheet.model
                                && (convert || data.uniform_type().is_some())
                                && data.uniform_type() != Some(i == 5)
                            {
                                data.set_bars(i == 5);
                                draft.body = data.write();
                                self.sheet.validate(draft);
                                self.sheet
                                    .history
                                    .command(&draft.body, self.sheet.model.clone());
                            }
                            ui.ctx().request_repaint();
                        }
                    }
                });
            }
            ui.add_space(4.);
            let mut body = dialog::editor_body(ui);
            let height = body.available_height();
            // Keep the action buttons reachable when the fixed flowchart
            // controls leave too little room for a side-by-side editor.
            let flow = self.sheet.visual && matches!(self.sheet.model, Some(Model::Flow(_)));
            let wide = body.available_width() >= 795. && height >= if flow { 170. } else { 82. };
            let edit = if self.sheet.visual {
                tr("Details", "Detaljer")
            } else {
                tr("Source", "Kilde")
            };
            body.push_id(("diagram-body", self.index), |ui| {
                if wide {
                    ui.columns(2, |cols| {
                        cols[0].label(RichText::new(edit).weak().size(12.));
                        self.sheet.fields(&mut cols[0], draft, height - 23.);
                        self.sheet
                            .preview(&mut cols[1], draft, height - 23., settings);
                    });
                } else {
                    egui::ScrollArea::vertical()
                        .max_height(height)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let h = (height - 27.).max(270.);
                            self.sheet.fields(ui, draft, h * 0.59);
                            self.sheet.preview(ui, draft, h * 0.41, settings);
                        });
                }
            });
            let hint = if self.sheet.model.is_none() {
                tr(
                    "This diagram uses source editing.",
                    "Dette diagrammet redigeres i Kilde.",
                )
            } else if !self.sheet.visual {
                tr(
                    "Writer adds the code fences.",
                    "Writer legger til kodegjerdet.",
                )
            } else if let Some(error) = &self.sheet.error {
                error
            } else if matches!(self.sheet.model, Some(Model::Flow(_))) {
                tr(
                    "Select a step or connection to insert after it.",
                    "Velg et trinn eller en kobling for å sette inn etter valget.",
                )
            } else if self.output.is_some() {
                tr(
                    "Edits here affect only the chart.",
                    "Endringer her gjelder bare diagrammet.",
                )
            } else if locked {
                tr(
                    "Changes apply when you update the diagram.",
                    "Endringene tas i bruk når du oppdaterer diagrammet.",
                )
            } else {
                tr(
                    "Only the selected diagram will be inserted.",
                    "Bare det valgte diagrammet settes inn.",
                )
            };
            done = if let Some(output) = &self.output {
                let valid = matches!(draft.preview, Some(Ok(_))) && self.replace_table().is_some();
                let label = if output.replace {
                    tr("Replace Table", "Erstatt tabell")
                } else {
                    tr("Insert Diagram", "Sett inn diagram")
                };
                dialog::editor_actions(ui, label, valid, hint)
            } else {
                draft.actions(ui, hint)
            };
        });
        done
    }
}

fn kind(body: &str) -> Option<usize> {
    use crate::mermaid::Kind;
    Some(match crate::mermaid::cached(body).ok()?.kind {
        Kind::Flow => 0,
        Kind::Sequence => 1,
        Kind::Pie => 2,
        Kind::Gantt => 3,
        Kind::XY => {
            if crate::mermaid::xy::Chart::read(body).is_some_and(|chart| !chart.series[0].bars) {
                4
            } else {
                5
            }
        }
    })
}

fn tile(ui: &mut Ui, index: usize, name: &str, width: f32, selected: bool, locked: bool) -> bool {
    let enabled = !locked || selected;
    let r = ui.add_enabled(
        enabled,
        egui::Button::new("")
            .min_size(vec2(width, 56.))
            .selected(selected)
            .corner_radius(5),
    );
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, name));
    let p = ui.painter();
    let color = ui.style().interact(&r).text_color();
    let ink = if enabled {
        color
    } else {
        color.gamma_multiply(0.45)
    };
    let stroke = egui::Stroke::new(1.5, ink);
    let origin = r.rect.center_top() + vec2(0., 18.);
    let at = |x, y| origin + vec2(x, y);
    let line = |a, b, c, d| {
        p.line_segment([at(a, b), at(c, d)], stroke);
    };
    let bar = |x, y, w, h| {
        p.rect_stroke(
            egui::Rect::from_min_size(at(x, y), vec2(w, h)),
            1,
            stroke,
            egui::StrokeKind::Middle,
        );
    };
    match index {
        0 => {
            bar(-6., -10., 12., 6.);
            line(0., -4., 0., 1.);
            line(-9., 1., 9., 1.);
            for x in [-9., 9.] {
                line(x, 1., x, 5.);
                bar(x - 5., 5., 10., 6.);
            }
        }
        1 => {
            for x in [-10., 10.] {
                bar(x - 4., -10., 8., 5.);
                line(x, -5., x, 11.);
            }
            for s in [-1., 1.] {
                let x = s * 9.;
                let y = 3. - s * 4.;
                line(-x, y, x, y);
                line(x, y, x - 4. * s, y - 3.);
                line(x, y, x - 4. * s, y + 3.);
            }
        }
        2 => {
            p.circle_stroke(origin, 11., stroke);
            line(0., -11., 0., 0.);
            line(0., 0., 10., -4.);
            line(0., 0., -8., 8.);
        }
        4 => {
            line(-13., 9., -5., -5.);
            line(-5., -5., 4., 2.);
            line(4., 2., 13., -10.);
            for (x, y) in [(-13., 9.), (-5., -5.), (4., 2.), (13., -10.)] {
                p.circle_filled(at(x, y), 2., ink);
            }
        }
        5 => {
            for (x, h) in [(-12., 10.), (-3., 21.), (6., 15.)] {
                bar(x, 10. - h, 6., h);
            }
        }
        _ => {
            line(-14., -11., -14., 11.);
            for (x, y, w) in [(-10., -9., 12.), (-4., -2., 16.), (3., 5., 11.)] {
                bar(x, y, w, 4.);
            }
        }
    }
    p.text(
        at(0., 23.),
        egui::Align2::CENTER_CENTER,
        name,
        egui::FontId::proportional(12.),
        ink,
    );
    r.on_disabled_hover_text(tr(
        "Insert a new diagram to choose a different type.",
        "Sett inn et nytt diagram for å velge en annen type.",
    ))
    .clicked()
}

#[cfg(test)]
mod tests;
