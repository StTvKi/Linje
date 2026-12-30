//! Visual and source editing share one private Markdown draft. Field edits
//! replace just their source range, leaving the rest of the expression alone.
use super::{Draft, Element, Range, Settings, dialog, tr, tr_format, writing};
use crate::history::History;
use eframe::egui::{
    self, Id, Key, Modifiers, RichText, TextEdit, Ui, text_edit::TextEditState, vec2,
};
use fields::Fields;
use palette::{Insert, Palette};

mod fields;
mod layout;
mod palette;

pub(super) struct Tools {
    visual: bool,
    active: usize,
    focus: Option<Range<usize>>,
    // TextEdit collapses its selection when a palette button takes focus.
    selection: Option<egui::text::CCursorRange>,
    palette: Palette,
    history: History<usize>,
    pending: dialog::PendingEdit,
}

fn char_at(text: &str, offset: usize) -> usize {
    text.char_indices()
        .nth(offset)
        .map_or(text.len(), |(i, _)| i)
}

impl Tools {
    pub fn new(body: &str, selected: Range<usize>) -> Self {
        let fields = Fields::read(body);
        let mut active = 0;
        let mut focus = selected.clone();
        if let Some(view) = &fields {
            active = if selected.is_empty() {
                view.slots.iter().position(|s| !s.before).unwrap_or(0)
            } else {
                view.at(char_at(body, selected.start))
            };
            let bytes = &view.slots[active].bytes;
            let start = body[..bytes.start].chars().count();
            let len = body[bytes.clone()].chars().count();
            focus = selected.start.saturating_sub(start).min(len)
                ..selected.end.saturating_sub(start).min(len);
        }
        Self {
            visual: fields.is_some(),
            active,
            focus: Some(focus),
            selection: None,
            palette: Palette::default(),
            history: History::new(body, active),
            pending: Default::default(),
        }
    }

    fn id(&self) -> Id {
        if self.visual {
            Id::unique("math-field").with(self.active)
        } else {
            Id::unique("math-source")
        }
    }

    fn insert(&mut self, draft: &mut Draft, insert: Insert) {
        let fields = Fields::read(&draft.body).filter(|_| self.visual);
        let field = fields.as_ref().and_then(|v| v.slots.get(self.active));
        let bounds = field.map_or(0..draft.body.len(), |f| f.bytes.clone());
        let text = &draft.body[bounds.clone()];
        let range = self
            .selection
            .take()
            .map(|r| {
                let [a, b] = r.sorted_cursors();
                bounds.start + char_at(text, a.index.0)..bounds.start + char_at(text, b.index.0)
            })
            .unwrap_or(bounds.end..bounds.end);
        let (value, at) = match insert {
            Insert::Symbol(ch) => (ch.to_string(), ch.len_utf8()),
            Insert::Shape(kind) => kind.wrap(&draft.body[range.clone()]),
        };
        let mut offset = range.start + at;
        let mut body = draft.body.clone();
        body.replace_range(range, &value);
        if field.is_some_and(|f| f.single) {
            let tail = draft.body.len() - bounds.end;
            body.insert(body.len() - tail, '}');
            body.insert(bounds.start, '{');
            offset += 1;
        }
        self.apply(draft, body, offset);
    }

    fn apply(&mut self, draft: &mut Draft, body: String, offset: usize) {
        let start = if self.visual {
            if let Some(view) = Fields::read(&body) {
                self.active = view.at(offset);
                view.slots[self.active].bytes.start
            } else {
                self.visual = false;
                0
            }
        } else {
            0
        };
        let caret = body[start..offset].chars().count();
        self.focus = Some(caret..caret);
        draft.body = body;
        draft.preview = None;
        self.history.command(&draft.body, self.active);
    }

