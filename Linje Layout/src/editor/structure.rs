use super::*;
use egui::epaint::text::{Galley, LayoutJob};
use source::Kind::*;
use std::sync::Arc;

pub(super) struct Entry {
    pub start: usize,
    pub kind: source::Kind,
    pub owner: usize,
    pub group: Option<usize>,
    pub depth: usize,
    pub story_offset: usize,
    pub prefix: usize,
}
pub(super) fn outline(text: &str, pending: Option<usize>) -> Vec<Entry> {
    let mut position = 0;
    let mut plain = 0;
    let mut offset = 0;
    source::structure::scan_editing(text, pending)
        .enumerate()
        .map(|(i, l)| {
            if l.owner != 0 {
                plain = 0
            } else if plain == 0 && !l.raw.trim().is_empty() {
                plain = i + 1;
            }
            let story_offset = offset;
            if matches!(l.kind, Markdown | Fenced) && l.owner.max(plain) != 0 {
                offset += l.content.trim_end_matches(['\r', '\n']).len() + 1;
            } else {
                offset = 0;
            }
            let start = position;
            position += l.raw.chars().count();
            Entry {
                start,
                story_offset,
                prefix: l.raw.len() - l.content.len(),
                kind: l.kind,
                group: l.group,
                owner: l.owner.max(plain),
                depth: l.depth,
            }
        })
        .collect()
}

impl Editor {
    // Match the one-based names in the group editor, even for empty boxes.
    pub(super) fn element_target(&self, owner: usize) -> String {
        let name = match self.outline.get(owner.wrapping_sub(1)) {
            Some(Entry {
                kind: Box,
                group: Some(group),
                ..
            }) => {
                let i = self.outline[*group..owner]
                    .iter()
                    .filter(|e| e.kind == Box)
                    .count();
                if self.outline[group - 1].kind == Layers {
                    ark_desktop::tr_format!("Layer {i}", "Lag {i}")
                } else {
                    ark_desktop::tr_format!("Row · Box {i}", "Rad · Boks {i}")
                }
            }
            Some(entry) => match entry.kind {
                Box => tr("Box", "Boks"),
                Row => tr("Row", "Rad"),
                Layers => tr("Layers", "Lag"),
                Style => tr("Style", "Stil"),
                _ => return tr("Document defaults", "Standardinnstillinger").to_owned(),
            }
            .to_owned(),
            None => return tr("Document defaults", "Standardinnstillinger").to_owned(),
        };
        ark_desktop::tr_format!("{name} · line {owner}", "{name} · linje {owner}")
    }

    pub(super) fn selection(&self) -> (usize, Option<usize>) {
        if let Some(e) = self.outline.get(self.line.saturating_sub(1)) {
            return (e.owner, e.group);
        }
        // A trailing newline leaves the caret on a line split_inclusive omits.
        if self.line == self.outline.len() + 1
            && self.doc.text.ends_with('\n')
            && let Some(e) = self.outline.last()
            && !matches!(e.kind, EndRow | EndLayers)
        {
            if e.kind == EndBox {
                return (e.group.unwrap_or(0), e.group);
            }
            if self.explicit(e.owner) || e.group.is_some() {
                return (e.owner, e.group);
            }
        }
        (0, None)
    }
    pub(super) fn defaults_line(&self) -> Option<usize> {
        self.outline
            .iter()
            .position(|e| e.kind == Defaults)
            .map(|i| i + 1)
    }
    pub(super) fn owner(&self) -> usize {
        self.selection().0
    }
    pub(super) fn explicit(&self, line: usize) -> bool {
        line > 0 && self.outline.get(line - 1).is_some_and(|e| e.kind == Box)
    }
    pub(super) fn install(&mut self, ctx: &Context, page: Paper) {
        self.invalidate_type();
        self.find.revision = None;
        self.search_selection = None;
        self.image_export = None;
        self.paper = page;
        self.value_catalog.take();
        self.value_form = None;
        self.outline = outline(&self.doc.text, self.paper.pending);
        self.texture = None;
        self.extra_pages.clear();
        self.doc.pending_property = self.paper.pending.is_some();
        self.saves.schedule(self.prefs.auto_save, &self.doc);
        self.saves.checkpoint(ctx, false, &self.doc);
        ctx.request_repaint();
    }

