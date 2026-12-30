use crate::locale::pick as tr;
use crate::{
    calculation, chrome,
    sheet::{self, Align, Cell, Change, Sheet},
};
use eframe::egui::{
    self, Align2, Event, FontId, Id, Key, Rect, RichText, Sense, Stroke, StrokeKind, Ui, vec2,
};
use std::ops::Range;

#[derive(Clone)]
struct State {
    sheet: Sheet,
    active: Cell,
    end: Cell,
}
impl State {
    fn bounds(&self) -> (Cell, Cell) {
        let ((r, c), (y, x)) = (self.active, self.end);
        ((r.min(y), c.min(x)), (r.max(y), c.max(x)))
    }
    fn selected(&self) -> String {
        let ((r, c), (y, x)) = self.bounds();
        self.sheet.rows[r..=y]
            .iter()
            .map(|row| {
                row[c..=x]
                    .iter()
                    .map(|v| {
                        if x > c && v.contains('"') {
                            format!("\"{}\"", v.replace('"', "\"\""))
                        } else {
                            v.clone()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("\t")
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}
pub struct TableEditor {
    pub range: Option<Range<usize>>,
    original: Sheet,
    cells: CellGrid,
    pub chart_requested: bool,
    pub origin: (u64, u64),
}

/// Shared cells, selection, keyboard and clipboard for tables and chart data.
/// The host owns the window, document range and commit policy.
pub struct CellGrid {
    chart: bool,
    state: State,
    past: Vec<State>,
    future: Vec<State>,
    editing: bool,
    typing: bool,
    reveal: bool,
    message: String,
    results: calculation::Results,
    first_error: Option<Cell>,
    dirty: bool,
    picking: Option<Id>,
    deferred: Vec<Event>,
    // View state only, separate from both the sheet and edit history.
    widths: Vec<Option<f32>>,
}
impl TableEditor {
    pub fn new(existing: Option<(Range<usize>, Sheet)>) -> Self {
        let (range, sheet) = existing.map_or_else(
            || {
                let mut sheet = Sheet::blank();
                if crate::locale::bokmal() {
                    sheet.rows[0] = vec!["Kolonne 1".into(), "Kolonne 2".into()];
                }
                (None, sheet)
            },
            |(range, sheet)| (Some(range), sheet),
        );
        Self {
            range,
            cells: CellGrid::new(sheet.clone(), false),
            original: sheet,
            chart_requested: false,
            origin: (0, 0),
        }
    }
    pub fn report(&mut self, message: &str) {
        self.cells.message = message.to_owned();
    }
    pub fn selection(&self) -> (&Sheet, (Cell, Cell)) {
        (&self.cells.state.sheet, self.cells.state.bounds())
    }
    pub fn matches(&self, text: &str) -> bool {
        self.range.as_ref().is_none_or(|range| {
            text.get(range.clone())
                .and_then(|s| Sheet::parse(s).ok())
                .as_ref()
                == Some(&self.original)
        })
    }
    pub fn changed(&self) -> bool {
        self.range.is_none() || self.original != self.cells.state.sheet
    }
    pub fn markdown(&self) -> String {
        self.cells.state.sheet.markdown()
    }
}

impl CellGrid {
    fn new(sheet: Sheet, chart: bool) -> Self {
        let state = State {
            sheet,
            active: (0, 0),
            end: (0, 0),
        };
        Self {
            chart,
            state,
            past: vec![],
            future: vec![],
            editing: false,
            typing: false,
            reveal: true,
            message: String::new(),
            results: calculation::Results::new(),
            first_error: None,
            dirty: true,
            picking: None,
            deferred: Vec::new(),
            widths: vec![],
        }
    }
    fn checkpoint(&mut self) {
        self.dirty = true;
        self.message.clear();
        if self.chart {
            return;
        } // One undo timeline for all diagram fields.
        let sheet = &self.state.sheet;
        let bytes = sheet
            .rows
            .iter()
            .flatten()
            .map(|v| v.len() + 32)
            .sum::<usize>();
        let capacity = (16_000_000 / bytes.max(1)).clamp(2, 80);
        while self.past.len() >= capacity {
            self.past.remove(0);
        }
        self.past.push(self.state.clone());
        self.future.clear();
    }
    fn history(&mut self, redo: bool) {
        let (from, to) = if redo {
            (&mut self.future, &mut self.past)
        } else {
            (&mut self.past, &mut self.future)
        };
        if let Some(state) = from.pop() {
            self.dirty = true;
            self.picking = None;
            to.push(std::mem::replace(&mut self.state, state));
            self.editing = false;
            self.typing = false;
            self.reveal = true;
            self.message.clear();
        }
    }
    fn select(&mut self, cell: Cell, extend: bool) {
        if !extend {
            self.state.active = cell;
        }
        self.picking = None;
        self.state.end = cell;
        self.editing = false;
        self.typing = false;
        self.message.clear();
    }
    fn structure(&mut self, column: bool, action: Change) {
        let (r, c) = self.state.active;
        let (h, w) = (self.state.sheet.rows.len(), self.state.sheet.align.len());
        if matches!(action, Change::Insert(_))
            && (h + usize::from(!column)) * (w + usize::from(column)) > sheet::LIMIT
        {
            self.message = tr(
                "The editor supports up to 20,000 cells.",
                "Redigeringen støtter opptil 20 000 celler.",
            )
            .into();
            return;
        }
        self.checkpoint();
        self.state.sheet.change(column, action);
        let at = match action {
            Change::Insert(i) | Change::Move(_, i) => i,
            Change::Delete(i) => i.min(if column { w - 2 } else { h - 2 }),
        };
        self.select(if column { (r, at) } else { (at, c) }, false);
        self.reveal = true;
    }
    fn clear(&mut self) {
        let ((r, c), (y, x)) = self.state.bounds();
        if self.state.sheet.rows[r..=y]
            .iter()
            .all(|row| row[c..=x].iter().all(String::is_empty))
        {
            return;
        }
        self.checkpoint();
        for row in &mut self.state.sheet.rows[r..=y] {
            for value in &mut row[c..=x] {
                value.clear();
            }
        }
        self.editing = false;
        self.picking = None;
        self.typing = false;
    }
    fn paste(&mut self, text: &str) {
        let origin = self.state.bounds().0;
        // Replacing the chart dataset must not leave sample rows or series behind.
        let replace =
            self.chart && origin == (0, 0) && text.contains('\t') && text.lines().count() > 1;
        let mut next = if replace {
            Sheet {
                rows: Vec::new(),
                align: Vec::new(),
            }
        } else {
            self.state.sheet.clone()
        };
        if let Err(e) = next.paste(origin, text) {
            self.message = crate::locale::table_message(e).into();
            return;
        }
        if replace && (next.rows.len() < 2 || next.align.len() < 2) {
            self.message = tr(
                "Paste headings and data in at least two columns.",
                "Lim inn overskrifter og data i minst to kolonner.",
            )
            .into();
            return;
        }
        if self.chart
            && (next.rows.len() > crate::mermaid::xy::MAX_POINTS + 1
                || next.align.len() > crate::mermaid::xy::MAX_SERIES + 1)
        {
            self.message = tr(
                "Paste at most 64 rows and six series.",
                "Lim inn høyst 64 rader og seks dataserier.",
            )
            .into();
            return;
        }
        if next == self.state.sheet {
            return;
        }
        self.checkpoint();
        self.state.sheet = next;
        self.select(self.state.bounds().0, false);
        self.reveal = true;
    }
    // Put a total below the selected range without replacing occupied cells.
    // An empty destination instead sums its neighbours above or to the left.
    fn autosum(&mut self) {
        let ((mut top, mut left), (mut bottom, right)) = self.state.bounds();
        let rows = &self.state.sheet.rows;
        let mut dest = (bottom + 1, right);
        top = top.max(1);
        if bottom == 0 {
            self.message = tr(
                "Select data cells to sum.",
                "Velg dataceller som skal summeres.",
            )
            .into();
            return;
        }
        let mut last = right;
        if top == bottom && left == right && rows[top][left].trim().is_empty() {
            dest = (top, left);
            while top > 1 && !rows[top - 1][left].trim().is_empty() {
                top -= 1
            }
            if top < bottom {
                bottom -= 1
            } else {
                while left > 0 && !rows[top][left - 1].trim().is_empty() {
                    left -= 1
                }
                if left == right {
                    self.message = tr(
                        "Select values or an empty cell beside them.",
                        "Velg verdier eller en tom celle ved siden av dem.",
                    )
                    .into();
                    return;
                }
                last -= 1;
            }
        } else if top == bottom && left == right {
            while top > 1 && !rows[top - 1][left].trim().is_empty() {
                top -= 1
            }
        }
        let insert = dest.0 == rows.len() || !rows[dest.0][dest.1].trim().is_empty();
        if insert && (rows.len() + 1) * self.state.sheet.align.len() > sheet::LIMIT {
            self.message = tr("No room for another row.", "Ikke plass til en ny rad.").into();
            return;
        }
        self.checkpoint();
        if insert {
            self.state.sheet.change(false, Change::Insert(dest.0))
        }
        self.select(dest, false);
        *self.current_mut() = format!(
            "=SUM({}:{})",
            sheet::address((top, left)),
            sheet::address((bottom, last))
        );
        self.reveal = true;
    }

    fn pick_reference(&mut self, ctx: &egui::Context, cell: Cell, id: Id) {
        if !self.typing {
            self.checkpoint();
            self.typing = true;
        }
        self.current_mut().push_str(&sheet::address(cell));
        self.dirty = true;
        self.picking = None;
        self.editing = id != Id::unique("table-value");
        let n = self.current_mut().chars().count();
        let mut state = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
        state
            .cursor
            .set_char_range(Some(crate::writing::cursors(n..n)));
        state.store(ctx, id);
        ctx.memory_mut(|m| m.request_focus(id));
    }

    fn keyboard(&mut self, ctx: &egui::Context) -> bool {
        let bar = Id::unique("table-value");
        let mut in_bar = ctx.memory(|m| m.has_focus(bar));
        let mut editing = self.editing || in_bar;
        let mut events = std::mem::take(&mut self.deferred);
        ctx.input_mut(|i| events.append(&mut i.events));
        let mut field_input = false;
        let mut dismiss = false;
        let mut events = events.into_iter();
        while let Some(mut event) = events.next() {
            // TextEdit must process input for this cell before we move to another.
            // Several keystrokes can arrive in one platform frame.
            if field_input
                && matches!(
                    event,
                    Event::Key {
                        key: Key::Tab
                            | Key::Enter
                            | Key::ArrowLeft
                            | Key::ArrowRight
                            | Key::ArrowUp
                            | Key::ArrowDown
                            | Key::Z
                            | Key::Y,
                        pressed: true,
                        ..
                    } | Event::Paste(_)
                )
            {
                self.deferred.push(event);
                self.deferred.extend(events);
                ctx.request_repaint();
                break;
            }
            if in_bar && let Event::Paste(data) = &mut event {
                match sheet::single_cell_paste(data) {
                    Ok(value) => *data = value,
                    Err(error) => {
                        self.message = crate::locale::table_message(error).into();
                        ctx.request_repaint();
                        continue;
                    }
                }
            }
            match event {
                Event::Key {
                    key: Key::Escape,
                    pressed: true,
                    ..
                } => {
                    dismiss = true;
                }
                Event::Key {
                    key: key @ (Key::Z | Key::Y),
                    modifiers,
                    pressed: true,
                    ..
                } if modifiers.command && !modifiers.alt => {
                    self.history(modifiers.shift || key == Key::Y);
                    ctx.memory_mut(|m| m.stop_text_input());
                }
                Event::Key {
                    key: Key::A,
                    modifiers,
                    pressed: true,
                    ..
                } if !editing && modifiers.command => {
                    self.select((0, 0), false);
                    self.state.end = (
                        self.state.sheet.rows.len() - 1,
                        self.state.sheet.align.len() - 1,
                    );
                }
                Event::Copy | Event::Cut if !editing => {
                    ctx.copy_text(self.state.selected());
                    if matches!(event, Event::Cut) {
                        self.clear();
                    }
                }
                Event::Paste(ref data)
                    if !in_bar && (!editing || data.contains(['\t', '\n', '\r'])) =>
                {
                    ctx.memory_mut(|m| m.stop_text_input());
                    self.paste(data);
                }
                Event::Key {
                    key: Key::Backspace | Key::Delete,
                    pressed: true,
                    ..
                } if !editing => self.clear(),
                Event::Key {
                    key,
                    modifiers,
                    pressed: true,
                    ..
                } if matches!(key, Key::Tab | Key::Enter)
                    || (!in_bar
                        && matches!(
                            key,
                            Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown
                        )) =>
                {
                    ctx.memory_mut(|m| m.stop_text_input());
                    let extend = modifiers.shift && !matches!(key, Key::Tab | Key::Enter);
                    let (r, c) = if extend {
                        self.state.end
                    } else {
                        self.state.active
                    };
                    let (h, w) = (self.state.sheet.rows.len(), self.state.sheet.align.len());
                    let step = if modifiers.shift { -1 } else { 1 };
                    let dest = match key {
                        Key::Tab => {
                            let i = (r * w + c).saturating_add_signed(step).min(h * w - 1);
                            (i / w, i % w)
                        }
                        Key::Enter => (r.saturating_add_signed(step).min(h - 1), c),
                        Key::ArrowLeft => (r, c.saturating_sub(1)),
                        Key::ArrowRight => (r, (c + 1).min(w - 1)),
                        Key::ArrowUp => (r.saturating_sub(1), c),
                        _ => ((r + 1).min(h - 1), c),
                    };
                    self.select(dest, extend);
                    self.reveal = true;
                }
                Event::Text(ref value)
                    if !editing && !value.is_empty() && !value.contains(['\n', '\r', '\t']) =>
                {
                    if !self.typing {
                        self.checkpoint();
                        self.current_mut().clear();
                        self.typing = true;
                    }
                    self.dirty = true;
                    self.current_mut().push_str(value);
                    self.editing = true;
                    self.reveal = true;
                }
                _ => {
                    field_input |= editing
                        && matches!(
                            event,
                            Event::Text(_)
                                | Event::Cut
                                | Event::Paste(_)
                                | Event::Ime(_)
                                | Event::Key {
                                    key: Key::Delete | Key::Backspace,
                                    pressed: true,
                                    ..
                                }
                        );
                    if editing && matches!(event, Event::Paste(_) | Event::Cut) {
                        self.typing = false;
                    }
                    ctx.input_mut(|i| i.events.push(event));
                    continue;
                }
            }
            // While starting a cell, accumulate all typed characters in this pass.
            if !matches!(
                event,
                Event::Text(_)
                    | Event::Key {
                        key: Key::Escape,
                        ..
                    }
            ) {
                editing = false;
                in_bar = false;
            }
            ctx.request_repaint();
        }
        dismiss
    }
    fn current_mut(&mut self) -> &mut String {
        let (r, c) = self.state.active;
        &mut self.state.sheet.rows[r][c]
    }
    fn edit_field(&mut self, ui: &mut Ui, rect: Rect, inline: bool) {
        let mut value = self.current_mut().clone();
        let id = if inline {
            Id::unique(("table-inline", self.state.active))
        } else {
            Id::unique("table-value")
        };
        let response = ui.put(
            rect,
            egui::TextEdit::singleline(&mut value)
                // Tab navigation belongs to keyboard(), after any pending text.
                .lock_focus(true)
                .id(id)
                .desired_width(rect.width())
                .font(FontId::proportional(14.0)),
        );
        if inline && !response.has_focus() && !response.lost_focus() {
            response.request_focus();
            let mut state = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
            let n = value.chars().count();
            state
                .cursor
                .set_char_range(Some(crate::writing::cursors(if self.typing {
                    n..n
                } else {
                    0..n
                })));
            state.store(ui.ctx(), id);
        }
        if !inline && response.has_focus() {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    id,
                    egui::EventFilter {
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        tab: true,
                        ..Default::default()
                    },
                )
            });
        }
        if response.has_focus() || inline && self.editing {
            let input = value.trim();
            self.picking = (!self.chart
                && self.state.active.0 > 0
                && input.starts_with('=')
                && input.ends_with(['=', '+', '-', '/', '*', '(', ',', ';', ':']))
            .then_some(id);
        }
        if response.changed() {
            self.dirty = true;
            ui.ctx().request_repaint();
            if !self.typing {
                self.checkpoint();
                self.typing = true;
            }
            *self.current_mut() = value;
            if ui.input(|input| {
                input
                    .events
                    .iter()
                    .any(|event| matches!(event, Event::Paste(_) | Event::Cut))
            }) {
                self.typing = false;
            }
        }
        if inline && response.lost_focus() {
            self.editing = false;
        }
        if !inline && response.has_focus() {
            self.editing = false;
        }
    }
    fn tools(&mut self, ui: &mut Ui) -> bool {
        ui.horizontal_wrapped(|ui| {
            let compact = ui.available_width() < 710.;
            ui.spacing_mut().item_spacing.x = if compact { 1. } else { 3. };
            ui.spacing_mut().button_padding.x = if compact { 4. } else { 7. };
            if history_icon(ui, false, !self.past.is_empty()) {
                self.history(false)
            }
            if history_icon(ui, true, !self.future.is_empty()) {
                self.history(true)
            }
            let (r, c) = self.state.active;
            for column in [false, true] {
                ui.separator();
                ui.label(
                    RichText::new(if column {
                        tr("Column", "Kolonne")
                    } else {
                        tr("Row", "Rad")
                    })
                    .size(12.0)
                    .color(crate::secondary_ink(ui)),
                );
                let (i, n, min, back, next) = if column {
                    (c, self.state.sheet.align.len(), 0, "←", "→")
                } else {
                    (r, self.state.sheet.rows.len(), 1, "↑", "↓")
                };
                let mut change = insert_buttons(ui, column, i, min);
                if icon(
                    ui,
                    "−",
                    if column {
                        tr("Delete column", "Slett kolonne")
                    } else {
                        tr("Delete row", "Slett rad")
                    },
                    i >= min && n > 1,
                    false,
                ) {
                    change = Some(Change::Delete(i))
                }
                if icon(
                    ui,
                    back,
                    if column {
                        tr("Move column left", "Flytt kolonne til venstre")
                    } else {
                        tr("Move row up", "Flytt rad opp")
                    },
                    i > min,
                    false,
                ) {
                    change = Some(Change::Move(i, i - 1))
                }
                if icon(
                    ui,
                    next,
                    if column {
                        tr("Move column right", "Flytt kolonne til høyre")
                    } else {
                        tr("Move row down", "Flytt rad ned")
                    },
                    i >= min && i + 1 < n,
                    false,
                ) {
                    change = Some(Change::Move(i, i + 1))
                }
                if let Some(change) = change {
                    self.structure(column, change);
                }
            }
            // Keep alignment and sum together when the dialog is resized.
            if ui.available_size_before_wrap().x < 122. + 5. * ui.spacing().item_spacing.x {
                ui.end_row();
            } else {
                ui.separator();
            }
            for (align, label) in [
                (Align::Left, tr("Align left", "Venstrejuster")),
                (Align::Center, tr("Center", "Midtstilt")),
                (Align::Right, tr("Align right", "Høyrejuster")),
            ] {
                let ((_, a), (_, b)) = self.state.bounds();
                let selected = self.state.sheet.align[a..=b].iter().all(|v| *v == align);
                if alignment_icon(ui, align, label, selected) {
                    self.checkpoint();
                    self.typing = false;
                    self.state.sheet.align[a..=b].fill(if selected { Align::Auto } else { align });
                }
            }
            ui.separator();
            if icon(
                ui,
                "Σ",
                tr(
                    "Sum selected cells or adjacent values",
                    "Summer valgte celler eller tilstøtende verdier",
                ),
                self.state.bounds().1.0 > 0,
                false,
            ) {
                self.autosum();
            }
            ui.separator();
            ui.button(tr("Create chart from table…", "Lag diagram fra tabell…"))
                .on_hover_text(tr(
                    "Use the selected cells or the entire table. The first column supplies category labels.",
                    "Bruk markerte celler eller hele tabellen. Første kolonne gir kategoriene.",
                )).clicked()
        }).inner
    }
    fn grid(&mut self, ui: &mut Ui, height: f32) {
        let cols = self.state.sheet.align.len();
        let rows = self.state.sheet.rows.len();
        let gutter = if self.chart { 54. } else { 40. };
        let minimum = if self.chart {
            // A category column and two series fit beside a compact preview.
            88.
        } else if cols >= 7 {
            96.
        } else {
            120.
        };
        let width = ((ui.available_width() - gutter - 10.) / cols as f32).max(minimum);
        self.widths.resize(cols, None);
        let mut edges = Vec::with_capacity(cols + 1);
        edges.push(gutter);
        for w in &self.widths {
            edges.push(edges.last().unwrap() + w.unwrap_or(width));
        }
        let column_at = |x: f32| {
            edges
                .partition_point(|&edge| edge <= x)
                .saturating_sub(1)
                .min(cols - 1)
        };
        let cell_h = 33.0;
        let font = FontId::proportional(14.0);
        let accent = ui.visuals().hyperlink_color;
        let rule = ui.visuals().window_stroke;
        let heading = ui.visuals().widgets.inactive.bg_fill;
        let fill = ui.visuals().extreme_bg_color;
        let chosen = ui.visuals().selection.bg_fill;
        let text = ui.visuals().text_color();
        let muted = crate::secondary_ink(ui);
        let scroll_id = ui.make_persistent_id(egui::IdSalt::new("table-grid"));
        let mut area = egui::ScrollArea::both()
            .id_salt("table-grid")
            .scroll_source(egui::scroll_area::ScrollSource {
                drag: egui::scroll_area::DragScroll::Never,
                ..Default::default()
            })
            .auto_shrink([false, false])
            .max_height(height);
        if std::mem::take(&mut self.reveal) {
            let mut off = egui::scroll_area::State::load(ui.ctx(), scroll_id)
                .unwrap_or_default()
                .clamped_offset();
            let (r, c) = self.state.end;
            let pos = vec2(edges[c], (r + 1) as f32 * cell_h);
            off.x = off
                .x
                .max(edges[c + 1] + 12.0 - ui.available_width())
                .min(pos.x)
                .max(0.0);
            off.y = off
                .y
                .min(pos.y)
                .max(pos.y + cell_h + 10.0 - height)
                .max(0.0);
            area = area.scroll_offset(off);
        }
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let typing = self.typing_in_cell(ui.ctx());
        area.show_viewport(ui, |ui, viewport| {
            let origin = ui.min_rect().min;
            ui.set_min_size(vec2(edges[cols], (rows + 1) as f32 * cell_h));
            let ((top, left), (bottom, right)) = self.state.bounds();
            let pointer = ui.input(|i| i.pointer.interact_pos());
            let mut click = None;
            let mut dragged = None;
            for y in (viewport.top() / cell_h) as usize
                ..=((viewport.bottom() / cell_h) as usize).min(rows)
            {
                let gutter_rect = Rect::from_min_size(
                    origin + vec2(0.0, y as f32 * cell_h),
                    vec2(gutter, cell_h),
                );
                ui.painter().rect_filled(gutter_rect, 0, heading);
                let title = match y {
                    0 => String::new(),
                    1 if self.chart => tr("Name", "Navn").into(),
                    1 => "H".into(),
                    _ => format!("{}", y - 1),
                };
                ui.painter().text(
                    gutter_rect.center(),
                    Align2::CENTER_CENTER,
                    title,
                    FontId::monospace(12.0),
                    if y == self.state.active.0 + 1 {
                        accent
                    } else {
                        muted
                    },
                );
                for c in column_at(viewport.left())..=column_at(viewport.right()) {
                    let width = edges[c + 1] - edges[c];
                    let rect = Rect::from_min_size(
                        origin + vec2(edges[c], cell_h * y as f32),
                        vec2(width, cell_h),
                    );
                    if y == 0 {
                        ui.painter().rect_filled(rect, 0, heading);
                        let (name, label_font) = if self.chart {
                            let name = if c == 0 {
                                tr("Categories", "Kategorier").to_owned()
                            } else {
                                ark_desktop::tr_format!("Series {c}", "Serie {c}")
                            };
                            (name, FontId::proportional(13.))
                        } else {
                            (sheet::letter(c), FontId::monospace(12.))
                        };
                        ui.painter_at(rect).text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            name,
                            label_font,
                            if c == self.state.active.1 {
                                accent
                            } else {
                                muted
                            },
                        );
                        let handle = Rect::from_center_size(rect.right_center(), vec2(10., cell_h));
                        let drag = ui
                            .interact(
                                handle,
                                ui.scope_id().with(("column-width", c)),
                                Sense::click_and_drag(),
                            )
                            .on_hover_cursor(egui::CursorIcon::ResizeHorizontal)
                            .on_hover_text(tr(
                                "Drag to resize this column. Double-click to reset.",
                                "Dra for å endre kolonnebredden. Dobbeltklikk for å tilbakestille.",
                            ));
                        let color = if drag.hovered() || drag.dragged() {
                            accent
                        } else {
                            muted
                        };
                        ui.painter().vline(
                            rect.right(),
                            rect.shrink(8.).y_range(),
                            Stroke::new(1.0_f32, color),
                        );
                        if drag.double_clicked() {
                            self.widths[c] = None;
                        } else if drag.dragged()
                            && let Some(pos) = drag.interact_pointer_pos()
                        {
                            self.widths[c] = Some((pos.x - rect.left()).clamp(54., 2048.));
                        }
                        continue;
                    }
                    let r = y - 1;
                    let selected = (top..=bottom).contains(&r) && (left..=right).contains(&c);
                    let active = self.state.active == (r, c);
                    ui.painter().rect_filled(
                        rect,
                        0,
                        if selected {
                            chosen
                        } else if r == 0 {
                            heading
                        } else {
                            fill
                        },
                    );
                    ui.painter().rect_stroke(rect, 0, rule, StrokeKind::Inside);
                    if active {
                        ui.painter().rect_stroke(
                            rect,
                            0,
                            Stroke::new(1.6_f32, accent),
                            StrokeKind::Inside,
                        );
                    }
                    if active && self.editing {
                        self.edit_field(ui, rect.shrink(2.0), true);
                        continue;
                    }
                    let response =
                        ui.interact(rect, ui.scope_id().with((r, c)), Sense::click_and_drag());
                    let (value, error) = match self.results.get(&(r, c)) {
                        Some(Ok(v)) => (v.as_str(), None),
                        Some(Err(_)) if typing => (self.state.sheet.rows[r][c].as_str(), None),
                        Some(Err(code)) => (
                            *code,
                            Some(crate::locale::table_message(calculation::explanation(code))),
                        ),
                        None => (self.state.sheet.rows[r][c].as_str(), None),
                    };
                    let (pos, anchor) = match self.state.sheet.align[c] {
                        Align::Right => {
                            (rect.right_center() - vec2(8.0, 0.0), Align2::RIGHT_CENTER)
                        }
                        Align::Center => (rect.center(), Align2::CENTER_CENTER),
                        _ => (rect.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER),
                    };
                    let bounds = ui.painter_at(rect.shrink(4.0)).text(
                        pos,
                        anchor,
                        value,
                        font.clone(),
                        if error.is_some() {
                            chrome::ink(ui, "cell_error")
                        } else {
                            text
                        },
                    );
                    if response.clicked() || response.drag_started() {
                        click = Some((
                            (r, c),
                            ui.input(|i| i.modifiers.shift),
                            response.double_clicked(),
                        ));
                    }
                    if response.dragged()
                        && let Some(p) = pointer
                    {
                        let rel = p - origin;
                        dragged = Some((
                            ((rel.y / cell_h) as usize).saturating_sub(1).min(rows - 1),
                            column_at(rel.x),
                        ));
                    }
                    if let Some(hint) = error {
                        response.on_hover_text(hint);
                    } else if bounds.width() > rect.width() - 12.0 {
                        response.on_hover_text(value);
                    }
                }
            }
            if let Some((cell, extend, double)) = click {
                if let Some(id) = self.picking
                    && cell.0 > 0
                    && cell != self.state.active
                {
                    self.pick_reference(ui.ctx(), cell, id);
                } else {
                    self.select(cell, extend);
                    self.editing = double;
                }
                ui.ctx().request_repaint();
            }
            if let Some(end) = dragged {
                self.state.end = end;
            }
        });
    }

    pub fn message(&self) -> Option<&str> {
        (!self.message.is_empty()).then_some(self.message.as_str())
    }

    fn typing_in_cell(&self, ctx: &egui::Context) -> bool {
        self.editing || ctx.memory(|m| m.has_focus(Id::unique("table-value")))
    }

    fn calculation_issue(&self) -> Option<String> {
        let cell = if matches!(self.results.get(&self.state.active), Some(Err(_))) {
            self.state.active
        } else {
            self.first_error?
        };
        let code = self.results.get(&cell)?.as_ref().err()?;
        Some(format!(
            "{} · {}",
            sheet::address(cell),
            crate::locale::table_message(calculation::explanation(code))
        ))
    }

    pub fn active_cell(&self) -> Cell {
        self.state.active
    }

    pub fn for_chart(sheet: &Sheet) -> Self {
        Self::new(sheet.clone(), true)
    }

    pub fn chart_data(&mut self, ui: &mut Ui, sheet: &mut Sheet, h: f32) {
        if self.state.sheet != *sheet {
            let (rows, cols) = (sheet.rows.len(), sheet.align.len());
            let (r, c) = self.state.active;
            let target = if rows > self.state.sheet.rows.len() {
                (rows - 1, 0)
            } else if cols > self.state.sheet.align.len() {
                (0, cols - 1)
            } else {
                (r.min(rows - 1), c.min(cols - 1))
            };
            self.state.sheet.clone_from(sheet);
            self.select(target, false);
            self.reveal = true;
        }
        let focused = ui.memory(|m| m.focused());
        if !egui::Popup::is_any_open(ui.ctx())
            && focused.is_none_or(|id| {
                id == Id::unique(("table-inline", self.state.active))
                    || id == Id::unique("table-value")
            })
        {
            self.keyboard(ui.ctx());
        }
        ui.horizontal(|ui| {
            let (r, c) = self.state.active;
            ui.label(match (r, c) {
                (0, 0) => tr("X-axis title", "Tittel på X-aksen").to_owned(),
                (0, c) => ark_desktop::tr_format!("Series {c} name", "Navn på serie {c}"),
                (r, 0) => ark_desktop::tr_format!("Category {r}", "Kategori {r}"),
                (r, c) => ark_desktop::tr_format!("Row {r} · Series {c}", "Rad {r} · Serie {c}"),
            });
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.), Sense::hover());
            self.edit_field(ui, rect, false);
        });
        self.chart_frame(ui, h);
        if *sheet != self.state.sheet {
            sheet.clone_from(&self.state.sheet);
        }
    }