    fn tabs(&mut self, ui: &mut Ui, draft: &mut Draft) {
        ui.horizontal(|ui| {
            let available = Fields::read(&draft.body);
            let mut visual = self.visual;
            ui.add_enabled_ui(available.is_some(), |ui| {
                ui.selectable_value(&mut visual, true, tr("Visual", "Visuell"));
            })
            .response
            .on_disabled_hover_text(tr(
                "Edit this notation in Source.",
                "Rediger denne skrivemåten i Kilde.",
            ));
            ui.selectable_value(&mut visual, false, tr("Source", "Kilde"));
            if visual != self.visual {
                self.visual = visual;
                self.palette.close();
                self.history.boundary();
                self.active = available
                    .as_ref()
                    .and_then(|v| v.slots.iter().position(|f| !f.before))
                    .unwrap_or(0);
                self.focus = Some(0..0);
            }
            if self.visual
                && ui.available_width() > 340.
                && let Some((kind, range)) = available
                    .as_ref()
                    .and_then(|v| v.slots.get(self.active))
                    .and_then(|f| f.parent.as_ref())
            {
                let name = kind.name().to_lowercase();
                if ui
                    .small_button(tr_format!("Remove {name}", "Fjern {name}"))
                    .clicked()
                {
                    let mut body = draft.body.clone();
                    body.replace_range(range.clone(), "");
                    self.apply(draft, body, range.start);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let inline = tr("Inline", "I tekst");
                let block = tr("Own line", "Egen linje");
                if draft.range.is_some() {
                    ui.weak(if draft.kind == Element::InlineMath {
                        inline
                    } else {
                        block
                    });
                    return;
                }
                let mut kind = draft.kind;
                ui.selectable_value(&mut kind, Element::DisplayMath, block);
                ui.selectable_value(&mut kind, Element::InlineMath, inline);
                if kind != draft.kind {
                    draft.kind = kind;
                    let (a, b) = if kind == Element::InlineMath {
                        ("$", "$")
                    } else {
                        ("$$\n", "\n$$")
                    };
                    draft.prefix = a.into();
                    draft.suffix = b.into();
                    draft.preview = None;
                    ui.ctx().memory_mut(|m| m.request_focus(self.id()));
                }
            });
        });
    }

