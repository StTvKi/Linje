use super::*;

pub(super) struct Tab {
    // The text editor is dormant for a saved PDF. Its Document never owns the PDF path.
    pub(super) reader: Option<Box<reader::Reader>>,
    pub(super) exported: Option<PathBuf>,
    pub(super) serial: u64,
    pub(super) source_id: String,
    text_state: TextEditState,
    pub(super) document: Document,
    pub(super) history:
        history::History<(document::Settings, Option<preferences::ProofingLanguage>)>,
    pub(super) wrapped_text: writing::WrappedText,
    pub(super) view: PageView,
    pub(super) find: writing::Find,
    pub(super) spelling: Option<spelling::Review>,
    pub(super) selected_range: Option<std::ops::Range<usize>>,
    pub(super) paper: Paper,
    pub(super) preview_layout: paper::PreviewLayout,
    pub(super) remote_images: remote_images::RemoteImages,
    pub(super) remote_urls: Vec<String>,
    pub(super) source_revision: u64,
    pub(super) parsed_revision: u64,
    pub(super) blocks: Arc<[markdown::Block]>,
    pub(super) next_layout: Option<Instant>,
    pub(super) parse_job: Option<(u64, mpsc::Receiver<ParsedDocument>)>,
    pub(super) date: String,
    pub(super) next_date_check: Instant,
    pub(super) pdf_only: bool,
    pub(super) split: bool,
    pub(super) layout_panel: page_layout::PanelState,
    pub(super) editor_content: markdown::EditorContent,
    pub(super) issues: Vec<Warning>,
    pub(super) warnings: diagnostics::Panel,
    pub(super) navigator: navigator::Navigator,
    pub(super) index: navigator::Index,
    pub(super) selected_heading: Option<usize>,
    pub(super) jump_to: Option<usize>,
    pub(super) scroll_sync: ScrollSync,
    pub(super) autosave: Autosave,
    pub(super) watch: desktop::FileWatch,
}

pub(super) fn scroll_id(name: &str, serial: u64) -> String {
    if serial == 0 {
        name.into()
    } else {
        format!("{name}-{serial}")
    }
}

impl Tab {
    pub(super) fn path(&self) -> Option<&std::path::Path> {
        self.reader
            .as_ref()
            .map(|r| r.path.as_path())
            .or(self.document.path.as_deref())
    }
    pub(super) fn owns(&self, path: &std::path::Path) -> bool {
        self.path().is_some_and(|p| file_io::same_path(p, path))
    }
    pub(super) fn title(&self) -> String {
        self.reader
            .as_ref()
            .and_then(|r| r.path.file_name())
            .map_or_else(
                || self.document.title(),
                |s| s.to_string_lossy().into_owned(),
            )
    }
    fn pdf(path: PathBuf, prefs: &Preferences, serial: u64) -> Self {
        let mut tab = Self::new(Document::default(), Autosave::default(), prefs, serial);
        tab.reader = Some(reader::Reader::new(path));
        tab
    }
    pub(super) fn schedule_layout(&mut self, deadline: Instant) {
        self.layout_panel.clear_pagination_feedback();
        self.next_layout = Some(deadline);
    }

    pub(super) fn clear_draft(&mut self) -> Result<(), String> {
        self.autosave.clear().map_err(|error| {
            tr_format!(
                "Could not remove the recovery draft. {error}",
                "Kunne ikke fjerne gjenopprettingsutkastet. {error}"
            )
        })
    }