    // Share the text widget's history with commands from the menu and preview.
    pub(super) fn transaction(
        &mut self,
        ctx: &Context,
        next: String,
        page: Paper,
        line: Option<usize>,
    ) {
        if self.doc.text == next {
            return;
        }
        let id = egui::Id::unique(("source", self.generation));
        let mut state = TextEditState::load(ctx, id).unwrap_or_default();
        let mut range = state.cursor.char_range().unwrap_or_default();
        let mut history = state.undoer();
        history.add_undo(&(range, self.doc.text.clone()));
        state.set_undoer(history);
        if let Some(line) = line {
            self.jump = Some(line);
        } else {
            // Typography edits can add or remove property lines above the
            // selection. Anchor unchanged prose to the end of the document.
            let shifted = next.matches('\n').count() != self.doc.text.matches('\n').count();
            for cursor in [&mut range.primary, &mut range.secondary] {
                let old = self
                    .doc
                    .text
                    .chars()
                    .take(cursor.index.0)
                    .collect::<String>();
                if shifted && let Some(prefix) = next.strip_suffix(&self.doc.text[old.len()..]) {
                    cursor.index.0 = prefix.chars().count();
                    continue;
                }
                let mut row = old.matches('\n').count();
                // Creating a style can move a box and edit its header in
                // the same transaction. Follow that box when the suffix changed.
                if shifted && self.explicit(row + 1) {
                    let ordinal = self.outline[..row].iter().filter(|e| e.kind == Box).count();
                    if let Some((index, _)) = source::structure::scan(&next)
                        .enumerate()
                        .filter(|(_, l)| l.kind == Box)
                        .nth(ordinal)
                    {
                        row = index;
                    }
                }
                let from = old.rsplit('\n').next().unwrap();
                let to = next.split('\n').nth(row).unwrap_or_default();
                let col = if from.trim_start().is_empty() {
                    from.chars().count().min(to.len() - to.trim_start().len())
                } else {
                    to.len() - to.trim_start().len() + from.trim_start().chars().count()
                };
                cursor.index.0 = next
                    .split_inclusive('\n')
                    .take(row)
                    .map(|s| s.chars().count())
                    .sum::<usize>()
                    + col.min(to.chars().count());
            }
            state.cursor.set_char_range(Some(range));
        }
        state.store(ctx, id);
        ctx.memory_mut(|m| m.request_focus(id));
        self.completion = None;
        self.doc.text = next;
        self.install(ctx, page);
    }
}

pub(super) fn guides(
    ui: &Ui,
    out: &egui::text_edit::TextEditOutput,
    entries: &[Entry],
    active: usize,
    issues: &[source::Issue],
    font: &FontId,
    show_indents: bool,
) {
    let mut lines = entries.iter().enumerate();
    let mut entry = lines.next();
    let unit = ui.fonts_mut(|f| f.glyph_width(font, ' '));
    let theme = chrome::theme(ui);
    for row in &out.galley.rows {
        let Some((idx, l)) = &entry else { break };
        let y = out.galley_pos.y + row.rect().top();
        if y > ui.clip_rect().bottom() {
            break;
        }
        let p = ui.painter();
        if y + row.rect().height() > ui.clip_rect().top() {
            let x = out.galley_pos.x;
            let end = y + row.rect().height();
            let selected = active != 0 && l.owner == active;
            if show_indents {
                for level in 0..l.depth {
                    let xx = x - 2. + 2. * unit * level as f32;
                    p.vline(
                        xx,
                        y..=end,
                        (
                            1.,
                            theme.color(if selected && level + 1 == l.depth {
                                "reference"
                            } else {
                                "line"
                            }),
                        ),
                    );
                }
            }
            let issue = issues.iter().find(|e| e.line == idx + 1);
            if let Some(issue) = issue {
                let rect = row.rect().translate(out.galley_pos.to_vec2());
                p.hline(
                    rect.x_range(),
                    rect.bottom() - 1.,
                    (1.5, theme.color("error")),
                );
                if out
                    .response
                    .hover_pos()
                    .is_some_and(|point| rect.contains(point))
                {
                    egui::Response::clone(&out.response).on_hover_text(&issue.message);
                }
            }
            let bad = issue.is_some();
            if bad || selected && !matches!(l.kind, Property | Markdown | Fenced) {
                p.vline(
                    x - 5.,
                    y + 2. ..=end - 2.,
                    (2.5, theme.color(if bad { "error" } else { "keyword" })),
                );
            }
        }
        if row.ends_with_newline {
            entry = lines.next();
        }
    }
}