    fn fields(&mut self, ui: &mut Ui, draft: &mut Draft, view: &Fields, h: f32) {
        let ctx = ui.ctx().clone();
        self.active = self.active.min(view.slots.len() - 1);
        if ctx.memory(|m| m.has_focus(self.id())) {
            let back = ctx.input(|i| i.modifiers.shift);
            if let Some(next) = view.next(self.active, back)
                && ctx.input_mut(|i| {
                    i.consume_key(
                        if back {
                            Modifiers::SHIFT
                        } else {
                            Modifiers::NONE
                        },
                        Key::Tab,
                    )
                })
            {
                self.active = next;
                let len = draft.body[view.slots[next].bytes.clone()].chars().count();
                self.focus = Some(len..len);
                self.history.boundary();
            }
        }
        let plan = layout::Plan::measure(ui, &draft.body, view, self.active);
        let mut edit = None;
        let mut activate = None;
        egui::Frame::new()
            .fill(ui.visuals().extreme_bg_color)
            .corner_radius(6)
            .stroke(ui.visuals().window_stroke)
            .inner_margin(6)
            .show(ui, |ui| {
                egui::ScrollArea::both()
                    .id_salt("math-canvas")
                    .auto_shrink([false, false])
                    .max_height(h - 14.)
                    .show(ui, |ui| {
                        let size =
                            vec2(ui.available_width(), h - 14.).max(plan.size + vec2(16., 16.));
                        let (canvas, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                        let origin = canvas.center() - plan.size * 0.5;
                        plan.paint(ui, origin);
                        for (i, rect) in &plan.inputs {
                            let i = *i;
                            let slot = &view.slots[i];
                            let id = Id::unique("math-field").with(i);
                            let rect = rect.translate(origin.to_vec2());
                            let focus =
                                self.active == i && self.focus.is_some() && !ui.is_sizing_pass();
                            if focus {
                                let mut state = TextEditState::default();
                                writing::set_selection(&mut state, self.focus.take().unwrap());
                                state.store(&ctx, id);
                                ctx.memory_mut(|m| m.request_focus(id));
                                ui.scroll_to_rect(rect.expand(5.), None);
                            }
                            let mut value = draft.body[slot.bytes.clone()].to_owned();
                            let small = rect.width() < 24.;
                            if small
                                && !ui.rect_contains_pointer(rect)
                                && !ctx.memory(|m| m.has_focus(id))
                            {
                                continue;
                            }
                            let hint = if small { "" } else { &slot.label };
                            let response = ui
                                .put(
                                    rect,
                                    TextEdit::singleline(&mut value)
                                        .id(id)
                                        .font(egui::FontId::proportional(16.))
                                        .desired_width(rect.width())
                                        .margin(egui::Margin::symmetric(
                                            if small { 1 } else { 6 },
                                            4,
                                        ))
                                        .align(egui::Align2::CENTER_CENTER)
                                        .hint_text(RichText::new(hint).size(if small {
                                            16.
                                        } else {
                                            13.
                                        })),
                                )
                                .on_hover_text(&slot.label);
                            if response.has_focus() || response.clicked() || response.changed() {
                                activate = Some(i);
                                if response.gained_focus() {
                                    response.scroll_to_me(None);
                                }
                            }
                            if response.changed() {
                                if slot.single {
                                    value = format!("{{{value}}}");
                                }
                                edit = Some((slot.bytes.clone(), value));
                            }
                        }
                    });
            });
        if let Some(i) = activate
            && i != self.active
        {
            self.active = i;
            self.history.boundary();
        }
        let changed = edit.is_some();
        if let Some((range, value)) = edit {
            draft.body.replace_range(range, &value);
            draft.preview = None;
            self.history.source(&ctx, &draft.body);
            ctx.request_repaint();
        }
        self.history.selection(&ctx, self.id(), changed);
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
            if self.palette.close() {
                return None;
            }
            return Some(false);
        }
        if let Some(active) = self.history.input(ctx, self.id(), &mut draft.body) {
            self.active = active;
            self.focus = Some(0..0);
            draft.preview = None;
        }
        if self.visual && Fields::read(&draft.body).is_none() {
            self.visual = false;
            let end = draft.body.chars().count();
            self.focus = Some(end..end);
        }
        let title = tr("Math Editor", "Formelredigering");
        let mut done = None;
        dialog::editor(ctx, title, dialog::Size::Large, |ui| {
            dialog::editor_title(ui, title, "");
            self.tabs(ui, draft);
            ui.add_space(3.);
            let before = draft.body.clone();
            let mut incomplete = None;
            let mut body = dialog::editor_body(ui);
            let height = body.available_height();
            egui::ScrollArea::vertical()
                .id_salt("math-body")
                .auto_shrink([false, false])
                .show(&mut body, |ui| {
                    let top = ui.cursor().top();
                    if let Some(insert) = self.palette.show(ui) {
                        self.insert(draft, insert);
                    }
                    ui.add_space(5.);
                    let free = (height - (ui.cursor().top() - top) - 31.).max(179.);
                    let h = (free * 0.60).max(106.);
                    if self.visual
                        && let Some(view) = Fields::read(&draft.body)
                    {
                        self.fields(ui, draft, &view, h);
                    } else {
                        let id = self.id();
                        draft.initial = self.focus.take();
                        let old = draft.body.clone();
                        draft.source(ui, h, id);
                        self.focus = draft.initial.take();
                        self.history.source(ctx, &draft.body);
                        self.history.selection(ctx, id, draft.body != old);
                    }
                    if ctx.memory(|m| m.has_focus(self.id())) {
                        self.selection =
                            TextEditState::load(ctx, self.id()).and_then(|s| s.cursor.char_range());
                    }
                    let fields = Fields::read(&draft.body);
                    let empty = draft.body.trim().is_empty();
                    let missing = fields.as_ref().is_some_and(|v| v.incomplete(&draft.body));
                    ui.label(
                        RichText::new(tr("Preview", "Forhåndsvisning"))
                            .weak()
                            .size(12.),
                    );
                    let ph = (free - h).max(76.);
                    if empty || missing {
                        draft.preview = None;
                        let (area, _) = ui.allocate_exact_size(
                            vec2(ui.available_width(), ph),
                            egui::Sense::hover(),
                        );
                        ui.painter().rect_filled(area, 5, egui::Color32::WHITE);
                        incomplete = Some(if empty {
                            tr(
                                "Type a formula or choose a template above.",
                                "Skriv en formel eller velg en mal ovenfor.",
                            )
                        } else {
                            tr(
                                "Fill in the empty fields to preview the formula.",
                                "Fyll ut de tomme feltene for å se formelen.",
                            )
                        });
                    } else {
                        draft.show_preview(ui, ph, settings, None);
                    }
                });
            let editing = self.pending.active(ctx, draft.body != before);
            let error = draft
                .preview
                .as_ref()
                .and_then(|p| p.as_ref().err())
                .filter(|_| !editing);
            let hint = if let Some(error) = error {
                error.as_str()
            } else if let Some(hint) = incomplete {
                hint
            } else if self.visual {
                tr(
                    "Tab moves between fields. Select text to wrap it.",
                    "Tab flytter mellom felt. Merk tekst for å omslutte den.",
                )
            } else if Fields::read(&draft.body).is_none() {
                tr(
                    "This expression uses source editing.",
                    "Dette uttrykket redigeres i Kilde.",
                )
            } else {
                tr(
                    "Writer adds the dollar signs.",
                    "Writer legger til dollartegnene.",
                )
            };
            done = draft.actions(ui, hint, error.is_some());
        });
        done
    }
}

#[cfg(test)]
mod tests;
