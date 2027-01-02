//! Notebook editing, calculation and output.
use crate::locale::{pick as tr, tr_format};
pub(crate) mod assistant;
pub(crate) use ark_desktop::calculations::{engine, notebook};
use engine::units;
mod preview;
mod references;
mod session;
mod tools;
mod ui;
mod visual;

use crate::preview::{PageView, PreviewMovement, ScrollSync};
use crate::{Action, autosave::Autosave, chrome, native, writing};
use eframe::egui::{self, Context, Id, text_edit::TextEditState};
use notebook::Line;
use preview::Preview;
use session::{Note, Preferences};
use std::{
    io,
    path::PathBuf,
    time::{Duration, Instant},
};
use tools::Tool;

#[derive(Clone, Copy, PartialEq)]
enum Dialog {
    Visual,
    Columns,
    Settings,
    NotebookDefaults,
    Help(bool),
}

#[derive(Default)]
struct Summary {
    calculations: usize,
    errors: Vec<usize>,
}

impl Summary {
    fn from_rows(rows: &[Line]) -> Self {
        let mut summary = Self::default();
        for (i, row) in rows.iter().enumerate() {
            summary.calculations += usize::from(row.calculation());
            if !row.problem.is_empty() {
                summary.errors.push(i);
            }
        }
        summary
    }
}

pub(crate) struct Workspace {
    live: ark_desktop::mcp::live::Live,
    note: Note,
    history: crate::history::History<notebook::Layout>,
    pub request: Option<Action>,
    layout_panel: crate::page_layout::PanelState,
    pending_rename: Option<(u64, references::Edit)>,
    rows: Vec<Line>,
    summary: Summary,
    revision: u64,
    prefs: Preferences,
    settings_path: Option<PathBuf>,
    saved_preferences: crate::preferences::Snapshot,
    autosave: Autosave,
    watch: crate::desktop::FileWatch,
    message: Option<String>,
    preview: Option<Preview>,
    render: Option<Instant>,
    recent: ark_desktop::recent::Recent,
    pdf_only: bool,
    tools_open: bool,
    pub split: bool,
    pub panel: bool,
    pub suggestions: bool,
    view: PageView,
    scroll_sync: ScrollSync,
    find: writing::Find,
    reveal: Option<usize>,
    visual: Option<visual::Editor>,
    preferences_error: Option<String>,
    navigator_mode: visual::NavigatorMode,
    search_names: String,
    dialog: Option<Dialog>,
    settings_focus: writing::SettingsFocus,
    conversion: [String; 3],
    headings: notebook::Fields,
    local: bool,
    other_names: notebook::Fields,
    reset_names: [bool; 2],
    errors: ark_desktop::diagnostics::Panel,
}