pub(super) fn highlight(
    ui: &Ui,
    text: &str,
    width: f32,
    font: &FontId,
    pending: Option<usize>,
) -> Arc<Galley> {
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    let theme = chrome::theme(ui);
    let midnight = theme == ark_desktop::chrome::Theme::Midnight;
    let format = |name: &str| egui::TextFormat {
        font_id: font.clone(),
        color: theme.color(name),
        line_height: Some(font.size + 6.),
        ..Default::default()
    };
    if text.is_empty() {
        // Give the caret and line number a full row before the first keystroke.
        job.append("", 0., format("text"));
    }
    let unit = ui.fonts_mut(|f| f.glyph_width(font, ' '));
    for (index, l) in source::structure::scan_editing(text, pending).enumerate() {
        let line = l.raw;
        let spaces = line.bytes().take_while(|&b| b == b' ').count();
        let mut inset = (2 * l.depth).saturating_sub(spaces) as f32 * unit;
        let indent = inset + spaces as f32 * unit;
        let mut add = |s: &str, name: &str| {
            if s.is_empty() {
                return;
            }
            // Keep line-specific wrap indents even when neighboring lines
            // have the same color (LayoutJob::append would merge them).
            let start = job.text.len();
            job.text.push_str(s);
            job.sections.push(egui::text::LayoutSection {
                byte_range: start.into()..job.text.len().into(),
                leading_space: std::mem::take(&mut inset),
                wrap_indent: indent,
                format: format(name),
            });
        };
        match l.kind {
            Box | EndBox | Legacy | Row | EndRow | Layers | EndLayers => add(line, "directive"),
            Defaults | Style => add(line, "definition"),
            Property => {
                if let Some((key, value)) = line.split_once(':') {
                    add(
                        key,
                        if key.trim_start().starts_with('$') {
                            "definition"
                        } else if midnight {
                            "property"
                        } else {
                            "muted"
                        },
                    );
                    add(":", if midnight { "keyword" } else { "muted" });
                    let paint = matches!(
                        key.trim().to_ascii_lowercase().as_str(),
                        "ink" | "fill" | "border" | "accent"
                    );
                    for entry in value.split_inclusive(',') {
                        if midnight {
                            let start = entry.trim_start();
                            let number = start.trim_start_matches(['+', '-']);
                            if number.starts_with(|c: char| c.is_ascii_digit()) {
                                let tail = number
                                    .trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
                                add(&entry[..entry.len() - tail.len()], "number");
                                add(tail, "keyword");
                                continue;
                            }
                        }
                        add(
                            entry,
                            if entry.trim_start().starts_with('$') {
                                "definition"
                            } else if paint {
                                "value"
                            } else if entry.trim_start().starts_with(|c: char| c.is_ascii_digit()) {
                                "number"
                            } else {
                                "reference"
                            },
                        );
                    }
                } else {
                    add(
                        line,
                        if pending == Some(index + 1) {
                            "property"
                        } else {
                            "error"
                        },
                    )
                }
            }
            Fenced => add(line, "property"),
            Markdown if l.content.starts_with("    ") => add(line, "property"),
            Markdown if l.content.trim_start().starts_with('#') => add(line, "definition"),
            Markdown => {
                // Keep prose neutral. Tint only paired emphasis and inline code.
                let mut rest = line;
                while let Some(i) = rest.find(['*', '\x60']) {
                    let marker = if rest[i..].starts_with("**") {
                        "**"
                    } else {
                        &rest[i..i + 1]
                    };
                    let start = i + marker.len();
                    if rest[start..].starts_with(char::is_whitespace) {
                        add(&rest[..start], "text");
                        rest = &rest[start..];
                        continue;
                    }
                    let Some(end) = rest[start..].find(marker) else {
                        break;
                    };
                    let stop = start + end + marker.len();
                    add(&rest[..i], "text");
                    add(
                        &rest[i..stop],
                        if marker == "`" { "property" } else { "keyword" },
                    );
                    rest = &rest[stop..];
                }
                add(rest, "text");
            }
        }
    }
    let base = ui.fonts_mut(|f| f.layout_job(job));
    let id = ui.scope_id().with("wrapped_source");
    type Layout = Arc<Galley>;
    if let Some((previous, wrapped)) = ui.data(|d| d.get_temp::<(Layout, Layout)>(id))
        && Arc::ptr_eq(&previous, &base)
    {
        return wrapped;
    }
    let wrapped = wrap_indents(&base);
    ui.data_mut(|d| d.insert_temp(id, (base, wrapped.clone())));
    wrapped
}

