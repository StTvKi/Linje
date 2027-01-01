//! Editable Markdown state, source revisions and the derived page preview.
//! Saved PDFs have their own Reader and never enter this lifecycle.
use super::*;

const PREVIEW_DELAY: Duration = Duration::from_millis(80);
// Allow for an intervening layout and paint on large manuscripts when
// deciding whether successive edits belong to the same typing burst.
const TYPING_INTERVAL: Duration = Duration::from_millis(200);
const TYPING_PAUSE: Duration = Duration::from_millis(150);
const SPELLING_DELAY: Duration = Duration::from_millis(180);

pub(super) struct Warning {
    pub(super) message: String,
    pub(super) source: Option<std::ops::Range<usize>>,
    line: Option<usize>,
}

impl Warning {
    pub(super) fn row(&self) -> diagnostics::Row<'_> {
        diagnostics::Row {
            line: self.line,
            message: &self.message,
        }
    }
}

pub(super) struct ParsedDocument {
    blocks: Arc<[markdown::Block]>,
    content: markdown::EditorContent,
    index: navigator::Index,
    wrapped_text: writing::WrappedText,
    pub(super) remote_urls: Vec<String>,
}

impl ParsedDocument {
    pub(super) fn new(blocks: Arc<[markdown::Block]>, source: &str) -> Self {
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

pub(super) struct MarkdownTab {
    pub(super) exported: Option<PathBuf>,
    pub(super) serial: u64,
    source_id: String,
    pub(super) text_state: TextEditState,
    pub(super) document: Document,
    pub(super) history:
        history::History<(document::Settings, Option<preferences::ProofingLanguage>)>,
    wrapped_text: writing::WrappedText,
    pub(super) view: PageView,
    pub(super) find: writing::Find,
    pub(super) spelling: Option<spelling::Review>,
    pub(super) selected_range: Option<std::ops::Range<usize>>,
    pub(super) paper: Paper,
    pub(super) preview_layout: paper::PreviewLayout,
    pub(super) remote_images: remote_images::RemoteImages,
    remote_urls: Vec<String>,
    pub(super) source_revision: u64,
    pub(super) parsed_revision: u64,
    pub(super) blocks: Arc<[markdown::Block]>,
    pub(super) next_layout: Option<Instant>,
    pub(super) last_edit: Option<Instant>,
    pub(super) parse_job: Option<(u64, mpsc::Receiver<ParsedDocument>)>,
    pub(super) date: String,
    pub(super) next_date_check: Instant,
    pub(super) preview_only: bool,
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

impl MarkdownTab {
    #[cfg(test)]
    pub(super) fn reflow_pending(&self) -> bool {
        self.wrapped_text.reflow_pending()
    }

    pub(super) fn release_layout_caches(&mut self) {
        self.wrapped_text.release_rows();
        self.view.clear();
        self.preview_layout = Default::default();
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
        let issues = Self::collect_issues(&document, &blocks, &remote_images, Some(&paper));
        Self {
            exported: None,
            serial,
            source_id: tabs::scroll_id("markdown", serial),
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
            view: PageView::new(tabs::scroll_id("pdf-pages", serial)),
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
            last_edit: None,
            parse_job: None,
            date,
            next_date_check: Instant::now() + DATE_CHECK_INTERVAL,
            preview_only: false,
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

    pub(super) fn document_changed(&mut self, text_changed: bool, auto_save: bool) {
        self.history.command(
            &self.document.text,
            (
                self.document.settings_with_absolute_cover(),
                self.document.proofing_language,
            ),
        );
        let now = Instant::now();
        if text_changed {
            self.navigator.highlight = None;
            self.navigator.preview = None;
            self.source_revision = self.source_revision.wrapping_add(1);
            if let Some(review) = &mut self.spelling {
                review.changed(now + SPELLING_DELAY);
            }
        }
        // Respond quickly to an isolated edit. During continuous typing,
        // let nearby keystrokes share a single full pagination pass.
        let typing = self
            .last_edit
            .replace(now)
            .is_some_and(|last| now.duration_since(last) < TYPING_INTERVAL);
        self.schedule_layout(now + if typing { TYPING_PAUSE } else { PREVIEW_DELAY });
        self.autosave.schedule(auto_save, &self.document);
    }

    pub(super) fn select_in_document(
        &mut self,
        ctx: &egui::Context,
        range: std::ops::Range<usize>,
        focus: bool,
    ) {
        let id = Editor::text_id();
        self.preview_only = false;
        self.jump_to = Some(range.start);
        self.selected_range = Some(range);
        if focus {
            ctx.memory_mut(|memory| memory.request_focus(id));
        }
        ctx.request_repaint();
    }

    pub(super) fn note_at(&self, offset: usize) -> Option<(&markdown::EditorNote, bool)> {
        if self.source_revision != self.parsed_revision {
            return None;
        }
        self.editor_content.notes.iter().find_map(|note| {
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

    pub(super) fn edit(
        &mut self,
        ui: &mut egui::Ui,
        preferences: &Preferences,
        interactive: bool,
        layout_open: bool,
    ) {
        let font = chrome::theme(ui).source_font(preferences.editor_size.clamp(11, 22) as f32);
        let lines = preferences.line_numbers.then(|| {
            self.document
                .text
                .bytes()
                .filter(|byte| *byte == b'\n')
                .count()
                + 1
        });
        let margin = crate::preview::text_margin(ui, &font, lines);
        let id = Editor::text_id();
        let jump = self.jump_to.take().map(CCursor::new);
        if let Some(cursor) = jump {
            let mut state = TextEditState::load(ui.ctx(), id).unwrap_or_default();
            if let Some(range) = self.selected_range.take() {
                writing::set_selection(&mut state, range);
            } else {
                state.cursor.set_char_range(Some(CCursorRange::one(cursor)));
                ui.memory_mut(|memory| memory.request_focus(id));
            }
            state.store(ui.ctx(), id);
        }
        let area = self.scroll_sync.editor_area(ui, &self.source_id);
        let mut editor_target = self.scroll_sync.editor_target(ui, id);
        let pending = self.wrapped_text.reflow_pending();
        // Resolve all rows before input that can move the caret or selection
        // outside the viewport. Passive resizing can update unseen rows later.
        let resizing = jump.is_none()
            && ui.input(|i| {
                i.events.iter().all(|e| {
                    matches!(
                        e,
                        egui::Event::PointerMoved(_)
                            | egui::Event::MouseMoved(_)
                            | egui::Event::PointerButton { .. }
                            | egui::Event::PointerGone
                    )
                })
            });
        if pending && editor_target.is_none() {
            editor_target = self.scroll_sync.editor_anchor.map(paper::ReadingLine::at);
        }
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
            let output = egui::TextEdit::multiline(&mut self.document.text)
                .id(id)
                .font(font.clone())
                .interactive(interactive)
                .layouter(&mut |ui, text, width| {
                    let text = text.as_str();
                    self.history.source(ui.ctx(), text);
                    self.wrapped_text.layout_viewport(
                        ui,
                        text,
                        width,
                        &font,
                        resizing.then_some(viewport),
                    )
                })
                .desired_width(f32::INFINITY)
                .desired_rows(22)
                .frame(egui::Frame::NONE.inner_margin(margin))
                .hint_text(tr("Write in Markdown", "Skriv i Markdown"))
                .show(ui);
            if self.wrapped_text.reflow_pending() && !ui.input(|i| i.pointer.any_down()) {
                ui.ctx().request_repaint();
            }
            let changed = output.response.changed();
            let handled = self.scroll_sync.editor_response(
                ui,
                &output,
                viewport,
                editor_target,
                jump.map(|c| self.navigator.preview.take().unwrap_or(c.index.0)),
            );
            if let Some(cursor) = jump {
                let rect = output
                    .galley
                    .pos_from_cursor(cursor)
                    .translate(output.galley_pos.to_vec2());
                ui.scroll_to_rect(rect, Some(Align::Center));
            }
            if !changed {
                self.navigator.mark(ui, &output);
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
                if self.warnings_current(layout_open, preferences.outline) {
                    for issue in &self.issues {
                        if let Some(source) = &issue.source {
                            writing::underline(ui, &output, source.clone(), &issue.message);
                        }
                    }
                }
                if self.find.open {
                    writing::highlight(ui, &output, &self.find.matches, self.find.current);
                }
                if let Some(mark) = self
                    .spelling
                    .as_mut()
                    .and_then(|review| review.mark(self.source_revision))
                {
                    mark.show(ui, &output);
                }
            }
            if preferences.line_numbers {
                paint_line_numbers(ui, &output);
            }
            (output, viewport.top(), handled)
        });
        if let Some(previous) = restore {
            ctx.options_mut(|o| o.input_options.surrender_focus_on = previous);
        }
        self.scroll_sync.editor_scrolled(ui, &scroll);
        if resizing
            && !scroll.inner.0.response.clicked()
            && !scroll.inner.0.response.dragged()
            && (pending || self.wrapped_text.reflow_pending())
            && let Some(target) = editor_target
        {
            // Keep the original source character. Rounding to the start
            // of a newly wrapped row at each step would drift backwards.
            if self.wrapped_text.reflow_pending() {
                self.scroll_sync.editor_anchor = Some(target.start);
            }
            if (scroll.state.clamped_offset().y - scroll.inner.1).abs() > 1. {
                ctx.request_discard("Reanchor the source after wrapping earlier paragraphs");
            }
        }
        let (output, _, _) = scroll.inner;
        self.history
            .selection(ui.ctx(), id, output.response.changed());
        if let Some(range) = output.state.cursor.char_range() {
            let position = writing::line_column(&output.galley, range.primary);
            if position != self.scroll_sync.line_column {
                self.scroll_sync.line_column = position;
                ui.ctx().request_repaint();
            }
        }
        if output.response.changed() {
            if let Some(range) = output.state.cursor.char_range()
                && markdown::refresh_table_charts(&mut self.document.text, range.primary.index.0)
            {
                self.history.finish_source_edit(&self.document.text);
            }
            self.selected_heading = None;
            self.document_changed(true, preferences.auto_save);
            ui.ctx().request_repaint();
        }
    }

    pub(super) fn save_suggestion(&self, preferences: &Preferences) -> (String, Option<PathBuf>) {
        let doc = &self.document;
        if let Some(path) = &doc.path {
            return (doc.title(), path.parent().map(ToOwned::to_owned));
        }
        let folder = preferences
            .default_folder
            .as_ref()
            .filter(|path| path.is_absolute() && path.is_dir())
            .cloned();
        let mode = preferences.suggested_name;
        if mode == preferences::SuggestedName::Untitled {
            return (doc.title(), folder);
        }
        // Saving can overtake the debounced parse after the last edit.
        let fresh;
        let content = if self.parsed_revision == self.source_revision {
            &self.editor_content
        } else {
            fresh = markdown::EditorContent::from_blocks(&markdown::parse_shared(&doc.text, None));
            &fresh
        };
        let heading = content
            .headings
            .iter()
            .find(|h| !h.title.is_empty())
            .map_or("", |h| h.title.as_str());
        let date = preferences.locale.format().filename(&native::local_date());
        (mode.filename(heading, &date, "md"), folder)
    }

    pub(super) fn markdown_export_suggestion(
        &self,
        preferences: &Preferences,
    ) -> (String, Option<PathBuf>) {
        let (name, directory) = self.save_suggestion(preferences);
        let name = PathBuf::from(name);
        let stem = name.file_stem().unwrap_or_default().to_string_lossy();
        let title = tr_format!("{stem} - export.md", "{stem} - eksport.md");
        (title, directory)
    }

    pub(super) fn save_message(&self, error: &str) -> String {
        let status = if self.document.dirty() && self.autosave.draft_current() {
            tr(
                "Your edits are still open in Linje Writer and saved in a local recovery draft.",
                "Endringene dine er fortsatt åpne i Linje Writer og lagret i et lokalt gjenopprettingsutkast.",
            )
        } else if self.document.dirty() {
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

    pub(super) fn refresh_date(&mut self) {
        let now = Instant::now();
        self.next_date_check = now + DATE_CHECK_INTERVAL;
        let date = paper::today();
        if self.date != date {
            self.date = date;
            self.schedule_layout(now);
        }
    }

    pub(super) fn external_images_notice(&mut self, ui: &mut egui::Ui) {
        let missing = self.remote_images.missing(self.remote_urls.iter());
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
            self.remote_images.load(missing, ui.ctx());
            self.schedule_layout(Instant::now());
        }
    }

    pub(super) fn needs_paper(&self, layout: bool, outline: bool) -> bool {
        self.split
            || layout && self.layout_panel.pagination_visible()
            || outline && !self.preview_only && self.navigator_needs_pages()
    }

    pub(super) fn parse_document(&mut self, needs_paper: bool) {
        if self.parsed_revision != self.source_revision {
            let blocks = markdown::parse_shared(&self.document.text, self.document.path.as_deref());
            self.apply_parse(
                ParsedDocument::new(blocks, &self.document.text),
                needs_paper,
            );
        }
    }

    fn apply_parse(&mut self, parsed: ParsedDocument, needs_paper: bool) {
        self.blocks = parsed.blocks;
        self.wrapped_text
            .apply_markdown(parsed.wrapped_text, &self.document.text);
        self.editor_content = parsed.content;
        self.index = parsed.index;
        self.remote_urls = parsed.remote_urls;
        self.parsed_revision = self.source_revision;
        if !needs_paper {
            self.issues =
                Self::collect_issues(&self.document, &self.blocks, &self.remote_images, None);
        }
    }

    pub(super) fn update_layout(
        &mut self,
        ctx: &egui::Context,
        needs_paper: bool,
        preferences: &Preferences,
    ) {
        if let Some((revision, job)) = &self.parse_job {
            let revision = *revision;
            match job.try_recv() {
                Ok(parsed) => {
                    self.parse_job = None;
                    if revision == self.source_revision && revision != self.parsed_revision {
                        self.apply_parse(parsed, needs_paper);
                    }
                }
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => self.parse_job = None,
            }
        }
        let Some(deadline) = self.next_layout else {
            return;
        };
        // Even in Markdown-only mode the rail needs current source ranges.
        if !needs_paper && self.parsed_revision == self.source_revision {
            return;
        }
        let now = Instant::now();
        if now < deadline {
            ctx.request_repaint_after(deadline - now);
            return;
        }
        if self.parsed_revision == self.source_revision {
            if needs_paper {
                self.apply_layout(preferences);
            }
            return;
        }
        let source = self.document.text.clone();
        let path = self.document.path.clone();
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
            self.parse_job = Some((self.source_revision, receive));
        } else {
            self.parse_document(needs_paper);
            ctx.request_repaint();
        }
    }

    pub(super) fn layout_document(&mut self, preferences: &Preferences) {
        self.parse_document(true);
        let paper = Paper::compose(
            &self.document,
            &self.blocks,
            &self.date,
            Some(&self.remote_images),
            preferences.proofing_language.identifier(),
        );
        self.layout_ready(paper);
    }

    pub(super) fn apply_layout(&mut self, preferences: &Preferences) {
        let paper = self.preview_layout.compose(
            &self.document,
            &self.blocks,
            &self.date,
            Some(&self.remote_images),
            preferences.proofing_language.identifier(),
        );
        self.layout_ready(paper);
    }

    fn layout_ready(&mut self, paper: Paper) {
        use page_layout::PageFillFeedback;
        // Compare the two actual previews, without composing a second copy.
        if self.layout_panel.page_fill == PageFillFeedback::Pending {
            let moved = paper.changed_page_breaks(&self.paper);
            self.layout_panel.page_fill = if moved > 0 {
                PageFillFeedback::Changed(moved)
            } else if let Some(page) = paper.first_changed_column_break(&self.paper) {
                PageFillFeedback::ColumnChanged(page)
            } else if let Some(page) = paper.first_rewrapped_page(&self.paper) {
                PageFillFeedback::Rewrapped(page)
            } else {
                PageFillFeedback::Changed(0)
            };
        }
        self.paper = paper;
        self.issues = Self::collect_issues(
            &self.document,
            &self.blocks,
            &self.remote_images,
            Some(&self.paper),
        );
        self.next_layout = None;
        self.view.clear();
        self.scroll_sync.layout_rebuilt(
            self.document.settings.title_page.enabled
                || self
                    .blocks
                    .iter()
                    .any(|b| matches!(b.kind, markdown::BlockKind::Title(_))),
        );
    }

    pub(super) fn warnings_current(&self, layout_open: bool, outline: bool) -> bool {
        self.source_revision == self.parsed_revision
            && (!self.needs_paper(layout_open, outline) || self.next_layout.is_none())
    }

    pub(super) fn output_warning(&self) -> Option<String> {
        let mut issues =
            ark_desktop::export::issues(&self.document, &self.blocks, Some(&self.remote_images));
        ark_desktop::export::margins(&self.paper, &mut issues);
        (!issues.is_empty()).then(|| ark_desktop::export::summary(issues.iter().cloned()))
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
}