    // No keyboard input, inline edit field or write-back for linked values.
    // The grid remains scrollable and column widths can still be adjusted.
    pub fn linked_chart_data(&mut self, ui: &mut Ui, h: f32) {
        self.editing = false;
        self.picking = None;
        self.chart_frame(ui, h);
    }

    fn chart_frame(&mut self, ui: &mut Ui, h: f32) {
        egui::Frame::new()
            .stroke(ui.visuals().window_stroke)
            .show(ui, |ui| {
                // The chart form scrolls as a whole. Reserve the grid's full
                // viewport even when only its header is initially in view.
                ui.set_height(h);
                self.grid(ui, h);
            });
    }
}

impl TableEditor {
    pub fn show(&mut self, ctx: &egui::Context) -> Option<bool> {
        self.show_with(ctx, crate::native::confirm_discard_table)
    }
    fn show_with(&mut self, ctx: &egui::Context, confirm: impl FnOnce() -> bool) -> Option<bool> {
        let inline = self.cells.editing;
        let dismiss = !egui::Popup::is_any_open(ctx) && self.cells.keyboard(ctx);
        let mut result = None;
        crate::dialog::editor(
            ctx,
            tr("Table Editor", "Tabellredigering"),
            crate::dialog::Size::Large,
            |ui| {
                let cols = self.cells.state.sheet.align.len();
                let rows = self.cells.state.sheet.rows.len() - 1;

                crate::dialog::editor_title(
                    ui,
                    tr("Table Editor", "Tabellredigering"),
                    &format!(
                        "{cols} {}  ·  {rows} {}",
                        if cols == 1 {
                            tr("column", "kolonne")
                        } else {
                            tr("columns", "kolonner")
                        },
                        if rows == 1 {
                            tr("row", "rad")
                        } else {
                            tr("rows", "rader")
                        }
                    ),
                );
                self.chart_requested = self.cells.tools(ui);
                let current = self.cells.current_mut().clone();
                ui.horizontal(|ui| {
                    ui.set_min_height(ui.spacing().interact_size.y);
                    if self.cells.state.active.0 == 0 || !current.trim_start().starts_with('=') {
                        return;
                    }
                    let suggestions = ark_desktop::assist::formula(&current);
                    for (name, example) in suggestions.options {
                        if ui.button(&name).on_hover_text(example).clicked() {
                            self.cells.checkpoint();
                            let len = current.len() - ark_desktop::assist::word(&current).len();
                            let value = self.cells.current_mut();
                            value.truncate(len);
                            value.push_str(&name);
                            let caret = value.chars().count() - 1;
                            let id = Id::unique("table-value");
                            let mut state =
                                egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
                            crate::writing::set_selection(&mut state, caret..caret);
                            state.store(ctx, id);
                            ctx.memory_mut(|m| m.request_focus(id));
                            self.cells.dirty = true;
                            self.cells.editing = false;
                        }
                    }
                    if !suggestions.hint.is_empty() {
                        ui.weak(suggestions.hint);
                    }
                });
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [78.0, 26.0],
                        egui::Label::new(
                            RichText::new(sheet::address(self.cells.state.active)).monospace(),
                        )
                        .truncate(),
                    );
                    let (rect, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
                    self.cells.edit_field(ui, rect, false);
                });
                ui.add_space(5.0);
                if std::mem::take(&mut self.cells.dirty) {
                    self.cells.results = calculation::calculate(&self.cells.state.sheet);
                    self.cells.first_error = self
                        .cells
                        .results
                        .iter()
                        .filter_map(|(&cell, value)| value.is_err().then_some(cell))
                        .min();
                }
                let mut body = crate::dialog::editor_body(ui);
                egui::Frame::new()
                    .fill(ui.visuals().panel_fill)
                    .stroke(ui.visuals().window_stroke)
                    .corner_radius(3)
                    .show(&mut body, |ui| self.cells.grid(ui, ui.available_height()));
                let label = if self.range.is_some() {
                    tr("Update Table", "Oppdater tabell")
                } else {
                    tr("Insert Table", "Sett inn tabell")
                };
                let valid = self.cells.state.sheet.rows[0]
                    .iter()
                    .any(|v| !v.trim().is_empty());
                let editing = self.cells.typing_in_cell(ctx);
                let issue = if let Some(message) = self.cells.message() {
                    Some(message.to_owned())
                } else if !valid && (!editing || self.cells.state.active.0 != 0) {
                    Some(
                        tr(
                            "Enter at least one column heading.",
                            "Skriv inn minst én kolonneoverskrift.",
                        )
                        .to_owned(),
                    )
                } else if !editing {
                    self.cells.calculation_issue()
                } else {
                    None
                };
                let hint = if let Some(message) = &issue {
                    message.as_str()
                } else if self.cells.picking.is_some() {
                    tr(
                        "Click a data cell to insert its reference.",
                        "Klikk på en datacelle for å sette inn en referanse.",
                    )
                } else {
                    tr(
                        "Paste into the field above to keep all text in one cell.",
                        "Lim inn i feltet over for å beholde all tekst i én celle.",
                    )
                };
                result = crate::dialog::editor_actions_with_status(
                    ui,
                    label,
                    valid,
                    hint,
                    issue.is_some(),
                );
            },
        );
        if dismiss || result == Some(false) {
            if self.original == self.cells.state.sheet || confirm() {
                return Some(false);
            }
            if dismiss && inline {
                self.cells.editing = true;
                ctx.memory_mut(|m| {
                    m.request_focus(Id::unique(("table-inline", self.cells.state.active)))
                });
            }
            ctx.request_repaint();
            return None;
        }
        result
    }
}
fn insert_buttons(ui: &mut Ui, column: bool, active: usize, min: usize) -> Option<Change> {
    let mut change = None;
    let insertions = if column {
        [
            (
                tr("+ Left", "+ Venstre"),
                tr("Insert Column Left", "Sett inn kolonne til venstre"),
            ),
            (
                tr("+ Right", "+ Høyre"),
                tr("Insert Column Right", "Sett inn kolonne til høyre"),
            ),
        ]
    } else {
        [
            (
                tr("+ Above", "+ Over"),
                tr("Insert Row Above", "Sett inn rad over"),
            ),
            (
                tr("+ Below", "+ Under"),
                tr("Insert Row Below", "Sett inn rad under"),
            ),
        ]
    };
    ui.add_space(3.);
    for (offset, (caption, label)) in insertions.into_iter().enumerate() {
        let index = active + offset;
        let enabled = index >= min;
        let corners = if offset == 0 {
            egui::CornerRadius {
                nw: 5,
                sw: 5,
                ..Default::default()
            }
        } else {
            // Share a single border between the two halves.
            ui.add_space(-ui.spacing().item_spacing.x - 1.);
            egui::CornerRadius {
                ne: 5,
                se: 5,
                ..Default::default()
            }
        };
        let response = ui.add_enabled(
            enabled,
            // Keep quick pointer movements on the button from dragging the window.
            egui::Button::new(caption)
                .sense(Sense::click_and_drag())
                .min_size(vec2(if column { 48. } else { 54. }, 26.))
                .corner_radius(corners),
        );
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
        if response.on_hover_text(label).clicked() {
            change = Some(Change::Insert(index));
        }
    }
    change
}