fn wrap_indents(base: &Arc<Galley>) -> Arc<Galley> {
    if base
        .rows
        .iter()
        .rev()
        .skip(1)
        .all(|row| row.ends_with_newline)
    {
        return base.clone();
    }
    let mut galley = (**base).clone();
    galley.rows.clear();
    galley.mesh_bounds = egui::Rect::NOTHING;
    galley.rect = egui::Rect::ZERO;
    for line in base.rows.split_inclusive(|row| row.ends_with_newline) {
        let mut rows = line.iter();
        let mut first = rows.next().unwrap().clone();
        // egui can leave an empty row (virtual indent) or a row containing
        // only spaces before an unbreakable word. Keep selectable spaces
        // with the word without adding a phantom line to the document.
        if first.glyphs.iter().all(|g| g.chr == ' ')
            && let Some(body) = rows.next()
        {
            let spaces = first;
            first = body.clone();
            if !spaces.glyphs.is_empty() {
                let offset = first.pos.x - spaces.pos.x;
                first.pos.x = spaces.pos.x;
                let row = Arc::make_mut(&mut first.row);
                for g in &mut row.glyphs {
                    g.pos.x += offset;
                }
                row.glyphs.splice(..0, spaces.glyphs.iter().copied());
                row.size.x += offset;
                let shift = vec2(offset, 0.);
                row.visuals.mesh.translate(shift);
                row.visuals.mesh_bounds = row.visuals.mesh_bounds.translate(shift);
            }
        }
        // Glyph origins and wrap indents round independently at fractional scales.
        let left = first
            .glyphs
            .iter()
            .find(|g| g.chr != ' ')
            .map(|g| first.pos.x + g.pos.x);
        for (i, mut row) in std::iter::once(first).chain(rows.cloned()).enumerate() {
            if i > 0
                && let Some(x) = left
            {
                row.pos.x = x;
            }
            row.pos.y = galley.rect.bottom();
            galley.rect = galley.rect.union(row.rect());
            galley.mesh_bounds = galley
                .mesh_bounds
                .union(row.visuals.mesh_bounds.translate(row.pos.to_vec2()));
            galley.rows.push(row);
        }
    }
    Arc::new(galley)
}

impl Editor {
    pub(super) fn format_selection(&mut self, ctx: &Context) {
        let id = egui::Id::unique(("source", self.generation));
        let Some(range) = TextEditState::load(ctx, id).and_then(|s| s.cursor.char_range()) else {
            return;
        };
        let a = range.primary.index.0;
        let b = range.secondary.index.0;
        if a == b {
            return;
        }
        let row = |n| self.doc.text.chars().take(n).filter(|c| *c == '\n').count();
        let next =
            source::structure::format_range(&self.doc.text, row(a.min(b))..row(a.max(b) - 1) + 1);
        let paper = self.layout(&next);
        self.transaction(ctx, next, paper, None);
    }

