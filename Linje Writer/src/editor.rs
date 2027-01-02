//! Linje Writer Markdown document and editor lifecycle.
use crate::locale::{pick as tr, tr_format};
mod insert;
mod markdown_tab;
mod navigator;
mod reader;
mod search;
mod tabs;
mod tracking;
#[cfg(target_os = "macos")]
pub(crate) mod windows;
use super::*;
#[cfg(test)]
use markdown_tab::ParsedDocument;
use markdown_tab::{MarkdownTab, Warning};
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};
use tabs::{Tab, Tabs};

use crate::autosave::Autosave;
use crate::preview::{PageView, PreviewMovement, ScrollSync};
use companion::WriterWindow;
use desktop::may_replace;
use document::Document;
use eframe::egui::{
    self, Align, FontId, RichText,
    text::{CCursor, CCursorRange},
    text_edit::TextEditState,
};
use native::is_tall;
use native::{ExternalChoice, SaveTarget, UnsavedChoice};
use paper::Paper;
use preferences::Preferences;
const DATE_CHECK_INTERVAL: Duration = Duration::from_secs(60);

pub(crate) fn install_fonts(ctx: &egui::Context) {
    use egui::{FontFamily, FontInsert, FontPriority, InsertFontFamily};

    fonts::install_fonts(ctx);
    // Keep the usual UI and source fonts, falling back for symbols such as ∓ and ∇.
    ctx.add_font(FontInsert::new(
        "Latin Modern Math",
        egui::FontData::from_static(include_bytes!("../../Shared/assets/latinmodern-math.otf")),
        [FontFamily::Proportional, FontFamily::Monospace]
            .into_iter()
            .map(|family| InsertFontFamily {
                family,
                priority: FontPriority::Lowest,
            })
            .collect(),
    ));
}

enum Replacement {
    Open(WriterWindow),
    CloseTab,
    Close,
}

enum Reply {
    Open(Option<PathBuf>),
    DefaultFolder(Option<PathBuf>),
    Save(std::io::Result<Option<SaveTarget>>),
    Conflict(std::io::Result<ExternalChoice>),
    Export(
        std::io::Result<Option<SaveTarget>>,
        ark_desktop::pdf::Profile,
    ),
    Reviewed(SaveTarget, Vec<u8>),
    Word(std::io::Result<Option<SaveTarget>>, docx::Package),
    Markdown(std::io::Result<Option<SaveTarget>>, portable::Export),
    DialogFailed,
    Message,
}

fn dialog_reply(run: impl FnOnce() -> Reply) -> Reply {
    // A Rust panic must not cross the AppKit callback boundary.
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).unwrap_or(Reply::DialogFailed)
}

struct PendingDialog {
    dialog: native::Dialog<Reply>,
    after_save: Option<Replacement>,
}

pub(crate) struct Editor {
    tab: Tab,
    tabs: Tabs,
    #[cfg(target_os = "macos")]
    requests: VecDeque<WriterWindow>,
    #[cfg(any(windows, test))]
    open_window: fn(WriterWindow) -> std::io::Result<()>,
    live: ark_desktop::mcp::live::Live,
    pending: Option<PendingDialog>,
    window: window::Window<Replacement>,
    batch: Option<batch_window::Window>,
    tool_editor: Option<element_editor::Editor>,
    templates_open: Option<insert::TemplateChooser>,
    recent: recent::Recent,
    tools_open: bool,
    preferences: Preferences,
    preferences_path: Option<PathBuf>,
    saved_preferences: preferences::Snapshot,
    preferences_error: Option<String>,
    preferences_open: bool,
    settings_focus: writing::SettingsFocus,
    page_layout_open: bool,
    about: Option<about::About>,
    guide: Option<guide::Guide>,
    error: Option<String>,
}

impl Editor {
    fn text_id() -> egui::Id {
        egui::Id::unique("document-text")
    }

    pub(crate) fn new(
        ctx: &egui::Context,
        screenshot: Option<PathBuf>,
        mut files: VecDeque<PathBuf>,
    ) -> Self {
        let app_support = screenshot.is_none().then(|| PRODUCT.directory());
        let migration = app_support
            .as_deref()
            .and_then(|base| preferences::import_existing(base).err());
        let preferences_path = app_support
            .as_ref()
            .map(|directory| directory.join("Settings.json"));
        let (mut preferences, preferences_error) =
            match app_support.as_deref().map(preferences::load::<Preferences>) {
                Some(Ok(preferences)) => (preferences, None),
                Some(Err(error)) => (
                    Preferences::default(),
                    Some(tr_format!(
                        "Could not read settings. {error}",
                        "Kunne ikke lese innstillingene. {error}"
                    )),
                ),
                None => (Preferences::default(), None),
            };
        preferences.locale.install();
        let separate = cfg!(windows) && std::env::var_os("LINJE_SEPARATE_WINDOW").is_some();
        let (autosave, restored) = if separate {
            (
                app_support
                    .as_ref()
                    .map(|base| Autosave::with_directory(base.join("Recovery")))
                    .unwrap_or_default(),
                Ok(None),
            )
        } else {
            Autosave::open(app_support.as_deref(), |store| {
                if let Some(legacy) = app_support.as_deref().and_then(std::path::Path::parent) {
                    store.adopt(&legacy.join("Recovery"))?;
                }
                store.restore()
            })
        };
        let (restored_document, message) = match restored {
            Ok(Some(draft)) => (
                Some(draft),
                Some(tr("Linje Writer opened your local recovery draft. Review it and use Save or Save As… to keep these edits. The original file has not been updated by recovery.", "Linje Writer har åpnet det lokale gjenopprettingsutkastet ditt. Se gjennom det og velg «Lagre» eller «Lagre som…» for å beholde endringene. Gjenopprettingen har ikke endret originalfilen.").into()),
            ),
            Ok(None) => (None, None),
            Err(error) => (None, Some(tr_format!("Could not start recovery. {error}", "Kunne ikke starte gjenoppretting. {error}"))),
        };
        let mut message = match migration {
            Some(error) => Some(tr_format!(
                "{} Could not import all previous settings or templates. {error}",
                "{} Kunne ikke importere alle tidligere innstillinger eller maler. {error}",
                message.unwrap_or_default()
            )),
            None => message,
        };
        let mut document = restored_document;
        if screenshot.is_none()
            && separate
            && let Some(key) = std::env::var_os("LINJE_TEMPLATE")
        {
            match templates::load(&key) {
                Ok(template) => document = Some(template),
                Err(error) => message = Some(error),
            }
        }
        preferences.theme.apply(ctx);
        install_fonts(ctx);
        let mut tabs = Tabs::default();
        // A multi-file capture must stay in its isolated window.
        if screenshot.is_some() && files.len() > 1 {
            preferences.open_in_tabs = true;
        }
        // Recovery and templates take precedence over files supplied at startup.
        // A standalone PDF does not need a placeholder document or preview.
        let pdf = files
            .front()
            .filter(|_| message.is_none() && document.is_none())
            .and_then(|path| path.canonicalize().ok())
            .filter(|path| reader::is_pdf(path));
        let tab = if let Some(path) = pdf {
            files.pop_front();
            Tab::pdf(path, 0)
        } else {
            Tab::Markdown(Box::new(MarkdownTab::new(
                document.unwrap_or_default(),
                autosave,
                &preferences,
                0,
            )))
        };
        if message.is_some() && tab.dirty() {
            tabs.restore_remaining(app_support.as_deref(), &preferences);
            if !tabs.others.is_empty()
                && let Some(message) = &mut message
            {
                message.push_str(&tr_format!(
                    " Recovered {} documents. You can review them in the tab bar.",
                    " Gjenopprettet {} dokumenter. Du finner dem på fanelinjen.",
                    tabs.others.len() + 1
                ));
            }
        }
        let mut editor = Self::with_tab(
            tab,
            preferences,
            preferences_path,
            window::Window::new(ctx, PRODUCT, screenshot, files),
        );
        editor.tabs = tabs;
        editor.preferences_error = preferences_error;
        editor.error = message;
        editor
    }