fn history_icon(ui: &mut Ui, redo: bool, enabled: bool) -> bool {
    let response = ui
        .add_enabled(
            enabled,
            egui::Button::new("")
                .frame(false)
                .min_size(vec2(26.0, 26.0)),
        )
        .on_hover_text(if redo {
            tr("Redo", "Gjør om")
        } else {
            tr("Undo", "Angre")
        });
    let sign = if redo { -1.0 } else { 1.0 };
    let p = |x: f32, y: f32| response.rect.center() + vec2(x * sign, y);
    let stroke = Stroke::new(
        1.5_f32,
        if enabled {
            ui.visuals().text_color()
        } else {
            ui.visuals().weak_text_color()
        },
    );
    ui.painter().add(egui::Shape::line(
        vec![p(-2., -7.), p(-6., -3.), p(-2., 1.)],
        stroke,
    ));
    ui.painter()
        .add(egui::epaint::CubicBezierShape::from_points_stroke(
            [p(-6., -3.), p(8., -4.), p(9., 6.), p(1., 6.)],
            false,
            egui::Color32::TRANSPARENT,
            stroke,
        ));
    response.clicked()
}
fn icon(ui: &mut Ui, glyph: &str, label: &str, enabled: bool, selected: bool) -> bool {
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(glyph).size(16.0))
            .min_size(vec2(26.0, 26.0))
            .frame(false)
            .selected(selected),
    )
    .on_hover_text(label)
    .clicked()
}
fn alignment_icon(ui: &mut Ui, align: Align, label: &str, selected: bool) -> bool {
    let response = ui
        .add(
            egui::Button::new("")
                .frame(false)
                .selected(selected)
                .min_size(vec2(28.0, 26.0)),
        )
        .on_hover_text(label);
    let p = response.rect.center();
    for (i, len) in [14.0, 9.0, 14.0, 9.0].into_iter().enumerate() {
        let x = p.x
            - match align {
                Align::Left => 7.0,
                Align::Right => len - 7.0,
                _ => len / 2.0,
            };
        ui.painter().hline(
            x..=x + len,
            p.y - 6.0 + i as f32 * 4.0,
            Stroke::new(1.2_f32, ui.visuals().text_color()),
        );
    }
    response.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wide_cells_reveal_their_start_in_a_narrow_view() {
        let sheet =
            Sheet::parse("A|B|C|D|E|F|G|H\n---|---|---|---|---|---|---|---\n1|2|3|4|5|6|7|8")
                .unwrap();
        let mut editor = TableEditor::new(Some((0..0, sheet)));
        let original = editor.markdown();
        editor.cells.widths = vec![None; 8];
        editor.cells.widths[6] = Some(1000.);
        editor.cells.select((1, 6), false);
        editor.cells.reveal = true;
        let ctx = egui::Context::default();
        let mut offset = 0.;
        for _ in 0..2 {
            let _ = ark_desktop::desktop::test_frame(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(580., 392.))),
                    ..Default::default()
                },
                |root| {
                    let ctx = &root.ctx().clone();
                    egui::CentralPanel::default().show(root, |ui| {
                        let id = ui.make_persistent_id(egui::IdSalt::new("table-grid"));
                        editor.cells.grid(ui, 280.);
                        offset = egui::scroll_area::State::load(ctx, id)
                            .unwrap()
                            .clamped_offset()
                            .x;
                    });
                },
            );
        }
        assert!((offset - (40. + 6. * 96.)).abs() < 1., "{offset}");
        assert_eq!(editor.markdown(), original);
    }

    #[test]
    fn dragging_column_boundary_only_changes_editor_width() {
        let mut editor = TableEditor::new(Some((0..0, Sheet::blank())));
        let before = editor.markdown();
        let ctx = egui::Context::default();
        let frame = |editor: &mut TableEditor, events| {
            let mut boundary = egui::Pos2::ZERO;
            let _ = ark_desktop::desktop::test_frame(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(720., 480.))),
                    events,
                    ..Default::default()
                },
                |root| {
                    egui::CentralPanel::default().show(root, |ui| {
                        let w = ((ui.available_width() - 50.)
                            / editor.cells.state.sheet.align.len() as f32)
                            .max(120.);
                        boundary = ui.cursor().min + vec2(40. + w, 16.);
                        editor.cells.grid(ui, 300.);
                    });
                },
            );
            boundary
        };
        let start = frame(&mut editor, vec![]);
        let end = start + vec2(55., 0.);
        let click = |pos, pressed| Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(
            &mut editor,
            vec![Event::PointerMoved(start), click(start, true)],
        );
        frame(&mut editor, vec![Event::PointerMoved(end)]);
        frame(&mut editor, vec![click(end, false)]);
        assert!(editor.cells.widths[0].is_some_and(|w| w > 170.));
        assert!(editor.cells.widths[1..].iter().all(Option::is_none));
        assert!(!editor.changed());
        assert!(editor.cells.past.is_empty());
        assert_eq!(editor.markdown(), before);
    }
    #[test]
    fn edit_only_the_parsed_table() {
        let raw = "A | B\n:-- | --:\n**Å** | [link](url)\n`code` | x\\|y";
        let doc = format!("文\n\n```\n{raw}\n```\n\n{raw}\n\nEnd");
        let blocks = crate::markdown::parse(&doc, None);
        assert!(
            crate::markdown::table_at(&doc, &blocks, 8)
                .unwrap()
                .is_none()
        );
        for offset in [0, 6, 20, raw.chars().count()] {
            let start = doc.rfind(raw).unwrap();
            let table =
                crate::markdown::table_at(&doc, &blocks, doc[..start].chars().count() + offset)
                    .unwrap()
                    .unwrap();
            assert_eq!(&doc[table.0.clone()], raw);
            let mut editor = TableEditor::new(Some(table));
            assert!(!editor.changed());
            editor.cells.select((2, 1), false);
            editor.cells.paste("⛵");
            editor.cells.history(false);
            assert!(!editor.changed());
            editor.cells.history(true);
            assert!(editor.markdown().contains("⛵"));
            assert!(editor.markdown().contains("[link](url)"));
        }
    }

    #[test]
    fn autosum_includes_spare_rows_in_estimate_and_pdf() {
        use crate::{document::Document, markdown, paper::Paper};
        let mut editor = TableEditor::new(None);
        editor.cells.paste("Beskrivelse\tAntall\tEnhet\tPris\tSum\nArbeid\t3\ttimer\t850 kr\t=B1*D1\nTransport\t1\trs\t1250 kr\t=B2*D2");
        for row in 3..=8 {
            editor.cells.state.sheet.change(false, Change::Insert(row));
        }
        editor.cells.select((1, 4), false);
        editor.cells.select((8, 4), true);
        editor.cells.autosum();
        assert_eq!(editor.cells.current_mut(), "=SUM(E1:E8)");
        assert_eq!(
            calculation::calculate(&editor.cells.state.sheet)[&(9, 4)].as_deref(),
            Ok("3800,00 kr")
        );
        let doc = Document::from_template(Default::default(), editor.markdown());
        let blocks = markdown::parse(&doc.text, None);
        assert!(blocks.iter().all(|b| b.calculation_error.is_none()));
        let paper = Paper::compose(&doc, &blocks, "", None, None);
        let text = crate::native::pdf_page_text(&paper.pdf().unwrap(), 0);
        assert!(text.contains("3800,00 kr"), "{text}");
        editor.cells.select((5, 4), false);
        editor.cells.paste("200 kr");
        assert_eq!(
            calculation::calculate(&editor.cells.state.sheet)[&(9, 4)].as_deref(),
            Ok("4000,00 kr")
        );
    }

    #[test]
    fn estimate_round_trip_and_output() {
        use crate::{
            document::{Document, DocumentStyle},
            markdown,
            paper::Paper,
            writing,
        };
        let mut editor = TableEditor::new(None);
        editor.cells.paste("Description\tQuantity\tUnit\tPrice\tTotal\nLabour\t2\thrs\t500\t=B1*D1\nMaterials\t3\tpcs\t320\t=B2*D2");
        editor.cells.select((1, 4), false);
        editor.cells.select((2, 4), true);
        editor.cells.autosum();
        assert_eq!(editor.cells.current_mut(), "=SUM(E1:E2)");
        editor.cells.select((3, 0), false);
        editor.cells.paste("**Total**");
        let mut doc = Document::from_template(Default::default(), "Ø\n\nEnd".into());
        writing::insert_element(
            &mut doc.text,
            writing::cursors(1..1),
            &editor.markdown(),
            true,
        );
        let path = std::env::temp_dir().join(format!("linje-estimate-{}.md", std::process::id()));
        doc.save(path.clone()).unwrap();
        let mut saved = Document::load(path.clone()).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(saved.text, doc.text);
        assert!(saved.text.contains("=SUM(E1:E2)"));
        let blocks = markdown::parse(&saved.text, None);
        assert!(blocks.iter().all(|b| b.calculation_error.is_none()));
        for style in DocumentStyle::ALL {
            saved.settings.document_style = Some(style);
            let paper = Paper::compose(&saved, &blocks, "", None, None);
            assert!(!paper.preview(0, 512).pixels().is_empty());
            let pdf = paper.pdf().unwrap();
            let text = crate::native::pdf_page_text(&pdf, 0);
            for value in ["1000", "960", "1960"] {
                assert!(text.contains(value), "{style:?} {text}")
            }
            assert!(!text.contains("=SUM"));
        }
        let found = markdown::table_at(&saved.text, &blocks, 8)
            .unwrap()
            .unwrap();
        let mut editor = TableEditor::new(Some(found));
        editor.cells.select((1, 1), false);
        editor.cells.paste("4");
        editor.cells.structure(false, Change::Move(1, 2));
        editor.cells.structure(true, Change::Move(1, 2));
        assert_eq!(editor.cells.state.sheet.rows[2][4], "=C2*D2");
        saved
            .text
            .replace_range(editor.range.clone().unwrap(), &editor.markdown());
        assert!(saved.text.starts_with("Ø\n\n") && saved.text.ends_with("\n\nEnd"));
        saved.text = saved.text.replace("=C2*D2", "=C2*D2/2");
        let blocks = markdown::parse(&saved.text, None);
        let paper = Paper::compose(&saved, &blocks, "", None, None);
        let text = crate::native::pdf_page_text(&paper.pdf().unwrap(), 0);
        assert!(text.contains("1960"), "{text}");
    }
    #[test]
    fn formulas_are_local_and_literal_equals_survive() {
        use crate::markdown::{BlockKind, parse};
        let source = "=2+3\n\nA|B|C\n---|---|---\n2|=A1*2*3|=B1+1\n\nA|B|C\n---|---|---\n4|=A1*2|\\=1+1\n`=1+1`|=1/0|=B2";
        let blocks = parse(source, None);
        assert_eq!(blocks[0].spans[0].text, "=2+3");
        let values = blocks
            .iter()
            .filter_map(|b| {
                if let BlockKind::TableRow {
                    header: false,
                    cells,
                    ..
                } = &b.kind
                {
                    Some(
                        cells
                            .iter()
                            .map(|c| c.iter().map(|s| s.text.as_str()).collect::<String>())
                            .collect::<Vec<_>>(),
                    )
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        assert_eq!(values[0], ["2", "12", "13"]);
        assert_eq!(values[1], ["4", "8", "=1+1"]);
        assert_eq!(values[2], ["=1+1", "#DIV/0!", "#DIV/0!"]);
        assert!(
            blocks
                .last()
                .unwrap()
                .calculation_error
                .as_ref()
                .unwrap()
                .contains("B2")
        );
    }

    #[test]
    fn grid_keys_click_references_and_history() {
        let ctx = egui::Context::default();
        let mut editor = TableEditor::new(None);
        let frame = |editor: &mut TableEditor, events| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(900., 600.))),
                events,
                ..Default::default()
            };
            let mut result = None;
            let out = ark_desktop::desktop::test_frame(&ctx, input, |root| {
                result = editor.show_with(root.ctx(), || true)
            });
            (out, result)
        };
        let key = |key| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        };
        frame(&mut editor, vec![]);
        frame(
            &mut editor,
            vec![Event::Paste("Units\tCost\n350\t\n4\t".into())],
        );
        frame(&mut editor, vec![key(Key::Enter)]);
        frame(&mut editor, vec![key(Key::Tab)]);
        assert_eq!(editor.cells.state.active, (1, 1));
        let (out, _) = frame(&mut editor, vec![Event::Text("=".into())]);
        let pos = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "350" => Some(t.pos + vec2(4., 4.)),
                _ => None,
            })
            .unwrap();
        assert!(editor.cells.picking.is_some());
        for pressed in [true, false] {
            frame(
                &mut editor,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
            );
        }
        assert_eq!(editor.cells.current_mut(), "=A1");
        frame(&mut editor, vec![Event::Text("*2".into())]);
        frame(&mut editor, vec![key(Key::Enter)]);
        assert_eq!(editor.cells.state.active, (2, 1));
        assert_eq!(editor.cells.results[&(1, 1)].as_deref(), Ok("700"));
        frame(&mut editor, vec![key(Key::ArrowLeft)]);
        assert_eq!(editor.cells.state.active, (2, 0));
        editor.cells.history(false);
        assert_eq!(editor.cells.state.sheet.rows[1][1], "");
        editor.cells.history(true);
        assert_eq!(editor.cells.state.sheet.rows[1][1], "=A1*2");
        assert_eq!(frame(&mut editor, vec![key(Key::Escape)]).1, Some(false));
    }

    #[test]
    fn selection_paste_and_sum_do_not_clobber_neighbours() {
        let mut editor = TableEditor::new(None);
        editor
            .cells
            .paste("Item\tCost\n\"\"\"A\"\"\"\t1\nB\t2\nC\t4");
        editor.cells.select((1, 0), false);
        editor.cells.select((2, 1), true);
        let mut copy = Sheet::blank();
        copy.paste((1, 0), &editor.cells.state.selected()).unwrap();
        assert_eq!(&copy.rows[1..], &editor.cells.state.sheet.rows[1..=2]);
        editor.cells.select((1, 1), false);
        editor.cells.select((2, 1), true);
        editor.cells.autosum();
        assert_eq!(editor.cells.state.sheet.rows[3][1], "=SUM(B1:B2)");
        assert_eq!(editor.cells.state.sheet.rows[4][1], "4");
        editor.cells.history(false);
        assert_eq!(editor.cells.state.sheet.rows[3][1], "4");
        editor.cells.structure(false, Change::Insert(4));
        editor.cells.autosum();
        assert_eq!(editor.cells.state.sheet.rows[4][1], "=SUM(B1:B3)");
    }
}