pub(crate) fn editor_id() -> Id {
    Id::unique("tall-source")
}
impl Workspace {
    pub fn new(base: Option<PathBuf>) -> Self {
        let mut prefs = Preferences::default();
        let mut settings_path = None;
        let mut message = None;
        if let Some(base) = &base {
            let path = base.join("Settings.json");
            match crate::preferences::load::<Preferences>(base) {
                Ok(p) if p.layout.valid() => prefs = p,
                Ok(_) => {
                    message = Some(
                        tr(
                            "Invalid notebook settings. Using defaults.",
                            "Ugyldige innstillinger for notatbok. Bruker standardverdier.",
                        )
                        .into(),
                    )
                }
                Err(e) => {
                    message = Some(tr_format!(
                        "Could not read settings. {e}",
                        "Kunne ikke lese innstillingene. {e}"
                    ))
                }
            }
            settings_path = Some(path);
        }
        prefs.locale.install();
        let (autosave, result) = Autosave::open(base.as_deref(), Note::restore);
        let restored = match result {
            Ok(Some(note)) => {
                message = Some(
                    tr(
                        "Recovered an unsaved notebook. Save it before continuing.",
                        "Gjenopprettet en ulagret notatbok. Lagre før du fortsetter.",
                    )
                    .into(),
                );
                Some(note)
            }
            Ok(None) => None,
            Err(e) => {
                message = Some(tr_format!(
                    "Could not start recovery. {e}",
                    "Kunne ikke starte gjenoppretting. {e}"
                ));
                None
            }
        };
        let note = restored.unwrap_or_else(|| Note::new(prefs.layout.clone(), !prefs.blank));
        let rows = notebook::calculate(&note.text, note.layout.digits);
        Self {
            live: Default::default(),
            request: None,
            layout_panel: Default::default(),
            history: crate::history::History::new(&note.text, note.layout.clone()),
            note,
            summary: Summary::from_rows(&rows),
            pending_rename: None,
            rows,
            revision: 0,
            scroll_sync: ScrollSync::new(prefs.scroll_sync_paused),
            saved_preferences: crate::preferences::Snapshot::new(&prefs),
            prefs,
            settings_path,
            autosave,
            watch: Default::default(),
            message,
            preview: None,
            render: Some(Instant::now()),
            recent: ark_desktop::recent::Recent::new(base.as_deref()),
            pdf_only: false,
            tools_open: true,
            split: true,
            panel: false,
            view: PageView::new("tall-pages"),
            suggestions: false,
            find: Default::default(),
            reveal: None,
            visual: None,
            preferences_error: None,
            navigator_mode: Default::default(),
            search_names: String::new(),
            dialog: None,
            settings_focus: Default::default(),
            conversion: ["10", "km", "mi"].map(String::from),
            headings: notebook::default_columns(),
            local: false,
            other_names: notebook::default_columns(),
            reset_names: [false; 2],
            errors: Default::default(),
        }
    }
    pub fn title(&self) -> String {
        self.note.title()
    }
    pub fn dirty(&self) -> bool {
        self.note.dirty()
    }
    pub fn path(&self) -> Option<&std::path::Path> {
        self.note.path.as_deref()
    }
    pub fn modal(&self) -> bool {
        self.dialog.is_some()
    }
    pub fn theme(&self, ctx: &Context) {
        self.prefs.theme.apply(ctx);
    }
    fn editing_preferences(&self) -> bool {
        matches!(
            self.dialog,
            Some(Dialog::Settings | Dialog::NotebookDefaults)
        )
    }
    fn preferences_changed(&mut self, ctx: &Context) {
        self.theme(ctx);
        if let Some(path) = &self.settings_path {
            self.preferences_error = self
                .saved_preferences
                .save(path, &self.prefs)
                .err()
                .map(|e| e.to_string());
            if !self.editing_preferences() && self.preferences_error.is_some() {
                self.message.clone_from(&self.preferences_error);
            }
        }
    }
    fn select(&mut self, ctx: &Context, range: std::ops::Range<usize>) {
        self.set_selection(ctx, range);
        ctx.memory_mut(|m| m.request_focus(editor_id()));
    }
    fn set_selection(&mut self, ctx: &Context, range: std::ops::Range<usize>) {
        let mut state = TextEditState::load(ctx, editor_id()).unwrap_or_default();
        self.reveal = Some(range.start);
        writing::set_selection(&mut state, range);
        state.store(ctx, editor_id());
        ctx.request_repaint();
    }
    fn select_line(&mut self, ctx: &Context, index: usize) {
        let Some(row) = self.rows.get(index) else {
            return;
        };
        let at = row.source_start;
        let end = self.rows.get(index + 1).map_or_else(
            || self.note.text.chars().count(),
            |next| next.source_start - 1,
        );
        self.select(ctx, at..end);
    }
    fn changed(&mut self, ctx: &Context) {
        self.revision += 1;
        self.scroll_sync
            .editor_moved(Self::caret(ctx), PreviewMovement::Reveal);
        let had_errors = !self.summary.errors.is_empty();
        self.rows = notebook::calculate(&self.note.text, self.note.layout.digits);
        self.summary = Summary::from_rows(&self.rows);
        if self.find.open {
            self.find.ensure_current(&self.note.text, self.revision);
        }
        self.layout_changed(ctx);
        if !had_errors && !self.summary.errors.is_empty() {
            self.render = Some(Instant::now());
        }
    }
    fn layout_changed(&mut self, ctx: &Context) {
        self.history
            .command(&self.note.text, self.note.layout.clone());
        self.autosave.schedule(self.prefs.auto_save, &self.note);
        self.render
            .get_or_insert_with(|| Instant::now() + Duration::from_millis(150));
        ctx.request_repaint();
    }
    fn insert(&mut self, ctx: &Context, tool: Tool, reference: &str) {
        writing::edit_with_undo(ctx, editor_id(), &mut self.note.text, |text, range| {
            tools::edit(text, range, tool, reference)
        });
        ctx.memory_mut(|m| m.request_focus(editor_id()));
        self.changed(ctx);
    }
    pub fn save_suggestion(&self) -> (String, Option<PathBuf>) {
        if let Some(path) = self.path() {
            let title = PathBuf::from(self.title()).with_extension("solve");
            return (
                title.to_string_lossy().into_owned(),
                path.parent().map(ToOwned::to_owned),
            );
        }
        let folder = self
            .prefs
            .default_folder
            .as_ref()
            .filter(|p| p.is_absolute() && p.is_dir())
            .cloned();
        let mode = self.prefs.suggested_name;
        if mode == crate::preferences::SuggestedName::Untitled {
            return (self.title(), folder);
        }
        let heading = self
            .rows
            .iter()
            .find(|row| matches!(row.kind, "title" | "section") && !row.label.trim().is_empty())
            .map_or("", |row| row.label.as_str());
        let date = self.prefs.locale.format().filename(&native::local_date());
        (mode.filename(heading, &date, "solve"), folder)
    }
    fn save_path(&self, copy: bool) -> Option<PathBuf> {
        if !copy && let Some(path) = self.path() {
            return Some(path.to_owned());
        }
        let (name, directory) = self.save_suggestion();
        native::save_panel_in(&name, false, directory.as_deref())
    }
    pub fn save_interactive(
        &mut self,
        ctx: &Context,
        copy: bool,
        requested: Option<PathBuf>,
    ) -> io::Result<bool> {
        let Some(path) = requested.or_else(|| self.save_path(copy)) else {
            return Ok(false);
        };
        if self
            .path()
            .is_some_and(|original| crate::file_io::same_path(original, &path))
            && self.note.changed_on_disk()
        {
            return self.resolve_file_change(ctx);
        }
        self.save(false, Some(path))
    }

