use super::*;
use ark_desktop::writing::{Find, Match};
use egui::{RichText, Ui};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

struct SearchFile {
    index: usize,
    body: Arc<String>,
    details: bool,
    original: bool,
}

struct ResultRow {
    index: usize,
    before: usize,
    count: usize,
}

#[derive(Default)]
struct Results {
    rows: Vec<ResultRow>,
    total: usize,
    documents: usize,
    row: usize,
    occurrence: usize,
    hits: Vec<Match>,
}

impl Results {
    // Keep the displayed order. Prefer the document that was active when
    // search opened if its text matches, otherwise take the first text hit.
    // Retain match ranges for only that row, even for very large projects.
    fn scan(query: String, files: impl IntoIterator<Item = SearchFile>) -> Self {
        let mut result = Self::default();
        let mut finder = Find {
            query,
            ..Default::default()
        };
        for file in files {
            ark_desktop::platform::pool(|| finder.refresh(&file.body, 0));
            let count = finder.matches.len();
            let before = result.total;
            if count > 0 {
                if file.original || result.hits.is_empty() {
                    result.row = result.rows.len();
                    result.hits = std::mem::take(&mut finder.matches);
                }
                result.total += count;
                result.documents += 1;
            }
            if count > 0 || file.details {
                result.rows.push(ResultRow {
                    index: file.index,
                    before,
                    count,
                });
            }
        }
        result
    }

    fn current(&self) -> Option<usize> {
        self.rows.get(self.row).map(|row| row.index)
    }

    fn hit(&self) -> Option<&Match> {
        self.hits.get(self.occurrence)
    }

    fn ordinal(&self) -> Option<usize> {
        self.hit()
            .map(|_| self.rows[self.row].before + self.occurrence + 1)
    }

    fn position(&self, index: usize) -> Option<usize> {
        self.rows.iter().position(|row| row.index == index)
    }

    fn select(&mut self, row: usize, occurrence: usize, entries: &[Entry], query: &str) {
        let target = &self.rows[row];
        if self.row != row {
            self.hits = matches(&entries[target.index].body, query);
            self.row = row;
        }
        self.occurrence = occurrence.min(target.count.saturating_sub(1));
    }

    // Details-only rows participate in navigation only if no text matched.
    fn step(&mut self, next: bool, entries: &[Entry], query: &str) -> bool {
        let n = self.rows.len();
        if n == 0 {
            return false;
        }
        if next && self.occurrence + 1 < self.rows[self.row].count {
            self.occurrence += 1;
        } else if !next && self.occurrence > 0 {
            self.occurrence -= 1;
        } else {
            let mut row = self.row;
            for _ in 0..n {
                row = if next {
                    (row + 1) % n
                } else {
                    (row + n - 1) % n
                };
                if self.total == 0 || self.rows[row].count != 0 {
                    break;
                }
            }
            let at = if next {
                0
            } else {
                self.rows[row].count.saturating_sub(1)
            };
            self.select(row, at, entries, query);
        }
        true
    }
}