    fn with_tab(
        tab: Tab,
        preferences: Preferences,
        preferences_path: Option<PathBuf>,
        mut window: window::Window<Replacement>,
    ) -> Self {
        window.focus_editor = matches!(tab, Tab::Markdown(_));
        let recent = recent::Recent::new(
            preferences_path
                .as_deref()
                .and_then(std::path::Path::parent),
        );
        Self {
            tab,
            tabs: Tabs::default(),
            #[cfg(target_os = "macos")]
            requests: Default::default(),
            #[cfg(any(windows, test))]
            open_window: companion::linje_window,
            live: Default::default(),
            pending: None,
            window,
            batch: None,
            tool_editor: None,
            templates_open: None,
            recent,
            tools_open: true,
            saved_preferences: preferences::Snapshot::new(&preferences),
            preferences,
            preferences_path,
            preferences_error: None,
            preferences_open: false,
            settings_focus: Default::default(),
            page_layout_open: false,
            about: None,
            guide: None,
            error: None,
        }
    }

    fn update_layout(&mut self, ctx: &egui::Context) {
        if let Some(tab) = self.tab.markdown_mut() {
            let needs_paper = tab.needs_paper(self.page_layout_open, self.preferences.outline);
            tab.update_layout(ctx, needs_paper, &self.preferences);
        }
    }

    fn ask(&mut self, ctx: &egui::Context, run: impl FnOnce() -> Reply + 'static) {
        self.tab.checkpoint(ctx);
        self.pending = Some(PendingDialog {
            dialog: native::Dialog::show(ctx, move || dialog_reply(run)),
            after_save: None,
        });
    }

    fn finish_dialog(
        &mut self,
        ctx: &egui::Context,
        reply: Reply,
        next: Option<Replacement>,
    ) -> Result<(), String> {
        let result = match reply {
            Reply::DefaultFolder(folder) => {
                if let Some(folder) = folder {
                    self.preferences.default_folder = Some(folder);
                    self.save_preferences();
                }
                return Ok(());
            }
            Reply::Open(Some(path)) => return self.open(ctx, path),
            Reply::DialogFailed => {
                return Err(tr(
                    "The dialog closed unexpectedly. Try again.",
                    "Dialogen ble lukket uventet. Prøv igjen.",
                )
                .into());
            }
            Reply::Open(None) | Reply::Message => return Ok(()),
            Reply::Export(result, profile) => {
                if let Some(target) = result.map_err(|e| e.to_string())? {
                    let ark_desktop::pdf::Output { bytes, preflight } = self
                        .tab
                        .editable()?
                        .paper
                        .prepare_pdf(profile)
                        .map_err(|e| e.to_string())?;
                    if let Some(message) = preflight {
                        self.ask(ctx, move || {
                            if native::confirm_preflight(&message) {
                                Reply::Reviewed(target, bytes)
                            } else {
                                Reply::Message
                            }
                        });
                    } else {
                        self.export_to(ctx, target, bytes)?;
                    }
                }
                return Ok(());
            }
            Reply::Word(result, package) => {
                if let Some(target) = result.map_err(|e| e.to_string())? {
                    native::export_to(
                        target,
                        "docx",
                        package.sources.iter().map(|p| p.as_path()),
                        || Ok(package.bytes),
                    )
                    .map_err(|e| e.to_string())?;
                }
                return Ok(());
            }
            Reply::Markdown(result, copy) => {
                if let Some(target) = result.map_err(|e| e.to_string())? {
                    let tabs = self.tabs.others.iter().filter_map(Tab::path);
                    native::export_to(
                        target,
                        "md",
                        copy.sources.iter().map(|p| p.as_path()).chain(tabs),
                        || Ok(copy.text.into_bytes()),
                    )
                    .map_err(|e| e.to_string())?;
                }
                return Ok(());
            }
            Reply::Reviewed(target, bytes) => return self.export_to(ctx, target, bytes),
            Reply::Save(result) => {
                result
                    .map_err(|e| e.to_string())
                    .and_then(|target| match target {
                        Some(target) => self.write_at(ctx, target),
                        None => Ok(false),
                    })
            }
            Reply::Conflict(result) => result
                .map_err(|e| e.to_string())
                .and_then(|choice| self.apply_conflict(ctx, choice)),
        };
        if self.save_result(ctx, result)? {
            if let Some(next) = next {
                self.replace_or_close(ctx, next)?;
            }
        } else if let Some(pending) = &mut self.pending {
            pending.after_save = next;
        }
        Ok(())
    }

    fn choose_destination(&mut self, ctx: &egui::Context) {
        let Some(tab) = self.tab.markdown() else {
            return;
        };
        let (title, directory) = tab.save_suggestion(&self.preferences);
        self.ask(ctx, move || {
            Reply::Save(native::document_target(&title, directory.as_deref()))
        });
    }

    fn save(&mut self, ctx: &egui::Context) -> Result<bool, String> {
        if let Some(path) = self.tab.editable()?.document.path.clone() {
            self.save_at(ctx, path)
        } else {
            self.choose_destination(ctx);
            Ok(false)
        }
    }

    fn save_at(&mut self, ctx: &egui::Context, path: PathBuf) -> Result<bool, String> {
        let tab = self.tab.editable_mut()?;
        let result = if tab.document.is_original(&path) {
            if tab.document.external_change().unwrap_or(true) {
                self.resolve_file_change(ctx);
                return Ok(false);
            }
            let expected = tab.document.original_revision().cloned();
            self.save_to(path, expected)
        } else {
            SaveTarget::inspect(path)
                .map_err(|e| e.to_string())
                .and_then(|target| self.write_at(ctx, target))
        };
        self.save_result(ctx, result)
    }

    fn save_result(
        &mut self,
        ctx: &egui::Context,
        result: Result<bool, String>,
    ) -> Result<bool, String> {
        let tab = self.tab.editable_mut()?;
        result.map_err(|error| {
            tab.autosave.failed(&error);
            tab.autosave.checkpoint(ctx, true, &tab.document);
            tab.save_message(&error)
        })
    }

    fn write_at(&mut self, ctx: &egui::Context, target: SaveTarget) -> Result<bool, String> {
        let tab = self.tab.editable()?;
        let SaveTarget { path, expected } = target;
        let saved = tab.document.original_revision();
        if tab.document.is_original(&path) {
            if !saved
                .zip(expected.as_ref())
                .is_some_and(|(a, b)| a.matches_saved(b))
            {
                self.resolve_file_change(ctx);
                return Ok(false);
            }
        } else if saved
            .zip(expected.as_ref())
            .is_some_and(|(a, b)| a.same_file(b) && !a.matches_saved(b))
        {
            // A moved original can still be reached by another name.
            return Err(file_io::changed().to_string());
        }
        self.save_to(path, expected)
    }

