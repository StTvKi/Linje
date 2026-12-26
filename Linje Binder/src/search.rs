use super::*;
use ark_desktop::writing::{Find, Match};
use egui::{RichText, Ui};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

struct Results {
    rows: Vec<(usize, usize)>,
    first: Option<(usize, Vec<Match>)>,
}
struct Pending {
    cancel: Arc<AtomicBool>,
    receiver: mpsc::Receiver<Results>,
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
    scope: Scope,
    original: Option<PathBuf>,
    checked: BTreeSet<PathBuf>,
    collective: bool,
    pub targets: Vec<usize>,
    pending: Option<Pending>,
    counts: Vec<usize>,
    total: usize,
    documents: usize,
    row: usize,
    occurrence: usize,
    hits: Vec<Match>,
    jump: bool,
}

impl Search {
    pub(super) fn current_occurrence(&self) -> usize {
        self.occurrence
    }

    pub fn refresh_marker(&mut self) {
        self.jump = self.open && !self.hits.is_empty();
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
            original: self.selected().map(|e| e.source.path.clone()),
            checked: self.checked_paths().collect(),
            collective: self.desk.collective,
            ..Default::default()
        };
    }

    pub fn close_search(&mut self) {
        self.clear_results();
        self.search = Search::default();
    }

    pub fn clear_results(&mut self) {
        self.search.pending = None;
        self.query.clear();
        self.sync.highlight = None;
        self.search.jump = false;
        self.search.counts.clear();
        self.search.hits.clear();
        self.search.total = 0;
        self.search.documents = 0;
        let saved = &self.search;
        self.desk.collective = saved.collective;
        self.marked = self
            .library
            .entries
            .iter()
            .enumerate()
            .filter_map(|(i, e)| saved.checked.contains(&e.source.path).then_some(i))
            .collect();
        if let Some(root) = &self.root {
            for g in &mut self.library.inventory.gaps {
                g.marked = saved.checked.contains(&root.join(&g.path));
            }
        }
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
            .filter(|(_, e)| match self.search.scope {
                Scope::All => true,
                Scope::Selected => self.search.checked.contains(&e.source.path),
                Scope::Current => self.search.original.as_ref() == Some(&e.source.path),
            })
            .map(|(i, _)| i)
            .collect();
        self.sort_indices(&mut indices);
        indices
    }

    pub(super) fn resume_search(&mut self, index: usize, occurrence: usize) {
        if self.search.open
            && !self.query.is_empty()
            && let Some(row) = self.visible.iter().position(|i| *i == index)
        {
            self.show_hit(
                row,
                occurrence.min(self.search.counts[row].saturating_sub(1)),
            );
        }
    }

    fn reset_matches(&mut self) {
        self.search.pending = None;
        self.sync.highlight = None;
        self.search.hits.clear();
        self.search.jump = false;
        self.search.row = 0;
        self.search.occurrence = 0;
        self.search.counts.clear();
        self.search.total = 0;
        self.search.documents = 0;
        self.visible.clear();
        self.matches.clear();
        self.clear_marks();
        self.desk.collective = false;
    }

    // Keep synchronous restoration for callers that immediately resume a
    // particular occurrence. Interactive searches only share immutable text.
    pub(crate) fn queue_search(&mut self, ctx: &Context) {
        let indices = self.search_indices();
        if indices.len() < 128
            && indices
                .iter()
                .map(|&i| self.library.entries[i].body.len())
                .sum::<usize>()
                < 256 * 1024
        {
            self.rebuild_search();
            return;
        }
        self.reset_matches();
        let query = self.query.clone();
        let lower = query.to_lowercase();
        let mut files: Vec<_> = indices
            .into_iter()
            .enumerate()
            .map(|(order, i)| {
                let entry = &self.library.entries[i];
                (order, i, entry.body.clone(), entry.metadata_matches(&lower))
            })
            .collect();
        if let Some(at) = files.iter().position(|f| {
            Some(&self.library.entries[f.1].source.path) == self.search.original.as_ref()
        }) {
            files[..=at].rotate_right(1);
        }
        let (send, receiver) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let ctx = ctx.clone();
        let worker = std::thread::Builder::new()
            .name("studio-search".into())
            .spawn(move || {
                let mut finder = Find {
                    query,
                    ..Default::default()
                };
                let mut first = None;
                let mut found = Vec::new();
                for (order, i, body, metadata) in files {
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    ark_desktop::platform::pool(|| finder.refresh(&body, 0));
                    let count = finder.matches.len();
                    if count > 0 && first.is_none() {
                        first = Some((i, std::mem::take(&mut finder.matches)));
                    }
                    if count > 0 || metadata {
                        found.push((order, i, count));
                    }
                }
                found.sort_unstable_by_key(|row| row.0);
                let rows = found.into_iter().map(|(_, i, n)| (i, n)).collect();
                if send.send(Results { rows, first }).is_ok() {
                    ctx.request_repaint();
                }
            });
        if worker.is_ok() {
            self.search.pending = Some(Pending { receiver, cancel });
        } else {
            self.rebuild_search();
        }
    }

    pub(crate) fn poll_search(&mut self) -> bool {
        let Some(pending) = &self.search.pending else {
            return true;
        };
        let result = match pending.receiver.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.rebuild_search();
                return true;
            }
        };
        self.search.pending = None;
        for (i, count) in result.rows {
            self.visible.push(i);
            self.search.counts.push(count);
            self.search.total += count;
            self.search.documents += usize::from(count > 0);
        }
        self.matches.clone_from(&self.visible);
        if let Some((index, hits)) = result.first {
            self.select(Some(index));
            self.search.row = self.visible.iter().position(|&i| i == index).unwrap();
            self.search.hits = hits;
            self.search.jump = true;
            self.reveal = true;
        } else {
            self.show_hit(0, 0);
        }
        true
    }

    pub fn rebuild_search(&mut self) {
        self.reset_matches();
        let query = self.query.to_lowercase();
        let indices = self.search_indices();
        let mut finder = Find {
            query: self.query.clone(),
            ..Default::default()
        };
        for i in indices {
            let e = &self.library.entries[i];
            finder.refresh(&e.body, 0);
            let count = finder.matches.len();
            if count > 0 || e.metadata_matches(&query) {
                self.visible.push(i);
                self.search.counts.push(count);
                self.search.total += count;
                self.search.documents += usize::from(count > 0);
            }
        }
        self.matches.clone_from(&self.visible);
        let row = self.search.counts.iter().position(|&n| n > 0).unwrap_or(0);
        self.show_hit(row, 0);
    }

    // Opening a row from a recovered form must also move the
    // search cursor. A match range belongs to exactly one document.
    pub fn select_visible(&mut self, index: usize) {
        if self.search.open
            && !self.query.is_empty()
            && let Some(row) = self.visible.iter().position(|&i| i == index)
        {
            self.show_hit(row, 0);
        } else {
            self.select(Some(index));
        }
    }

    fn show_hit(&mut self, row: usize, occurrence: usize) {
        let index = self.visible.get(row).copied();
        if self.current != index {
            self.select(index);
        }
        if let Some(i) = index {
            self.search.hits = matches(&self.library.entries[i].body, &self.query);
        } else {
            self.search.hits.clear();
        }
        self.search.row = row;
        self.search.occurrence = occurrence;
        self.search.jump = true;
        self.reveal = true;
    }

    pub fn step_hit(&mut self, next: bool) {
        let n = self.search.counts.len();
        if n == 0 {
            return;
        }
        let mut row = self.search.row;
        let k = self.search.occurrence;
        if next && k + 1 < self.search.counts[row] {
            self.search.occurrence += 1;
        } else if !next && k > 0 {
            self.search.occurrence -= 1;
        } else {
            for _ in 0..n {
                row = if next {
                    (row + 1) % n
                } else {
                    (row + n - 1) % n
                };
                if self.search.total == 0 || self.search.counts[row] != 0 {
                    break;
                }
            }
            self.show_hit(
                row,
                if next {
                    0
                } else {
                    self.search.counts[row].saturating_sub(1)
                },
            );
        }
        self.search.jump = true;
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
        changed |= previous != self.search.scope || self.search.counts.len() != self.visible.len();
        if changed && !self.query.is_empty() {
            self.queue_search(ui.ctx());
        }
        if !self.poll_search() {
            ui.weak(tr("Searching…", "Søker…"));
            return;
        }
        if !self.query.is_empty() {
            ui.strong(summary(self.search.total, self.search.documents));
            let extra = self.visible.len() - self.search.documents;
            if extra > 0 {
                ui.weak(tr_format!(
                    "Also in file names or details · {extra}",
                    "Også i filnavn eller opplysninger · {extra}"
                ));
            }
        }
        ui.horizontal_wrapped(|ui| {
            let can_step = !self.query.is_empty() && !self.visible.is_empty();
            for (next, arrow, hint) in [
                (false, "↑", tr("Previous match", "Forrige treff")),
                (true, "↓", tr("Next match", "Neste treff")),
            ] {
                if ui
                    .add_enabled(can_step, egui::Button::new(arrow))
                    .on_hover_text(hint)
                    .clicked()
                {
                    self.step_hit(next);
                }
            }
            if self.search.total > 0 && !self.query.is_empty() && !self.search.hits.is_empty() {
                let index = self.search.counts[..self.search.row].iter().sum::<usize>()
                    + self.search.occurrence
                    + 1;
                ui.label(format!("{index} / {}", self.search.total));
            }
            if ui.button(tr("Replace…", "Erstatt…")).clicked() {
                let mut c = update::Changes {
                    find: self.query.clone(),
                    ignore_case: true,
                    ..Default::default()
                };
                self.search.targets = self.search_indices();
                c.batch.scope = batch::Scope::Search;
                self.panel = Some(Panel::Task(Box::new(c), panels::Task::Search));
            }
        });
        ui.separator();
        if self.query.is_empty() {
            ui.weak(tr(
                "Search text, file names and document details.",
                "Søk i tekst, filnavn og dokumentopplysninger.",
            ));
            return;
        }
        if let Some(hit) = self.search.hits.get(self.search.occurrence)
            && let Some(index) = self.visible.get(self.search.row)
        {
            let text = &self.library.entries[*index].body;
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
        if std::mem::take(&mut self.reveal) {
            area = area.vertical_scroll_offset(
                (self.search.row as f32 * (stride + ui.spacing().item_spacing.y)
                    - ui.available_height() * 0.4)
                    .max(0.),
            );
        }
        area.show_rows(ui, stride, self.visible.len(), |ui, range| {
            for row in range {
                let e = &self.library.entries[self.visible[row]];
                let n = self.search.counts[row];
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
                if row == self.search.row || response.hovered() {
                    ui.painter().rect_filled(
                        rect,
                        4.,
                        if row == self.search.row {
                            ui.visuals().selection.bg_fill
                        } else {
                            ui.visuals().widgets.hovered.bg_fill
                        },
                    );
                }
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
        if let Some(row) = clicked {
            self.show_hit(row, 0);
        }
    }

    pub fn reveal_hit(&mut self) {
        if self.desk.proposed.is_some() {
            self.sync.highlight = None;
            self.search.jump = self.search.open && !self.query.is_empty();
            return;
        }
        if self.search.jump
            && self.search.open
            && self.panel.is_none()
            && let Some(Ok(preview)) = &self.preview
        {
            self.search.jump = false;
            self.sync.highlight = None;
            if let Some(hit) = self.search.hits.get(self.search.occurrence) {
                self.sync.reset_preview = false;
                self.sync.highlight = preview.search_position(hit.chars.start);
                self.sync.destination = self.sync.highlight.map(|(position, _)| position);
            }
        }
    }
}

pub fn replacement(ui: &mut Ui, c: &mut update::Changes, entries: &[&Entry]) -> bool {
    let mut found = false;
    for (name, slot) in [
        (tr("Find", "Finn"), &mut c.find),
        (tr("Replace with", "Erstatt med"), &mut c.replacement),
    ] {
        ui.label(name);
        ui.add(
            egui::TextEdit::singleline(slot)
                .id_salt(name)
                .desired_width(f32::INFINITY),
        );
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
        if c.replacement.is_empty() {
            ui.label(tr(
                "An empty replacement deletes the matches.",
                "Et tomt erstatningsfelt sletter treffene.",
            ));
        }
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
    if let Err(err) = c.validate() {
        ui.colored_label(
            chrome::color("error", ui.visuals().dark_mode),
            err.to_string(),
        );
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
        app.marked.insert(0);
        app.start_search();
        app.query = "første".into();
        app.queue_search(&ctx);
        let stop = app.search.pending.as_ref().unwrap().cancel.clone();
        app.query = "slutt".into();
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
                assert_eq!(app.current, Some(1));
            } else {
                assert_eq!(app.visible, [0]);
                assert_eq!(app.search.total, 1);
            }
        }
        app.queue_search(&ctx);
        app.close_search();
        assert!(app.search.pending.is_none() && app.query.is_empty());
        assert_eq!(app.current, Some(1));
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
        app.marked.extend([0, 2]);
        app.start_search();
        app.query = "åse".into();
        app.rebuild_search();
        assert_eq!(app.search.counts, [2, 1, 0]);
        assert_eq!((app.search.total, app.search.documents), (3, 2));
        app.step_hit(false);
        assert_eq!(app.current, Some(1));
        app.step_hit(true);
        assert_eq!(app.current, Some(0));
        app.step_hit(true);
        assert_eq!(app.search.occurrence, 1);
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
            find: app.query.clone(),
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
        assert_eq!(app.marked, BTreeSet::from([0, 2]));
        assert!(!app.search.open && app.sync.highlight.is_none());
    }
}