struct Pending {
    cancel: Arc<AtomicBool>,
    receiver: mpsc::Receiver<Results>,
}
impl Pending {
    fn start(ctx: &Context, query: String, files: Vec<SearchFile>) -> io::Result<Self> {
        let (send, receiver) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let ctx = ctx.clone();
        std::thread::Builder::new()
            .name("studio-search".into())
            .spawn(move || {
                // Dropping Pending cancels this scan and discards its receiver.
                let files = files
                    .into_iter()
                    .take_while(|_| !stop.load(Ordering::Relaxed));
                let results = Results::scan(query, files);
                if send.send(results).is_ok() {
                    ctx.request_repaint();
                }
            })?;
        Ok(Self { receiver, cancel })
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Scope {
    #[default]
    All,
    Current,
    Selected,
}

#[derive(Default)]
pub struct Search {
    pub open: bool,
    pub query: String,
    pub focus: bool,
    scope: Scope,
    original: Option<PathBuf>,
    checked: BTreeSet<PathBuf>,
    collective: bool,
    pub targets: Vec<usize>,
    pending: Option<Pending>,
    results: Results,
    jump: bool,
}

impl Search {
    pub(super) fn active(&self) -> bool {
        self.open && !self.query.is_empty()
    }

    pub(super) fn current_occurrence(&self) -> usize {
        self.results.occurrence
    }

    pub fn refresh_marker(&mut self) {
        self.jump = self.open && !self.results.hits.is_empty();
    }

    fn reset_results(&mut self) {
        self.pending = None;
        self.results = Results::default();
        self.jump = false;
    }

    fn includes(&self, entry: &Entry) -> bool {
        match self.scope {
            Scope::All => true,
            Scope::Selected => self.checked.contains(&entry.source.path),
            Scope::Current => self.original.as_ref() == Some(&entry.source.path),
        }
    }

    fn files(&self, entries: &[Entry], indices: Vec<usize>) -> Vec<SearchFile> {
        let lower = self.query.to_lowercase();
        indices
            .into_iter()
            .map(|index| {
                let entry = &entries[index];
                SearchFile {
                    index,
                    body: entry.body.clone(),
                    details: entry.metadata_matches(&lower),
                    original: self.original.as_ref() == Some(&entry.source.path),
                }
            })
            .collect()
    }

    // Resuming a draft may never widen its scope to include new files.
    pub fn pin(&mut self, paths: &[PathBuf]) {
        self.scope = Scope::Selected;
        self.checked = paths.iter().cloned().collect();
    }
}

pub fn matches(text: &str, query: &str) -> Vec<Match> {
    let mut find = Find {
        query: query.to_owned(),
        ..Default::default()
    };
    find.refresh(text, 0);
    find.matches
}

pub fn summary(total: usize, documents: usize) -> String {
    if crate::locale::bokmal() {
        format!(
            "{total} treff i {documents} {}",
            if documents == 1 {
                "dokument"
            } else {
                "dokumenter"
            }
        )
    } else {
        format!(
            "{total} {} in {documents} {}",
            if total == 1 { "match" } else { "matches" },
            if documents == 1 {
                "document"
            } else {
                "documents"
            }
        )
    }
}

impl Studio {
    pub fn start_search(&mut self) {
        if self.search.open {
            return;
        }
        self.search = Search {
            open: true,
            query: std::mem::take(&mut self.search.query),
            original: self.selected().map(|e| e.source.path.clone()),
            checked: self.checked_paths().collect(),
            collective: self.selection.collective,
            ..Default::default()
        };
    }

    pub fn close_search(&mut self) {
        self.clear_results();
        self.search = Search::default();
    }

    pub fn clear_results(&mut self) {
        self.search.reset_results();
        self.search.query.clear();
        self.sync.highlight = None;
        let saved = &self.search;
        self.selection.collective = saved.collective;
        self.selection
            .restore_marks(&mut self.library, self.root.as_deref(), &saved.checked);
        if saved.original.is_some() {
            self.select(
                self.library
                    .entries
                    .iter()
                    .position(|e| Some(&e.source.path) == saved.original.as_ref()),
            );
        }
        self.filter();
    }

    fn search_indices(&self) -> Vec<usize> {
        let mut indices: Vec<_> = self
            .library
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| self.search.includes(e))
            .map(|(i, _)| i)
            .collect();
        self.sort_indices(&mut indices);
        indices
    }

    pub(super) fn resume_search(&mut self, index: usize, occurrence: usize) {
        if self.search.active()
            && let Some(row) = self.search.results.position(index)
        {
            self.show_hit(row, occurrence);
        }
    }

    // Restoration needs its results immediately. Interactive searches can
    // defer the same scan on a snapshot of the immutable text.
    pub(crate) fn queue_search(&mut self, ctx: &Context) {
        self.run_search(Some(ctx));
    }

    pub fn rebuild_search(&mut self) {
        self.run_search(None);
    }

    fn run_search(&mut self, ctx: Option<&Context>) {
        self.search.reset_results();
        self.sync.highlight = None;
        self.visible.clear();
        self.matches.clear();
        self.clear_marks();
        self.selection.collective = false;

        let files = self
            .search
            .files(&self.library.entries, self.search_indices());
        let query = self.search.query.clone();
        if let Some(ctx) = ctx
            && (files.len() >= 128
                || files.iter().map(|file| file.body.len()).sum::<usize>() >= 256 * 1024)
        {
            match Pending::start(ctx, query, files) {
                Ok(pending) => self.search.pending = Some(pending),
                Err(_) => self.rebuild_search(),
            }
        } else {
            self.apply_search(Results::scan(query, files));
        }
    }

    pub(crate) fn poll_search(&mut self) -> bool {
        let Some(pending) = &self.search.pending else {
            return true;
        };
        match pending.receiver.try_recv() {
            Ok(result) => self.apply_search(result),
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => self.rebuild_search(),
        }
        true
    }

    fn apply_search(&mut self, results: Results) {
        self.search.pending = None;
        self.visible.clear();
        self.visible
            .extend(results.rows.iter().map(|row| row.index));
        self.matches.clone_from(&self.visible);
        self.search.results = results;
        self.reveal_search_row();
    }

    // A match range belongs to one document. Always move the search cursor
    // when opening a result from a recovered form or another view.
    pub fn select_visible(&mut self, index: usize) {
        if self.search.active()
            && let Some(row) = self.search.results.position(index)
        {
            self.show_hit(row, 0);
        } else {
            self.select(Some(index));
        }
    }

    fn reveal_search_row(&mut self) {
        let index = self.search.results.current();
        if self.selection.current != index {
            self.select(index);
        }
        self.search.jump = true;
        self.reveal = true;
    }

    fn show_hit(&mut self, row: usize, occurrence: usize) {
        self.search
            .results
            .select(row, occurrence, &self.library.entries, &self.search.query);
        self.reveal_search_row();
    }

    pub fn step_hit(&mut self, next: bool) {
        if self
            .search
            .results
            .step(next, &self.library.entries, &self.search.query)
        {
            self.reveal_search_row();
        }
    }

    pub fn search_tools(&mut self, ui: &mut Ui, mut changed: bool) {
        let previous = self.search.scope;
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.search.scope, Scope::All, tr("All", "Alle"));
            ui.add_enabled_ui(self.search.original.is_some(), |ui| {
                ui.selectable_value(
                    &mut self.search.scope,
                    Scope::Current,
                    tr("Current", "Gjeldende"),
                );
            });
            let count = self.search.checked.len();
            ui.add_enabled_ui(count > 0, |ui| {
                ui.selectable_value(
                    &mut self.search.scope,
                    Scope::Selected,
                    tr_format!("Selected ({count})", "Valgte ({count})"),
                );
            })
            .response
            .on_disabled_hover_text(tr(
                "Check documents in the list first.",
                "Kryss av dokumenter i listen først.",
            ));
        });
        if self.search.scope == Scope::Current
            && let Some(path) = &self.search.original
        {
            ui.add(
                egui::Label::new(path.file_name().unwrap_or_default().to_string_lossy()).truncate(),
            )
            .on_hover_text(path.display().to_string());
        }
        changed |=
            previous != self.search.scope || self.search.results.rows.len() != self.visible.len();
        if changed && !self.search.query.is_empty() {
            self.queue_search(ui.ctx());
        }
        if !self.poll_search() {
            ui.weak(tr("Searching…", "Søker…"));
            return;
        }
        if !self.search.query.is_empty() {
            let results = &self.search.results;
            ui.strong(summary(results.total, results.documents));
            let extra = results.rows.len() - results.documents;
            if extra > 0 {
                ui.weak(tr_format!(
                    "Also in file names or details · {extra}",
                    "Også i filnavn eller opplysninger · {extra}"
                ));
            }
        }
        ui.horizontal_wrapped(|ui| {
            let can_step = !self.search.query.is_empty() && !self.visible.is_empty();
            for (next, arrow, hint) in [
                (false, "↑", tr("Previous match", "Forrige treff")),
                (true, "↓", tr("Next match", "Neste treff")),
            ] {
                if ui
                    .add_enabled(can_step, egui::Button::new(arrow))
                    .accessible_name(hint)
                    .on_hover_text(hint)
                    .clicked()
                {
                    self.step_hit(next);
                }
            }
            if let Some(index) = self.search.results.ordinal() {
                ui.label(format!("{index} / {}", self.search.results.total));
            }
            if ui.button(tr("Replace…", "Erstatt…")).clicked() {
                let mut c = update::Changes {
                    find: self.search.query.clone(),
                    ignore_case: true,
                    ..Default::default()
                };
                self.search.targets = self.search_indices();
                c.batch.scope = batch::Scope::Search;
                self.panel = Some(Panel::Task(Box::new(c), panels::Task::Search));
            }
        });
        ui.separator();
        if self.search.query.is_empty() {
            ui.weak(tr(
                "Search text, file names and document details.",
                "Søk i tekst, filnavn og dokumentopplysninger.",
            ));
            return;
        }
        let reveal = std::mem::take(&mut self.reveal);
        let clicked = self.search.results.show(ui, &self.library.entries, reveal);
        if let Some(row) = clicked {
            self.show_hit(row, 0);
        }
    }

    pub fn reveal_hit(&mut self) {
        if self.desk.proposed.is_some() {
            self.sync.highlight = None;
            self.search.jump = self.search.active();
            return;
        }
        if self.search.jump
            && self.search.open
            && self.panel.is_none()
            && let Some(Ok(preview)) = &self.preview
        {
            self.search.jump = false;
            self.sync.highlight = None;
            if let Some(hit) = self.search.results.hit() {
                self.sync.reset_preview = false;
                self.sync.highlight = preview.search_position(hit.chars.start);
                self.sync.destination = self.sync.highlight.map(|(position, _)| position);
            }
        }
    }
}