    pub fn reopen(&mut self, ctx: &Context) -> io::Result<()> {
        if self.note.changed_on_disk() {
            self.resolve_file_change(ctx)?;
        }
        Ok(())
    }

    fn resolve_file_change(&mut self, ctx: &Context) -> io::Result<bool> {
        use native::ExternalChoice;
        let Some(path) = self.note.path.clone() else {
            return Ok(false);
        };
        let result = match native::confirm_file_change(
            &path,
            self.note.original_revision(),
            self.dirty(),
            &self.note.layout.encode(&self.note.text),
        )? {
            ExternalChoice::Cancel => return Ok(false),
            ExternalChoice::Relink(new) => {
                self.note.path = Some(new);
                self.invalidate_preview();
                self.watch.reset();
                self.autosave.schedule(self.prefs.auto_save, &self.note);
                self.autosave.checkpoint(ctx, true, &self.note);
                return Ok(false);
            }
            ExternalChoice::Reload(expected) => {
                let note = Note::open(&path)?;
                if note.original_revision() != Some(&expected) {
                    return Err(crate::file_io::changed());
                }
                self.install(ctx, note)?;
                return Ok(false);
            }
            ExternalChoice::Copy(copy) => self.note.commit(copy.path, copy.expected.as_ref()),
            ExternalChoice::Overwrite(expected) => self.note.commit(path, Some(&expected)),
        };
        self.finish_save(result, true)
    }

    pub fn save(&mut self, copy: bool, requested: Option<PathBuf>) -> io::Result<bool> {
        let path = requested.or_else(|| self.save_path(copy));
        let Some(path) = path else { return Ok(false) };
        let old_title = self.note.title();
        let result = self.note.save(&path);
        self.finish_save(result, old_title != self.note.title())
    }

    fn finish_save(&mut self, result: io::Result<()>, refresh: bool) -> io::Result<bool> {
        if let Err(error) = result {
            self.autosave.failed(&error);
            return Err(error);
        }
        if refresh {
            self.invalidate_preview();
        }
        self.watch.reset();
        self.recent.remember(self.note.path.as_deref());
        self.history.boundary();
        self.autosave.saved();
        Ok(true)
    }
    pub fn clear_draft(&mut self) -> io::Result<()> {
        self.autosave.clear()
    }
    pub fn replace(
        &mut self,
        ctx: &Context,
        path: Option<&std::path::Path>,
        example: bool,
    ) -> io::Result<()> {
        let note = match path {
            Some(path) => Note::open(path)?,
            None => Note::new(self.prefs.layout.clone(), example),
        };
        self.install(ctx, note)
    }

