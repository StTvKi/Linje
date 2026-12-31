//! Linje Writer Markdown document and editor lifecycle.
use crate::locale::{pick as tr, tr_format};
mod insert;
mod navigator;
mod reader;
mod search;
mod tabs;
mod tracking;
#[cfg(target_os = "macos")]
pub(crate) mod windows;
use super::*;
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
const LAYOUT_DELAY: Duration = Duration::from_millis(180);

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
    templates_open: Option<Vec<PathBuf>>,
    recent: recent::Recent,
    tools_open: bool,
    preferences: Preferences,
    preferences_path: Option<PathBuf>,
    saved_preferences: preferences::Snapshot,
    preferences_error: Option<String>,
    preferences_open: bool,
    page_layout_open: bool,
    about: Option<about::About>,
    guide: Option<guide::Guide>,
    error: Option<String>,
}

struct Warning {
    message: String,
    source: Option<std::ops::Range<usize>>,
    line: Option<usize>,
}

impl Warning {
    fn row(&self) -> diagnostics::Row<'_> {
        diagnostics::Row {
            line: self.line,
            message: &self.message,
        }
    }
}

struct ParsedDocument {
    blocks: Arc<[markdown::Block]>,
    content: markdown::EditorContent,
    index: navigator::Index,
    wrapped_text: writing::WrappedText,
    remote_urls: Vec<String>,
}

impl ParsedDocument {
    fn new(blocks: Arc<[markdown::Block]>, source: &str) -> Self {
        let mut content = markdown::EditorContent::from_blocks(&blocks);
        content.targets = markdown::editor_targets(source, &blocks);
        let index = navigator::Index::new(&blocks, &content);
        // Prepare Unicode positions and syntax spans on the parser thread.
        // The actual glyph layout still belongs to egui on the UI thread.
        let mut wrapped_text = writing::WrappedText::default();
        wrapped_text.markdown(source, &blocks, &content.targets);
        let remote_urls = blocks
            .iter()
            .flat_map(|block| {
                let cells = match &block.kind {
                    markdown::BlockKind::TableRow { cells, .. } => cells.as_slice(),
                    _ => &[],
                };
                block.spans.iter().chain(cells.iter().flatten())
            })
            .filter_map(|span| match &span.image {
                Some(markdown::ImageSource::Remote(url)) => Some(url.clone()),
                _ => None,
            })
            .collect();
        Self {
            blocks,
            content,
            index,
            wrapped_text,
            remote_urls,
        }
    }
}

impl Editor {
    fn text_id() -> egui::Id {
        egui::Id::unique("document-text")
    }

    pub(crate) fn new(
        ctx: &egui::Context,
        screenshot: Option<PathBuf>,
        files: VecDeque<PathBuf>,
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
        let mut document = restored_document.unwrap_or_default();
        if screenshot.is_none()
            && separate
            && let Some(key) = std::env::var_os("LINJE_TEMPLATE")
        {
            match templates::load(&key) {
                Ok(template) => document = template,
                Err(error) => message = Some(error),
            }
        }
        preferences.theme.apply(ctx);
        install_fonts(ctx);
        let tab = Tab::new(document, autosave, &preferences, 0);
        let mut tabs = Tabs::default();
        // A multi-file capture must stay in its isolated window.
        if screenshot.is_some() && files.len() > 1 {
            preferences.open_in_tabs = true;
        }
        if message.is_some() && tab.document.dirty() {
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
        window: window::Window<Replacement>,
    ) -> Self {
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
            page_layout_open: false,
            about: None,
            guide: None,
            error: None,
        }
    }

    fn parse_document(&mut self) {
        if self.tab.parsed_revision != self.tab.source_revision {
            let blocks =
                markdown::parse_shared(&self.tab.document.text, self.tab.document.path.as_deref());
            self.apply_parse(ParsedDocument::new(blocks, &self.tab.document.text));
        }
    }

    fn layout_document(&mut self) {
        self.parse_document();
        let paper = Paper::compose(
            &self.tab.document,
            &self.tab.blocks,
            &self.tab.date,
            Some(&self.tab.remote_images),
            self.preferences.proofing_language.identifier(),
        );
        self.layout_ready(paper);
    }

    fn apply_parse(&mut self, parsed: ParsedDocument) {
        self.tab.blocks = parsed.blocks;
        self.tab.wrapped_text = parsed.wrapped_text;
        self.tab.editor_content = parsed.content;
        self.tab.index = parsed.index;
        self.tab.remote_urls = parsed.remote_urls;
        self.tab.parsed_revision = self.tab.source_revision;
        if !self.needs_paper() {
            self.tab.issues = Self::collect_issues(
                &self.tab.document,
                &self.tab.blocks,
                &self.tab.remote_images,
                None,
            );
        }
    }

    fn external_images_notice(&mut self, ui: &mut egui::Ui) {
        let missing = self.tab.remote_images.missing(self.tab.remote_urls.iter());
        if missing.is_empty() {
            return;
        }
        let load = egui::Frame::group(ui.style())
            .fill(ui.visuals().panel_fill)
            .show(ui, |ui| {
                ui.label(tr(
                    "External images are blocked in this preview.",
                    "Eksterne bilder er blokkert i denne forhåndsvisningen.",
                ));
                ui.button(tr("Load External Images…", "Last inn eksterne bilder…"))
                    .clicked()
            })
            .inner;
        ui.add_space(6.0);
        if load && native::confirm_external_images(missing.len()) {
            self.tab.remote_images.load(missing, ui.ctx());
            self.tab.schedule_layout(Instant::now());
        }
    }

    fn apply_layout(&mut self) {
        let paper = self.tab.preview_layout.compose(
            &self.tab.document,
            &self.tab.blocks,
            &self.tab.date,
            Some(&self.tab.remote_images),
            self.preferences.proofing_language.identifier(),
        );
        self.layout_ready(paper);
    }