impl Results {
    fn show(&self, ui: &mut Ui, entries: &[Entry], reveal: bool) -> Option<usize> {
        if let Some(hit) = self.hit()
            && let Some(index) = self.current()
        {
            let text = &entries[index].body;
            let left = text[..hit.bytes.start]
                .rsplit('\n')
                .next()
                .unwrap_or_default();
            let start = left.char_indices().rev().nth(36).map_or(0, |(i, _)| i);
            let right = text[hit.bytes.end..].split('\n').next().unwrap_or_default();
            let end = right.char_indices().nth(54).map_or(right.len(), |(i, _)| i);
            let mut job = egui::text::LayoutJob::default();
            let font = egui::TextStyle::Body.resolve(ui.style());
            for (s, active) in [
                (&left[start..], false),
                (&text[hit.bytes.clone()], true),
                (&right[..end], false),
            ] {
                job.append(
                    &s.replace(['\n', '\r'], " "),
                    0.,
                    egui::TextFormat {
                        font_id: font.clone(),
                        color: ui.visuals().text_color(),
                        background: if active {
                            ui.visuals().selection.bg_fill
                        } else {
                            egui::Color32::TRANSPARENT
                        },
                        ..Default::default()
                    },
                );
            }
            ui.label(job);
            ui.separator();
        }
        let mut clicked = None;
        let stride = 46.;
        let mut area = egui::ScrollArea::vertical().id_salt("search-results");
        if reveal {
            area = area.vertical_scroll_offset(
                (self.row as f32 * (stride + ui.spacing().item_spacing.y)
                    - ui.available_height() * 0.4)
                    .max(0.),
            );
        }
        area.show_rows(ui, stride, self.rows.len(), |ui, range| {
            for row in range {
                let result = &self.rows[row];
                let e = &entries[result.index];
                let n = result.count;
                let count = if n == 0 {
                    tr("Details", "Opplysninger").to_owned()
                } else {
                    n.to_string()
                };
                let (rect, response) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), stride),
                    egui::Sense::click(),
                );
                if response.clicked() {
                    clicked = Some(row);
                }
                let active = row == self.row;
                if active || response.hovered() {
                    ui.painter().rect_filled(
                        rect,
                        4.,
                        if active {
                            ui.visuals().selection.bg_fill
                        } else {
                            ui.visuals().widgets.hovered.bg_fill
                        },
                    );
                }
                let matches = match n {
                    0 => count.clone(),
                    1 => tr("1 match", "1 treff").to_owned(),
                    _ => tr_format!("{n} matches", "{n} treff"),
                };
                ui::document_row(ui, &response, e, active, &matches);
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(5.)));
                child.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.strong(count);
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.add(
                                egui::Label::new(RichText::new(&e.title).strong())
                                    .truncate()
                                    .selectable(false),
                            );
                        });
                    });
                });
                child.add(
                    egui::Label::new(
                        RichText::new(e.source.relative.display().to_string()).small(),
                    )
                    .truncate()
                    .selectable(false),
                );
                response.on_hover_text(e.source.relative.display().to_string());
            }
        });
        clicked
    }
}

