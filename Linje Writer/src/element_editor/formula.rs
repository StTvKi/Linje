//! Visual and source editing share one private Markdown draft. Field edits
//! replace just their source range, leaving the rest of the expression alone.
use super::{Draft, Element, Range, Settings, dialog, tr, tr_format, writing};
use crate::history::History;
use eframe::egui::{
    self, Id, Key, Modifiers, RichText, TextEdit, Ui, text_edit::TextEditState, vec2,
};
use fields::{Fields, Kind, Span};
use palette::Insert;
use std::sync::Arc;

mod fields;
mod input;
mod layout;
mod palette;
mod selection;

pub(super) struct Tools {
    visual: bool,
    active: usize,
    focus: Option<Range<usize>>,
    reveal_edit: bool,
    // TextEdit collapses its selection when a palette button takes focus.
    selection: Option<egui::text::CCursorRange>,
    // A source selection may cross several fields or end inside a command.
    // Restore it when switching straight back without moving or editing.
    source_selection: Option<(Range<usize>, Range<usize>)>,
    marked: Option<Span>,
    placing: Option<Kind>,
    history: History<(usize, Element)>,
    pending: dialog::PendingEdit,
    parsed: String,
    fields: Option<Arc<Fields>>,
}

fn char_at(text: &str, offset: usize) -> usize {
    text.char_indices()
        .nth(offset)
        .map_or(text.len(), |(i, _)| i)
}

// A display must occupy its own lines in the document. Keep this padding
// out of the standalone expression used for the live preview.
pub(super) fn place(text: &str, range: &mut Range<usize>, source: &mut String) -> Option<()> {
    let old = text.get(range.clone())?;
    let display = source.starts_with("$$");
    if display == old.starts_with("$$") {
        return Some(());
    }
    let before = &text[..range.start];
    let after = &text[range.end..];
    if display {
        if !before.rsplit('\n').next()?.trim().is_empty() {
            source.insert(0, '\n');
        }
        if !after.split('\n').next()?.trim().is_empty() {
            source.push('\n');
        }
    } else {
        // Rejoin a split sentence at its existing spaces. Leave independent
        // paragraphs, hard breaks and unpadded lines alone.
        if let Some(left) = before.strip_suffix('\n')
            && let Some(word) = left.strip_suffix(' ')
            && word.ends_with(|c: char| !c.is_whitespace())
        {
            range.start -= 1;
        }
        if let Some(right) = after.strip_prefix('\n') {
            let word = right
                .strip_prefix(' ')
                .is_some_and(|s| s.starts_with(char::is_alphanumeric));
            let punctuation = right
                .strip_prefix([',', '.', ';', ':', '!', '?', ')'])
                .is_some_and(|s| s.is_empty() || s.starts_with(char::is_whitespace));
            if word || punctuation {
                range.end += 1;
            }
        }
    }
    Some(())
}

impl Tools {
    pub fn new(body: &str, selected: Range<usize>, kind: Element) -> Self {
        let fields = Fields::read(body).map(Arc::new);
        let mut active = 0;
        let mut focus = selected.clone();
        if let Some(view) = &fields {
            active = if selected.is_empty() {
                view.slots.iter().position(|s| !s.before).unwrap_or(0)
            } else {
                view.at(char_at(body, selected.start))
            };
            let input = &view.slots[active].input;
            focus = input.index(char_at(body, selected.start))
                ..input.index(char_at(body, selected.end));
        }
        Self {
            visual: fields.is_some(),
            active,
            focus: Some(focus),
            reveal_edit: false,
            selection: None,
            source_selection: None,
            marked: None,
            placing: None,
            history: History::new(body, (active, kind)),
            pending: Default::default(),
            parsed: body.to_owned(),
            fields,
        }
    }

    fn view(&mut self, body: &str) -> Option<Arc<Fields>> {
        if body != self.parsed {
            self.source_selection = None;
            self.marked = None;
            self.placing = None;
            self.fields = Fields::read(body).map(Arc::new);
            body.clone_into(&mut self.parsed);
        }
        self.fields.clone()
    }

    // The editor, the source buffer and the visual fields each have their
    // own character indices. Only the original byte offsets are shared.
    pub(super) fn focus_bytes(&mut self, body: &str, range: Range<usize>) {
        self.placing = None;
        self.marked = None;
        if self.visual
            && let Some(view) = self.view(body)
        {
            self.active = view.at(range.start);
            let field = &view.slots[self.active];
            let start = field.input.index(range.start);
            let end = if range.end <= field.bytes.end {
                field.input.index(range.end)
            } else {
                start
            };
            self.focus = Some(start..end);
        } else {
            self.visual = false;
            self.focus =
                Some(body[..range.start].chars().count()..body[..range.end].chars().count());
        }
        self.selection = None;
    }