    fn install(&mut self, ctx: &Context, note: Note) -> io::Result<()> {
        self.clear_draft()?;
        self.live = Default::default();
        self.history = crate::history::History::new(&note.text, note.layout.clone());
        let reload = note.path.is_some() && note.path == self.note.path;
        let state = if reload {
            self.view.clear();
            writing::reloaded_state(ctx, editor_id(), &self.note.text, &note.text)
        } else {
            self.errors = Default::default();
            self.find = Default::default();
            self.search_names.clear();
            self.navigator_mode = Default::default();
            self.view = PageView::new("tall-pages");
            self.scroll_sync.reset_document();
            let mut state = TextEditState::default();
            writing::set_selection(&mut state, 0..0);
            state
        };
        if note.path.is_none() || note.text.trim().is_empty() {
            self.pdf_only = false;
        }
        self.note = note;
        self.recent.remember(self.note.path.as_deref());
        self.preview = None;
        self.watch.reset();
        self.message = None;
        state.store(ctx, editor_id());
        self.reveal = (!reload).then_some(0);
        self.changed(ctx);
        self.render = Some(Instant::now());
        Ok(())
    }
    pub fn export(
        &mut self,
        ctx: &Context,
        action: Action,
        confirm: impl FnOnce(&str, &str) -> bool,
    ) -> io::Result<()> {
        if matches!(
            action,
            Action::Export
                | Action::ExportArchive
                | Action::ExportPress
                | Action::ExportDocx
                | Action::ExportMarkdown
        ) && self.note.text.trim().is_empty()
            && !self.note.layout.page.title_page.enabled
        {
            return Err(io::Error::other(tr(
                "Add content before exporting.",
                "Legg til innhold før eksport.",
            )));
        }
        if !self.summary.errors.is_empty() {
            let title = match self.summary.errors.len() {
                1 => tr("1 line has an error", "1 linje har feil").to_owned(),
                count => tr_format!("{count} lines have errors", "{count} linjer har feil"),
            };
            let details = ark_desktop::export::summary(self.summary.errors.iter().map(|&i| {
                tr_format!("Line {} · {}", "Linje {} · {}", i + 1, self.rows[i].problem)
            }));
            let message = tr_format!(
                "{details}\n\nResults with errors will appear as “—”. Continue?",
                "{details}\n\nResultater med feil vises som «—». Fortsette?"
            );
            if !confirm(&title, &message) {
                return Ok(());
            }
        }
        if action == Action::CopyMarkdown {
            ctx.copy_text(notebook::export(&self.rows, &self.note.layout));
            return Ok(());
        }
        if action == Action::Print {
            return native::print_paper(self.output()).map_err(io::Error::other);
        }
        ctx.stop_dragging();
        let protected = self.note.path.clone();
        let directory = protected.as_deref().and_then(std::path::Path::parent);
        let name = self.note.title();
        let extension = match action {
            Action::ExportDocx => "docx",
            Action::ExportMarkdown => "md",
            _ => "pdf",
        };
        let title = PathBuf::from(&name).with_extension(extension);
        let title = title.to_string_lossy();
        if extension == "pdf" {
            let Some(profile) = ark_desktop::pdf::Format::for_action(action).resolve()? else {
                return Ok(());
            };
            let Some(path) = native::save_panel_in(&title, true, directory) else {
                return Ok(());
            };
            let target = native::SaveTarget::inspect(path)?;
            let output = self.output().prepare_pdf(profile)?;
            if output.confirm() {
                target.write_export(
                    "pdf",
                    protected.as_deref().into_iter(),
                    || Ok(output.bytes),
                )?;
            }
            return Ok(());
        }
        let destination = if action == Action::ExportDocx {
            native::docx_panel(&title, directory)
        } else {
            native::markdown_panel(&title, directory)
        };
        let Some(path) = destination else {
            return Ok(());
        };
        native::export_to(
            native::SaveTarget::inspect(path)?,
            extension,
            protected.as_deref().into_iter(),
            || {
                if action == Action::ExportDocx {
                    crate::calculations::word(&self.rows, &self.note.layout, &name)
                } else {
                    Ok(notebook::export(&self.rows, &self.note.layout).into_bytes())
                }
            },
        )
    }
    pub fn invalidate_preview(&mut self) {
        self.render = Some(Instant::now());
    }
    fn output(&mut self) -> &crate::paper::Paper {
        if self.render.is_some() || self.preview.is_none() {
            self.compose();
        }
        &self.preview.as_ref().unwrap().paper
    }
    fn compose(&mut self) {
        self.render = None;
        self.view.clear();
        self.scroll_sync
            .layout_rebuilt(self.note.layout.page.title_page.enabled);
        self.preview = Some(Preview::compose(
            &self.rows,
            &self.note.layout,
            &self.note.title(),
        ));
    }
    pub fn act(&mut self, ctx: &Context, action: Action) {
        use Action::*;
        match action {
            CopyResult => {
                if let Some((i, r)) = self.nearest_result(ctx) {
                    if r.problem.is_empty() {
                        ctx.copy_text(r.result.clone());
                    } else {
                        self.select_line(ctx, i);
                    }
                }
            }
            Suggestions => {
                self.pdf_only = false;
                self.find.open = false;
                self.suggestions = !self.suggestions;
                ctx.input_mut(|i| {
                    i.consume_key(eframe::egui::Modifiers::NONE, eframe::egui::Key::F2)
                });
                ctx.memory_mut(|m| m.request_focus(editor_id()));
            }
            Find | Replace => {
                self.find.replace = action == Replace;
                self.pdf_only = false;
                self.find.open = true;
                self.find.focus = true;
                self.find.ensure_current(&self.note.text, self.revision);
            }
            FindPrevious | FindNext => {
                self.pdf_only = false;
                self.find.ensure_current(&self.note.text, self.revision);
                let previous = action == FindPrevious;
                if let Some(m) = self.find.next(previous) {
                    let range = m.chars.clone();
                    if self.find.open {
                        self.set_selection(ctx, range);
                    } else {
                        self.select(ctx, range);
                    }
                }
            }
            Split | Markdown => {
                self.pdf_only = false;
                self.split = action == Split;
            }
            Diagnostics => self.errors.open = !self.errors.open,
            PageLayout | Export => {
                if !self.panel {
                    self.layout_panel.cancel_slider_drafts();
                }
                self.panel = action == Export || !self.panel;
            }
            Preferences | Help | MarkdownGuide => {
                self.dialog = Some(if action == Preferences {
                    self.settings_focus.pause(ctx, editor_id(), self.revision);
                    self.panel = false;
                    Dialog::Settings
                } else {
                    ctx.memory_mut(|m| m.stop_text_input());
                    Dialog::Help(action == MarkdownGuide)
                });
            }
            _ => return,
        }
        ctx.request_repaint();
    }
    fn current_row(&self, ctx: &Context) -> usize {
        let caret = Self::caret(ctx);
        self.rows
            .partition_point(|row| row.source_start <= caret)
            .saturating_sub(1)
    }
    fn nearest_result(&self, ctx: &Context) -> Option<(usize, &Line)> {
        let line = self.current_row(ctx);
        self.rows
            .iter()
            .enumerate()
            .take(line + 1)
            .rfind(|(_, r)| r.calculation())
    }
    fn caret(ctx: &Context) -> usize {
        TextEditState::load(ctx, editor_id())
            .and_then(|s| s.cursor.char_range())
            .map_or(0, |r| r.primary.index.0)
    }
}
impl Workspace {
    pub fn checkpoint(&mut self, ctx: &Context) {
        self.autosave.checkpoint(ctx, true, &self.note);
    }

