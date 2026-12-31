#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
use crate::locale::{pick as tr, tr_format};
mod assistant;
mod batch;
mod categories;
mod change_log;
mod control;
mod documents;
mod drafts;
mod history;
mod history_ui;
mod images;
mod inserts;
mod inventory;
mod jobs;
mod library;
mod linje;
mod membership;
mod options;
mod overview;
mod panels;
mod project;
mod project_setup;
mod publication;
mod publish;
mod recent;
mod search;
mod template;
mod terms;
mod ui;
mod update;
mod workspace_files;

use ark_desktop::{
    Action, about, chrome, desktop, dispatch_edit, fonts, locale,
    native::{self, Product},
    paper, preferences,
    preview::{PageView, ScrollSync},
    window::Window,
};
use eframe::egui::{self, Context, Key, Modifiers};
use jobs::{Job, Output, Report, Work};
use library::{Entry, Library, Source, Stage};
use panels::Panel;
use publish::Preview;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeSet, VecDeque},
    io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
const APP_ICON: &[u8] = include_bytes!("../assets/Linje Binder.png");
const PRODUCT: Product = Product::Studio;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--mcp")) {
        return Ok(assistant::serve()?);
    }
    desktop::run(PRODUCT, APP_ICON, Studio::new)
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Preferences {
    locale: locale::Locale,
    private_recent: bool,
    #[serde(flatten, with = "ark_desktop::preferences::theme")]
    theme: ark_desktop::chrome::Theme,
    recent: Vec<PathBuf>,
    project_names: std::collections::BTreeMap<PathBuf, String>,
    project_info: std::collections::BTreeMap<PathBuf, recent::Info>,
    #[cfg(windows)]
    linje: Option<PathBuf>,
}

#[derive(Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
enum Filter {
    #[default]
    All,
    Stage(Stage),
    Changed,
    Due,
    Unassigned,
    Overrides,
    Labels,
}

