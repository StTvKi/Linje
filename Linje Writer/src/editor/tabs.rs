use super::*;

pub(super) enum Tab {
    Markdown(Box<MarkdownTab>),
    Pdf {
        serial: u64,
        reader: Box<reader::Reader>,
    },
}

impl Tab {
    pub(super) fn pdf(path: PathBuf, serial: u64) -> Self {
        Self::Pdf {
            serial,
            reader: reader::Reader::new(path),
        }
    }

    pub(super) fn markdown(&self) -> Option<&MarkdownTab> {
        match self {
            Self::Markdown(tab) => Some(tab),
            Self::Pdf { .. } => None,
        }
    }

    pub(super) fn markdown_mut(&mut self) -> Option<&mut MarkdownTab> {
        match self {
            Self::Markdown(tab) => Some(tab),
            Self::Pdf { .. } => None,
        }
    }

    fn read_only() -> String {
        tr("PDF files are read-only.", "PDF-filer er skrivebeskyttet.").into()
    }

    pub(super) fn editable(&self) -> Result<&MarkdownTab, String> {
        self.markdown().ok_or_else(Self::read_only)
    }

    pub(super) fn editable_mut(&mut self) -> Result<&mut MarkdownTab, String> {
        self.markdown_mut().ok_or_else(Self::read_only)
    }

    pub(super) fn serial(&self) -> u64 {
        match self {
            Self::Markdown(tab) => tab.serial,
            Self::Pdf { serial, .. } => *serial,
        }
    }

    pub(super) fn path(&self) -> Option<&std::path::Path> {
        match self {
            Self::Markdown(tab) => tab.document.path.as_deref(),
            Self::Pdf { reader, .. } => Some(&reader.path),
        }
    }

    pub(super) fn owns(&self, path: &std::path::Path) -> bool {
        self.path().is_some_and(|p| file_io::same_path(p, path))
    }

    pub(super) fn title(&self) -> String {
        match self {
            Self::Markdown(tab) => tab.document.title(),
            Self::Pdf { reader, .. } => reader
                .path
                .file_name()
                .unwrap_or(reader.path.as_os_str())
                .to_string_lossy()
                .into_owned(),
        }
    }

    pub(super) fn dirty(&self) -> bool {
        self.markdown().is_some_and(|tab| tab.document.dirty())
    }

    pub(super) fn split(&self) -> bool {
        self.markdown().is_some_and(|tab| tab.split)
    }

    pub(super) fn spelling_status(&self, interactive: bool) -> [bool; 3] {
        let Some(tab) = self.markdown() else {
            return [false; 3];
        };
        let ready = tab
            .spelling
            .as_ref()
            .filter(|review| interactive && review.ready(tab.source_revision));
        [
            tab.spelling.is_some(),
            ready.is_some_and(spelling::Review::can_previous),
            ready.is_some_and(spelling::Review::can_next),
        ]
    }

    pub(super) fn checkpoint(&mut self, ctx: &egui::Context) {
        if let Self::Markdown(tab) = self {
            tab.autosave.checkpoint(ctx, true, &tab.document);
        }
    }

    pub(super) fn clear_draft(&mut self) -> Result<(), String> {
        match self {
            Self::Markdown(tab) => tab.clear_draft(),
            Self::Pdf { .. } => Ok(()),
        }
    }
}

pub(super) fn scroll_id(name: &str, serial: u64) -> String {
    if serial == 0 {
        name.into()
    } else {
        format!("{name}-{serial}")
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
            let mut tab = MarkdownTab::new(doc, store, prefs, self.serial);
            tab.preview_layout = Default::default();
            self.others.push(Tab::Markdown(Box::new(tab)));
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
            reader: matches!(self.tab, Tab::Pdf { .. }),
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
        (self.preferences.open_in_tabs || self.tabs.others.is_empty())
            && self.tab.markdown().is_some_and(|tab| {
                let doc = &tab.document;
                doc.path.is_none() && doc.text.is_empty() && !doc.dirty()
            })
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
                self.tab.clear_draft()?;
                self.activate(
                    ctx,
                    Tab::pdf(path.clone(), self.tab.serial()),
                    self.tabs.active,
                );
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
            return Ok(Tab::pdf(path.clone(), serial));
        }
        let document = Self::load_document(request)?;
        let autosave = self
            .preferences_path
            .as_deref()
            .and_then(std::path::Path::parent)
            .map(|base| Autosave::with_directory(base.join("Recovery")))
            .unwrap_or_default();
        self.recent.remember(document.path.as_deref());
        Ok(Tab::Markdown(Box::new(MarkdownTab::new(
            document,
            autosave,
            &self.preferences,
            serial,
        ))))
    }

    // Inactive tabs stay in display order, with a gap at the active index.
    pub(super) fn select_tab(&mut self, ctx: &egui::Context, index: usize) {
        if index == self.tabs.active {
            return;
        }
        let slot = index - usize::from(index > self.tabs.active);
        let next = self.tabs.others.remove(slot);
        match &mut self.tab {
            Tab::Pdf { reader, .. } => reader.suspend(),
            Tab::Markdown(tab) => {
                tab.autosave.checkpoint(ctx, true, &tab.document);
                tab.history.boundary();
                tab.view.clear();
                tab.preview_layout = Default::default();
                tab.text_state = TextEditState::load(ctx, Self::text_id()).unwrap_or_default();
            }
        }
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
        match &mut next {
            Tab::Markdown(tab) => std::mem::take(&mut tab.text_state).store(ctx, Self::text_id()),
            // The previous cursor and undo stack belong only to its Markdown tab.
            Tab::Pdf { .. } => ctx.data_mut(|data| data.remove::<TextEditState>(Self::text_id())),
        }
        self.tabs.active = index;
        self.tabs.reveal = true;
        ctx.memory_mut(|m| m.stop_text_input());
        self.window.focus_editor = matches!(next, Tab::Markdown(_));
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
        if self.tab.dirty() {
            self.close_current(ctx)?;
            if self.window.closing {
                return Ok(());
            }
        }
        // Keep saved tabs in place in case another document cancels the close.
        loop {
            if !self.tab.dirty() {
                let Some(slot) = self.tabs.others.iter().position(Tab::dirty) else {
                    break;
                };
                self.select_tab(ctx, slot + usize::from(slot >= self.tabs.active));
            }
            if !self.ready_to_replace(ctx) {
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
            if !tab.dirty() {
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
            let mut name = if tab.path().is_none() && tab.serial() > 0 {
                tr_format!("Untitled {}.md", "Uten navn {}.md", tab.serial() + 1)
            } else {
                tab.title()
            };
            if tab.dirty() {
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
