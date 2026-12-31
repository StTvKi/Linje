use super::{
    Draft, Fields, Key, Modifiers, Tools, Ui, egui,
    fields::{FractionParts, Piece, Row, Span},
    layout::Plan,
    tr,
};
use std::ops::Range;

impl Span {
    pub fn contains(&self, other: &Self) -> bool {
        self.bytes.start <= other.bytes.start && self.bytes.end >= other.bytes.end
    }
}

impl Fields {
    fn span(&self, piece: &Piece) -> Span {
        match piece {
            Piece::Group(_, _, span) => span.clone(),
            Piece::Text(i) => Span {
                bytes: self.slots[*i].bytes.clone(),
                slots: *i..*i + 1,
                single: self.slots[*i].single,
            },
        }
    }

    pub fn whole(&self) -> Span {
        Span {
            bytes: 0..self.slots.last().unwrap().bytes.end,
            slots: 0..self.slots.len(),
            single: false,
        }
    }

    // Within a row, select adjacent pieces. Crossing an argument boundary
    // includes the whole enclosing template, never half a command or brace.
    fn select(&self, row: &Row, slots: Range<usize>, grow: Option<&Span>) -> Option<Span> {
        let left = row
            .0
            .iter()
            .position(|p| self.span(p).slots.contains(&slots.start))?;
        let right = row
            .0
            .iter()
            .rposition(|p| self.span(p).slots.contains(&(slots.end - 1)))?;
        if left == right {
            match &row.0[left] {
                Piece::Group(_, rows, span) => {
                    if let Some(inner) = rows
                        .iter()
                        .find_map(|r| self.select(r, slots.clone(), grow))
                    {
                        return Some(inner);
                    }
                    if grow.is_none_or(|s| !s.contains(span)) {
                        return Some(span.clone());
                    }
                }
                Piece::Text(_) if row.0.len() == 1 => return None,
                Piece::Text(_) => {}
            }
        }
        let pieces = if grow.is_some() {
            &row.0[..]
        } else {
            &row.0[left..=right]
        };
        let first = self.span(pieces.first()?);
        let last = self.span(pieces.last()?);
        let span = Span {
            bytes: first.bytes.start..last.bytes.end,
            slots: first.slots.start..last.slots.end,
            single: false,
        };
        (!span.bytes.is_empty() && grow.is_none_or(|s| !s.contains(&span))).then_some(span)
    }

    pub fn between(&self, a: usize, b: usize) -> Option<Span> {
        self.select(&self.row, a.min(b)..a.max(b) + 1, None)
    }

    // Project a Source selection only when both ends match complete pieces.
    // A partial command must never silently expand on a mode switch.
    pub fn matching(&self, bytes: &Range<usize>) -> Option<Span> {
        if bytes.is_empty() {
            return None;
        }
        if *bytes == self.whole().bytes {
            return Some(self.whole());
        }
        let first = self.slots.partition_point(|f| f.bytes.start < bytes.start);
        let end = self.slots.partition_point(|f| f.bytes.end <= bytes.end);
        if first >= end {
            return None;
        }
        self.between(first, end - 1)
            .filter(|span| span.bytes == *bytes)
    }

    pub fn expand(&self, active: usize, selected: Option<&Span>) -> Option<Span> {
        let current = self.span(&Piece::Text(active));
        let start = selected.unwrap_or(&current);
        self.select(&self.row, start.slots.clone(), Some(start))
    }
}

impl Plan {
    pub fn extend_to(
        &self,
        response: &egui::Response,
        origin: egui::Pos2,
        index: usize,
        active: usize,
    ) -> Option<usize> {
        if response.dragged() || response.drag_stopped() {
            let point = response.ctx.pointer_interact_pos()? - origin.to_vec2();
            let (other, _) = self.inputs.iter().find(|(_, r)| r.contains(point))?;
            return (*other != index).then_some(*other);
        }
        if (response.clicked() || response.is_pointer_button_down_on()) && index != active {
            let shift = response.ctx.input(|i| {
                i.events.iter().any(
                    |e| matches!(e, egui::Event::PointerButton {modifiers, ..} if modifiers.shift),
                ) || i.modifiers.shift
            });
            return shift.then_some(active);
        }
        None
    }
}