    fn layout_ready(&mut self, paper: Paper) {
        use page_layout::PageFillFeedback;
        // Compare the two actual previews, without composing a second copy.
        if self.tab.layout_panel.page_fill == PageFillFeedback::Pending {
            let moved = paper.changed_page_breaks(&self.tab.paper);
            self.tab.layout_panel.page_fill = if moved > 0 {
                PageFillFeedback::Changed(moved)
            } else if let Some(page) = paper.first_changed_column_break(&self.tab.paper) {
                PageFillFeedback::ColumnChanged(page)
            } else if let Some(page) = paper.first_rewrapped_page(&self.tab.paper) {
                PageFillFeedback::Rewrapped(page)
            } else {
                PageFillFeedback::Changed(0)
            };
        }
        self.tab.paper = paper;
        self.tab.issues = Self::collect_issues(
            &self.tab.document,
            &self.tab.blocks,
            &self.tab.remote_images,
            Some(&self.tab.paper),
        );
        self.tab.next_layout = None;
        self.tab.view.clear();
        self.tab.scroll_sync.layout_rebuilt(
            self.tab.document.settings.title_page.enabled
                || self
                    .tab
                    .blocks
                    .iter()
                    .any(|b| matches!(b.kind, markdown::BlockKind::Title(_))),
        );
    }

    fn needs_paper(&self) -> bool {
        self.tab.split
            || self.page_layout_open && self.tab.layout_panel.pagination_visible()
            || self.preferences.outline && !self.tab.pdf_only && self.tab.navigator_needs_pages()
    }

    fn update_layout(&mut self, ctx: &egui::Context) {
        let needs_paper = self.needs_paper();
        if let Some((revision, job)) = &self.tab.parse_job {
            let revision = *revision;
            match job.try_recv() {
                Ok(parsed) => {
                    self.tab.parse_job = None;
                    if revision == self.tab.source_revision && revision != self.tab.parsed_revision
                    {
                        self.apply_parse(parsed);
                    }
                }
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => self.tab.parse_job = None,
            }
        }
        let Some(deadline) = self.tab.next_layout else {
            return;
        };
        // Even in Markdown-only mode the rail needs current source ranges.
        if !needs_paper && self.tab.parsed_revision == self.tab.source_revision {
            return;
        }
        let now = Instant::now();
        if now < deadline {
            ctx.request_repaint_after(deadline - now);
            return;
        }
        if self.tab.parsed_revision == self.tab.source_revision {
            if needs_paper {
                self.apply_layout();
            }
            return;
        }
        let source = self.tab.document.text.clone();
        let path = self.tab.document.path.clone();
        let repaint = ctx.clone();
        let (send, receive) = mpsc::sync_channel(1);
        let worker = thread::Builder::new()
            .name("Linje Writer Markdown".into())
            .spawn(move || {
                let blocks = markdown::parse_shared(&source, path.as_deref());
                if send.send(ParsedDocument::new(blocks, &source)).is_ok() {
                    repaint.request_repaint();
                }
            });
        if worker.is_ok() {
            self.tab.parse_job = Some((self.tab.source_revision, receive));
        } else {
            self.parse_document();
            ctx.request_repaint();
        }
    }

    fn refresh_date(&mut self) {
        let now = Instant::now();
        self.tab.next_date_check = now + DATE_CHECK_INTERVAL;
        let date = paper::today();
        if self.tab.date != date {
            self.tab.date = date;
            self.tab.schedule_layout(now);
        }
    }

    fn document_changed(&mut self, text_changed: bool) {
        self.tab.history.command(
            &self.tab.document.text,
            (
                self.tab.document.settings_with_absolute_cover(),
                self.tab.document.proofing_language,
            ),
        );
        let now = Instant::now();
        if text_changed {
            self.tab.navigator.highlight = None;
            self.tab.navigator.preview = None;
            self.tab.source_revision = self.tab.source_revision.wrapping_add(1);
            if let Some(review) = &mut self.tab.spelling {
                review.changed(now + LAYOUT_DELAY);
            }
        }
        self.tab.schedule_layout(now + LAYOUT_DELAY);
        self.tab
            .autosave
            .schedule(self.preferences.auto_save, &self.tab.document);
    }