    fn selection_bytes(&self, body: &str, field: Option<&fields::Field>) -> Range<usize> {
        if let Some(span) = &self.marked {
            return span.bytes.clone();
        }
        let byte = |pos| match field {
            Some(f) => f.input.byte(pos, f.bytes.end),
            None => char_at(body, pos),
        };
        if let Some(selection) = self.selection {
            let [a, b] = selection.sorted_cursors();
            byte(a.index.0)..byte(b.index.0)
        } else if let Some(range) = &self.focus {
            byte(range.start)..byte(range.end)
        } else {
            let end = field.map_or(body.len(), |f| f.bytes.end);
            end..end
        }
    }

    fn id(&self) -> Id {
        if self.visual {
            Id::unique("math-field").with(self.active)
        } else {
            Id::unique("math-source")
        }
    }

    fn insert(&mut self, draft: &mut Draft, insert: Insert, position: Option<usize>) {
        let fields = self.view(&draft.body).filter(|_| self.visual);
        let field = fields.as_ref().and_then(|v| v.slots.get(self.active));
        let range = self.selection_bytes(&draft.body, field);
        let (value, at) = match insert {
            Insert::Symbol(ch) => (ch.to_string(), ch.len_utf8()),
            Insert::Shape(kind) => {
                let selected = &draft.body[range.clone()];
                if let Some(position) = position {
                    kind.wrap_at(selected, position)
                } else if self.marked.is_some() && kind.count() > 1 {
                    self.placing = Some(kind);
                    return;
                } else {
                    kind.wrap(selected)
                }
            }
        };
        let single = if let Some(span) = &self.marked {
            span.single.then(|| span.bytes.clone())
        } else {
            field.filter(|f| f.single).map(|f| f.bytes.clone())
        };
        let mut offset = range.start + at;
        let mut body = draft.body.clone();
        body.replace_range(range, &value);
        if let Some(bounds) = single {
            let tail = draft.body.len() - bounds.end;
            body.insert(body.len() - tail, '}');
            body.insert(bounds.start, '{');
            offset += 1;
        }
        self.apply(draft, body, offset);
    }

    fn apply(&mut self, draft: &mut Draft, body: String, offset: usize) {
        self.focus_bytes(&body, offset..offset);
        draft.body = body;
        draft.preview = None;
        self.history.command(&draft.body, (self.active, draft.kind));
    }

    fn tabs(&mut self, ui: &mut Ui, draft: &mut Draft) {
        ui.horizontal(|ui| {
            let available = self.view(&draft.body);
            let mut visual = self.visual;
            ui.add_enabled_ui(available.is_some(), |ui| {
                ui.selectable_value(&mut visual, true, tr("Visual", "Visuell"));
            })
            .response
            .on_disabled_hover_text(tr(
                "Check the formula in Source before switching to Visual.",
                "Sjekk formelen i Kilde før du bytter til Visuell.",
            ));
            ui.selectable_value(&mut visual, false, tr("Source", "Kilde"));
            if visual != self.visual {
                let field = available
                    .as_ref()
                    .filter(|_| self.visual)
                    .and_then(|v| v.slots.get(self.active));
                let mut range = self.selection_bytes(&draft.body, field);
                if !visual
                    && let Some((projected, original)) = self.source_selection.take()
                    && projected == range
                {
                    range = original;
                }
                self.visual = visual;
                self.history.boundary();
                self.focus_bytes(&draft.body, range.clone());
                if visual && let Some(view) = &available {
                    let projected = self.selection_bytes(&draft.body, view.slots.get(self.active));
                    if projected != range
                        && let Some(span) = view.matching(&range)
                    {
                        self.mark(ui.ctx(), span);
                    } else {
                        self.source_selection = Some((projected, range));
                    }
                }
            }
            if self.visual
                && self.marked.is_none()
                && ui.available_width() > 340.
                && let Some(parent) = available
                    .as_ref()
                    .and_then(|v| v.slots.get(self.active))
                    .and_then(|f| f.parent.as_ref())
            {
                let name = parent.kind.name().to_lowercase();
                if ui
                    .small_button(tr_format!("Remove {name}", "Fjern {name}"))
                    .clicked()
                {
                    let mut body = draft.body.clone();
                    let offset = parent.remove(&mut body);
                    self.apply(draft, body, offset);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let inline = tr("Inline", "I tekst");
                let block = tr("Own line", "Egen linje");
                let mut kind = draft.kind;
                ui.selectable_value(&mut kind, Element::DisplayMath, block);
                ui.selectable_value(&mut kind, Element::InlineMath, inline);
                if kind != draft.kind {
                    draft.kind = kind;
                    draft.preview = None;
                    self.history.command(&draft.body, (self.active, kind));
                    if self.marked.is_none() {
                        ui.ctx().memory_mut(|m| m.request_focus(self.id()));
                    }
                }
            });
        });
    }