    fn save_to(
        &mut self,
        path: PathBuf,
        expected: Option<file_io::Revision>,
    ) -> Result<bool, String> {
        let tab = self.tab.editable_mut()?;
        if reader::is_pdf(&path)
            || is_tall(&path)
            || path
                .canonicalize()
                .is_ok_and(|p| is_tall(&p) || reader::is_pdf(&p))
        {
            return Err(tr(
                "Choose a Markdown filename ending in .md.",
                "Velg et Markdown-filnavn med filendelsen .md.",
            )
            .into());
        }
        if self.tabs.others.iter().any(|t| t.owns(&path)) {
            return Err(tr(
                "This file is open in another tab. Choose another file.",
                "Filen er åpen i en annen fane. Velg en annen fil.",
            )
            .into());
        }
        let previous_path = tab.document.path.clone();
        let saving_original = previous_path.as_ref() == Some(&path);
        if let Err(error) = tab.document.save_checked(path, expected.as_ref()) {
            if saving_original {
                tab.watch.reset();
                tab.watch.changed = tab.document.external_change().unwrap_or(true);
            }
            return Err(error.to_string());
        }
        tab.watch.reset();
        self.recent.remember(tab.document.path.as_deref());
        if previous_path != tab.document.path {
            tab.source_revision = tab.source_revision.wrapping_add(1);
            tab.schedule_layout(Instant::now());
        }
        tab.history.boundary();
        tab.autosave.saved();
        Ok(true)
    }

    fn resolve_file_change(&mut self, ctx: &egui::Context) {
        let Some(tab) = self.tab.markdown() else {
            return;
        };
        let Some(path) = tab.document.path.clone() else {
            return;
        };
        let revision = tab.document.original_revision().cloned();
        let dirty = tab.document.dirty();
        let source = tab.document.current_source();
        self.ask(ctx, move || {
            Reply::Conflict(source.and_then(|open| {
                native::confirm_file_change(&path, revision.as_ref(), dirty, &open)
            }))
        });
    }

    fn apply_conflict(
        &mut self,
        ctx: &egui::Context,
        choice: ExternalChoice,
    ) -> Result<bool, String> {
        let tab = self.tab.editable_mut()?;
        let Some(path) = tab.document.path.clone() else {
            return Ok(false);
        };
        match choice {
            ExternalChoice::Reload(expected) => {
                let replacement = Document::load(path).map_err(|error| {
                    tr_format!(
                        "Could not reload the document. {error}",
                        "Kunne ikke laste inn dokumentet på nytt. {error}"
                    )
                })?;
                if replacement.original_revision() != Some(&expected) {
                    return Err(file_io::changed().to_string());
                }
                self.replace_document(ctx, replacement)?;
                // Stay on the reloaded document even if the user was closing.
                Ok(false)
            }
            ExternalChoice::Relink(new) => {
                let found = file_io::revision(&new).map_err(|e| e.to_string())?;
                if !tab
                    .document
                    .original_revision()
                    .is_some_and(|saved| saved.matches_saved(&found))
                {
                    return Err(file_io::changed().to_string());
                }
                tab.document.path = Some(new);
                tab.layout_panel.clear_pagination_feedback();
                tab.source_revision = tab.source_revision.wrapping_add(1);
                tab.remote_images = Default::default();
                tab.layout_document(&self.preferences);
                tab.watch.reset();
                tab.autosave
                    .schedule(self.preferences.auto_save, &tab.document);
                tab.autosave.checkpoint(ctx, true, &tab.document);
                Ok(false)
            }
            ExternalChoice::Copy(copy) => self.save_to(copy.path, copy.expected),
            ExternalChoice::Overwrite(expected) => self.save_to(path, Some(expected)),
            ExternalChoice::Cancel => Ok(false),
        }
    }

    fn replace_document(
        &mut self,
        ctx: &egui::Context,
        replacement: Document,
    ) -> Result<(), String> {
        let tab = self.tab.editable_mut()?;
        tab.exported = None;
        let replacement = replacement.with_structure_lines();
        tab.clear_draft()?;
        self.live = Default::default();
        tab.history = history::History::new(
            &replacement.text,
            (
                replacement.settings_with_absolute_cover(),
                replacement.proofing_language,
            ),
        );
        let reload = replacement.path.is_some() && replacement.path == tab.document.path;
        let state = if reload {
            tab.view.clear();
            writing::reloaded_state(ctx, Self::text_id(), &tab.document.text, &replacement.text)
        } else {
            tab.view = PageView::new(tabs::scroll_id("pdf-pages", tab.serial));
            tab.scroll_sync.reset_document();
            TextEditState::default()
        };
        cover::folio::disconnect_linje(ctx);
        tab.warnings = Default::default();
        if replacement.path.is_none() || replacement.text.trim().is_empty() {
            tab.preview_only = false;
        }
        tab.layout_panel.clear_pagination_feedback();
        tab.document = replacement;
        tab.preview_layout = Default::default();
        tab.last_edit = None;
        tab.parse_job = None;
        self.recent.remember(tab.document.path.as_deref());
        tab.source_revision = tab.source_revision.wrapping_add(1);
        tab.spelling = None;
        tab.remote_images = remote_images::RemoteImages::default();
        tab.watch.reset();
        tab.selected_heading = None;
        if !reload {
            tab.navigator = Default::default();
        }
        tab.navigator.highlight = None;
        tab.navigator.preview = None;
        tab.selected_range = None;
        tab.jump_to = None;
        state.store(ctx, Self::text_id());
        if tab.needs_paper(self.page_layout_open, self.preferences.outline) {
            tab.parse_document(true);
            tab.apply_layout(&self.preferences);
        } else {
            // Release the previous document's pages and warnings. Source only
            // needs the outline and tools until preview, print or export.
            tab.paper = Paper::compose(&Document::default(), &[], &tab.date, None, None);
            tab.parse_document(false);
            tab.schedule_layout(Instant::now());
        }
        Ok(())
    }

    fn action(&mut self, ctx: &egui::Context, action: Action) {
        if (self.tool_editor.is_some() || self.batch.is_some())
            && !matches!(
                action,
                Action::Copy
                    | Action::Paste
                    | Action::Cut
                    | Action::Undo
                    | Action::Redo
                    | Action::SelectAll
            )
        {
            return;
        }
        if self.window.closing
            || self.error.is_some()
            || self.window.pending()
            || self.pending.is_some()
        {
            return;
        }
        if let Err(error) = self.perform(ctx, action) {
            self.error = Some(error);
        }
    }

    fn share_markdown(
        &mut self,
        ctx: &egui::Context,
        action: Action,
        confirm: impl FnOnce(&str, &str) -> bool,
    ) -> Result<(), String> {
        let tab = self.tab.editable()?;
        let doc = &tab.document;
        let copy = portable::export(doc)?;
        if let Some(message) = copy.warning()
            && !confirm(
                tr("Check the Markdown copy", "Kontroller Markdown-kopien"),
                &message,
            )
        {
            return Ok(());
        }
        if action == Action::CopyMarkdown {
            ctx.copy_text(copy.text);
            return Ok(());
        }
        let (title, directory) = tab.markdown_export_suggestion(&self.preferences);
        self.ask(ctx, move || {
            let path = native::markdown_panel(&title, directory.as_deref());
            Reply::Markdown(path.map(SaveTarget::inspect).transpose(), copy)
        });
        Ok(())
    }