    // Folding is a navigation view. Hidden lines never disappear from the
    // editable buffer or change the offsets used by Undo and accessibility.
    pub(super) fn show_sidebar(&mut self, root: &mut eframe::egui::Ui) {
        let ctx = &root.ctx().clone();
        let active = self.owner();
        let mut jump = None;
        let mut value_action = None;
        let width = root.available_rect_before_wrap().width();
        let max = (width - if self.split { 490. } else { 320. }).clamp(154., 360.);
        let id = egui::Id::unique(if self.values_open {
            if self.split {
                "values_split"
            } else {
                "values_source"
            }
        } else if self.split {
            "outline_split"
        } else {
            "outline_source"
        });
        let preferred =
            chrome::divider(root, id, if self.values_open { 252. } else { 218. }).min(max);
        let panel = egui::Panel::left(id)
            .default_size(preferred)
            .size_range(154. ..=max)
            .resizable(true)
            .frame(
                egui::Frame::side_top_panel(&ctx.global_style())
                    .inner_margin(egui::Margin::symmetric(8, 10)),
            )
            .show(root, |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                ui.spacing_mut().item_spacing = vec2(3., 3.);
                ui.spacing_mut().indent = 13.;
                ui.spacing_mut().button_padding = vec2(5., 3.);
                let title = if self.values_open {
                    tr("Styles & Values", "Stiler og verdier")
                } else {
                    tr("Navigator", "Navigator")
                };
                ui.label(RichText::new(title).strong().size(13.));
                if !self.values_open {
                    self.navigator.controls(ui);
                }
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_salt((
                        "sidebar",
                        self.generation,
                        self.values_open,
                        self.navigator,
                        self.value_form.as_ref().map(|form| form.id),
                    ))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.push_id(self.generation, |ui| {
                            if self.values_open {
                                value_action = self.values_panel(ui);
                            } else {
                                let lines: Vec<_> = self.doc.text.lines().collect();
                                if self.navigator.filter == Filter::Tree {
                                    outline_items(
                                        ui,
                                        &self.outline,
                                        &lines,
                                        0..self.outline.len(),
                                        active,
                                        &mut jump,
                                    );
                                } else {
                                    let rows =
                                        self.navigator.rows(&self.outline, &lines, &self.paper);
                                    if rows.is_empty() {
                                        ui.weak(tr("No matches", "Ingen treff"));
                                    }
                                    for (line, title) in rows {
                                        let label = format!("{line}   {title}");
                                        if ui
                                            .selectable_label(
                                                line == active || line == self.line,
                                                RichText::new(&label).size(12.),
                                            )
                                            .on_hover_text(label)
                                            .clicked()
                                        {
                                            jump = Some(line);
                                        }
                                    }
                                }
                            }
                        });
                    });
            });
        let actual = panel.response.rect.width();
        if (actual - preferred).abs() > 0.5 {
            ctx.data_mut(|data| data.insert_temp(id, actual));
        }
        if let Some(line) = jump {
            self.jump = Some(line);
            if ctx.input(|i| {
                i.pointer
                    .button_double_clicked(egui::PointerButton::Primary)
            }) {
                self.visual_edit(line);
            }
        }
        if let Some(action) = value_action {
            Self::report(self.edit_value(ctx, action));
        }
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Filter {
    #[default]
    Tree,
    Boxes,
    Headings,
    Shapes,
    Images,
    Groups,
    Columns,
    Lines,
    Styles,
}

#[derive(Default, Debug, Clone, Copy, Hash)]
pub(super) struct Navigator {
    filter: Filter,
    alphabetical: bool,
}

impl Navigator {
    fn controls(&mut self, ui: &mut Ui) {
        let choices = [
            (Filter::Tree, tr("Document", "Dokument")),
            (Filter::Boxes, tr("Boxes", "Bokser")),
            (Filter::Headings, tr("Headings", "Overskrifter")),
            (Filter::Shapes, tr("Shapes", "Figurer")),
            (Filter::Images, tr("Images", "Bilder")),
            (Filter::Groups, tr("Rows & layers", "Rader og lag")),
            (Filter::Columns, tr("Columns", "Spalter")),
            (Filter::Lines, tr("Lines", "Linjer")),
            (Filter::Styles, tr("Box styles", "Boksstiler")),
        ];
        egui::ComboBox::from_id_salt("navigation-filter")
            .width(ui.available_width())
            .selected_text(choices.iter().find(|c| c.0 == self.filter).unwrap().1)
            .show_ui(ui, |ui| {
                for (filter, label) in choices {
                    ui.selectable_value(&mut self.filter, filter, label);
                }
            });
        if self.filter != Filter::Tree {
            ui.horizontal(|ui| {
                ui.selectable_value(
                    &mut self.alphabetical,
                    false,
                    tr("Source order", "Kilderekkefølge"),
                );
                ui.selectable_value(&mut self.alphabetical, true, "A–Z");
            });
        }
    }