    pub fn autosave(&mut self, ctx: &Context) -> Result<(), String> {
        self.autosave
            .tick(ctx, self.prefs.auto_save, &mut self.note)
            .map_err(|e| e.to_string())
    }
    pub fn update(&mut self, root: &mut eframe::egui::Ui) {
        let ctx = &root.ctx().clone();
        if self.dialog.is_none() {
            self.settings_focus.resume(ctx, editor_id(), self.revision);
            if let Some(next) =
                self.live
                    .editor(ctx, self.note.path.as_deref(), editor_id(), &self.note.text)
            {
                self.note.text = next;
                self.changed(ctx);
            }
            if let Some(layout) = self.history.input(ctx, editor_id(), &mut self.note.text) {
                self.note.layout = layout;
                self.reveal = Some(Self::caret(ctx));
                self.changed(ctx);
            }
            self.input(ctx);
        }
        self.watch.update(
            ctx,
            self.note.path.as_deref(),
            self.note.original_revision(),
        );
        let settings = self.editing_preferences().then(|| self.prefs.clone());
        let outline = self.prefs.outline;
        let blank = self.prefs.blank;
        let auto_save = self.prefs.auto_save;
        self.workspace(root);
        if settings
            .as_ref()
            .is_some_and(|s| s.locale != self.prefs.locale)
        {
            self.prefs.locale.install();
            if !self.summary.errors.is_empty() {
                self.rows = notebook::calculate(&self.note.text, self.note.layout.digits);
                self.summary = Summary::from_rows(&self.rows);
            }
            self.invalidate_preview();
            ctx.request_repaint();
        }
        if auto_save != self.prefs.auto_save {
            self.autosave.set_enabled(self.prefs.auto_save, &self.note);
            ctx.request_repaint();
        }
        if outline != self.prefs.outline
            || blank != self.prefs.blank
            || auto_save != self.prefs.auto_save
            || settings.as_ref().is_some_and(|p| p != &self.prefs)
            || self.prefs.scroll_sync_paused != self.scroll_sync.paused
        {
            self.prefs.scroll_sync_paused = self.scroll_sync.paused;
            self.preferences_changed(ctx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::OutputCommand;

    fn click_control(
        app: &mut Workspace,
        label: &str,
        frame: impl Fn(&mut Workspace, Vec<egui::Event>) -> egui::FullOutput,
    ) -> Vec<OutputCommand> {
        frame(app, vec![]);
        let output = frame(app, vec![]);
        let pos = output
            .shapes
            .iter()
            .rev()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("Missing {label}"));
        let mut send = |pressed| {
            frame(
                app,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
            )
        };
        send(true);
        send(false).platform_output.commands
    }

    #[test]
    fn layout_panel_edits_new_notebook_defaults_without_changing_the_open_notebook() {
        use crate::document::{DocumentStyle, PaperSize};
        use std::fs;

        let ctx = Context::default();
        chrome::install(&ctx, false);
        let root = std::env::temp_dir().join(format!("solve-defaults-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let path = root.join("Settings.json");
        let mut app = Workspace::new(Some(root.clone()));
        app.replace(&ctx, None, true).unwrap();
        app.compose();
        let layout = app.note.layout.clone();
        let export = notebook::export(&app.rows, &layout);
        let revision = app.revision;
        app.act(&ctx, Action::PageLayout);
        let click = |app: &mut Workspace, label: &str| {
            click_control(app, label, |app, events| {
                ark_desktop::desktop::test_frame(
                    &ctx,
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(820., 610.),
                        )),
                        events,
                        ..Default::default()
                    },
                    |root| app.update(root),
                )
            })
        };
        click(&mut app, "Document Style");
        click(&mut app, "Defaults for new notebooks…");
        assert!(app.dialog == Some(Dialog::NotebookDefaults));
        fs::create_dir(&path).unwrap();
        click(&mut app, "Landscape");
        assert!(app.preferences_error.is_some());
        fs::remove_dir(&path).unwrap();
        click(&mut app, "Retry");
        assert!(app.preferences_error.is_none() && path.is_file());
        for label in [
            "Contemporary",
            "Editorial",
            "A4",
            "A5",
            "2",
            "0",
            "Show calculations",
            "Done",
        ] {
            click(&mut app, label);
        }
        assert!(app.dialog.is_none() && app.panel);
        assert_eq!(app.note.layout, layout);
        assert_eq!(app.revision, revision);
        assert_eq!(notebook::export(&app.rows, &app.note.layout), export);
        assert!(!app.dirty());
        let defaults = app.prefs.layout.clone();
        assert_eq!(defaults.page.style_id(), DocumentStyle::Editorial);
        assert_eq!(defaults.page.layout.paper, PaperSize::A5);
        assert!(defaults.page.layout.landscape);
        assert_eq!(defaults.digits, Some(0));
        assert!(!defaults.formulas);
        app.replace(&ctx, None, false).unwrap();
        assert_eq!(app.note.layout, defaults);
        drop(app);
        let app = Workspace::new(Some(root.clone()));
        assert_eq!(app.note.layout, defaults);
        drop(app);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn error_panel_jumps_from_pdf_copies_and_tracks_corrections() {
        let ctx = Context::default();
        chrome::install(&ctx, true);
        let mut app = Workspace::new(None);
        let source = "# Blåbær 🫐\nPrice = 2**8\nCost = Price * 2";
        app.note.text = source.into();
        app.changed(&ctx);
        app.pdf_only = true;
        let frame = |app: &mut Workspace, events| {
            ark_desktop::desktop::test_frame(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(730., 490.),
                    )),
                    events,
                    ..Default::default()
                },
                |root| app.workspace(root),
            )
        };
        let click = |app: &mut Workspace, label: &str| click_control(app, label, frame);
        let first = format!("Line 2 · {}", app.rows[1].problem);
        let second = format!("Line 3 · {}", app.rows[2].problem);
        click(&mut app, "2 errors");
        assert!(app.errors.open);
        click(&mut app, "Line 3");
        assert!(!app.pdf_only && app.errors.open);
        assert_eq!(app.current_row(&ctx), 2);
        click(&mut app, &first);
        assert_eq!(app.current_row(&ctx), 1);
        let commands = click(&mut app, "Copy All");
        assert!(commands.iter().any(|c|matches!(c,OutputCommand::CopyText(s) if s.ends_with(&format!("{first}\n{second}\n")))));
        assert_eq!(app.note.text, source);
        app.note.text = source.replace("2**8", "2^8");
        app.changed(&ctx);
        assert!(app.summary.errors.is_empty() && app.errors.open);
        assert!(click(&mut app, "Copy All").is_empty());
        app.act(&ctx, Action::Diagnostics);
        assert!(!app.errors.open);
    }

    #[test]
    fn export_opens_the_panel_and_blank_notebooks_cannot_export_files() {
        let ctx = Context::default();
        let mut app = Workspace::new(None);
        for _ in 0..2 {
            app.act(&ctx, Action::Export);
            assert!(app.panel && app.request.is_none());
        }
        for action in [
            Action::Export,
            Action::ExportArchive,
            Action::ExportPress,
            Action::ExportDocx,
            Action::ExportMarkdown,
        ] {
            assert!(
                app.export(&ctx, action, |_, _| panic!("unexpected confirmation"))
                    .is_err()
            );
        }
        app.act(&ctx, Action::Preferences);
        assert!(!app.panel && app.dialog == Some(Dialog::Settings));
        app.act(&ctx, Action::MarkdownGuide);
        assert!(app.dialog == Some(Dialog::Help(true)));
        app.act(&ctx, Action::Help);
        assert!(app.dialog == Some(Dialog::Help(false)));
    }

    #[test]
    fn new_notebook_suggests_a_safe_name_and_existing_files_keep_their_folder() {
        let ctx = Context::default();
        let mut app = Workspace::new(None);
        let folder = std::env::temp_dir();
        app.prefs.default_folder = Some(folder.clone());
        app.prefs.suggested_name = crate::preferences::SuggestedName::FirstHeading;
        app.note.text = "# Øst / vest.SOLVE\nTall = 3".into();
        app.changed(&ctx);
        assert_eq!(
            app.save_suggestion(),
            ("Øst vest.solve".into(), Some(folder.clone()))
        );
        let original = folder.join("Test ø").join("first.tall");
        app.note.path = Some(original.clone());
        assert_eq!(
            app.save_suggestion(),
            ("first.solve".into(), Some(folder.join("Test ø")))
        );
        assert_eq!(app.save_path(false), Some(original));
    }

    #[test]
    fn notebook_errors_require_confirmation_before_sharing() {
        let ctx = Context::default();
        let mut app = Workspace::new(None);
        let source = "# Budget\nPrice = 2**8\nCost = Price * 2\n100 + 50";
        app.note.text = source.into();
        app.changed(&ctx);
        let problem = app.rows[1].problem.clone();
        let mut prompts = 0;
        for action in [
            Action::Export,
            Action::ExportDocx,
            Action::ExportArchive,
            Action::ExportPress,
            Action::Print,
            Action::ExportMarkdown,
            Action::CopyMarkdown,
        ] {
            app.export(&ctx, action, |title, message| {
                prompts += 1;
                assert_eq!(title, "2 lines have errors");
                assert!(message.contains("Line 2") && message.contains(&problem));
                assert!(message.contains("Line 3"));
                false
            })
            .unwrap();
        }
        assert_eq!(prompts, 7);
        assert!(ctx.output(|o| o.commands.is_empty()));
        assert!(app.preview.is_none());

        app.export(&ctx, Action::CopyMarkdown, |_, _| true).unwrap();
        let OutputCommand::CopyText(md) = ctx.output_mut(|o| o.commands.pop()).unwrap() else {
            panic!("Expected fixed Markdown");
        };
        assert_eq!(md.matches('—').count(), 2, "{md}");
        assert!(md.contains("150,00"));
        let pdf = app.output().pdf().unwrap();
        let text = native::pdf_page_text(&pdf, 0);
        assert_eq!(text.matches('—').count(), 2, "{text}");
        assert!(text.contains("150,00"), "{text}");
        assert_eq!(app.note.text, source);

        app.note.text = "2^8".into();
        app.changed(&ctx);
        app.export(&ctx, Action::CopyMarkdown, |_, _| {
            panic!("No warning expected")
        })
        .unwrap();
        assert!(ctx.output(|o| matches!(o.commands.last(), Some(OutputCommand::CopyText(text)) if text.contains("256,00"))));
    }
}