    fn perform(&mut self, ctx: &egui::Context, action: Action) -> Result<(), String> {
        if !self.tab_menu().allows(action) {
            return Ok(());
        }
        if let Tab::Pdf { reader, .. } = &mut self.tab {
            match action {
                Action::Print => return reader.print(),
                Action::Find | Action::FindNext | Action::FindPrevious => {
                    reader.find(action);
                    ctx.request_repaint();
                    return Ok(());
                }
                _ => (),
            }
        }
        if matches!(
            action,
            Action::Export
                | Action::ExportArchive
                | Action::ExportPress
                | Action::ExportDocx
                | Action::ExportMarkdown
                | Action::CopyMarkdown
                | Action::Print
                | Action::Save
                | Action::SaveAs
                | Action::Open
        ) {
            ctx.stop_dragging();
        }
        match action {
            Action::Suggestions | Action::CopyResult | Action::Example => {}
            Action::CopyMarkdown | Action::ExportMarkdown => {
                self.share_markdown(ctx, action, native::confirm_output)?;
            }
            Action::NewTemplate => {
                self.templates_open = Some(insert::TemplateChooser {
                    paths: templates::custom(&PRODUCT.directory())
                        .map_err(|error| error.to_string())?,
                    query: String::new(),
                });
                ctx.memory_mut(|memory| memory.stop_text_input());
            }
            Action::New | Action::NewTab => self.open_document(ctx, WriterWindow::New)?,
            Action::TabBar => self.tabs.toggle(),
            Action::CloseTab => self.request_replacement(ctx, Replacement::CloseTab)?,
            Action::NextTab | Action::PreviousTab => {
                self.cycle_tab(ctx, action == Action::PreviousTab)
            }
            Action::Open => self.ask(ctx, || Reply::Open(native::open_panel(PRODUCT))),
            Action::Save => {
                self.save(ctx)?;
            }
            Action::SaveAs => self.choose_destination(ctx),
            Action::BatchExport | Action::BatchUpdate => {
                if self.preferences_open
                    || self.about.is_some()
                    || self.guide.is_some()
                    || self.templates_open.is_some()
                {
                    return Ok(());
                }
                let paths = native::batch_files();
                if !paths.is_empty() {
                    let mode = if action == Action::BatchExport {
                        batch_window::Mode::Export
                    } else {
                        batch_window::Mode::Update
                    };
                    self.batch = Some(batch_window::Window::new(mode, paths, ctx));
                    ctx.request_repaint();
                }
            }
            Action::Export => self.show_page_layout(ctx, true),
            Action::ExportDocx => {
                let tab = self.tab.editable()?;
                let doc = &tab.document;
                let package = docx::export(
                    doc,
                    self.preferences.proofing_language.identifier(),
                    &tab.remote_images.snapshot(),
                )
                .map_err(|e| e.to_string())?;
                let title = PathBuf::from(doc.title()).with_extension("docx");
                let directory = doc
                    .path
                    .as_deref()
                    .and_then(|p| p.parent())
                    .map(PathBuf::from);
                self.ask(ctx, move || {
                    let path = native::docx_panel(&title.to_string_lossy(), directory.as_deref());
                    Reply::Word(path.map(SaveTarget::inspect).transpose(), package)
                });
            }
            Action::ExportArchive => self.export_pdf(ctx, ark_desktop::pdf::Format::PdfA2b)?,
            Action::ExportPress => self.export_pdf(ctx, ark_desktop::pdf::Format::PdfX4)?,
            Action::Print => {
                let tab = self.tab.editable_mut()?;
                tab.refresh_date();
                tab.layout_document(&self.preferences);
                if !Self::confirm_output(tab.output_warning()) {
                    return Ok(());
                }
                native::print_paper(&tab.paper)?;
            }
            Action::Close => self.request_replacement(ctx, Replacement::Close)?,

            Action::Markdown | Action::Split => {
                let tab = self.tab.editable_mut()?;
                tab.preview_only = false;
                tab.split = action == Action::Split;
            }
            Action::Preferences => {
                self.settings_focus
                    .pause(ctx, Self::text_id(), self.tab.serial());
                self.about = None;
                self.guide = None;
                self.preferences_open = true;
            }
            Action::Diagnostics => {
                let tab = self.tab.editable_mut()?;
                tab.warnings.open = !tab.warnings.open;
            }
            Action::PageLayout => self.show_page_layout(ctx, !self.page_layout_open),
            Action::Minimize | Action::ZoomWindow | Action::FullScreen => (),
            Action::About => {
                ctx.memory_mut(|memory| memory.stop_text_input());
                self.preferences_open = false;
                self.page_layout_open = false;
                self.guide = None;
                self.about = Some(about::About::new(
                    PRODUCT,
                    env!("CARGO_PKG_VERSION"),
                    env!("CARGO_PKG_DESCRIPTION"),
                ));
            }
            Action::Help | Action::MarkdownGuide => {
                ctx.memory_mut(|memory| memory.stop_text_input());
                self.preferences_open = false;
                self.about = None;
                self.guide = Some(guide::Guide::new(action == Action::MarkdownGuide));
            }
            Action::Find | Action::Replace => {
                let tab = self.tab.editable_mut()?;
                if tab.spelling.take().is_some() {
                    egui::Popup::close_all(ctx);
                }
                tab.preview_only = false;
                tab.find.open = true;
                tab.find.focus = true;
                tab.find.replace = action == Action::Replace;
            }
            Action::FindNext | Action::FindPrevious => {
                let tab = self.tab.editable_mut()?;
                tab.preview_only = false;
                tab.navigate_find(ctx, action == Action::FindPrevious);
            }
            Action::Spelling => {
                let tab = self.tab.editable_mut()?;
                tab.preview_only = false;
                tab.toggle_spelling(ctx)
            }
            Action::SpellingPrevious => self.tab.editable_mut()?.review_action(
                ctx,
                spelling::ReviewAction::Previous,
                &self.preferences,
            ),
            Action::SpellingNext => self.tab.editable_mut()?.review_action(
                ctx,
                spelling::ReviewAction::Next,
                &self.preferences,
            ),
            edit @ (Action::Undo
            | Action::Redo
            | Action::Cut
            | Action::Copy
            | Action::Paste
            | Action::SelectAll) => dispatch_edit(ctx, edit),
        }
        Ok(())
    }

    fn open(&mut self, ctx: &egui::Context, path: PathBuf) -> Result<(), String> {
        self.refresh_tab_mode();
        let resolved = path.canonicalize().map_err(|e| e.to_string())?;

        if is_tall(&resolved) {
            return Err(tr(
                "Choose a Markdown or plain-text document.",
                "Velg et Markdown-dokument eller en ren tekstfil.",
            )
            .into());
        }
        if self.select_existing(ctx, &resolved) {
            if let Tab::Pdf { reader, .. } = &mut self.tab {
                reader.reload();
                ctx.request_repaint();
                return Ok(());
            }
            if self
                .tab
                .editable_mut()?
                .document
                .external_change()
                .unwrap_or(true)
            {
                self.resolve_file_change(ctx);
            }
            return Ok(());
        }
        self.open_document(ctx, WriterWindow::File(resolved))
    }
    fn request_replacement(
        &mut self,
        ctx: &egui::Context,
        next: Replacement,
    ) -> Result<(), String> {
        if self.ready_to_replace(ctx) {
            return self.replace_or_close(ctx, next);
        }
        self.ask_before_replacement(ctx, next);
        Ok(())
    }

    fn ready_to_replace(&mut self, ctx: &egui::Context) -> bool {
        self.tab.checkpoint(ctx);
        !self.tab.dirty()
    }