    fn rows(&self, entries: &[Entry], lines: &[&str], paper: &Paper) -> Vec<(usize, String)> {
        if self.filter == Filter::Headings {
            let mut rows = Vec::new();
            let mut current = None;
            let mut starts = Vec::new();
            for (i, e) in entries
                .iter()
                .enumerate()
                .filter(|(_, e)| e.kind == Markdown)
            {
                if current != Some(e.owner) {
                    current = Some(e.owner);
                    starts.clear();
                    if let Some(markup) = paper.markup.get(&e.owner) {
                        starts.extend(markup.headings().map(|(_, range)| range.start));
                    }
                }
                let start = starts.partition_point(|&n| n < e.story_offset);
                let len = lines[i].len().saturating_sub(e.prefix);
                if starts.get(start).is_some_and(|&n| n < e.story_offset + len) {
                    rows.push((i + 1, lines[i].trim().trim_matches('#').trim().to_owned()));
                }
            }
            if self.alphabetical {
                rows.sort_by_cached_key(|(_, name)| name.to_lowercase());
            }
            return rows;
        }
        // Include properties inherited from a style. A continued story has just one entry.
        let mut frames = std::collections::HashMap::new();
        for block in &paper.blocks {
            frames.entry(block.frame.line).or_insert(&block.frame);
        }
        let mut rows = Vec::new();
        for (i, e) in entries.iter().enumerate() {
            let line = i + 1;
            let mut end = i + 1;
            match e.kind {
                Style if self.filter == Filter::Styles => {}
                Row | Layers if self.filter == Filter::Groups => {
                    while end < entries.len() && entries[end].group == Some(line) {
                        end += 1;
                    }
                }
                Box | Legacy
                    if !matches!(
                        self.filter,
                        Filter::Styles | Filter::Groups | Filter::Headings
                    ) =>
                {
                    let mut shape = false;
                    let mut image = false;
                    while end < entries.len() && entries[end].owner == line {
                        if entries[end].kind == Property
                            && let Some((key, _)) = lines[end].split_once(':')
                        {
                            shape |= key.trim().eq_ignore_ascii_case("shape");
                            image |= key.trim().eq_ignore_ascii_case("image");
                        }
                        end += 1;
                    }
                    let frame = frames.get(&line);
                    let matched = match self.filter {
                        Filter::Boxes => true,
                        Filter::Images => image || frame.is_some_and(|f| f.image.file.is_some()),
                        Filter::Shapes => {
                            shape
                                || frame.is_some_and(|f| {
                                    f.shape != source::Shape::Rectangle || f.art.active()
                                })
                        }
                        Filter::Columns => frame.is_some_and(|f| f.columns > 1),
                        Filter::Lines => frame.is_some_and(|f| f.line_style.is_some()),
                        _ => false,
                    };
                    if !matched {
                        continue;
                    }
                }
                _ => continue,
            }
            let title = item_title(entries, lines, i, end);
            let name = title
                .split_once(" · ")
                .filter(|_| matches!(e.kind, Box | Legacy))
                .map_or(title.as_str(), |(_, t)| t);
            rows.push((line, name.to_owned()));
        }
        if self.alphabetical {
            rows.sort_by_cached_key(|(_, name)| name.to_lowercase());
        }
        rows
    }
}