pub fn replacement(ui: &mut Ui, c: &mut update::Changes, entries: &[&Entry]) -> bool {
    let mut found = false;
    let mut changed = false;
    for (name, slot) in [
        (tr("Find", "Finn"), &mut c.find),
        (tr("Replace with", "Erstatt med"), &mut c.replacement),
    ] {
        ui.label(name);
        changed |= ui
            .add(
                egui::TextEdit::singleline(slot)
                    .id_salt(name)
                    .desired_width(f32::INFINITY),
            )
            .changed();
    }
    let mut exact = !c.ignore_case;
    if ui
        .checkbox(
            &mut exact,
            tr("Match case", "Skill mellom store og små bokstaver"),
        )
        .changed()
    {
        c.ignore_case = !exact;
    }
    if !c.find.is_empty() {
        let key = entries
            .iter()
            .fold(ui.scope_id().with("replacement-count"), |id, e| {
                id.with(&e.source.stamp)
            });
        let saved = ui.data(|d| d.get_temp::<(String, bool, usize, usize)>(key));
        let (total, files) = if let Some((query, case, total, files)) = saved
            && query == c.find
            && case == exact
        {
            (total, files)
        } else {
            let (total, files) = entries
                .iter()
                .map(|e| c.match_count(&e.body))
                .fold((0, 0), |(total, files), n| {
                    (total + n, files + usize::from(n > 0))
                });
            ui.data_mut(|d| d.insert_temp(key, (c.find.clone(), exact, total, files)));
            (total, files)
        };
        found = total > 0;
        ui.strong(summary(total, files));
        ui.weak(tr("Includes Markdown code, links and formulas. Check the changes before updating files.",
            "Omfatter også kode, lenker og formler i Markdown. Sjekk endringene før filene oppdateres."));
    }
    if let Some(p) = entries.first().and_then(|e| e.source.project.as_ref())
        && (!p.rules.terms.is_empty() || !c.terms.is_empty())
    {
        ui.separator();
        let mut apply = !c.terms.is_empty();
        if ui
            .checkbox(
                &mut apply,
                tr(
                    "Replace terms using project rules",
                    "Erstatt uttrykk etter prosjektets regler",
                ),
            )
            .on_hover_text(tr(
                "In headings and paragraphs",
                "I overskrifter og avsnitt",
            ))
            .changed()
        {
            c.terms = if apply { p.rules.terms.clone() } else { vec![] };
        }
        for [old, new] in &c.terms {
            ui.label(format!("{old}  →  {new}"));
        }
    }
    let pending = crate::panels::editing(ui, changed);
    if let Err(err) = c.validate() {
        if !pending {
            ark_desktop::dialog::report_error(ui, &err.to_string());
        }
        return false;
    }
    found || !c.terms.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Folder;

    #[test]
    fn background_search_discards_stale_queries_and_scopes() {
        let ctx = Context::default();
        let root = Folder::new("Background search");
        root.put("a.md", &("Første eksempel. ".repeat(17000) + "slutt"));
        root.put("b.md", "Slutt");
        let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
        app.library = root.scan();
        app.order = Sort::Path;
        app.filter();
        app.select(Some(1));
        app.selection.marked.insert(0);
        app.start_search();
        app.search.query = "første".into();
        app.queue_search(&ctx);
        let stop = app.search.pending.as_ref().unwrap().cancel.clone();
        app.search.query = "slutt".into();
        app.queue_search(&ctx);
        assert!(stop.load(Ordering::Relaxed));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        for scope in [Scope::All, Scope::Selected] {
            app.search.scope = scope;
            app.queue_search(&ctx);
            while !app.poll_search() {
                assert!(std::time::Instant::now() < deadline);
                std::thread::yield_now();
            }
            if scope == Scope::All {
                assert_eq!(app.visible, [0, 1]);
                assert_eq!(app.selection.current, Some(1));
            } else {
                assert_eq!(app.visible, [0]);
                assert_eq!(app.search.results.total, 1);
            }
        }
        app.queue_search(&ctx);
        app.close_search();
        assert!(app.search.pending.is_none() && app.search.query.is_empty());
        assert_eq!(app.selection.current, Some(1));
    }

    #[test]
    fn search_keeps_order_counts_and_hit_ranges_across_execution_modes() {
        let ctx = Context::default();
        let root = Folder::new("Search priority");
        root.put("a-åse.md", "Bare i filnavnet");
        root.put("b.md", "Åse og Åse");
        root.put("c.md", "Her er ÅSE");
        for background in [false, true] {
            root.put("d.md", &"x".repeat(if background { 256 * 1024 } else { 1 }));
            let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
            app.library = root.scan();
            app.order = Sort::Path;
            app.filter();
            // Active text hit, details-only match and no match in the active file.
            for (active, expected, ordinal) in [(2, 2, 3), (0, 1, 1), (3, 1, 1)] {
                app.select(Some(active));
                app.start_search();
                app.search.query = "åse".into();
                app.queue_search(&ctx);
                assert_eq!(app.search.pending.is_some(), background);
                let deadline = Instant::now() + Duration::from_secs(10);
                while !app.poll_search() {
                    assert!(Instant::now() < deadline);
                    std::thread::yield_now();
                }
                for rebuild in [false, true] {
                    if rebuild {
                        app.rebuild_search();
                    }
                    let results = &app.search.results;
                    assert_eq!(app.visible, [0, 1, 2]);
                    assert_eq!(app.selection.current, Some(expected));
                    assert_eq!((results.total, results.documents), (3, 2));
                    assert_eq!(results.ordinal(), Some(ordinal));
                    let hit = results.hit().unwrap();
                    let text = &app.library.entries[expected].body[hit.bytes.clone()];
                    assert_eq!(text, if expected == 2 { "ÅSE" } else { "Åse" });
                }
                app.close_search();
                assert_eq!(app.selection.current, Some(active));
            }
        }
    }

    #[test]
    fn search_counts_text_separately_and_navigates_scoped_matches() {
        let ctx = Context::default();
        let root = Folder::new("Søk og erstatt");
        let one = root.put(
            "A.md",
            &format!(
                "# Alpha\n\nÅse\n\n{}Her er ÅSE.",
                "Linje Writer med tekst\n\n".repeat(110)
            ),
        );
        root.put("B.md", "# Beta\n\nÅse");
        root.put("C-åse.md", "# Charlie");
        let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
        app.root = Some(root.0.clone());
        app.library = root.scan();
        app.order = Sort::Path;
        app.filter();
        app.select(Some(1));
        app.selection.marked.extend([0, 2]);
        app.start_search();
        app.search.query = "åse".into();
        app.rebuild_search();
        assert_eq!(
            app.search
                .results
                .rows
                .iter()
                .map(|r| r.count)
                .collect::<Vec<_>>(),
            [2, 1, 0]
        );
        assert_eq!(
            (app.search.results.total, app.search.results.documents),
            (3, 2)
        );
        // The active document wins even on the synchronous path.
        assert_eq!(app.selection.current, Some(1));
        app.step_hit(false);
        assert_eq!(app.selection.current, Some(0));
        assert_eq!(app.search.results.occurrence, 1);
        app.step_hit(true);
        assert_eq!(app.selection.current, Some(1));
        app.step_hit(true);
        assert_eq!(app.selection.current, Some(0));
        app.step_hit(true);
        assert_eq!(app.search.results.occurrence, 1);
        app.preview = Some(Ok(
            Preview::load_entry(app.selected().unwrap(), &app.date).unwrap()
        ));
        app.reveal_hit();
        assert!(app.sync.destination.unwrap().page > 0);
        assert_eq!(
            app.sync.highlight.unwrap().0.page,
            app.sync.destination.unwrap().page
        );
        app.search.scope = Scope::Current;
        app.rebuild_search();
        assert_eq!(app.visible, [1]);
        app.search.scope = Scope::Selected;
        app.rebuild_search();
        assert_eq!(app.visible, [0, 2]);
        app.search.targets = app.search_indices();
        let mut c = update::Changes {
            find: app.search.query.clone(),
            replacement: "Bjørn".into(),
            ignore_case: true,
            ..Default::default()
        };
        c.batch.scope = batch::Scope::Search;
        let targets = app.edit_targets(&c);
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].path, one);
        let proposal = c.propose(&targets[0]).unwrap().unwrap();
        assert_eq!(proposal.text.matches("Bjørn").count(), 2);
        assert!(!std::fs::read_to_string(one).unwrap().contains("Bjørn"));
        c.ignore_case = false;
        assert!(app.edit_targets(&c).is_empty());
        app.close_search();
        assert_eq!(app.selection.marked, BTreeSet::from([0, 2]));
        assert!(!app.search.open && app.sync.highlight.is_none());
    }
}