    fn ask_before_replacement(&mut self, ctx: &egui::Context, next: Replacement) {
        self.window.ask(ctx, &self.tab.title(), next);
    }
    fn apply_choice(
        &mut self,
        ctx: &egui::Context,
        next: Replacement,
        choice: UnsavedChoice,
    ) -> Result<(), String> {
        // Use the regular Save flow, including its checked destination for a new file.
        if may_replace(choice, || self.save(ctx))? {
            self.replace_or_close(ctx, next)?;
        } else if let Some(dialog) = &mut self.pending {
            dialog.after_save = Some(next);
        }
        Ok(())
    }
    fn replace_or_close(&mut self, ctx: &egui::Context, next: Replacement) -> Result<(), String> {
        match next {
            Replacement::CloseTab => return self.close_current(ctx),
            Replacement::Close => return self.close_window(ctx),
            Replacement::Open(request) => {
                let template = matches!(request, WriterWindow::Template(_));
                self.replace_document(ctx, Self::load_document(request)?)?;
                if template {
                    self.tab.editable_mut()?.split = true;
                }
            }
        }
        self.window.focus_editor = true;
        ctx.request_repaint();
        Ok(())
    }

    fn caret(ctx: &egui::Context) -> usize {
        TextEditState::load(ctx, Self::text_id())
            .and_then(|s| s.cursor.char_range())
            .map_or(0, |range| range.primary.index.0)
    }
    fn workspace(&mut self, root: &mut eframe::egui::Ui, was_split: bool, escape_active: bool) {
        let ctx = &root.ctx().clone();
        let compact = root.available_width() < navigator::COMPACT_WIDTH;
        match &mut self.tab {
            Tab::Pdf { reader, .. } => {
                if let Err(error) = reader.top(root, escape_active) {
                    self.error = Some(error);
                }
            }
            Tab::Markdown(_) => self.markdown_toolbar(root, compact),
        }
        self.tab_bar(root);
        // A tab click can switch document type in the same frame.
        let tab = match &mut self.tab {
            Tab::Pdf { serial, reader } => {
                reader.show(root, *serial, &mut self.recent, escape_active);
                return;
            }
            Tab::Markdown(tab) => tab,
        };
        if !was_split && tab.split && tab.next_layout.is_some() {
            tab.update_layout(ctx, true, &self.preferences);
        }
        if was_split != tab.split && tab.split && !tab.scroll_sync.paused {
            tab.scroll_sync
                .preview_movement
                .get_or_insert(PreviewMovement::Reveal);
        }

        self.markdown_status(root);
        if self.page_layout_open {
            self.page_layout(root);
        }
        let nav_open = self.navigator_visible(compact);
        let Some(tab) = self.tab.markdown_mut() else {
            return;
        };
        if tab.preview_only && tab.spelling.is_none() && !tab.find.open {
            crate::preview::full_page(root, |ui| self.preview(ui, escape_active));
            return;
        }
        tab.preview_only = false;
        if self.tools_open
            && let Some(action) = toolbar::insert_panel(
                root,
                tab.target(ctx).map(|t| t.kind),
                tab.note_at(Self::caret(ctx)).is_some(),
                tab.document.settings.notes.placement,
                nav_open,
            )
        {
            self.insert_markdown(ctx, action);
        }
        if nav_open {
            self.navigator(root);
        }
        if self.tab.split() {
            crate::preview::split_panel(root, nav_open, |ui| self.preview(ui, escape_active));
        }
        crate::preview::editor_panel(
            root,
            self,
            |editor, ui| {
                if let Tab::Markdown(tab) = &mut editor.tab {
                    if tab.find.open {
                        tab.find_bar(ui, escape_active, &editor.preferences);
                    } else if tab.spelling.is_some() {
                        tab.spelling_bar(ui, &editor.preferences);
                    }
                }
            },
            Self::edit,
        );
    }
    fn markdown_toolbar(&mut self, root: &mut egui::Ui, compact: bool) {
        let ctx = &root.ctx().clone();
        let nav_open = self.navigator_visible(compact);
        let Some(tab) = self.tab.markdown_mut() else {
            return;
        };
        let mut toggle_nav = false;
        let mut action = None;
        toolbar::top_panel(ctx, "toolbar").show(root, |ui| {
            ui.with_layout(egui::Layout::left_to_right(Align::Center), |ui| {
                toolbar::tools_button(ui, &mut self.tools_open, &mut tab.preview_only);
                if toolbar::Button::side_panel(
                    ui,
                    tr("Navigator", "Oversikt"),
                    false,
                    nav_open && !tab.preview_only,
                )
                .clicked()
                {
                    self.preferences.outline = tab.preview_only || !nav_open;
                    if !self.preferences.outline {
                        tab.navigator.highlight = None;
                    }
                    tab.preview_only = false;
                    toggle_nav = true;
                }
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if toolbar::Button::Layout(self.page_layout_open)
                        .show(ui)
                        .clicked()
                    {
                        action = Some(Action::PageLayout);
                    }
                    ui.separator();
                    if toolbar::Button::Spelling(tab.spelling.is_some())
                        .show(ui)
                        .clicked()
                    {
                        action = Some(Action::Spelling);
                    }
                    if toolbar::Button::Find(tab.find.open).show(ui).clicked() {
                        if tab.find.open {
                            tab.close_find(ctx);
                        } else {
                            action = Some(Action::Find);
                        }
                    }
                    toolbar::views(ui, &mut tab.split, &mut tab.preview_only);
                    if tab.preview_only {
                        tab.find.open = false;
                        tab.spelling = None;
                    }
                });
            });
        });
        if toggle_nav {
            if compact && self.preferences.outline {
                self.show_page_layout(ctx, false);
            }
            self.save_preferences();
        }
        if let Some(action) = action {
            self.action(ctx, action);
        }
    }

    fn markdown_status(&mut self, root: &mut egui::Ui) {
        let ctx = &root.ctx().clone();
        let Some(tab) = self.tab.markdown_mut() else {
            return;
        };
        // Reserve the full window width before either side panel takes space.
        let mut conflict = false;
        let mut jump = false;
        let mut previous = None;
        toolbar::status_panel(ctx, "word-count").show(root, |ui| {
            if tab.watch.changed || tab.autosave.recovery_failed() {
                ui.horizontal(|ui| {
                    conflict = tab.watch.changed && ui.button(tab.watch.conflict_label()).clicked();
                    tab.autosave.recovery_warning(ui);
                });
            }
            if let Some(path) = tab.exported.clone() {
                ui.horizontal(|ui| {
                    ui.label(toolbar::status_text(
                        ui,
                        tr("PDF exported", "PDF eksportert"),
                    ))
                    .on_hover_text(path.display().to_string());
                    if ui.link(tr("Open PDF", "Åpne PDF")).clicked() {
                        self.window.enqueue_file(path.clone());
                        ctx.request_repaint()
                    }
                    if ui
                        .link(platform::shortcut(
                            tr("Show in Finder", "Vis i Finder"),
                            tr("Show in File Explorer", "Vis i Filutforsker"),
                        ))
                        .clicked()
                    {
                        #[cfg(target_os = "macos")]
                        let result = std::process::Command::new("/usr/bin/open")
                            .arg("-R")
                            .arg(&path)
                            .spawn();
                        #[cfg(windows)]
                        let result = std::process::Command::new("explorer.exe")
                            .arg("/select,")
                            .arg(&path)
                            .spawn();
                        match result {
                            Ok(mut child) => {
                                thread::spawn(move || {
                                    let _ = child.wait();
                                });
                            }
                            Err(e) => self.error = Some(e.to_string()),
                        }
                    }
                    if ui
                        .button("×")
                        .on_hover_text(tr("Dismiss", "Lukk"))
                        .clicked()
                    {
                        tab.exported = None
                    }
                });
            }
            let count = tab.editor_content.word_count;
            let unit = if count == 1 {
                tr("word", "ord")
            } else {
                tr("words", "ord")
            };
            let current = tab.warnings_current(self.page_layout_open, self.preferences.outline);
            let auto_save = self.preferences.auto_save;
            let paused = self.preferences.scroll_sync_paused;
            let (line, column) = tab.scroll_sync.line_column;
            toolbar::status(
                ui,
                &mut tab.view.zoom,
                tab.split,
                &mut tab.scroll_sync,
                (
                    &mut self.preferences.auto_save,
                    &tab.autosave,
                    &tab.document,
                    &tab.watch,
                ),
                current && !tab.issues.is_empty(),
                |ui| {
                    toolbar::counts(ui, Some(format!("{count} {unit}")), (line + 1, column + 1));
                    if current && let Some(first) = tab.issues.first() {
                        jump = tab.warnings.status(
                            ui,
                            diagnostics::Kind::Warnings,
                            tab.issues.len(),
                            first.row(),
                        );
                    }
                },
            );
            if auto_save != self.preferences.auto_save || paused != tab.scroll_sync.paused {
                previous = Some(Preferences {
                    auto_save,
                    ..self.preferences.clone()
                });
                self.preferences.scroll_sync_paused = tab.scroll_sync.paused;
            }
        });
        let warnings = tab.warnings.open;
        if conflict {
            self.resolve_file_change(ctx);
        }
        if let Some(previous) = previous {
            self.apply_preferences(ctx, previous);
        }
        if jump {
            self.visit_warning(ctx, 0);
        }
        if warnings {
            self.warning_list(root);
        }
    }
    fn edit(&mut self, ui: &mut egui::Ui) {
        if let Tab::Markdown(tab) = &mut self.tab {
            tab.edit(
                ui,
                &self.preferences,
                self.tool_editor.is_none() && self.batch.is_none(),
                self.page_layout_open,
            );
        }
    }

    fn preview(&mut self, ui: &mut egui::Ui, interactive: bool) {
        let Some(tab) = self.tab.markdown_mut() else {
            return;
        };
        if tab.document.text.trim().is_empty() && !tab.document.settings.title_page.enabled {
            if let Some(path) = self.recent.show(
                ui,
                tab.document.path.is_none() && !tab.document.dirty() && interactive,
            ) && let Err(error) = self.open(ui.ctx(), path)
            {
                self.error = Some(error);
            }
            return;
        }
        tab.external_images_notice(ui);
        tab.view.show(
            ui,
            &tab.paper,
            &mut tab.scroll_sync,
            interactive,
            tab.next_layout.is_none(),
        );
        if let Some(at) = tab.scroll_sync.edit_source.take()
            && interactive
            && tab.next_layout.is_none()
            && tab.source_revision == tab.parsed_revision
            && let Some(kind) = tab
                .editor_content
                .targets
                .iter()
                .find(|t| t.contains(at))
                .map(|t| t.kind)
        {
            let id = Self::text_id();
            let mut state = TextEditState::load(ui.ctx(), id).unwrap_or_default();
            writing::set_selection(&mut state, at..at);
            state.store(ui.ctx(), id);
            self.insert_markdown(ui.ctx(), toolbar::InsertAction::Editor(kind, None));
        }
    }

    fn show_page_layout(&mut self, ctx: &egui::Context, open: bool) {
        let Some(tab) = self.tab.markdown_mut() else {
            return;
        };
        self.about = None;
        self.guide = None;
        self.preferences_open = false;
        if open && !self.page_layout_open {
            tab.layout_panel.cancel_slider_drafts();
        }
        self.page_layout_open = open;
        ctx.request_repaint();
    }

    fn warning_list(&mut self, root: &mut egui::Ui) {
        let Some(tab) = self.tab.markdown_mut() else {
            return;
        };
        let rows = tab
            .warnings_current(self.page_layout_open, self.preferences.outline)
            .then(|| tab.issues.iter().map(Warning::row).collect::<Vec<_>>());
        let title = tab.document.title();
        let kind = diagnostics::Kind::Warnings;
        match tab.warnings.show(
            root,
            kind,
            (tab.serial, tab.source_revision),
            &title,
            rows.as_deref(),
        ) {
            Some(diagnostics::Action::Jump(index)) => self.visit_warning(root.ctx(), index),
            Some(diagnostics::Action::Save(report)) => {
                let paths = tab
                    .document
                    .path
                    .iter()
                    .cloned()
                    .chain(
                        self.tabs
                            .others
                            .iter()
                            .filter_map(|t| t.path().map(PathBuf::from)),
                    )
                    .collect();
                let directory = tab
                    .document
                    .path
                    .as_ref()
                    .and_then(|p| p.parent())
                    .map(PathBuf::from);
                tab.warnings
                    .save(root.ctx(), kind, &title, directory, paths, report);
            }
            None => (),
        }
    }

    fn visit_warning(&mut self, ctx: &egui::Context, index: usize) {
        let Some(tab) = self.tab.markdown_mut() else {
            return;
        };
        if let Some(range) = tab.issues[index].source.clone() {
            tab.select_in_document(ctx, range, true);
        } else {
            let cover_issue = tab
                .paper
                .cover_error()
                .is_some_and(|error| error.to_string() == tab.issues[index].message);
            if cover_issue
                && let Some(number) = tab.paper.cover_error_number()
                && let Some(start) = tab
                    .blocks
                    .iter()
                    .find(|b| b.title_number() == Some(number))
                    .and_then(|b| b.source_start)
            {
                tab.select_in_document(ctx, start..start, true);
                if let Some(target) = tab
                    .editor_content
                    .targets
                    .iter()
                    .find(|t| t.start() == start)
                    && let Ok(editor) = element_editor::Editor::open(
                        markdown::Element::TitlePage,
                        None,
                        &tab.document,
                        &tab.blocks,
                        start,
                        Some(target),
                    )
                {
                    self.tool_editor = Some(editor);
                }
            } else {
                tab.layout_panel.open_header_footer();
                self.show_page_layout(ctx, true);
            }
        }
    }

    fn confirm_output(warning: Option<String>) -> bool {
        warning.is_none_or(|message| {
            native::confirm_output(
                tr(
                    "Check document before continuing",
                    "Kontroller dokumentet før du fortsetter",
                ),
                &message,
            )
        })
    }

    fn export_pdf(
        &mut self,
        ctx: &egui::Context,
        format: ark_desktop::pdf::Format,
    ) -> Result<(), String> {
        let tab = self.tab.editable_mut()?;
        ctx.stop_dragging();
        tab.refresh_date();
        // An image can change without an edit to the Markdown.
        tab.layout_document(&self.preferences);
        tab.paper.check_cover().map_err(|e| e.to_string())?;
        let warning = tab.output_warning();
        let title = PathBuf::from(tab.document.title()).with_extension("pdf");
        self.ask(ctx, move || {
            let profile = match format.resolve() {
                Ok(Some(profile)) => profile,
                Ok(None) => return Reply::Message,
                Err(e) => return Reply::Export(Err(e), Default::default()),
            };
            let selected = Self::confirm_output(warning)
                .then(|| native::save_panel(&title.to_string_lossy(), true))
                .flatten();
            Reply::Export(selected.map(SaveTarget::inspect).transpose(), profile)
        });
        Ok(())
    }

    fn export_to(
        &mut self,
        ctx: &egui::Context,
        target: SaveTarget,
        bytes: Vec<u8>,
    ) -> Result<(), String> {
        let tab = self.tab.editable_mut()?;
        let path = target.path.clone();
        let original = tab.document.path.as_deref();
        let covers: Vec<_> = tab
            .document
            .settings
            .titles()
            .filter_map(|title| title.pdf.as_ref()?.resolve(original).ok())
            .collect();
        native::export_to(
            target,
            "pdf",
            original
                .into_iter()
                .chain(covers.iter().map(|p| p.as_path())),
            || Ok(bytes),
        )
        .map_err(|error| error.to_string())?;
        reader::exported();
        tab.exported = Some(path.clone());
        if self.preferences.open_pdf {
            self.open(ctx, path)?
        }
        Ok(())
    }

    fn page_layout(&mut self, root: &mut eframe::egui::Ui) {
        let Some(tab) = self.tab.markdown_mut() else {
            return;
        };
        let ctx = &root.ctx().clone();
        tab.layout_panel.saved_control = tab.document.saved_control();
        tab.layout_panel
            .sync_markers(tab.parsed_revision, &tab.blocks);
        tab.layout_panel.empty_source = tab.document.text.trim().is_empty();
        tab.layout_panel.adjusted_paragraphs = (tab.next_layout.is_none()
            && tab.parsed_revision == tab.source_revision)
            .then_some(tab.paper.adjusted_paragraphs);
        tab.layout_panel.local_adjustments = if tab.parsed_revision == tab.source_revision {
            tab.index.spacing.len()
        } else {
            0
        };
        tab.layout_panel.local_spacing = if tab.layout_panel.local_adjustment_visible() {
            tab.local_spacing(ctx)
        } else {
            None
        };
        let pagination =
            |layout: &document::PageLayout| (layout.pagination_balance, layout.fine_tuning_step());
        let old_fill = pagination(&tab.document.settings.layout);
        let (change, export) = page_layout::show(
            root,
            &mut tab.document.settings,
            &tab.paper.warnings,
            &mut tab.layout_panel,
            &mut tab.document.proofing_language,
            self.preferences.proofing_language,
        );
        let note_settings = std::mem::take(&mut tab.layout_panel.show_note_settings);
        let adjustments = std::mem::take(&mut tab.layout_panel.show_adjustments);
        let spacing_edit = tab.layout_panel.spacing_edit.take();
        if note_settings {
            self.insert_markdown(ctx, toolbar::InsertAction::NoteSettings);
        }
        if adjustments {
            self.show_adjustments(root);
        }
        let Some(tab) = self.tab.markdown_mut() else {
            return;
        };
        if let Some(edit) = spacing_edit {
            tab.apply_spacing(
                ctx,
                edit,
                self.preferences.auto_save,
                tab.needs_paper(self.page_layout_open, self.preferences.outline),
            );
        }
        if let Some(change) = change {
            use page_layout::PageFillFeedback;
            // Consecutive key presses can arrive before the next preview.
            // Never compare against stale text or unrelated layout edits.
            let compare = old_fill != pagination(&tab.document.settings.layout)
                && (tab.next_layout.is_none()
                    || tab.layout_panel.page_fill == PageFillFeedback::Pending);
            tab.document_changed(false, self.preferences.auto_save);
            if compare {
                tab.layout_panel.page_fill = PageFillFeedback::Pending;
            }
            tab.scroll_sync.layout_changed(change);
            ctx.request_repaint();
        }
        match export {
            Some(Action::Export) => {
                if let Err(error) = self.export_pdf(ctx, ark_desktop::pdf::Format::Standard) {
                    self.error = Some(error);
                }
            }
            Some(action) => self.action(ctx, action),
            None => {}
        }
    }

    fn show_preferences(&mut self, ctx: &egui::Context) {
        let previous = self.preferences.clone();
        let action = self.preferences.show(
            ctx,
            self.preferences_error.as_deref(),
            &mut self.live,
            self.tab
                .markdown()
                .and_then(|tab| tab.document.path.as_deref()),
        );
        if self.preferences != previous || action.retry {
            self.apply_preferences(ctx, previous);
        }
        if action.choose_folder {
            self.ask(ctx, || Reply::DefaultFolder(native::batch_folder()));
        }
        if action.close {
            self.preferences_open = false;
        }
    }

    fn apply_preferences(&mut self, ctx: &egui::Context, previous: Preferences) {
        self.update_preferences(ctx, previous);
        self.save_preferences();
    }

    fn update_preferences(&mut self, ctx: &egui::Context, previous: Preferences) {
        if self.preferences.open_in_tabs != previous.open_in_tabs {
            self.tabs.hidden = false;
        }
        let locale_changed = self.preferences.locale != previous.locale;
        if locale_changed {
            self.preferences.locale.install();
        }
        if self.preferences.theme != previous.theme {
            self.preferences.theme.apply(ctx);
        }
        let date = locale_changed.then(paper::today);
        let now = Instant::now();
        for tab in std::iter::once(&mut self.tab)
            .chain(&mut self.tabs.others)
            .filter_map(Tab::markdown_mut)
        {
            if self.preferences.auto_save != previous.auto_save {
                tab.autosave
                    .set_enabled(self.preferences.auto_save, &tab.document);
            }
            if self.preferences.scroll_sync_paused != previous.scroll_sync_paused {
                tab.scroll_sync.paused = self.preferences.scroll_sync_paused;
            }
            if self.preferences.locale.language != previous.locale.language {
                // Discard outstanding parses with diagnostics from the previous language.
                tab.parse_job = None;
                tab.parsed_revision = tab.source_revision.wrapping_sub(1);
            }
            if let Some(date) = &date {
                tab.date.clone_from(date);
            }
            if locale_changed || self.preferences.proofing_language != previous.proofing_language {
                tab.schedule_layout(now);
            }
        }
        ctx.request_repaint();
    }

    fn save_preferences(&mut self) {
        self.preferences_error = self.preferences_path.as_deref().and_then(|path| {
            self.saved_preferences
                .save(path, &self.preferences)
                .err()
                .map(|error| {
                    tr_format!(
                        "Could not save settings. {error}",
                        "Kunne ikke lagre innstillingene. {error}"
                    )
                })
        });
    }

    fn show_message(&mut self, ctx: &egui::Context) {
        if let Some(message) = self.error.take() {
            let title = self.tab.title();
            self.ask(ctx, move || {
                native::document_message(&title, &message);
                Reply::Message
            });
        }
    }

    fn modal(&self) -> bool {
        self.window.pending()
            || self.pending.is_some()
            || self.tool_editor.is_some()
            || self.batch.is_some()
            || self.error.is_some()
            || self.preferences_open
            || self.about.is_some()
            || self.guide.is_some()
            || self.templates_open.is_some()
    }

    fn draw_window(&mut self, root: &mut egui::Ui, quitting: bool) {
        let ctx = &root.ctx().clone();
        if self.window.closing {
            return;
        }

        if ctx.input(|i| i.events.contains(&egui::Event::WindowFocused(true))) {
            self.refresh_tab_mode();
        }
        if let Tab::Markdown(tab) = &mut self.tab
            && self.pending.is_none()
            && !self.window.pending()
            && !self.preferences_open
            && let Some(next) = self.live.editor(
                ctx,
                tab.document.path.as_deref(),
                Self::text_id(),
                &tab.document.text,
            )
        {
            tab.document.text = next;
            tab.document_changed(true, self.preferences.auto_save);
        }
        if let Some(pending) = self.pending.take() {
            self.window.cancel_close(ctx);
            if let Some(reply) = pending.dialog.take_result() {
                if let Err(error) = self.finish_dialog(ctx, reply, pending.after_save) {
                    self.error = Some(error);
                }
                ctx.request_repaint();
            } else {
                self.pending = Some(pending);
            }
            // Paint behind the native panel, including on the completion frame.
            if !self.window.closing {
                self.workspace(root, self.tab.split(), false);
                if self.preferences_open {
                    self.show_preferences(ctx);
                }
            }
            return;
        }
        if self.window.pending() {
            if let Some((next, choice)) = self.window.decision(ctx)
                && let Err(error) = self.apply_choice(ctx, next, choice)
            {
                self.error = Some(error);
            }
            if !self.window.closing {
                self.workspace(root, self.tab.split(), false);
            }
            return;
        }
        let was_split = self.tab.split();
        #[cfg(windows)]
        {
            self.window.tab_menu = self.tab_menu();
        }
        let (actions, close_requested) = self.window.actions(
            root,
            self.modal(),
            was_split,
            self.page_layout_open,
            self.tab.spelling_status(true),
        );
        let mut close_tab = false;
        for action in actions {
            if action == Action::CloseTab {
                close_tab = true;
                break;
            }
            self.action(ctx, action);
            if self.window.pending() || self.pending.is_some() {
                self.window.cancel_close(ctx);
                self.workspace(root, self.tab.split(), false);
                self.tab.checkpoint(ctx);
                return;
            }
        }
        let dialog_open = self.modal();
        if !dialog_open {
            self.settings_focus
                .resume(ctx, Self::text_id(), self.tab.serial());
        }
        if let Tab::Markdown(tab) = &mut self.tab {
            if Instant::now() >= tab.next_date_check {
                tab.refresh_date();
            }
            ctx.request_repaint_after(
                tab.next_date_check
                    .saturating_duration_since(Instant::now()),
            );
            if !dialog_open && self.window.focus_editor {
                // The previous frame's modal layer still blocks focus for one pass.
                if ctx.memory(|m| m.top_modal_layer().is_some()) {
                    ctx.request_repaint();
                } else {
                    self.window.focus(ctx, Self::text_id());
                }
            }
            if !dialog_open
                && let Some((settings, language)) =
                    tab.history
                        .input(ctx, Self::text_id(), &mut tab.document.text)
            {
                let mut settings = settings;
                for pdf in settings.linked_pdfs_mut() {
                    let _ = pdf.rebase(None, tab.document.path.as_deref());
                }
                tab.document.settings = settings;
                tab.document.proofing_language = language;
                tab.jump_to = None;
                tab.selected_range = None;
                tab.selected_heading = None;
                tab.document_changed(true, self.preferences.auto_save);
            }
            tab.watch.update(
                ctx,
                tab.document.path.as_deref(),
                tab.document.original_revision(),
            );
            if tab.remote_images.poll(ctx) {
                tab.schedule_layout(Instant::now());
            }
            if !dialog_open && tab.spelling.is_some() {
                tab.refresh_spelling(ctx, &self.preferences);
                if ctx.input_mut(|input| input.consume_shortcut(&spelling::EXIT)) {
                    tab.toggle_spelling(ctx);
                } else {
                    for (shortcut, action) in [
                        (&spelling::PREVIOUS, Action::SpellingPrevious),
                        (&spelling::NEXT, Action::SpellingNext),
                    ] {
                        if ctx.input_mut(|input| input.consume_shortcut(shortcut)) {
                            self.action(ctx, action);
                        }
                    }
                }
            }
            self.update_layout(ctx);
            if let Tab::Markdown(tab) = &mut self.tab
                && !tab.split
            {
                tab.view.clear();
            }
        }
        self.workspace(root, was_split, !dialog_open);
        self.show_tool_editor(ctx);
        if self.batch.as_mut().is_some_and(|batch| {
            batch.show(
                ctx,
                self.tab.markdown().map(|tab| &tab.document),
                self.preferences.proofing_language.identifier(),
            )
        }) {
            self.batch = None;
        }
        if self.preferences_open {
            self.show_preferences(ctx);
        }
        if self.about.as_mut().is_some_and(|about| about.show(ctx)) {
            self.about = None;
        }
        if self.guide.as_mut().is_some_and(|guide| guide.show(ctx)) {
            self.guide = None;
        }
        // A final keystroke and Close Tab, Close Window or Quit can arrive
        // together. Let the editor consume the input before checking for edits.
        if close_requested || quitting {
            self.action(ctx, Action::Close);
            self.window.cancel_close(ctx);
        } else if close_tab {
            self.action(ctx, Action::CloseTab);
        }
        if self.window.closing {
            return;
        }
        if self.window.pending() || self.pending.is_some() {
            self.tab.checkpoint(ctx);
            return;
        }
        self.update_layout(ctx);
        #[cfg(target_os = "macos")]
        if let Some(menu) = &self.window.menu {
            menu.sync(self.tab.split(), self.page_layout_open);
            menu.sync_tabs(self.tab_menu());
            let [active, previous, next] = self.tab.spelling_status(!dialog_open);
            menu.sync_spelling(active, previous, next);
        }
        if self.error.is_none() {
            self.show_templates(ctx);
        }
        if let Some(tab) = self.tab.markdown_mut()
            && let Err(error) =
                tab.autosave
                    .tick(ctx, self.preferences.auto_save, &mut tab.document)
        {
            self.error = Some(tab.save_message(&error.to_string()));
        }
        for tab in self.tabs.others.iter_mut().filter_map(Tab::markdown_mut) {
            if let Err(error) =
                tab.autosave
                    .tick(ctx, self.preferences.auto_save, &mut tab.document)
            {
                self.error.get_or_insert_with(|| {
                    tr_format!(
                        "Could not save {}. {error}",
                        "Kunne ikke lagre {}. {error}",
                        tab.document.title()
                    )
                });
                break;
            }
        }
        self.show_message(ctx);
        #[cfg(windows)]
        self.window
            .accept_external_files(ctx, self.preferences.open_in_tabs || self.can_reuse_blank());
        if let Some(path) = self.window.next_file(ctx, self.modal())
            && let Err(error) = self.open(ctx, path)
        {
            self.error = Some(error);
        }
        self.window.finish(ctx, &self.tab.title(), self.tab.dirty());
    }
}
impl eframe::App for Editor {
    fn clear_color(&self, visuals: &eframe::egui::Visuals) -> [f32; 4] {
        visuals.panel_fill.to_normalized_gamma_f32()
    }

    fn raw_input_hook(&mut self, _: &egui::Context, input: &mut egui::RawInput) {
        if self.pending.is_some() || self.window.pending() {
            // Even a reentrant repaint must leave the document and focus alone.
            input.events.clear();
        }
    }

    fn ui(&mut self, root: &mut eframe::egui::Ui, _: &mut eframe::Frame) {
        self.draw_window(root, false);
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        let ctx = egui::Context::default();
        for tab in self.tabs.others.iter_mut().chain([&mut self.tab]) {
            tab.checkpoint(&ctx);
        }
        if let Tab::Markdown(tab) = &mut self.tab {
            tab.parse_job = None;
            tab.remote_images = remote_images::RemoteImages::default();
            tab.view.clear();
        }
    }
}

#[cfg(test)]
mod tests;