#[cfg(test)]
mod lifecycle {
    use super::*;
    use egui::{Event, Key, Modifiers, RawInput};
    use std::fs;
    fn frame(app: &mut Workspace, ctx: &Context, events: Vec<Event>) {
        let _ = ark_desktop::desktop::test_frame(
            ctx,
            RawInput {
                events,
                ..Default::default()
            },
            |root| app.update(root),
        );
        app.autosave(ctx).unwrap();
    }
    fn history(redo: bool) -> Event {
        Event::Key {
            key: Key::Z,
            modifiers: Modifiers {
                command: true,
                shift: redo,
                ..Default::default()
            },
            physical_key: None,
            pressed: true,
            repeat: false,
        }
    }
    #[test]
    fn reference_rename_handles_temporary_reserved_names_and_deletion() {
        let ctx = Context::default();
        let mut app = Workspace::new(None);
        app.select(&ctx, 0..0);
        frame(&mut app, &ctx, vec![]);
        frame(
            &mut app,
            &ctx,
            vec![Event::Paste("Pris = 10\nSumma = Pris * 2".into())],
        );
        app.select(&ctx, 0..4);
        frame(&mut app, &ctx, vec![Event::Text("E".into())]);
        frame(&mut app, &ctx, vec![Event::Text("nhet".into())]);
        assert_eq!(app.note.text, "Enhet = 10\nSumma = Enhet * 2");
        app.select(&ctx, 0..5);
        frame(
            &mut app,
            &ctx,
            vec![Event::Key {
                key: Key::Backspace,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
        );
        frame(&mut app, &ctx, vec![Event::Text("Pris".into())]);
        assert_eq!(app.note.text, "Pris = 10\nSumma = Pris * 2");
    }

    #[test]
    fn reference_rename_and_paste_are_single_undo_steps() {
        let ctx = Context::default();
        let mut app = Workspace::new(None);
        app.select(&ctx, 0..0);
        frame(&mut app, &ctx, vec![]);
        let src = "Pris = 10\nSumma = Pris * 2\n// Pris\n";
        frame(&mut app, &ctx, vec![Event::Paste(src.into())]);
        app.select(&ctx, 0..4);
        frame(&mut app, &ctx, vec![Event::Text("Kostnad".into())]);
        assert_eq!(
            app.note.text,
            "Kostnad = 10\nSumma = Kostnad * 2\n// Pris\n"
        );
        frame(&mut app, &ctx, vec![history(false)]);
        assert_eq!(app.note.text, src);
        let end = src.chars().count();
        app.select(&ctx, end..end);
        frame(&mut app, &ctx, vec![Event::Paste(src.into())]);
        assert!(
            app.note.text.contains("Summa_2 = Pris_2 * 2"),
            "{}",
            app.note.text
        );
        frame(&mut app, &ctx, vec![history(false)]);
        assert_eq!(app.note.text, src);
    }

    #[test]
    fn undo_redo_follow_rows_commands_and_formatting_across_saves() {
        let root =
            std::env::temp_dir().join(format!("Linje Solve historikk ø {}", std::process::id()));
        let ctx = Context::default();
        let mut app = Workspace::new(Some(root.clone()));
        app.select(&ctx, 0..0);
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![Event::Paste("1\n2\n3".into())]);
        let path = root.join("Prøve 1.solve");
        app.save(false, Some(path.clone())).unwrap();
        let mut versions = vec![app.note.text.clone()];
        for (i, value) in [(0, "4"), (2, "5"), (4, "6")] {
            app.select(&ctx, i..i + 1);
            frame(&mut app, &ctx, vec![Event::Text(value.into())]);
            versions.push(app.note.text.clone());
        }
        assert_eq!(app.note.text, "4\n5\n6");
        assert_eq!(app.autosave.label(true, &app.note), "Unsaved changes");
        std::thread::sleep(Duration::from_millis(1550));
        app.autosave(&ctx).unwrap();
        assert!(!app.dirty());
        assert_eq!(Note::open(&path).unwrap().text, "4\n5\n6");
        app.note.layout.formulas = false;
        app.layout_changed(&ctx);
        app.note.layout.digits = Some(4);
        app.changed(&ctx);
        frame(&mut app, &ctx, vec![history(false)]);
        assert_eq!(app.note.layout.digits, Some(2));
        assert!(!app.note.layout.formulas);
        frame(&mut app, &ctx, vec![history(false)]);
        assert!(app.note.layout.formulas);
        assert!(!app.dirty());
        for expected in versions.iter().rev().skip(1) {
            frame(&mut app, &ctx, vec![history(false)]);
            assert_eq!(&app.note.text, expected);
            assert!(app.dirty());
        }
        frame(&mut app, &ctx, vec![history(false)]);
        assert_eq!(app.note.text, "");
        for expected in &versions {
            frame(&mut app, &ctx, vec![history(true)]);
            assert_eq!(&app.note.text, expected);
        }
        assert!(!app.dirty());
        assert!(!root.join("Recovery/draft.json").exists());
        frame(&mut app, &ctx, vec![history(false)]);
        frame(&mut app, &ctx, vec![Event::Paste("9".into())]);
        let latest = app.note.text.clone();
        frame(&mut app, &ctx, vec![history(true)]);
        assert_eq!(app.note.text, latest);
        app.replace(&ctx, None, false).unwrap();
        frame(&mut app, &ctx, vec![history(false)]);
        assert!(app.note.text.is_empty());
        drop(app);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn turning_off_auto_save_cancels_the_pending_write_and_keeps_the_draft() {
        let root =
            std::env::temp_dir().join(format!("Linje Solve ø toggle {}", std::process::id()));
        let path = root.join("Brøk og prosent.solve");
        let ctx = Context::default();
        let mut app = Workspace::new(Some(root.clone()));
        app.note.text = "12 / 2".into();
        app.changed(&ctx);
        app.save(false, Some(path.clone())).unwrap();
        app.select(&ctx, 6..6);
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![Event::Text(" + 5".into())]);
        let screen = |app: &mut Workspace| {
            ark_desktop::desktop::test_frame(&ctx, RawInput::default(), |root| app.update(root))
        };
        let label = |app: &mut Workspace, text: &str| {
            screen(app)
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == text => {
                        Some(t.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing {text}"))
        };
        let pos = label(&mut app, "Auto Save on");
        for pressed in [true, false] {
            frame(
                &mut app,
                &ctx,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
        label(&mut app, "Auto Save off");
        label(&mut app, "Unsaved changes");
        app.checkpoint(&ctx);
        assert!(app.autosave.draft_current() && app.dirty());
        std::thread::sleep(Duration::from_millis(1550));
        app.autosave(&ctx).unwrap();
        assert_eq!(Note::open(&path).unwrap().text, "12 / 2");
        drop(app);
        let mut app = Workspace::new(Some(root.clone()));
        assert!(!app.prefs.auto_save && app.dirty());
        assert_eq!(app.note.text, "12 / 2 + 5");
        app.save(false, None).unwrap();
        label(&mut app, "Saved");
        assert_eq!(Note::open(&path).unwrap().text, "12 / 2 + 5");
        assert!(!root.join("Recovery/draft.json").exists());
        drop(app);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn drafts_first_save_conflict_and_recovery() {
        let root = std::env::temp_dir().join(format!("Linje Solve ø draft {}", std::process::id()));
        let ctx = Context::default();
        let mut app = Workspace::new(Some(root.clone()));
        app.prefs.auto_save = false;
        app.note.text = "2 + 3".into();
        app.changed(&ctx);
        app.autosave(&ctx).unwrap();
        drop(app);
        let mut app = Workspace::new(Some(root.clone()));
        assert_eq!(app.note.text, "2 + 3");
        assert!(app.dirty() && app.path().is_none());
        assert_eq!(app.autosave.label(true, &app.note), "Not saved yet");
        assert!(app.save(false, Some(root.join("bad.md"))).is_err());
        assert_eq!(app.autosave.label(true, &app.note), "Could not save");
        assert!(root.join("Recovery/draft.json").exists());
        assert!(!app.autosave.eligible(&app.note));
        let path = root.join("Øvelse 2.solve");
        app.save(false, Some(path.clone())).unwrap();
        assert_eq!(app.autosave.label(true, &app.note), "All changes saved");
        assert!(!root.join("Recovery/draft.json").exists());
        app.note.text.push_str(" + 6");
        app.changed(&ctx);
        app.autosave(&ctx).unwrap();
        fs::write(&path, "99").unwrap();
        std::thread::sleep(Duration::from_millis(1550));
        assert!(app.autosave(&ctx).is_err());
        assert_eq!(app.autosave.label(true, &app.note), "Could not save");
        drop(app);
        let mut app = Workspace::new(Some(root.clone()));
        assert_eq!(app.note.text, "2 + 3 + 6");
        assert!(app.dirty());
        assert!(app.save(false, None).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "99");
        let copy = root.join("Copy.solve");
        app.save(true, Some(copy.clone())).unwrap();
        assert_eq!(Note::open(&copy).unwrap().text, "2 + 3 + 6");
        drop(app);
        assert!(!Workspace::new(Some(root.clone())).dirty());
        fs::remove_dir_all(root).unwrap();
    }
}