#[cfg(test)]
mod interaction {
    use super::*;
    use egui::Modifiers;

    fn key(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            modifiers,
            pressed: true,
            repeat: false,
            physical_key: None,
        }
    }
    #[test]
    fn invalid_formula_waits_for_enter_and_reports_the_cell_in_the_footer() {
        let ctx = egui::Context::default();
        let mut editor = TableEditor::new(None);
        let mut frame = |events| {
            crate::desktop::test_frame(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(900., 600.))),
                    events,
                    ..Default::default()
                },
                |root| assert_eq!(editor.show_with(root.ctx(), || panic!("discard")), None),
            )
        };
        let position = |frame: &egui::FullOutput, label: &str| {
            frame.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(t.pos.y + t.galley.size().y / 2.)
                }
                _ => None,
            })
        };
        let enter = || key(Key::Enter, Modifiers::NONE);
        let issue = "A1 · Cannot divide by zero.";
        frame(vec![]);
        frame(vec![enter(), Event::Text("=1/".into())]);
        frame(vec![Event::Text("0".into())]);
        let editing = frame(vec![]);
        assert!(position(&editing, issue).is_none());
        assert!(position(&editing, "#DIV/0!").is_none());
        frame(vec![enter()]);
        let after = frame(vec![]);
        let footer = position(&after, "Insert Table").unwrap();
        assert_eq!(position(&editing, "Insert Table"), Some(footer));
        assert!((position(&after, issue).unwrap() - footer).abs() < 3.);
        assert!(position(&after, "#DIV/0!").is_some());
        assert_eq!(editor.cells.state.sheet.rows[1][0], "=1/0");
    }

    #[test]
    fn clicking_value_field_routes_arrows_selection_and_paste_to_one_cell() {
        let ctx = egui::Context::default();
        let mut editor = TableEditor::new(None);
        let frame = |editor: &mut TableEditor, events| {
            let _ = ark_desktop::desktop::test_frame(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(900., 600.))),
                    events,
                    ..Default::default()
                },
                |root| assert_eq!(editor.show_with(root.ctx(), || panic!("discard")), None),
            );
        };
        let press = |k| key(k, Modifiers::NONE);
        frame(&mut editor, vec![]);
        frame(
            &mut editor,
            vec![press(Key::Enter), Event::Text("Æø!".into())],
        );
        frame(&mut editor, vec![]);
        let bar = Id::unique("table-value");
        let pos = ctx.read_response(bar).unwrap().rect.center();
        for pressed in [true, false] {
            frame(
                &mut editor,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        pressed,
                        button: egui::PointerButton::Primary,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
        assert!(ctx.memory(|m| m.has_focus(bar)));
        frame(
            &mut editor,
            vec![press(Key::ArrowUp), press(Key::ArrowDown), press(Key::End)],
        );
        frame(
            &mut editor,
            vec![press(Key::ArrowLeft), key(Key::ArrowLeft, Modifiers::SHIFT)],
        );
        let paste = || Event::Paste("Å\r\nB\tC\rD\nE".into());
        frame(&mut editor, vec![paste(), press(Key::Tab)]);
        frame(&mut editor, vec![]);
        assert_eq!(editor.cells.state.active, (1, 1));
        assert_eq!(
            editor.cells.state.sheet.rows[1][0],
            "ÆÅ<br>B&#9;C<br>D<br>E!"
        );
        assert_eq!(
            Sheet::parse(&editor.markdown()).unwrap(),
            editor.cells.state.sheet
        );
        frame(&mut editor, vec![key(Key::Z, Modifiers::COMMAND)]);
        assert_eq!(editor.cells.current_mut(), "Æø!");
        frame(&mut editor, vec![press(Key::ArrowRight), paste()]);
        assert_eq!(editor.cells.state.active, (1, 1));
        assert_eq!(editor.cells.state.sheet.rows[2][1..], ["B", "C"]);
        assert_eq!(editor.cells.state.sheet.rows[4][1], "E");
    }

    #[test]
    fn arrows_tab_escape_and_history_preserve_live_cells() {
        let ctx = egui::Context::default();
        let mut editor = TableEditor::new(None);
        let frame = |editor: &mut TableEditor, events, choice: Option<bool>| {
            let mut result = None;
            let mut asked = false;
            let _ = ark_desktop::desktop::test_frame(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(900., 600.))),
                    events,
                    ..Default::default()
                },
                |root| {
                    let ctx = &root.ctx().clone();
                    result = editor.show_with(ctx, || {
                        asked = true;
                        choice.expect("unexpected discard prompt")
                    });
                },
            );
            assert_eq!(asked, choice.is_some());
            result
        };
        let press = |k| key(k, Modifiers::NONE);
        frame(&mut editor, vec![], None);
        assert_eq!(
            frame(&mut editor, vec![press(Key::Escape)], None),
            Some(false)
        );
        frame(
            &mut editor,
            vec![press(Key::ArrowDown), Event::Text("5".into())],
            None,
        );
        frame(&mut editor, vec![press(Key::ArrowRight)], None);
        assert_eq!(editor.cells.state.active, (1, 1));
        frame(&mut editor, vec![Event::Text("=A1(".into())], None);
        frame(
            &mut editor,
            vec![Event::Text("5+6)".into()), press(Key::ArrowDown)],
            None,
        );
        frame(&mut editor, vec![], None);
        assert_eq!(editor.cells.state.active, (2, 1));
        assert_eq!(editor.cells.state.sheet.rows[1][1], "=A1(5+6)");
        assert_eq!(editor.cells.results[&(1, 1)].as_deref(), Ok("55"));
        frame(&mut editor, vec![Event::Text("Third".into())], None);
        let before = editor.cells.state.sheet.clone();
        assert_eq!(
            frame(&mut editor, vec![press(Key::Escape)], Some(false)),
            None
        );
        assert_eq!(editor.cells.state.sheet, before);
        frame(&mut editor, vec![Event::Text("!".into())], None);
        assert_eq!(editor.cells.current_mut(), "Third!");
        frame(&mut editor, vec![Event::Paste(" 🙂".into())], None);
        frame(&mut editor, vec![Event::Text("x".into())], None);
        assert_eq!(editor.cells.current_mut(), "Third! 🙂x");
        for expected in ["Third! 🙂", "Third!"] {
            frame(&mut editor, vec![key(Key::Z, Modifiers::COMMAND)], None);
            assert_eq!(editor.cells.current_mut(), expected);
        }
        let before = editor.cells.state.sheet.clone();
        frame(
            &mut editor,
            vec![press(Key::ArrowLeft), press(Key::ArrowUp)],
            None,
        );
        assert_eq!(editor.cells.state.active, (1, 0));
        frame(&mut editor, vec![press(Key::Tab), press(Key::Tab)], None);
        assert_eq!(editor.cells.state.active, (2, 0));
        frame(&mut editor, vec![key(Key::Tab, Modifiers::SHIFT)], None);
        assert_eq!(editor.cells.state.active, (1, 1));
        for cell in [(2, 1), (1, 1), (1, 0)] {
            frame(&mut editor, vec![key(Key::Z, Modifiers::COMMAND)], None);
            assert_eq!(editor.cells.state.active, cell);
            assert_eq!(editor.cells.current_mut(), "");
        }
        assert_eq!(editor.cells.state.sheet, editor.original);
        for _ in 0..3 {
            frame(&mut editor, vec![key(Key::Y, Modifiers::COMMAND)], None);
        }
        assert_eq!(editor.cells.state.sheet, before);
        assert_eq!(
            frame(&mut editor, vec![press(Key::Escape)], Some(true)),
            Some(false)
        );
    }

    #[test]
    fn repeated_clicks_insert_at_the_same_pointer_position() {
        for (width, dark) in [(920., false), (690., true), (610., false)] {
            let ctx = egui::Context::default();
            crate::fonts::install_fonts(&ctx);
            chrome::install(&ctx, dark);
            let mut editor = TableEditor::new(None);
            let frame = |editor: &mut TableEditor, events| {
                ark_desktop::desktop::test_frame(
                    &ctx,
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 520.))),
                        events,
                        ..Default::default()
                    },
                    |root| {
                        let ctx = &root.ctx().clone();
                        assert_eq!(
                            editor.show_with(ctx, || panic!("unexpected dismissal")),
                            None
                        );
                    },
                )
            };
            frame(&mut editor, vec![]);
            let output = frame(&mut editor, vec![]);
            let click = |editor: &mut TableEditor, caption| {
                // Look up coordinates only in the initial frame, before any insertions.
                let pos = output
                    .shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Text(text) if text.galley.text() == caption => {
                            Some(text.visual_bounding_rect().center())
                        }
                        _ => None,
                    })
                    .expect(caption);
                for pressed in [true, false] {
                    frame(
                        editor,
                        vec![
                            Event::PointerMoved(pos),
                            Event::PointerButton {
                                pos,
                                pressed,
                                button: egui::PointerButton::Primary,
                                modifiers: Modifiers::NONE,
                            },
                        ],
                    );
                }
            };
            click(&mut editor, "+ Above");
            assert!(editor.cells.past.is_empty(), "the header must stay first");
            for (caption, column, after) in [
                ("+ Below", false, true),
                ("+ Above", false, false),
                ("+ Right", true, true),
                ("+ Left", true, false),
            ] {
                for _ in 0..3 {
                    let (r, c) = editor.cells.state.active;
                    let index = if column { c } else { r } + usize::from(after);
                    let mut expected = editor.cells.state.sheet.clone();
                    expected.change(column, Change::Insert(index));
                    click(&mut editor, caption);
                    assert_eq!(editor.cells.state.sheet, expected, "{caption}");
                    assert_eq!(
                        editor.cells.state.active,
                        if column { (r, index) } else { (index, c) }
                    );
                }
            }
            assert_eq!(editor.cells.past.len(), 12);
            for _ in 0..12 {
                editor.cells.history(false);
            }
            assert_eq!(editor.cells.state.sheet, editor.original);
        }
    }

    #[test]
    fn directional_insertions_deletions_and_paste_undo_one_at_a_time() {
        let sheet = Sheet::parse("A|B\n:---|---:\n2|=A1(3)\n3|=SUM(A1:A2)").unwrap();
        let mut t = TableEditor::new(Some((0..0, sheet.clone())));
        t.cells.select((1, 0), false);
        let mut steps = vec![sheet];
        for (column, change) in [
            (false, Change::Insert(1)),
            (false, Change::Insert(2)),
            (true, Change::Insert(0)),
            (true, Change::Insert(1)),
            (true, Change::Delete(1)),
            (false, Change::Delete(2)),
        ] {
            t.cells.structure(column, change);
            steps.push(t.cells.state.sheet.clone());
        }
        assert_eq!(t.cells.state.sheet.rows[2][2], "=B2(3)");
        assert_eq!(t.cells.state.sheet.rows[3][2], "=SUM(B2:B3)");
        assert_eq!(
            t.cells.state.sheet.align,
            [Align::Auto, Align::Left, Align::Right]
        );
        t.cells.select((1, 0), false);
        t.cells.paste("x\ty\na\tb");
        let pasted = t.cells.state.sheet.clone();
        for expected in steps.iter().rev() {
            t.cells.history(false);
            assert_eq!(&t.cells.state.sheet, expected);
        }
        assert!(!t.changed());
        for expected in steps.iter().skip(1) {
            t.cells.history(true);
            assert_eq!(&t.cells.state.sheet, expected);
        }
        t.cells.history(true);
        assert_eq!(t.cells.state.sheet, pasted);
        t.cells.history(false);
        t.cells.paste("new");
        assert!(t.cells.future.is_empty());
    }
}