    pub(super) fn new(
        document: Document,
        autosave: Autosave,
        preferences: &Preferences,
        serial: u64,
    ) -> Self {
        let document = document.with_structure_lines();
        let date = paper::today();
        let ParsedDocument {
            blocks,
            content: editor_content,
            index,
            wrapped_text,
            remote_urls,
        } = ParsedDocument::new(
            markdown::parse_shared(&document.text, document.path.as_deref()),
            &document.text,
        );
        let remote_images = remote_images::RemoteImages::default();
        let mut preview_layout = paper::PreviewLayout::default();
        let paper = preview_layout.compose(
            &document,
            &blocks,
            &date,
            Some(&remote_images),
            preferences.proofing_language.identifier(),
        );
        let issues = Editor::collect_issues(&document, &blocks, &remote_images, Some(&paper));
        Self {
            reader: None,
            exported: None,
            serial,
            source_id: scroll_id("markdown", serial),
            text_state: TextEditState::default(),
            history: history::History::new(
                &document.text,
                (
                    document.settings_with_absolute_cover(),
                    document.proofing_language,
                ),
            ),
            document,
            wrapped_text,
            view: PageView::new(scroll_id("pdf-pages", serial)),
            find: writing::Find::default(),
            spelling: None,
            selected_range: None,
            paper,
            preview_layout,
            remote_images,
            remote_urls,
            source_revision: 0,
            parsed_revision: 0,
            blocks,
            next_layout: None,
            parse_job: None,
            date,
            next_date_check: Instant::now() + DATE_CHECK_INTERVAL,
            pdf_only: false,
            split: true,
            layout_panel: page_layout::PanelState::default(),
            editor_content,
            issues,
            warnings: Default::default(),
            navigator: Default::default(),
            index,
            selected_heading: None,
            jump_to: None,
            scroll_sync: ScrollSync::new(preferences.scroll_sync_paused),
            autosave,
            watch: desktop::FileWatch::default(),
        }
    }
}

#[derive(Default)]
pub(super) struct Tabs {
    pub(super) hidden: bool,
    pub(super) others: Vec<Tab>,
    active: usize,
    serial: u64,
    reveal: bool,
}

impl Tabs {
    pub(super) fn toggle(&mut self) {
        self.hidden = !self.hidden;
        self.reveal = true;
    }

    pub(super) fn restore_remaining(
        &mut self,
        base: Option<&std::path::Path>,
        prefs: &Preferences,
    ) {
        loop {
            // Keep the current locks while claiming other drafts from the interrupted session.
            let (store, draft) = Autosave::open(base, document::Recovery::restore);
            let Ok(Some(doc)) = draft else { break };
            self.serial += 1;
            let mut tab = Tab::new(doc, store, prefs, self.serial);
            tab.preview_layout = Default::default();
            self.others.push(tab);
        }
    }
}

impl Editor {
    pub(super) fn tab_menu(&self) -> native::TabMenu {
        let enabled = self.preferences.open_in_tabs;
        let multiple = !self.tabs.others.is_empty();
        // Keep existing and recovered documents reachable until the last sibling closes.
        native::TabMenu {
            enabled,
            multiple,
            reader: self.tab.reader.is_some(),
            visible: if enabled { !self.tabs.hidden } else { multiple },
        }
    }

    // A different Writer window can change the preference while this one
    // is inactive. Refresh on focus and file opens, without polling the disk.
    pub(super) fn refresh_tab_mode(&mut self) {
        if self.preferences_error.is_none()
            && let Some(base) = self
                .preferences_path
                .as_deref()
                .and_then(std::path::Path::parent)
            && let Ok(saved) = preferences::load::<Preferences>(base)
            && (saved.open_in_tabs != self.preferences.open_in_tabs
                || saved.open_pdf != self.preferences.open_pdf)
        {
            self.preferences.open_pdf = saved.open_pdf;
            self.preferences.open_in_tabs = saved.open_in_tabs;
            self.tabs.hidden = false;
            self.saved_preferences = preferences::Snapshot::new(&self.preferences);
        }
    }

    pub(super) fn can_reuse_blank(&self) -> bool {
        let doc = &self.tab.document;
        self.tab.reader.is_none()
            && (self.preferences.open_in_tabs || self.tabs.others.is_empty())
            && doc.path.is_none()
            && doc.text.is_empty()
            && !doc.dirty()
    }

    pub(super) fn load_document(request: WriterWindow) -> Result<Document, String> {
        match request {
            WriterWindow::File(path) => Document::load(path).map_err(|e| e.to_string()),
            WriterWindow::New => Ok(Document::default()),
            WriterWindow::Template(key) => templates::load(&key),
        }
    }

    pub(super) fn open_document(
        &mut self,
        ctx: &egui::Context,
        request: WriterWindow,
    ) -> Result<(), String> {
        #[cfg(target_os = "macos")]
        if self.window.managed {
            self.requests.push_back(request);
            ctx.request_repaint_of(egui::ViewportId::ROOT);
            return Ok(());
        }
        #[cfg(any(windows, test))]
        if self.needs_window(&request) {
            return (self.open_window)(request).map_err(|e| e.to_string());
        }
        self.open_here(ctx, request)
    }