fn item_title(entries: &[Entry], lines: &[&str], start: usize, end: usize) -> String {
    let header = lines[start].trim().trim_start_matches('\u{feff}');
    match entries[start].kind {
        Box | Legacy => {
            let title = (start + 1..end)
                .find(|&n| entries[n].kind == Markdown && !lines[n].trim().is_empty())
                .map(|n| lines[n].trim().trim_matches(['#', '*', ' ']))
                .or_else(|| {
                    (start + 1..end)
                        .take_while(|&n| entries[n].kind == Property)
                        .find_map(|n| {
                            let (key, value) = lines[n].split_once(':')?;
                            matches!(key.trim().to_ascii_lowercase().as_str(), "image" | "shape")
                                .then(|| value.trim())
                        })
                });
            let columns = (start + 1..end)
                .take_while(|&n| entries[n].kind == Property)
                .any(|n| {
                    lines[n].split_once(':').is_some_and(|(k, v)| {
                        k.trim().eq_ignore_ascii_case("columns") && v.trim() != "1"
                    })
                });
            let divider = (start + 1..end)
                .take_while(|&n| entries[n].kind == Property)
                .any(|n| {
                    lines[n]
                        .split_once(':')
                        .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case("line style"))
                });
            let name = if divider {
                tr("Line", "Linje")
            } else if columns {
                tr("Columns", "Spalter")
            } else {
                header
            };
            title.map_or_else(|| name.to_owned(), |t| format!("{name} · {t}"))
        }
        Row | Layers => {
            let count = entries[start + 1..end]
                .iter()
                .filter(|e| e.kind == Box)
                .count();
            format!(
                "{header} · {count} {}",
                if count == 1 {
                    tr("box", "boks")
                } else {
                    tr("boxes", "bokser")
                }
            )
        }
        _ => header.to_owned(),
    }
}

fn outline_items(
    ui: &mut Ui,
    entries: &[Entry],
    lines: &[&str],
    range: std::ops::Range<usize>,
    active: usize,
    jump: &mut Option<usize>,
) {
    let mut start = range.start;
    while start < range.end {
        let l = &entries[start];
        if lines[start].trim().is_empty() {
            start += 1;
            continue;
        }
        let line = start + 1;
        let mut end = start + 1;
        if matches!(l.kind, Row | Layers) {
            while end < range.end && !matches!(entries[end].kind, Row | EndRow | Layers | EndLayers)
            {
                end += 1;
            }
        } else if matches!(l.kind, Box | Legacy | Style | Defaults) {
            while end < range.end && entries[end].owner == line {
                end += 1;
            }
        }
        let title = item_title(entries, lines, start, end);
        let label = format!("{line}   {title}");
        let label = RichText::new(label).size(12.);
        let label = if matches!(l.kind, Property | Markdown | Fenced) {
            label.color(chrome::secondary_ink(ui))
        } else {
            label
        };
        if end > start + 1 {
            let id = ui.make_persistent_id(("fold", line));
            egui::collapsing_header::CollapsingState::load_with_default_open(
                ui.ctx(),
                id,
                matches!(l.kind, Row | Layers),
            )
            .show_header(ui, |ui| {
                if ui.selectable_label(active == line, label).clicked() {
                    *jump = Some(line);
                }
            })
            .body(|ui| outline_items(ui, entries, lines, start + 1..end, active, jump));
        } else if !matches!(l.kind, EndRow | EndLayers | EndBox)
            && ui.selectable_label(active == line, label).clicked()
        {
            *jump = Some(line);
        }
        start = end;
    }
}

#[test]
fn format_selection_never_changes_unselected_code() {
    let src = "Row\nBox\n  pad: 1\n\n    literal\nEnd Row\nRow\nBox\nAfter\nEnd Row";
    let formatted = source::structure::format_range(src, 6..10);
    assert!(formatted.starts_with("Row\nBox\n  pad: 1\n\n    literal\nEnd Row\n"));
    assert!(formatted.ends_with("Row\n  Box\n    After\nEnd Row"));
    assert_eq!(source::structure::format_range(src, 1..2), src);
}

#[test]
fn navigator_recognizes_markdown_headings_and_resolved_shapes() {
    let src = "Style Mark\n  shape: star\n\nBox Mark\n  width: 65\n\n# Øy\nEnd Box\n\nBox\n\nSetext\n------\n\n~~~\n# example\n~~~\n";
    let paper = Paper::layout(src);
    let entries = outline(src, None);
    let lines = src.lines().collect::<Vec<_>>();
    let view = |filter| {
        Navigator {
            filter,
            alphabetical: false,
        }
        .rows(&entries, &lines, &paper)
    };
    assert_eq!(
        view(Filter::Headings),
        vec![(7, "Øy".into()), (12, "Setext".into())]
    );
    assert_eq!(view(Filter::Shapes), vec![(4, "Øy".into())]);
}