impl Filter {
    fn label(self) -> &'static str {
        match self {
            Self::All => tr("All documents", "Alle dokumenter"),
            Self::Stage(s) => s.display(),
            Self::Changed => tr("Needs approval", "Krever godkjenning"),
            Self::Due => tr("Review due", "Tid for gjennomgang"),
            Self::Unassigned => tr("No owner", "Mangler eier"),
            Self::Overrides => tr("Layout overrides", "Egne sideoppsett"),
            Self::Labels => tr("Different table labels", "Andre rader og etiketter"),
        }
    }
    fn caption(self, library: &Library) -> &str {
        let names = library
            .project
            .as_ref()
            .and_then(|p| p.rules.status_names.as_ref());
        match (names, self) {
            (Some(names), Self::Stage(stage)) => names.display(stage as usize),
            (Some(names), Self::Changed) => names.display(4),
            _ => self.label(),
        }
    }

    fn accepts(self, e: &Entry, today: &str) -> bool {
        match self {
            Self::All => true,
            Self::Stage(s) => e.fields.managed() && !e.changed && s == e.fields.status,
            Self::Changed => e.changed,
            Self::Due => e.due(today),
            Self::Unassigned => e.fields.owner.is_empty(),
            Self::Overrides => e.has_overrides(),
            Self::Labels => e.has_different_labels(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
enum Sort {
    Reading,
    Path,
    Title,
    Number,
    Category,
    Owner,
    ValidFrom,
    Review,
}
impl Sort {
    fn label(self) -> &'static str {
        match self {
            Self::Reading => tr("Reading order", "Leserekkefølge"),
            Self::Path => tr("File path", "Filsti"),
            Self::Title => tr("Title", "Tittel"),
            Self::Number => tr("Document number", "Dokumentnummer"),
            Self::Category => tr("Category", "Kategori"),
            Self::Owner => tr("Owner", "Eier"),
            Self::ValidFrom => tr("Valid from", "Gyldig fra"),
            Self::Review => tr("Next review", "Neste gjennomgang"),
        }
    }
}

struct Studio {
    live: ark_desktop::mcp::live::Live,
    images: ark_desktop::remote_images::RemoteImages,
    batch_images: ark_desktop::remote_images::RemoteImages,
    window: Window<()>,
    directory: Option<PathBuf>,
    preferences: Preferences,
    saved_preferences: preferences::Snapshot,
    recent: recent::Checks,
    drafts: drafts::Session,
    paused_properties: Option<Box<drafts::PausedProperties>>,
    root: Option<PathBuf>,
    library: Library,
    batch: Option<Library>,
    folders: BTreeSet<PathBuf>,
    folder: Option<PathBuf>,
    category: Option<String>,
    tree: categories::Tree,
    desk: ui::Workspace,
    browser: ui::Browser,
    matches: Vec<usize>,
    query: String,
    search: search::Search,
    filter: Filter,
    order: Sort,
    check_day: Instant,
    visible: Vec<usize>,
    marked: BTreeSet<usize>,
    current: Option<usize>,
    reveal: bool,
    focus_search: bool,
    preview: Option<Result<Preview, String>>,
    warnings: ark_desktop::diagnostics::Panel,
    book_preview: Option<Result<Preview, String>>,
    book_view: PageView,
    book_sync: ScrollSync,
    layout_at: Instant,
    view: PageView,
    sync: ScrollSync,
    day: String,
    date: String,
    was_focused: bool,
    monitor: workspace_files::Monitor,
    job: Option<Job>,
    prepared: Option<history::Transaction>,
    panel: Option<Panel>,
    settings_over_form: bool,
    suggest_list: bool,
    notice: String,
}

impl Studio {
    fn new(ctx: &Context, screenshot: Option<PathBuf>, files: VecDeque<PathBuf>) -> Self {
        let mut directory = screenshot.is_none().then(|| PRODUCT.directory());
        let mut notice = String::new();
        let recovery = directory.clone();
        let prefs = directory
            .as_deref()
            .map(preferences::load::<Preferences>)
            .transpose()
            .unwrap_or_else(|e| {
                notice = tr_format!(
                    "Could not read settings · {e}",
                    "Kunne ikke lese innstillingene · {e}"
                );
                directory = None;
                None
            })
            .unwrap_or_default();
        prefs.locale.install();
        #[cfg(not(test))]
        if let Some(dir) = &recovery
            && let Err(e) = history::Store::for_file(dir).and_then(|s| s.expire())
        {
            notice = tr_format!("File history · {e}", "Filhistorikk · {e}");
        }
        let drafts = drafts::Session::open(recovery.as_deref(), &mut notice);
        prefs.theme.apply(ctx);
        fonts::install_fonts(ctx);
        ark_desktop::dialog::enable_title_drag(ctx);
        Self {
            live: Default::default(),
            window: Window::new(ctx, PRODUCT, screenshot, files),
            drafts,
            paused_properties: None,
            directory,
            saved_preferences: preferences::Snapshot::new(&prefs),
            preferences: prefs,
            recent: Default::default(),
            root: None,
            library: Library::default(),
            batch: None,
            folders: BTreeSet::new(),
            folder: None,
            category: None,
            tree: Default::default(),
            desk: Default::default(),
            browser: Default::default(),
            matches: vec![],
            query: String::new(),
            search: Default::default(),
            filter: Filter::All,
            order: Sort::Reading,
            check_day: Instant::now() + Duration::from_secs(60),
            visible: vec![],
            marked: BTreeSet::new(),
            current: None,
            reveal: false,
            focus_search: false,
            images: Default::default(),
            batch_images: Default::default(),
            preview: None,
            warnings: Default::default(),
            book_preview: None,
            book_view: PageView::new("studio-book-pages"),
            book_sync: ScrollSync::new(true),
            layout_at: Instant::now(),
            view: PageView::new("studio-pages"),
            sync: ScrollSync::new(true),
            day: native::local_date(),
            date: paper::today(),
            was_focused: false,
            monitor: Default::default(),
            job: None,
            prepared: None,
            panel: None,
            settings_over_form: false,
            suggest_list: false,
            notice,
        }
    }
    fn save_preferences(&mut self) {
        if let Some(dir) = &self.directory
            && let Err(e) = self.saved_preferences.save_if(
                &dir.join("Settings.json"),
                &self.preferences,
                |disk, local| {
                    // Another window may have disabled history while this one was open.
                    !disk.private_recent
                        || local.private_recent
                        || local.recent.is_empty()
                        || (local.recent == disk.recent
                            && local.project_names == disk.project_names
                            && local.project_info == disk.project_info)
                },
            )
        {
            self.notice = tr_format!(
                "Could not save settings · {e}",
                "Kunne ikke lagre innstillingene · {e}"
            );
        }
    }
    // Reading order and overview headings travel with the folder without
    // changing any document defaults. Keep every source on the new revision.
    fn save_folder_rules(&mut self, edit: impl FnOnce(&mut project::Rules)) -> io::Result<()> {
        if self.library.inventory.unsafe_project {
            return Err(ark_desktop::file_io::changed());
        }
        let root = self.root.as_ref().filter(|r| r.is_dir()).ok_or_else(|| {
            io::Error::other(tr(
                "Open a project folder first.",
                "Åpne en prosjektmappe først.",
            ))
        })?;
        let mut project = if let Some(p) = self.library.project.as_deref() {
            p.clone()
        } else {
            let p = project::Project::open(root)?;
            if p.saved() {
                return Err(io::Error::other(tr(
                    "Project changed. Refresh the folder first.",
                    "Prosjektet er endret. Oppdater mappen først.",
                )));
            }
            p.for_categories()
        };
        edit(&mut project.rules);
        project.save()?;
        let project = std::sync::Arc::new(project);
        for entry in &mut self.library.entries {
            entry.source.project = Some(project.clone());
        }
        if self.preferences.record(
            root,
            &project,
            &self.library,
            self.library.project.is_none(),
        ) {
            self.save_preferences();
        }
        self.library.project = Some(project);
        self.refresh_preview();
        Ok(())
    }
    fn selected(&self) -> Option<&Entry> {
        self.current.map(|i| &self.library.entries[i])
    }
    fn first_target(&self) -> Option<&Entry> {
        if let Some(batch) = &self.batch {
            return batch.entries.first();
        }
        self.visible
            .iter()
            .find(|i| self.marked.contains(i) || self.group_active())
            .map(|&i| &self.library.entries[i])
            .or_else(|| {
                if self.has_marks() {
                    None
                } else {
                    self.selected()
                }
            })
    }
    fn target_entries(&self) -> Vec<&Entry> {
        if let Some(batch) = &self.batch {
            batch.entries.iter().collect()
        } else {
            self.selection_indices()
                .into_iter()
                .map(|i| &self.library.entries[i])
                .collect()
        }
    }
    #[cfg(test)]
    fn targets(&self) -> Vec<Source> {
        self.target_entries()
            .into_iter()
            .map(|e| e.source.clone())
            .collect()
    }
    fn group_active(&self) -> bool {
        self.desk.collective && !self.has_marks() && self.batch.is_none()
    }
    fn selection_indices(&self) -> Vec<usize> {
        if self.group_active() {
            self.visible.clone()
        } else if !self.has_marks() {
            self.current.into_iter().collect()
        } else {
            self.visible
                .iter()
                .copied()
                .filter(|i| self.marked.contains(i))
                .collect()
        }
    }
    fn pending_approvals(&self) -> usize {
        if self.batch.is_none() && !self.has_marks() && !self.group_active() {
            return usize::from(self.selected().is_some_and(|e| e.changed));
        }
        self.target_entries().iter().filter(|e| e.changed).count()
    }
    fn review_approvals(&mut self, ctx: &Context) {
        if self.pending_approvals() > 0 {
            let mut changes = update::Changes {
                status: Some(Stage::Approved),
                approval_date: Some(library::today()),
                ..Default::default()
            };
            changes.batch.scope = batch::Scope::Pending;
            self.panel = Some(Panel::Properties(Box::new(changes)));
            ctx.request_repaint();
        }
    }
    fn refresh_book(&mut self) {
        self.book_view.clear();
        self.book_preview = Some((|| {
            if !self.library.inventory.gaps.is_empty() || self.library.inventory.unsafe_project {
                return Err(tr(
                    "Review missing documents before previewing the book.",
                    "Kontroller manglende dokumenter før du forhåndsviser boken.",
                )
                .into());
            }
            let mut indices: Vec<_> = (0..self.library.entries.len()).collect();
            self.library.reading_order(&mut indices);
            let sources: Vec<_> = indices
                .into_iter()
                .map(|i| self.library.entries[i].source.clone())
                .collect();
            let options = publish::Export {
                combined: true,
                ..Default::default()
            };
            options
                .book(&sources, &self.date, |_| true)
                .map_err(|e| e.to_string())
        })());
    }
    fn refresh_preview(&mut self) {
        self.browser.invalidate();
        if self.book_preview.is_some() {
            self.refresh_book();
        }
        self.desk.preview_pending = true;
        self.layout_at = Instant::now();
        self.search.refresh_marker();
    }
    fn select(&mut self, i: Option<usize>) {
        self.current = i;
        self.desk.proposed = None;
        self.desk.preview_pending = false;
        self.desk.preview_error = None;
        self.preview = None;
        self.view.clear();
        self.sync.reset_document();
        self.layout_at = Instant::now() + Duration::from_millis(70);
    }
    fn filter(&mut self) {
        if matches!(self.filter, Filter::Stage(_) | Filter::Changed)
            && !self.library.entries.iter().any(|e| e.fields.managed())
        {
            self.filter = Filter::All;
        }
        if self.search.open && !self.query.is_empty() {
            self.rebuild_search();
            return;
        }
        let query = self.query.to_lowercase();
        self.matches = self
            .library
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                self.folder.as_deref().is_none_or(|p| p == e.folder())
                    && self.filter.accepts(e, &self.day)
                    && e.matches(&query)
            })
            .map(|(i, _)| i)
            .collect();
        self.sort();
        let visible: BTreeSet<_> = self.visible.iter().copied().collect();
        self.marked.retain(|i| visible.contains(i));
        if self.current.is_none_or(|i| !self.visible.contains(&i)) {
            self.select(self.visible.first().copied());
        }
        self.reveal = true;
    }
    fn sort(&mut self) {
        let mut indices = std::mem::take(&mut self.matches);
        self.sort_indices(&mut indices);
        self.matches = indices;
        self.visible = self
            .matches
            .iter()
            .copied()
            .filter(|&i| self.in_branch(i))
            .collect();
        self.reveal = true;
    }
    fn in_branch(&self, index: usize) -> bool {
        let e = &self.library.entries[index];
        self.category.as_deref().is_none_or(|path| {
            if path.is_empty() {
                e.category().is_none()
            } else {
                e.category().is_some_and(|p| categories::below(p, path))
            }
        }) && self
            .desk
            .folder
            .as_deref()
            .is_none_or(|folder| e.folder().starts_with(folder))
    }
    fn sort_indices(&self, indices: &mut [usize]) {
        self.sort_by(indices, self.order)
    }
    fn sort_by(&self, indices: &mut [usize], order: Sort) {
        let entries = &self.library.entries;
        if order == Sort::Reading {
            self.library.reading_order(indices);
            return;
        }
        indices.sort_by_cached_key(|&i| {
            let e = &entries[i];
            let text = match order {
                Sort::Path | Sort::Reading => "",
                Sort::Title => &e.title,
                Sort::Number => &e.fields.number,
                Sort::Category => e.category().unwrap_or(""),
                Sort::Owner => &e.fields.owner,
                Sort::ValidFrom => &e.fields.valid_from,
                Sort::Review => &e.fields.review_date,
            };
            (text.is_empty(), text.to_lowercase(), i)
        });
    }
    fn step(&mut self, next: bool) {
        if self.search.open && !self.query.is_empty() {
            self.step_hit(next);
            return;
        }
        if let Some(pos) = self.visible.iter().position(|i| Some(*i) == self.current) {
            let n = self.visible.len();
            self.select(Some(
                self.visible[if next {
                    (pos + 1) % n
                } else {
                    (pos + n - 1) % n
                }],
            ));
            self.reveal = true;
        }
    }
    fn busy(&self) -> bool {
        self.job.is_some() || self.panel.is_some() || self.drafts.prompt.is_some()
    }
    fn editing_properties(&self) -> bool {
        !self.settings_over_form
            && matches!(self.panel, Some(Panel::Properties(_)))
            && self.job.is_none()
            && self.drafts.prompt.is_none()
    }

    fn action(&mut self, ctx: &Context, action: Action) {
        use Action::*;
        if matches!(action, Cut | Copy | Paste | SelectAll | Undo | Redo) {
            dispatch_edit(ctx, action);
            return;
        }
        if self.busy() {
            if action == Preferences
                && self.job.is_none()
                && self.drafts.prompt.is_none()
                && matches!(
                    self.panel,
                    Some(Panel::Properties(_) | Panel::Task(..) | Panel::Project(_))
                )
            {
                ctx.memory_mut(|m| m.stop_text_input());
                self.settings_over_form = true;
            }
            return;
        }
        if !matches!(action, FindNext | FindPrevious) {
            ctx.memory_mut(|m| m.stop_text_input());
        }
        match action {
            Diagnostics if self.root.is_some() => {
                if self.active_view() != ui::View::Book {
                    self.switch_view(ui::View::Document);
                }
                self.warnings.open = !self.warnings.open;
            }
            New => self.panel = Some(Panel::NewProject(Default::default(), String::new())),
            native::STUDIO_NEW_FOLDER => {
                self.panel = Some(Panel::NewFolder(String::new(), String::new()))
            }
            native::STUDIO_LIBRARY => self.close_project(),
            native::STUDIO_PROJECT_FROM_FOLDER => {
                if let Some(root) = native::existing_folder() {
                    self.import_folder(ctx, root)
                }
            }
            Open => {
                if let Some(path) = native::existing_folder() {
                    self.open(ctx, path)
                }
            }
            Find if self.root.is_none() => self.recent.focus_search = true,
            Find => {
                self.switch_view(ui::View::Document);
                self.desk.navigation = true;
                if ctx.content_rect().width() < 990. {
                    self.desk.properties = Some(false);
                }
                self.focus_search = true;
            }
            FindNext | FindPrevious => {
                self.switch_view(ui::View::Document);
                self.step(action == FindNext);
            }
            Preferences => self.panel = Some(Panel::Settings),
            About => {
                self.panel = Some(Panel::About(about::About::new(
                    PRODUCT,
                    env!("CARGO_PKG_VERSION"),
                    env!("CARGO_PKG_DESCRIPTION"),
                )))
            }
            native::STUDIO_HISTORY => self.open_history(false),
            Help => self.panel = Some(Panel::help()),
            Example => {
                if let Some(parent) = native::batch_folder() {
                    match library::examples(&parent) {
                        Ok(path) => self.open(ctx, path),
                        Err(e) => self.notice = e.to_string(),
                    }
                }
            }
            BatchUpdate | BatchExport => {
                self.batch = Some(Library::default());
                self.panel = Some(Panel::Pick(action == BatchExport))
            }
            native::STUDIO_UPDATE if self.root.is_some() => {
                self.switch_view(ui::View::Document);
                self.desk.properties = Some(true);
            }
            native::STUDIO_EXPORT_SELECTION if !self.selection_indices().is_empty() => {
                self.panel = Some(Panel::export(self.library.project.as_deref()))
            }
            native::STUDIO_PUBLISH if !self.selection_indices().is_empty() => {
                let all_drafts = self
                    .target_entries()
                    .iter()
                    .all(|e| !e.fields.managed() || e.fields.status == Stage::Draft);
                self.panel = Some(Panel::Publish {
                    drafts: all_drafts,
                    pattern: "{filename}".into(),
                    format: Default::default(),
                })
            }
            Print | Export | ExportArchive | ExportPress => {
                if let Some(entry) = self.selected() {
                    let result = export(&entry.source, action);
                    match result {
                        Ok(Some(message)) => self.notice = message,
                        Ok(None) => (),
                        Err(e) => self.notice = e.to_string(),
                    }
                }
            }
            _ => (),
        }
        ctx.request_repaint();
    }

    fn frame(&mut self, root: &mut eframe::egui::Ui) {
        let ctx = &root.ctx().clone();
        if self.window.closing {
            return;
        }
        self.poll(ctx);
        self.resume_properties(ctx);
        self.live.project(self.root.as_deref(),||serde_json::json!({
            "selected":self.current.and_then(|i|self.library.entries.get(i)).map(|e|&e.source.relative),
            "marked":self.marked.iter().filter_map(|i|self.library.entries.get(*i).map(|e|&e.source.relative)).collect::<Vec<_>>(),
            "documents":self.library.entries.len()
        }));
        self.poll_images(ctx);
        if !self.busy() && self.drafts.dirty() {
            self.drafts.prompt = Some(drafts::Prompt::Resume);
        }
        if !self.busy() {
            self.batch = None;
        }
        let (actions, close) = self
            .window
            .actions(root, self.busy(), true, false, [false; 3]);
        let quit = close && self.job.is_none();
        if close
            && let Some(job) = &mut self.job
            && native::confirm_stop_job(job.title)
        {
            job.cancel();
        }
        for action in actions {
            self.action(ctx, action)
        }
        let dropped = ctx.input_mut(|input| {
            if input.raw.dropped_files.len() > 1 || matches!(self.panel, Some(Panel::Pick(_))) {
                std::mem::take(&mut input.raw.dropped_files)
                    .into_iter()
                    .map(|f| f.path().to_owned())
                    .collect::<Vec<_>>()
            } else {
                vec![]
            }
        });
        if !dropped.is_empty() && (!self.busy() || matches!(self.panel, Some(Panel::Pick(_)))) {
            let export = matches!(self.panel, Some(Panel::Pick(true)));
            self.panel = None;
            self.begin(ctx, Work::Collect(dropped, export));
        }
        if let Some(path) = self.window.next_file(ctx, self.busy()) {
            self.open(ctx, path)
        }
        let focused = ctx.input(|i| i.focused);
        self.check_workspace(ctx, focused);
        if self.root.is_none()
            && !self.busy()
            && self
                .recent
                .update(ctx, &mut self.preferences, focused && !self.was_focused)
        {
            self.save_preferences();
        }
        self.was_focused = focused;
        if !self.busy() {
            if Instant::now() >= self.check_day {
                let day = native::local_date();
                if self.day != day {
                    self.day = day;
                    self.date = paper::today();
                    self.refresh_preview();
                    if self.filter == Filter::Due {
                        self.filter()
                    }
                }
                self.check_day = Instant::now() + Duration::from_secs(60);
            }
            if self.root.is_some() {
                ctx.request_repaint_after(self.check_day.saturating_duration_since(Instant::now()));
            }
            self.keys(ctx);
        }
        if self.busy() && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Comma)) {
            self.action(ctx, Action::Preferences);
        }
        if !self.settings_over_form {
            self.form_history(ctx);
        }
        self.workspace(root);
        self.dialog(ctx);
        // The first edit may arrive in the same frame as the close request.
        if quit && !self.window.closing && self.job.is_none() {
            self.request_form_quit(ctx);
        }
        self.window.cancel_close(ctx);
        if self.window.closing {
            return;
        }
        if let Some(notice) = ark_desktop::cover::folio::studio_notice(ctx) {
            self.notice = notice;
        }
        self.drafts.retry(ctx);
        if !self.busy() {
            self.batch = None;
        }
        let name = self
            .root
            .as_deref()
            .map(|root| recent::name(root, self.library.project.as_deref()))
            .unwrap_or(tr("Library", "Bibliotek").into());
        self.window.finish(ctx, &name, self.has_form_changes());
    }

    fn keys(&mut self, ctx: &Context) {
        if ctx.input(|i| i.modifiers.alt) {
            return;
        }
        if ctx.input_mut(|i| {
            i.consume_key(Modifiers::COMMAND, Key::R) || i.consume_key(Modifiers::NONE, Key::F5)
        }) {
            self.refresh(ctx);
            return;
        }
        if self.active_view() != ui::View::Document {
            return;
        }
        if !ctx.egui_wants_keyboard_input() || ctx.memory(|m| m.has_focus(ui::search_id())) {
            if self.search.open && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                self.close_search();
                ctx.memory_mut(|m| m.surrender_focus(ui::search_id()));
                return;
            }
            for (key, next) in [(Key::ArrowDown, true), (Key::ArrowUp, false)] {
                if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key)) {
                    self.step(next)
                }
            }
        }
    }
}