    fn ask(&mut self, ctx: &egui::Context, run: impl FnOnce() -> Reply + 'static) {
        self.tab.autosave.checkpoint(ctx, true, &self.tab.document);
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
                    let tabs = self
                        .tabs
                        .others
                        .iter()
                        .filter_map(|tab| tab.document.path.as_deref());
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

    fn save_suggestion(&self) -> (String, Option<PathBuf>) {
        let doc = &self.tab.document;
        if let Some(path) = &doc.path {
            return (doc.title(), path.parent().map(ToOwned::to_owned));
        }
        let folder = self
            .preferences
            .default_folder
            .as_ref()
            .filter(|path| path.is_absolute() && path.is_dir())
            .cloned();
        let mode = self.preferences.suggested_name;
        if mode == preferences::SuggestedName::Untitled {
            return (doc.title(), folder);
        }
        // Saving can overtake the debounced parse after the last edit.
        let fresh;
        let content = if self.tab.parsed_revision == self.tab.source_revision {
            &self.tab.editor_content
        } else {
            fresh = markdown::EditorContent::from_blocks(&markdown::parse_shared(&doc.text, None));
            &fresh
        };
        let heading = content
            .headings
            .iter()
            .find(|h| !h.title.is_empty())
            .map_or("", |h| h.title.as_str());
        let date = self
            .preferences
            .locale
            .format()
            .filename(&native::local_date());
        (mode.filename(heading, &date, "md"), folder)
    }

    fn choose_destination(&mut self, ctx: &egui::Context) {
        let (title, directory) = self.save_suggestion();
        self.ask(ctx, move || {
            Reply::Save(native::document_target(&title, directory.as_deref()))
        });
    }

    fn save(&mut self, ctx: &egui::Context) -> Result<bool, String> {
        if let Some(path) = self.tab.document.path.clone() {
            self.save_at(ctx, path)
        } else {
            self.choose_destination(ctx);
            Ok(false)
        }
    }

    fn save_at(&mut self, ctx: &egui::Context, path: PathBuf) -> Result<bool, String> {
        let result = if self.tab.document.is_original(&path) {
            if self.tab.document.external_change().unwrap_or(true) {
                self.resolve_file_change(ctx);
                return Ok(false);
            }
            self.save_to(path, self.tab.document.original_revision().cloned())
        } else {
            SaveTarget::inspect(path)
                .map_err(|e| e.to_string())
                .and_then(|target| self.write_at(ctx, target))
        };
        self.save_result(ctx, result)
    }

    fn save_message(&self, error: &str) -> String {
        let status = if self.tab.document.dirty() && self.tab.autosave.draft_current() {
            tr(
                "Your edits are still open in Linje Writer and saved in a local recovery draft.",
                "Endringene dine er fortsatt åpne i Linje Writer og lagret i et lokalt gjenopprettingsutkast.",
            )
        } else if self.tab.document.dirty() {
            tr(
                "Your edits are still open in Linje Writer. There is no confirmed recovery draft of the latest changes.",
                "Endringene dine er fortsatt åpne i Linje Writer. Det er ikke bekreftet at de siste endringene er lagret i et utkast.",
            )
        } else {
            tr(
                "Your document is still open in Linje Writer.",
                "Dokumentet er fortsatt åpent i Linje Writer.",
            )
        };
        tr_format!(
            "Could not save the file. {status} Try Save As… to save elsewhere.\n\n{error}",
            "Kunne ikke lagre filen. {status} Bruk «Lagre som…» for å lagre et annet sted.\n\n{error}"
        )
    }

    fn save_result(
        &mut self,
        ctx: &egui::Context,
        result: Result<bool, String>,
    ) -> Result<bool, String> {
        result.map_err(|error| {
            self.tab.autosave.failed(&error);
            self.tab.autosave.checkpoint(ctx, true, &self.tab.document);
            self.save_message(&error)
        })
    }

    fn write_at(&mut self, ctx: &egui::Context, target: SaveTarget) -> Result<bool, String> {
        let SaveTarget { path, expected } = target;
        let saved = self.tab.document.original_revision();
        if self.tab.document.is_original(&path) {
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
        if self.tab.reader.is_some()
            || reader::is_pdf(&path)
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
        if self
            .tabs
            .others
            .iter()
            .any(|t| t.document.is_original(&path))
        {
            return Err(tr(
                "This file is open in another tab. Choose another file.",
                "Filen er åpen i en annen fane. Velg en annen fil.",
            )
            .into());
        }
        let previous_path = self.tab.document.path.clone();
        let saving_original = previous_path.as_ref() == Some(&path);
        if let Err(error) = self.tab.document.save_checked(path, expected.as_ref()) {
            if saving_original {
                self.tab.watch.reset();
                self.tab.watch.changed = self.tab.document.external_change().unwrap_or(true);
            }
            return Err(error.to_string());
        }
        self.tab.watch.reset();
        self.recent.remember(self.tab.document.path.as_deref());
        if previous_path != self.tab.document.path {
            self.tab.source_revision = self.tab.source_revision.wrapping_add(1);
            self.tab.schedule_layout(Instant::now());
        }
        self.tab.history.boundary();
        self.tab.autosave.saved();
        Ok(true)
    }

    fn resolve_file_change(&mut self, ctx: &egui::Context) {
        let Some(path) = self.tab.document.path.clone() else {
            return;
        };
        let revision = self.tab.document.original_revision().cloned();
        let dirty = self.tab.document.dirty();
        let source = self.tab.document.current_source();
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
        let Some(path) = self.tab.document.path.clone() else {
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
                if !self
                    .tab
                    .document
                    .original_revision()
                    .is_some_and(|saved| saved.matches_saved(&found))
                {
                    return Err(file_io::changed().to_string());
                }
                self.tab.document.path = Some(new);
                self.tab.layout_panel.clear_pagination_feedback();
                self.tab.source_revision = self.tab.source_revision.wrapping_add(1);
                self.tab.remote_images = Default::default();
                self.layout_document();
                self.tab.watch.reset();
                self.tab
                    .autosave
                    .schedule(self.preferences.auto_save, &self.tab.document);
                self.tab.autosave.checkpoint(ctx, true, &self.tab.document);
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
        self.tab.exported = None;
        let replacement = replacement.with_structure_lines();
        self.tab.clear_draft()?;
        self.live = Default::default();
        self.tab.history = history::History::new(
            &replacement.text,
            (
                replacement.settings_with_absolute_cover(),
                replacement.proofing_language,
            ),
        );
        let reload = replacement.path.is_some() && replacement.path == self.tab.document.path;
        let state = if reload {
            self.tab.view.clear();
            writing::reloaded_state(
                ctx,
                Self::text_id(),
                &self.tab.document.text,
                &replacement.text,
            )
        } else {
            self.tab.view = PageView::new(tabs::scroll_id("pdf-pages", self.tab.serial));
            self.tab.scroll_sync.reset_document();
            TextEditState::default()
        };
        cover::folio::disconnect_linje(ctx);
        self.tab.warnings = Default::default();
        if replacement.path.is_none() || replacement.text.trim().is_empty() {
            self.tab.pdf_only = false;
        }
        self.tab.layout_panel.clear_pagination_feedback();
        self.tab.document = replacement;
        self.tab.preview_layout = Default::default();
        self.tab.parse_job = None;
        self.recent.remember(self.tab.document.path.as_deref());
        self.tab.source_revision = self.tab.source_revision.wrapping_add(1);
        self.tab.spelling = None;
        self.tab.remote_images = remote_images::RemoteImages::default();
        self.tab.watch.reset();
        self.tab.selected_heading = None;
        if !reload {
            self.tab.navigator = Default::default();
        }
        self.tab.navigator.highlight = None;
        self.tab.navigator.preview = None;
        self.tab.selected_range = None;
        self.tab.jump_to = None;
        state.store(ctx, Self::text_id());
        if self.needs_paper() {
            self.parse_document();
            self.apply_layout();
        } else {
            // Release the previous document's pages and warnings. Source only
            // needs the outline and tools until preview, print or export.
            self.tab.paper = Paper::compose(&Document::default(), &[], &self.tab.date, None, None);
            self.parse_document();
            self.tab.schedule_layout(Instant::now());
        }
        Ok(())
    }

    fn file_status(&mut self, ui: &mut egui::Ui) {
        if self.tab.watch.changed && ui.button(self.tab.watch.conflict_label()).clicked() {
            self.resolve_file_change(ui.ctx());
        }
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

    fn markdown_export_suggestion(&self) -> (String, Option<PathBuf>) {
        let (name, directory) = self.save_suggestion();
        let name = PathBuf::from(name);
        let stem = name.file_stem().unwrap_or_default().to_string_lossy();
        let title = tr_format!("{stem} - export.md", "{stem} - eksport.md");
        (title, directory)
    }

    fn share_markdown(
        &mut self,
        ctx: &egui::Context,
        action: Action,
        confirm: impl FnOnce(&str, &str) -> bool,
    ) -> Result<(), String> {
        let doc = &self.tab.document;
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
        let (title, directory) = self.markdown_export_suggestion();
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
        if let Some(reader) = &mut self.tab.reader {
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
                self.templates_open = Some(
                    templates::custom(&PRODUCT.directory()).map_err(|error| error.to_string())?,
                );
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
                let doc = &self.tab.document;
                let package = docx::export(
                    doc,
                    self.preferences.proofing_language.identifier(),
                    &self.tab.remote_images.snapshot(),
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
                self.refresh_date();
                self.layout_document();
                if !Self::confirm_output(self.output_warning()) {
                    return Ok(());
                }
                native::print_paper(&self.tab.paper)?;
            }
            Action::Close => self.request_replacement(ctx, Replacement::Close)?,

            Action::Markdown | Action::Split => {
                self.tab.pdf_only = false;
                self.tab.split = action == Action::Split;
            }
            Action::Preferences => {
                ctx.memory_mut(|memory| memory.stop_text_input());
                self.about = None;
                self.guide = None;
                self.page_layout_open = false;
                self.preferences_open = true;
            }
            Action::Diagnostics => self.tab.warnings.open = !self.tab.warnings.open,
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
                if self.tab.spelling.take().is_some() {
                    egui::Popup::close_all(ctx);
                }
                self.tab.pdf_only = false;
                self.tab.find.open = true;
                self.tab.find.focus = true;
                self.tab.find.replace = action == Action::Replace;
            }
            Action::FindNext | Action::FindPrevious => {
                self.tab.pdf_only = false;
                self.navigate_find(ctx, action == Action::FindPrevious);
            }
            Action::Spelling => {
                self.tab.pdf_only = false;
                self.toggle_spelling(ctx)
            }
            Action::SpellingPrevious => self.review_action(ctx, spelling::ReviewAction::Previous),
            Action::SpellingNext => self.review_action(ctx, spelling::ReviewAction::Next),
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
            if let Some(pdf) = &mut self.tab.reader {
                pdf.reload();
                ctx.request_repaint();
                return Ok(());
            }
            if self.tab.document.external_change().unwrap_or(true) {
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
        if self.tab.reader.is_some() {
            return true;
        }
        self.tab.autosave.checkpoint(ctx, true, &self.tab.document);
        !self.tab.document.dirty()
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
                    self.tab.split = true;
                }
            }
        }
        self.window.focus_editor = true;
        ctx.request_repaint();
        Ok(())
    }

    fn select_in_document(
        &mut self,
        ctx: &egui::Context,
        range: std::ops::Range<usize>,
        focus: bool,
    ) {
        let id = Self::text_id();
        self.tab.pdf_only = false;
        self.tab.jump_to = Some(range.start);
        self.tab.selected_range = Some(range);
        if focus {
            ctx.memory_mut(|memory| memory.request_focus(id));
        }
        ctx.request_repaint();
    }

    fn caret(ctx: &egui::Context) -> usize {
        TextEditState::load(ctx, Self::text_id())
            .and_then(|s| s.cursor.char_range())
            .map_or(0, |range| range.primary.index.0)
    }
    fn workspace(&mut self, root: &mut eframe::egui::Ui, was_split: bool, escape_active: bool) {
        let ctx = &root.ctx().clone();
        if let Some(reader) = &mut self.tab.reader {
            if let Err(error) = reader.top(root, escape_active) {
                self.error = Some(error)
            }
            self.tab_bar(root);
            if let Some(reader) = &mut self.tab.reader {
                reader.show(root, self.tab.serial, &mut self.recent, escape_active)
            }
            return;
        }
        let compact = root.available_width() < navigator::COMPACT_WIDTH;
        let nav_open = self.navigator_visible(compact);
        toolbar::top_panel(ctx, "toolbar").show(root, |ui| {
            ui.with_layout(egui::Layout::left_to_right(Align::Center), |ui| {
                toolbar::tools_button(ui, &mut self.tools_open, &mut self.tab.pdf_only);
                if toolbar::Button::side_panel(
                    ui,
                    tr("Navigator", "Oversikt"),
                    false,
                    nav_open && !self.tab.pdf_only,
                )
                .clicked()
                {
                    self.preferences.outline = self.tab.pdf_only || !nav_open;
                    if !self.preferences.outline {
                        self.tab.navigator.highlight = None;
                    } else if compact {
                        self.show_page_layout(ctx, false);
                    }
                    self.tab.pdf_only = false;
                    self.save_preferences();
                }
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if toolbar::Button::Layout(self.page_layout_open)
                        .show(ui)
                        .clicked()
                    {
                        self.action(ctx, Action::PageLayout);
                    }
                    ui.separator();
                    if toolbar::Button::Spelling(self.tab.spelling.is_some())
                        .show(ui)
                        .clicked()
                    {
                        self.action(ctx, Action::Spelling);
                    }
                    if toolbar::Button::Find(self.tab.find.open).show(ui).clicked() {
                        if self.tab.find.open {
                            self.close_find(ctx);
                        } else {
                            self.action(ctx, Action::Find);
                        }
                    }
                    toolbar::views(ui, &mut self.tab.split, &mut self.tab.pdf_only);
                    if self.tab.pdf_only {
                        self.tab.find.open = false;
                        self.tab.spelling = None;
                    }
                });
            });
        });
        self.tab_bar(root);
        if self.tab.reader.is_some() {
            return;
        }
        if !was_split && self.tab.split && self.tab.next_layout.is_some() {
            self.update_layout(ctx);
        }
        if was_split != self.tab.split && self.tab.split && !self.tab.scroll_sync.paused {
            self.tab
                .scroll_sync
                .preview_movement
                .get_or_insert(PreviewMovement::Reveal);
        }

        // Reserve the full window width before either side panel takes space.
        toolbar::status_panel(ctx, "word-count").show(root, |ui| {
            if self.tab.watch.changed || self.tab.autosave.recovery_failed() {
                ui.horizontal(|ui| {
                    self.file_status(ui);
                    self.tab.autosave.recovery_warning(ui);
                });
            }
            if let Some(path) = self.tab.exported.clone() {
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
                        self.tab.exported = None
                    }
                });
            }
            let count = self.tab.editor_content.word_count;
            let unit = if count == 1 {
                tr("word", "ord")
            } else {
                tr("words", "ord")
            };
            let mut jump = false;
            let current = self.warnings_current();
            let auto_save = self.preferences.auto_save;
            let paused = self.preferences.scroll_sync_paused;
            let (line, column) = self.tab.scroll_sync.line_column;
            toolbar::status(
                ui,
                &mut self.tab.view.zoom,
                self.tab.split,
                &mut self.tab.scroll_sync,
                (
                    &mut self.preferences.auto_save,
                    &self.tab.autosave,
                    &self.tab.document,
                    &self.tab.watch,
                ),
                current && !self.tab.issues.is_empty(),
                |ui| {
                    toolbar::counts(ui, Some(format!("{count} {unit}")), (line + 1, column + 1));
                    if current && let Some(first) = self.tab.issues.first() {
                        jump = self.tab.warnings.status(
                            ui,
                            diagnostics::Kind::Warnings,
                            self.tab.issues.len(),
                            first.row(),
                        );
                    }
                },
            );
            if auto_save != self.preferences.auto_save || paused != self.tab.scroll_sync.paused {
                let previous = Preferences {
                    auto_save,
                    ..self.preferences.clone()
                };
                self.preferences.scroll_sync_paused = self.tab.scroll_sync.paused;
                self.apply_preferences(ctx, previous);
            }
            if jump {
                self.visit_warning(ctx, 0);
            }
        });
        if self.tab.warnings.open {
            self.warning_list(root);
        }
        if self.page_layout_open {
            self.page_layout(root);
        }
        if self.tab.pdf_only && self.tab.spelling.is_none() && !self.tab.find.open {
            crate::preview::full_page(root, |ui| self.preview(ui, escape_active));
            return;
        }
        self.tab.pdf_only = false;
        let nav_open = self.navigator_visible(compact);
        if self.tools_open
            && let Some(action) = toolbar::insert_panel(
                root,
                self.target(ctx).map(|t| t.kind),
                self.note_at(Self::caret(ctx)).is_some(),
                self.tab.document.settings.notes.placement,
                nav_open,
            )
        {
            self.insert_markdown(ctx, action);
        }
        if nav_open {
            self.navigator(root);
        }
        if self.tab.split {
            crate::preview::split_panel(root, nav_open, |ui| self.preview(ui, escape_active));
        }
        crate::preview::editor_panel(
            root,
            self,
            |editor, ui| {
                if editor.tab.find.open {
                    editor.find_bar(ui, escape_active);
                } else if editor.tab.spelling.is_some() {
                    editor.spelling_bar(ui);
                }
            },
            Self::edit,
        );
    }

    fn note_at(&self, offset: usize) -> Option<(&markdown::EditorNote, bool)> {
        if self.tab.source_revision != self.tab.parsed_revision {
            return None;
        }
        self.tab.editor_content.notes.iter().find_map(|note| {
            if note.definition.contains(&offset) {
                Some((note, true))
            } else if note
                .references
                .iter()
                .any(|r| r.start <= offset && offset <= r.end)
            {
                Some((note, false))
            } else {
                None
            }
        })
    }

    fn edit(&mut self, ui: &mut egui::Ui) {
        let font = chrome::theme(ui).source_font(self.preferences.editor_size.clamp(11, 22) as f32);
        let lines = self.preferences.line_numbers.then(|| {
            self.tab
                .document
                .text
                .bytes()
                .filter(|byte| *byte == b'\n')
                .count()
                + 1
        });
        let margin = crate::preview::text_margin(ui, &font, lines);
        let id = Self::text_id();
        let jump = self.tab.jump_to.take().map(CCursor::new);
        if let Some(cursor) = jump {
            let mut state = TextEditState::load(ui.ctx(), id).unwrap_or_default();
            if let Some(range) = self.tab.selected_range.take() {
                writing::set_selection(&mut state, range);
            } else {
                state.cursor.set_char_range(Some(CCursorRange::one(cursor)));
                ui.memory_mut(|memory| memory.request_focus(id));
            }
            state.store(ui.ctx(), id);
        }
        let area = self.tab.scroll_sync.editor_area(ui, &self.tab.source_id);
        let editor_target = self.tab.scroll_sync.editor_target(ui, id);
        // A divider press resizes the workspace. Keep focus in the source
        // so TextEdit does not collapse the selection on the next frame.
        let ctx = ui.ctx().clone();
        let keep_focus = ctx.input(|i| i.pointer.primary_pressed())
            && ctx.output(|o| {
                matches!(
                    o.cursor_icon,
                    egui::CursorIcon::ResizeHorizontal
                        | egui::CursorIcon::ResizeEast
                        | egui::CursorIcon::ResizeWest
                )
            });
        let restore = keep_focus.then(|| {
            ctx.options_mut(|o| {
                std::mem::replace(
                    &mut o.input_options.surrender_focus_on,
                    egui::SurrenderFocusOn::Never,
                )
            })
        });
        let scroll = area.show_viewport(ui, |ui, viewport| {
            let output = egui::TextEdit::multiline(&mut self.tab.document.text)
                .id(id)
                .font(font.clone())
                .interactive(self.tool_editor.is_none() && self.batch.is_none())
                .layouter(&mut |ui, text, width| {
                    let text = text.as_str();
                    self.tab.history.source(ui.ctx(), text);
                    self.tab.wrapped_text.layout(ui, text, width, &font)
                })
                .desired_width(f32::INFINITY)
                .desired_rows(22)
                .frame(egui::Frame::NONE.inner_margin(margin))
                .hint_text(tr("Write in Markdown", "Skriv i Markdown"))
                .show(ui);
            let changed = output.response.changed();
            let handled = self.tab.scroll_sync.editor_response(
                ui,
                &output,
                viewport,
                editor_target,
                jump.map(|c| self.tab.navigator.preview.take().unwrap_or(c.index.0)),
            );
            if let Some(cursor) = jump {
                let rect = output
                    .galley
                    .pos_from_cursor(cursor)
                    .translate(output.galley_pos.to_vec2());
                ui.scroll_to_rect(rect, Some(Align::Center));
            }
            if !changed {
                self.tab.navigator.mark(ui, &output);
                if let Some(pointer) = output.response.hover_pos() {
                    let cursor = output.galley.cursor_from_pos(pointer - output.galley_pos);
                    if let Some((note, definition)) = self.note_at(cursor.index.0)
                        && (!definition
                            || cursor.index.0
                                <= note.definition.start + note.id.chars().count() + 3)
                    {
                        let command = ui.input(|i| i.modifiers.command && !i.modifiers.alt);
                        if command {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        let hint = if definition {
                            tr("Go to reference", "Gå til henvisning")
                        } else {
                            tr("Go to note", "Gå til note")
                        };
                        let click = if cfg!(windows) {
                            tr("Ctrl-click", "Ctrl-klikk")
                        } else {
                            tr("⌘-click", "⌘-klikk")
                        };
                        egui::Response::clone(&output.response)
                            .on_hover_text(format!("{}\n{click} · {hint}", note.preview));
                        if command && output.response.clicked() {
                            let target = if definition {
                                note.references[0].start
                            } else {
                                note.definition.start
                            };
                            self.select_in_document(ui.ctx(), target..target, true);
                        }
                    }
                }
                if self.warnings_current() {
                    for issue in &self.tab.issues {
                        if let Some(source) = &issue.source {
                            writing::underline(ui, &output, source.clone(), &issue.message);
                        }
                    }
                }
                if self.tab.find.open {
                    writing::highlight(ui, &output, &self.tab.find.matches, self.tab.find.current);
                }
                if let Some(mark) = self
                    .tab
                    .spelling
                    .as_mut()
                    .and_then(|review| review.mark(self.tab.source_revision))
                {
                    mark.show(ui, &output);
                }
            }
            if self.preferences.line_numbers {
                paint_line_numbers(ui, &output);
            }
            (output, viewport.top(), handled)
        });
        if let Some(previous) = restore {
            ctx.options_mut(|o| o.input_options.surrender_focus_on = previous);
        }
        self.tab.scroll_sync.editor_scrolled(ui, &scroll);
        let (output, _, _) = scroll.inner;
        self.tab
            .history
            .selection(ui.ctx(), id, output.response.changed());
        if let Some(range) = output.state.cursor.char_range() {
            let position = writing::line_column(&output.galley, range.primary);
            if position != self.tab.scroll_sync.line_column {
                self.tab.scroll_sync.line_column = position;
                ui.ctx().request_repaint();
            }
        }
        if output.response.changed() {
            if let Some(range) = output.state.cursor.char_range()
                && markdown::refresh_table_charts(
                    &mut self.tab.document.text,
                    range.primary.index.0,
                )
            {
                self.tab.history.finish_source_edit(&self.tab.document.text);
            }
            self.tab.selected_heading = None;
            self.document_changed(true);
            ui.ctx().request_repaint();
        }
    }

    fn preview(&mut self, ui: &mut egui::Ui, interactive: bool) {
        if self.tab.document.text.trim().is_empty()
            && !self.tab.document.settings.title_page.enabled
        {
            if let Some(path) = self.recent.show(
                ui,
                self.tab.document.path.is_none() && !self.tab.document.dirty() && interactive,
            ) && let Err(error) = self.open(ui.ctx(), path)
            {
                self.error = Some(error);
            }
            return;
        }
        self.external_images_notice(ui);
        self.tab.view.show(
            ui,
            &self.tab.paper,
            &mut self.tab.scroll_sync,
            interactive,
            self.tab.next_layout.is_none(),
        );
        if let Some(at) = self.tab.scroll_sync.edit_source.take()
            && interactive
            && self.tab.next_layout.is_none()
            && self.tab.source_revision == self.tab.parsed_revision
            && let Some(kind) = self
                .tab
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
        self.about = None;
        self.guide = None;
        self.preferences_open = false;
        if open && !self.page_layout_open {
            self.tab.layout_panel.cancel_slider_drafts();
        }
        self.page_layout_open = open;
        ctx.request_repaint();
    }

    fn collect_issues(
        doc: &Document,
        blocks: &[markdown::Block],
        images: &remote_images::RemoteImages,
        paper: Option<&Paper>,
    ) -> Vec<Warning> {
        if doc.text.is_empty() && !doc.settings.title_page.enabled {
            return vec![];
        }
        let mut issues = ark_desktop::export::located(doc, blocks, Some(images));
        issues.sort_by_key(|issue| issue.source.as_ref().map(|s| s.start));
        if let Some(paper) = paper {
            let mut messages = std::collections::BTreeSet::new();
            ark_desktop::export::margins(paper, &mut messages);
            if let Some(error) = paper.cover_error() {
                messages.insert(error.to_string());
            }
            issues.extend(
                messages
                    .into_iter()
                    .map(|message| ark_desktop::export::Issue {
                        message,
                        source: None,
                    }),
            );
        }
        // Source ranges are ordered character offsets. Walk the source once
        // per parse so the status bar never rescans the document on repaint.
        let mut chars = doc.text.chars();
        let mut at = 0;
        let mut line = 1;
        issues
            .into_iter()
            .map(|issue| {
                let number = issue.source.as_ref().map(|range| {
                    line += chars
                        .by_ref()
                        .take(range.start - at)
                        .filter(|&c| c == '\n')
                        .count();
                    at = range.start;
                    line
                });
                Warning {
                    line: number,
                    source: issue.source,
                    message: issue.message,
                }
            })
            .collect()
    }

    fn warnings_current(&self) -> bool {
        self.tab.source_revision == self.tab.parsed_revision
            && (!self.needs_paper() || self.tab.next_layout.is_none())
    }

    fn warning_list(&mut self, root: &mut egui::Ui) {
        let rows = self
            .warnings_current()
            .then(|| self.tab.issues.iter().map(Warning::row).collect::<Vec<_>>());
        let title = self.tab.document.title();
        let kind = diagnostics::Kind::Warnings;
        match self.tab.warnings.show(
            root,
            kind,
            (self.tab.serial, self.tab.source_revision),
            &title,
            rows.as_deref(),
        ) {
            Some(diagnostics::Action::Jump(index)) => self.visit_warning(root.ctx(), index),
            Some(diagnostics::Action::Save(report)) => {
                let paths = std::iter::once(&self.tab)
                    .chain(&self.tabs.others)
                    .filter_map(|t| t.document.path.clone())
                    .collect();
                let directory = self
                    .tab
                    .document
                    .path
                    .as_ref()
                    .and_then(|p| p.parent())
                    .map(PathBuf::from);
                self.tab
                    .warnings
                    .save(root.ctx(), kind, &title, directory, paths, report);
            }
            None => (),
        }
    }

    fn visit_warning(&mut self, ctx: &egui::Context, index: usize) {
        if let Some(range) = self.tab.issues[index].source.clone() {
            self.select_in_document(ctx, range, true);
        } else {
            let cover_issue = self
                .tab
                .paper
                .cover_error()
                .is_some_and(|error| error.to_string() == self.tab.issues[index].message);
            if cover_issue
                && let Some(number) = self.tab.paper.cover_error_number()
                && let Some(start) = self
                    .tab
                    .blocks
                    .iter()
                    .find(|b| b.title_number() == Some(number))
                    .and_then(|b| b.source_start)
            {
                self.select_in_document(ctx, start..start, true);
                if let Some(target) = self
                    .tab
                    .editor_content
                    .targets
                    .iter()
                    .find(|t| t.start() == start)
                    && let Ok(editor) = element_editor::Editor::open(
                        markdown::Element::TitlePage,
                        None,
                        &self.tab.document,
                        &self.tab.blocks,
                        start,
                        Some(target),
                    )
                {
                    self.tool_editor = Some(editor);
                }
            } else {
                self.show_page_layout(ctx, true);
                self.tab.layout_panel.open_header_footer();
            }
        }
    }

    fn output_warning(&self) -> Option<String> {
        let mut issues = ark_desktop::export::issues(
            &self.tab.document,
            &self.tab.blocks,
            Some(&self.tab.remote_images),
        );
        ark_desktop::export::margins(&self.tab.paper, &mut issues);
        (!issues.is_empty()).then(|| ark_desktop::export::summary(issues.iter().cloned()))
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
        ctx.stop_dragging();
        self.refresh_date();
        // An image can change without an edit to the Markdown.
        self.layout_document();
        self.tab.paper.check_cover().map_err(|e| e.to_string())?;
        let warning = self.output_warning();
        let title = PathBuf::from(self.tab.document.title()).with_extension("pdf");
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
        let path = target.path.clone();
        let original = self.tab.document.path.as_deref();
        let covers: Vec<_> = self
            .tab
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
        self.tab.exported = Some(path.clone());
        if self.preferences.open_pdf {
            self.open(ctx, path)?
        }
        Ok(())
    }

    fn page_layout(&mut self, root: &mut eframe::egui::Ui) {
        let ctx = &root.ctx().clone();
        self.tab.layout_panel.saved_control = self.tab.document.saved_control();
        self.tab
            .layout_panel
            .sync_markers(self.tab.parsed_revision, &self.tab.blocks);
        self.tab.layout_panel.empty_source = self.tab.document.text.trim().is_empty();
        self.tab.layout_panel.adjusted_paragraphs = (self.tab.next_layout.is_none()
            && self.tab.parsed_revision == self.tab.source_revision)
            .then_some(self.tab.paper.adjusted_paragraphs);
        self.tab.layout_panel.local_adjustments =
            if self.tab.parsed_revision == self.tab.source_revision {
                self.tab.index.spacing.len()
            } else {
                0
            };
        self.tab.layout_panel.local_spacing = if self.tab.layout_panel.local_adjustment_visible() {
            self.local_spacing(ctx)
        } else {
            None
        };
        let pagination =
            |layout: &document::PageLayout| (layout.pagination_balance, layout.fine_tuning_step());
        let old_fill = pagination(&self.tab.document.settings.layout);
        let (change, export) = page_layout::show(
            root,
            &mut self.tab.document.settings,
            &self.tab.paper.warnings,
            &mut self.tab.layout_panel,
            &mut self.tab.document.proofing_language,
            self.preferences.proofing_language,
        );
        if std::mem::take(&mut self.tab.layout_panel.show_note_settings) {
            self.insert_markdown(ctx, toolbar::InsertAction::NoteSettings);
        }
        if std::mem::take(&mut self.tab.layout_panel.show_adjustments) {
            self.show_adjustments(root);
        }
        if let Some(edit) = self.tab.layout_panel.spacing_edit.take() {
            self.apply_spacing(ctx, edit);
        }
        if let Some(change) = change {
            use page_layout::PageFillFeedback;
            // Consecutive key presses can arrive before the next preview.
            // Never compare against stale text or unrelated layout edits.
            let compare = old_fill != pagination(&self.tab.document.settings.layout)
                && (self.tab.next_layout.is_none()
                    || self.tab.layout_panel.page_fill == PageFillFeedback::Pending);
            self.document_changed(false);
            if compare {
                self.tab.layout_panel.page_fill = PageFillFeedback::Pending;
            }
            self.tab.scroll_sync.layout_changed(change);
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
            self.tab.document.path.as_deref(),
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
        for tab in &mut self.tabs.others {
            if self.preferences.auto_save != previous.auto_save {
                tab.autosave
                    .set_enabled(self.preferences.auto_save, &tab.document);
            }
            tab.scroll_sync.paused = self.preferences.scroll_sync_paused;
            if self.preferences.locale != previous.locale
                || self.preferences.proofing_language != previous.proofing_language
            {
                tab.parse_job = None;
                tab.parsed_revision = tab.source_revision.wrapping_sub(1);
                tab.next_date_check = Instant::now();
                tab.schedule_layout(Instant::now());
            }
        }
        if self.preferences.auto_save != previous.auto_save {
            self.tab
                .autosave
                .set_enabled(self.preferences.auto_save, &self.tab.document);
        }
        if self.preferences.locale != previous.locale {
            self.preferences.locale.install();
            if self.preferences.locale.language != previous.locale.language {
                // Parsed blocks can contain human-readable formula and diagram errors.
                self.tab.parse_job = None;
                self.tab.parsed_revision = self.tab.source_revision.wrapping_sub(1);
            }
            self.tab.date = paper::today();
            self.tab.schedule_layout(Instant::now());
        }
        if self.preferences.theme != previous.theme {
            self.preferences.theme.apply(ctx);
        }
        if self.preferences.proofing_language != previous.proofing_language {
            self.tab.schedule_layout(Instant::now());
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
            let title = self.tab.document.title();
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
        if self.tab.reader.is_none()
            && self.pending.is_none()
            && !self.window.pending()
            && !self.preferences_open
            && let Some(next) = self.live.editor(
                ctx,
                self.tab.document.path.as_deref(),
                Self::text_id(),
                &self.tab.document.text,
            )
        {
            self.tab.document.text = next;
            self.document_changed(true);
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
                self.workspace(root, self.tab.split, false);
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
                self.workspace(root, self.tab.split, false);
            }
            return;
        }
        let was_split = self.tab.split;
        let ready = self
            .tab
            .spelling
            .as_ref()
            .filter(|review| review.ready(self.tab.source_revision));
        #[cfg(windows)]
        {
            self.window.tab_menu = self.tab_menu();
        }
        let (actions, close_requested) = self.window.actions(
            root,
            self.modal(),
            self.tab.split,
            self.page_layout_open,
            [
                self.tab.spelling.is_some(),
                ready.is_some_and(spelling::Review::can_previous),
                ready.is_some_and(spelling::Review::can_next),
            ],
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
                self.workspace(root, self.tab.split, false);
                self.tab.autosave.checkpoint(ctx, true, &self.tab.document);
                return;
            }
        }
        let dialog_open = self.modal();
        if self.tab.reader.is_none() {
            if Instant::now() >= self.tab.next_date_check {
                self.refresh_date();
            }
            ctx.request_repaint_after(
                self.tab
                    .next_date_check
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
                    self.tab
                        .history
                        .input(ctx, Self::text_id(), &mut self.tab.document.text)
            {
                let mut settings = settings;
                for pdf in settings.linked_pdfs_mut() {
                    let _ = pdf.rebase(None, self.tab.document.path.as_deref());
                }
                self.tab.document.settings = settings;
                self.tab.document.proofing_language = language;
                self.tab.jump_to = None;
                self.tab.selected_range = None;
                self.tab.selected_heading = None;
                self.document_changed(true);
            }
            self.tab.watch.update(
                ctx,
                self.tab.document.path.as_deref(),
                self.tab.document.original_revision(),
            );
            if !dialog_open && self.tab.spelling.is_some() {
                self.refresh_spelling(ctx);
                if ctx.input_mut(|input| input.consume_shortcut(&spelling::EXIT)) {
                    self.toggle_spelling(ctx);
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
            if self.tab.remote_images.poll(ctx) {
                self.tab.schedule_layout(Instant::now());
            }
            self.update_layout(ctx);
            if !self.tab.split {
                self.tab.view.clear();
            }
        }
        self.workspace(root, was_split, !dialog_open);
        self.show_tool_editor(ctx);
        if self.batch.as_mut().is_some_and(|batch| {
            batch.show(
                ctx,
                &self.tab.document,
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
            self.tab.autosave.checkpoint(ctx, true, &self.tab.document);
            return;
        }
        if self.tab.reader.is_none() {
            self.update_layout(ctx);
        }
        #[cfg(target_os = "macos")]
        if let Some(menu) = &self.window.menu {
            menu.sync(self.tab.split, self.page_layout_open);
            menu.sync_tabs(self.tab_menu());
            let ready = self
                .tab
                .spelling
                .as_ref()
                .filter(|review| !dialog_open && review.ready(self.tab.source_revision));
            menu.sync_spelling(
                self.tab.spelling.is_some(),
                ready.is_some_and(spelling::Review::can_previous),
                ready.is_some_and(spelling::Review::can_next),
            );
        }
        if self.error.is_none() {
            self.show_templates(ctx);
        }
        if self.tab.reader.is_none()
            && let Err(error) =
                self.tab
                    .autosave
                    .tick(ctx, self.preferences.auto_save, &mut self.tab.document)
        {
            self.error = Some(self.save_message(&error.to_string()));
        }
        for tab in &mut self.tabs.others {
            if tab.reader.is_none()
                && let Err(error) =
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
        self.window
            .finish(ctx, &self.tab.title(), self.tab.document.dirty());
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
        for tab in &mut self.tabs.others {
            tab.autosave
                .checkpoint(&egui::Context::default(), true, &tab.document);
        }
        self.tab
            .autosave
            .checkpoint(&egui::Context::default(), true, &self.tab.document);
        self.tab.parse_job = None;
        self.tab.remote_images = remote_images::RemoteImages::default();
        self.tab.view.clear();
    }
}

#[cfg(test)]
mod tests;