    pub(super) fn needs_window(&self, request: &WriterWindow) -> bool {
        !self.preferences.open_in_tabs
            && (!self.can_reuse_blank() || matches!(request, WriterWindow::New))
    }

    pub(super) fn open_here(
        &mut self,
        ctx: &egui::Context,
        request: WriterWindow,
    ) -> Result<(), String> {
        if self.can_reuse_blank() && !matches!(request, WriterWindow::New) {
            if let WriterWindow::File(ref path) = request
                && reader::is_pdf(path)
            {
                self.live = Default::default();
                self.tab.clear_draft()?;
                self.tab = Tab::pdf(path.clone(), &self.preferences, self.tab.serial);
                self.window.focus_editor = false;
                ctx.memory_mut(|m| m.stop_text_input());
                ctx.request_repaint();
                return Ok(());
            }
            return self.request_replacement(ctx, Replacement::Open(request));
        }
        let next = self.new_tab(request, self.tabs.serial + 1)?;
        self.tabs.serial += 1;
        self.tabs.others.push(next);
        self.select_tab(ctx, self.tabs.others.len());
        Ok(())
    }

    pub(super) fn new_tab(&mut self, request: WriterWindow, serial: u64) -> Result<Tab, String> {
        if let WriterWindow::File(ref path) = request
            && reader::is_pdf(path)
        {
            return Ok(Tab::pdf(path.clone(), &self.preferences, serial));
        }
        let document = Self::load_document(request)?;
        let autosave = self
            .preferences_path
            .as_deref()
            .and_then(std::path::Path::parent)
            .map(|base| Autosave::with_directory(base.join("Recovery")))
            .unwrap_or_default();
        self.recent.remember(document.path.as_deref());
        Ok(Tab::new(document, autosave, &self.preferences, serial))
    }

    // Inactive tabs stay in display order, with a gap at the active index.
    pub(super) fn select_tab(&mut self, ctx: &egui::Context, index: usize) {
        if index == self.tabs.active {
            return;
        }
        let slot = index - usize::from(index > self.tabs.active);
        let next = self.tabs.others.remove(slot);
        if let Some(r) = &mut self.tab.reader {
            r.suspend()
        } else {
            self.tab.autosave.checkpoint(ctx, true, &self.tab.document);
        }
        self.tab.history.boundary();
        self.tab.view.clear();
        self.tab.preview_layout = Default::default();
        let old_index = self.tabs.active;
        let previous = self.activate(ctx, next, index);
        self.tabs
            .others
            .insert(old_index - usize::from(index < old_index), previous);
    }

    fn activate(&mut self, ctx: &egui::Context, mut next: Tab, index: usize) -> Tab {
        self.live = Default::default();
        ctx.stop_dragging();
        egui::Popup::close_all(ctx);
        self.tab.text_state = TextEditState::load(ctx, Self::text_id()).unwrap_or_default();
        std::mem::take(&mut next.text_state).store(ctx, Self::text_id());
        self.tabs.active = index;
        self.tabs.reveal = true;
        ctx.memory_mut(|m| m.stop_text_input());
        self.window.focus_editor = next.reader.is_none();
        ctx.request_repaint();
        std::mem::replace(&mut self.tab, next)
    }

    pub(super) fn close_current(&mut self, ctx: &egui::Context) -> Result<(), String> {
        self.tab.clear_draft()?;
        if self.tabs.others.is_empty() {
            self.window.terminate(ctx);
        } else {
            let index = self.tabs.active.min(self.tabs.others.len() - 1);
            let next = self.tabs.others.remove(index);
            self.activate(ctx, next, index);
        }
        Ok(())
    }

    pub(super) fn close_window(&mut self, ctx: &egui::Context) -> Result<(), String> {
        // Only a confirmed discard can leave the current tab dirty here.
        if self.tab.document.dirty() {
            self.close_current(ctx)?;
            if self.window.closing {
                return Ok(());
            }
        }
        // Keep saved tabs in place in case another document cancels the close.
        loop {
            if !self.tab.document.dirty() {
                let Some(slot) = self.tabs.others.iter().position(|t| t.document.dirty()) else {
                    break;
                };
                self.select_tab(ctx, slot + usize::from(slot >= self.tabs.active));
            }
            if !self.ready_to_replace(ctx)? {
                self.ask_before_replacement(ctx, Replacement::Close);
                return Ok(());
            }
        }
        for tab in &mut self.tabs.others {
            tab.clear_draft()?;
        }
        self.tab.clear_draft()?;
        self.window.terminate(ctx);
        Ok(())
    }