impl eframe::App for Studio {
    fn clear_color(&self, visuals: &eframe::egui::Visuals) -> [f32; 4] {
        visuals.panel_fill.to_normalized_gamma_f32()
    }

    fn ui(&mut self, root: &mut eframe::egui::Ui, _: &mut eframe::Frame) {
        self.frame(root)
    }
}

fn export(source: &Source, action: Action) -> io::Result<Option<String>> {
    let preview = Preview::load(source, &paper::today())?;
    if !preview.issues.is_empty()
        && !native::confirm_output(
            tr("Check the preview", "Sjekk forhåndsvisningen"),
            &tr_format!(
                "{}\n\nContinue with these issues visible?",
                "{}\n\nFortsette med disse synlige problemene?",
                preview.problems()
            ),
        )
    {
        return Ok(None);
    }
    if action == Action::Print {
        source.verify()?;
        native::print_paper(&preview.paper).map_err(io::Error::other)?;
        return Ok(None);
    }
    let Some(profile) = ark_desktop::pdf::Format::for_action(action).resolve()? else {
        return Ok(None);
    };
    let title = source.path.with_extension("pdf");
    let Some(path) = native::save_panel(&title.file_name().unwrap().to_string_lossy(), true) else {
        return Ok(None);
    };
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
        || ark_desktop::file_io::same_path(&source.path, &path)
    {
        return Err(io::Error::other(tr(
            "Choose a separate .pdf file.",
            "Velg en egen .pdf-fil.",
        )));
    }
    let expected = ark_desktop::file_io::destination(&path)?;
    let output = preview.paper.prepare_pdf(profile)?;
    if !output.confirm() {
        return Ok(None);
    }
    source.verify()?;
    ark_desktop::file_io::write_checked(&path, &output.bytes, expected.as_ref())?;
    Ok(Some(tr_format!(
        "Exported {}",
        "Eksporterte {}",
        path.display()
    )))
}

#[cfg(test)]
mod tests;