    fn fields(&mut self, ui: &mut Ui, draft: &mut Draft, view: &Fields, h: f32) {
        let ctx = ui.ctx().clone();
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
                let len = view.slots[next].input.value.chars().count();
                self.focus = Some(len..len);
                self.history.boundary();
            }
        }
        let plan = layout::Plan::measure(ui, view, self.active, self.marked.as_ref());
        let reveal_edit = std::mem::take(&mut self.reveal_edit);
        let mut edit = None;
        let mut activate = None;
        let mut extend = None;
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
                        let (origin, jump) = plan.canvas(ui, view, h - 14.);
                        if let Some(offset) = jump {
                            self.source_selection = None;
                            self.history.boundary();
                            self.focus_bytes(&draft.body, offset..offset);
                        }
                        plan.paint(ui, origin);
                        ui.visuals_mut().weak_text_color =
                            Some(crate::chrome::ink(ui, "secondary"));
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
                            }
                            let mut value = slot.input.clone();
                            let compact = view.compact(i, self.active);
                            let mut field = TextEdit::singleline(&mut value)
                                .id(id)
                                .font(egui::FontId::proportional(16.))
                                .desired_width(rect.width())
                                .align(egui::Align2::CENTER_CENTER);
                            if compact {
                                field = field.frame(egui::Frame::NONE);
                            } else {
                                field = field
                                    .margin(egui::Margin::symmetric(6, 4))
                                    .hint_text(RichText::new(&slot.label).size(13.));
                                if !slot.required && slot.input.value.is_empty() {
                                    field = field.background_color(crate::chrome::ink(ui, "code"));
                                }
                            }
                            let response = ui
                                .put(rect, field)
                                .accessible_name(&slot.label)
                                .on_hover_text(&slot.label);
                            if compact && !response.changed() {
                                layout::insertion_point(ui, rect, response.hovered());
                            }
                            // Keep native text selection within a field. As soon
                            // as a drag crosses fields, snap to complete pieces.
                            if let Some(other) = plan.extend_to(&response, origin, i, self.active)
                                && let Some(span) = view.between(i, other)
                            {
                                extend = Some(span);
                                ctx.memory_mut(|m| m.surrender_focus(id));
                            } else if response.has_focus()
                                || response.clicked()
                                || response.changed()
                            {
                                activate = Some(i);
                            }
                            if focus || response.gained_focus() || (reveal_edit && self.active == i)
                            {
                                // The first character in an edge field adds a control
                                // beside it on the following layout pass.
                                let margin = vec2(layout::EDGE_WIDTH + 6., 5.);
                                ui.scroll_to_rect(
                                    rect.expand2(margin).intersect(ui.min_rect()),
                                    None,
                                );
                            }
                            if response.changed() && value.value != slot.input.value {
                                let caret = TextEditState::load(&ctx, id)
                                    .and_then(|s| s.cursor.char_range())
                                    .map_or(0, |r| r.primary.index.0);
                                let (mut value, offset) = value.source(&draft.body, caret);
                                if slot.single {
                                    value = format!("{{{value}}}");
                                }
                                let offset = slot.bytes.start + usize::from(slot.single) + offset;
                                edit = Some((slot.bytes.clone(), value, offset, caret));
                            }
                        }
                    });
            });
        if let Some(span) = extend {
            self.mark(&ctx, span);
        } else if let Some(i) = activate {
            self.marked = None;
            self.placing = None;
            if i != self.active {
                self.active = i;
                self.source_selection = None;
                self.history.boundary();
            }
        }
        let changed = edit.is_some();
        let id = self.id();
        if let Some((range, value, offset, caret)) = edit {
            draft.body.replace_range(range, &value);
            self.reveal_edit = true;
            draft.preview = None;
            // Pasting a structure, or finishing a command, can change the
            // number of fields and the length of the visible text.
            if !self.view(&draft.body).is_some_and(|view| {
                let i = view.at(offset);
                i == self.active && view.slots[i].input.index(offset) == caret
            }) {
                self.focus_bytes(&draft.body, offset..offset);
            }
            self.history
                .source_with_format(&ctx, &draft.body, (self.active, draft.kind));
            ctx.request_repaint();
        }
        self.history.selection(&ctx, id, changed);
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        draft: &mut Draft,
        settings: &Settings,
    ) -> Option<bool> {
        if egui::Popup::is_any_open(ctx) {
            // Let Escape reach the popup, then continue editing at the previous selection.
            if self.marked.is_none() && ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.focus = self.selection.map(|s| {
                    let [a, b] = s.sorted_cursors();
                    a.index.0..b.index.0
                });
            }
        } else if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
            && self.placing.take().is_none()
        {
            if self.marked.is_none() {
                return Some(false);
            }
            self.clear_mark();
        }
        if let Some((active, kind)) = self.history.input(ctx, self.id(), &mut draft.body) {
            self.active = active;
            draft.kind = kind;
            self.focus = Some(0..0);
            draft.preview = None;
        }
        if self.visual {
            if let Some(view) = self.view(&draft.body) {
                self.active = self.active.min(view.slots.len() - 1);
                if !egui::Popup::is_any_open(ctx) {
                    self.selection_keys(ctx, draft, &view);
                }
            } else {
                self.visual = false;
                let end = draft.body.chars().count();
                self.focus = Some(end..end);
            }
        }
        // On the first frame after a mode switch egui has not installed
        // TextEdit's arrow filter yet. Keep the caret in its field.
        if ctx.memory(|m| m.has_focus(self.id()))
            && ctx.input(|i| i.key_pressed(Key::ArrowLeft) || i.key_pressed(Key::ArrowRight))
        {
            ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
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
                    let short = height < 290.;
                    if short {
                        ui.spacing_mut().item_spacing.y = 2.;
                    }
                    if let Some(kind) = self.placing {
                        ui.horizontal(|ui| {
                            ui.strong(kind.name());
                            ui.separator();
                            ui.label(tr(
                                "Where should the selection go?",
                                "Hvor skal det merkede stå?",
                            ));
                        });
                        if let Some(index) = layout::Plan::placement(ui, kind) {
                            self.insert(draft, Insert::Shape(kind), Some(index));
                        }
                    } else {
                        if let Some(insert) = palette::show(ui, short) {
                            self.insert(draft, insert, None);
                        }
                        if self.visual
                            && let Some(view) = self.view(&draft.body)
                        {
                            self.selection_bar(ui, draft, &view);
                        }
                    }
                    if !short {
                        ui.add_space(5.);
                    }
                    // In a short window put the preview label beside the preview,
                    // leaving room for both rows of a fraction and its result.
                    let remaining = height - (ui.cursor().top() - top);
                    let compact = remaining < 206.;
                    let free = remaining - if compact { 5. } else { 26. };
                    let h = (free * 0.60).max(94.);
                    if self.visual
                        && let Some(view) = self.view(&draft.body)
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
                    if self.focus.is_none() && ctx.memory(|m| m.has_focus(self.id())) {
                        self.selection =
                            TextEditState::load(ctx, self.id()).and_then(|s| s.cursor.char_range());
                    }
                    let fields = self.view(&draft.body);
                    let empty = draft.body.trim().is_empty();
                    let missing = fields.as_ref().is_some_and(|v| v.incomplete(&draft.body));
                    let preview = |ui: &mut Ui| {
                        ui.label(
                            RichText::new(tr("Preview", "Forhåndsvisning"))
                                .weak()
                                .size(12.),
                        );
                        let ph = (top + height - ui.cursor().top()).max(48.);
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
                    };
                    let layout = if compact {
                        egui::Layout::left_to_right(egui::Align::Center)
                    } else {
                        egui::Layout::top_down(egui::Align::Min)
                    };
                    let size = vec2(
                        ui.available_width(),
                        (top + height - ui.cursor().top()).max(48.),
                    );
                    ui.allocate_ui_with_layout(size, layout, preview);
                });
            let editing = self.pending.active(ctx, draft.body != before);
            let error = draft
                .preview
                .as_ref()
                .and_then(|p| p.as_ref().err())
                .filter(|_| !editing);
            let hint = if self.placing.is_some() {
                tr(
                    "Click a field to place the selection. Esc goes back.",
                    "Klikk i et felt for å plassere det merkede. Esc går tilbake.",
                )
            } else if self.marked.is_some() {
                tr(
                    "Choose a template above. Esc clears the selection.",
                    "Velg en mal ovenfor. Esc opphever markeringen.",
                )
            } else if let Some(error) = error {
                error.as_str()
            } else if let Some(hint) = incomplete {
                hint
            } else if self.visual {
                tr(
                    "Drag across fields to select. Tab moves between fields.",
                    "Dra over felt for å merke. Tab flytter mellom felt.",
                )
            } else if self.fields.is_none() {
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
            if self.placing.is_some() {
                // A choice of position is still provisional. Going back must
                // never discard the draft or commit an unfinished change.
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(tr("Back", "Tilbake")).clicked() {
                        self.placing = None;
                    }
                    dialog::footer_status(ui, hint, false);
                });
            } else {
                done = draft.actions(ui, hint, error.is_some());
            }
        });
        done
    }
}

#[cfg(test)]
mod tests;