    pub(super) fn click_tab(&mut self, ctx: &egui::Context, index: usize, close: bool) {
        if close && index != self.tabs.active {
            let slot = index - usize::from(index > self.tabs.active);
            let tab = &mut self.tabs.others[slot];
            if !tab.document.dirty() {
                if let Err(error) = tab.clear_draft() {
                    self.error = Some(error);
                    return;
                }
                self.tabs.others.remove(slot);
                self.tabs.active -= usize::from(index < self.tabs.active);
                self.tabs.reveal = true;
                return;
            }
        }
        self.select_tab(ctx, index);
        if close {
            self.action(ctx, Action::CloseTab);
        }
    }

    pub(super) fn cycle_tab(&mut self, ctx: &egui::Context, previous: bool) {
        let count = self.tabs.others.len() + 1;
        let step = if previous { count - 1 } else { 1 };
        self.select_tab(ctx, (self.tabs.active + step) % count);
    }

    pub(super) fn select_existing(&mut self, ctx: &egui::Context, path: &std::path::Path) -> bool {
        if !self.tab.owns(path) {
            let Some(slot) = self.tabs.others.iter().position(|t| t.owns(path)) else {
                return false;
            };
            self.select_tab(ctx, slot + usize::from(slot >= self.tabs.active));
        }
        true
    }

    fn tab_list(&self, ui: &mut egui::Ui) -> Option<(usize, bool)> {
        ui.spacing_mut().item_spacing.x = 3.;
        let active = self.tabs.active;
        let (left, right) = self.tabs.others.split_at(active);
        let mut selected = None;
        for (index, tab) in left.iter().chain([&self.tab]).chain(right).enumerate() {
            let doc = &tab.document;
            let mut name = if tab.path().is_none() && tab.serial > 0 {
                tr_format!("Untitled {}.md", "Uten navn {}.md", tab.serial + 1)
            } else {
                tab.title()
            };
            if doc.dirty() {
                name.insert_str(0, "• ");
            }
            let title = ui
                .add_sized(
                    [146., 24.],
                    egui::Button::selectable(index == active, &name).truncate(),
                )
                .on_hover_text(
                    tab.path()
                        .map_or_else(|| name.clone(), |p| p.display().to_string()),
                );
            let close = ui
                .add(egui::Button::new("×").frame(false))
                .on_hover_text(tr_format!("Close {name}", "Lukk {name}"));
            let closing = close.clicked() || title.middle_clicked();
            if title.clicked() || closing {
                selected = Some((index, closing));
            }
            if index == active && self.tabs.reveal {
                ui.scroll_to_rect(title.rect.union(close.rect), None);
            }
            ui.separator();
        }
        selected
    }

    pub(super) fn tab_bar(&mut self, root: &mut egui::Ui) {
        if !self.tab_menu().visible {
            return;
        }
        let ctx = root.ctx().clone();
        let mut selected = None;
        let mut new = false;
        let enabled = !self.modal() && !self.window.closing;
        egui::Panel::top("document-tabs")
            .frame(toolbar::bar_frame(&ctx, 4))
            .show(root, |ui| {
                ui.add_enabled_ui(enabled, |ui| {
                    ui.horizontal(|ui| {
                        if self.preferences.open_in_tabs {
                            new = ui
                                .button("+")
                                .on_hover_text(tr("New tab", "Ny fane"))
                                .clicked();
                            ui.separator();
                        }
                        egui::ScrollArea::horizontal()
                            .id_salt("tab-list")
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                selected = ui.horizontal(|ui| self.tab_list(ui)).inner;
                            });
                    });
                });
            });
        self.tabs.reveal = false;
        if new {
            self.action(&ctx, Action::NewTab);
        } else if let Some((index, close)) = selected {
            self.click_tab(&ctx, index, close);
        }
    }
}