impl FractionParts {
    fn swap(&self, source: &str, in_top: bool, caret: usize) -> (String, usize) {
        // Move the original arguments, including their spelling and any
        // nested structures. Protect bare arguments from adjacent letters.
        let argument = |range: Range<usize>| {
            let s = &source[range];
            if s.starts_with('{') {
                s.to_owned()
            } else {
                format!("{{{s}}}")
            }
        };
        let top = argument(self.top.clone());
        let bottom = argument(self.bottom.clone());
        let mut body = source.to_owned();
        body.replace_range(self.bottom.clone(), &top);
        body.replace_range(self.top.clone(), &bottom);
        // Follow the same field even when it is inside a nested template.
        let (old, new) = if in_top {
            (
                &self.top,
                self.top.start + bottom.len() + (self.bottom.start - self.top.end),
            )
        } else {
            (&self.bottom, self.top.start)
        };
        let extra = usize::from(!source[old.clone()].starts_with('{'));
        (body, new + (caret - old.start) + extra)
    }
}

impl Tools {
    pub(super) fn mark(&mut self, ctx: &egui::Context, span: Span) {
        self.history.boundary();
        self.source_selection = None;
        self.focus = None;
        ctx.memory_mut(|m| m.surrender_focus(self.id()));
        self.marked = Some(span);
        self.placing = None;
    }

    pub(super) fn clear_mark(&mut self) {
        self.marked = None;
        self.placing = None;
        let caret = self.selection.map_or(0, |s| s.primary.index.0);
        self.focus = Some(caret..caret);
    }

    pub(super) fn selection_keys(&mut self, ctx: &egui::Context, draft: &mut Draft, view: &Fields) {
        if let Some(kind) = self.placing {
            if ctx.memory(|m| m.focused().is_none())
                && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter))
            {
                self.insert(draft, super::Insert::Shape(kind), Some(kind.primary()));
            }
            return;
        }
        let field = &view.slots[self.active];
        // The first Select All belongs to TextEdit. Repeating it extends
        // the selection beyond the field, including enclosing structures.
        if !draft.body.is_empty()
            && (self.marked.is_some()
                || (!field.bytes.is_empty()
                    && ctx.memory(|m| m.has_focus(self.id()))
                    && self.selection_bytes(&draft.body, Some(field)) == field.bytes))
            && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::A))
        {
            self.mark(ctx, view.whole());
        }
        let Some(span) = &self.marked else { return };
        let mut copy = false;
        let mut replacement = String::new();
        let mut edit = false;
        ctx.input_mut(|input| {
            input.events.retain(|e| {
                match e {
                    egui::Event::Copy => {
                        copy = true;
                        return false;
                    }
                    egui::Event::Cut => copy = true,
                    egui::Event::Text(s) | egui::Event::Paste(s) if !s.is_empty() => {
                        replacement.push_str(s)
                    }
                    egui::Event::Key {
                        key: Key::Delete | Key::Backspace,
                        pressed: true,
                        ..
                    } => {}
                    _ => return true,
                }
                edit = true;
                false
            })
        });
        if copy {
            ctx.copy_text(draft.body[span.bytes.clone()].to_owned());
        }
        if edit {
            let mut body = draft.body.clone();
            let offset = span.replace(&mut body, &replacement);
            self.apply(draft, body, offset);
        }
    }

    pub(super) fn selection_bar(&mut self, ui: &mut Ui, draft: &mut Draft, view: &Fields) {
        let whole = view.whole();
        let more = view
            .expand(self.active, self.marked.as_ref())
            .filter(|s| s.bytes != whole.bytes || view.slots[self.active].parent.is_some());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            if ui
                .add_enabled(
                    !whole.bytes.is_empty()
                        && self.marked.as_ref().is_none_or(|s| !s.contains(&whole)),
                    egui::Button::new(tr("Select formula", "Merk hele formelen")),
                )
                .clicked()
            {
                self.mark(ui.ctx(), whole);
            }
            if ui
                .add_enabled(
                    more.is_some(),
                    egui::Button::new(tr("Select more", "Utvid markering")),
                )
                .on_hover_text(tr(
                    "Select the surrounding part. Repeat to include more.",
                    "Merk delen rundt feltet. Gjenta for å ta med mer.",
                ))
                .clicked()
                && let Some(span) = more
            {
                self.mark(ui.ctx(), span);
            }
            if self.marked.is_some() {
                if ui.button(tr("Deselect", "Opphev markering")).clicked() {
                    self.clear_mark();
                }
            } else if let Some(parts) = view
                .fractions
                .iter()
                .find(|f| f.slots.contains(&self.active))
                && ui
                    .button(tr("Swap top and bottom", "Bytt over og under"))
                    .clicked()
            {
                let field = &view.slots[self.active];
                let caret = self.selection_bytes(&draft.body, Some(field)).start;
                let (body, focus) =
                    parts.swap(&draft.body, field.bytes.start < parts.bottom.start, caret);
                self.apply(draft, body, focus);
            }
        });
    }
}
