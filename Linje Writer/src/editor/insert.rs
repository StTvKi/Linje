//! Template dialogs and the element insertion tools.
use super::*;
pub(super) struct TemplateChooser {
    pub paths: Vec<PathBuf>,
    pub query: String,
}

impl TemplateChooser {
    fn rows(&self, ui: &mut egui::Ui) -> Option<std::ffi::OsString> {
        let query = self.query.trim().to_lowercase();
        let mut built_in = false;
        for (index, template) in templates::Template::ALL.into_iter().enumerate() {
            let label = format!("{}  ·  {}", template.name(), template.style().label());
            if !label.to_lowercase().contains(&query) {
                continue;
            }
            if !built_in {
                chrome::section(ui, tr("Built-in Templates", "Innebygde maler"));
                built_in = true;
            }
            if chrome::menu_row(ui, &label).clicked() {
                return Some(index.to_string().into());
            }
        }
        let mut custom = false;
        for path in &self.paths {
            let title = path.file_stem().unwrap_or_default().to_string_lossy();
            if !title.to_lowercase().contains(&query) {
                continue;
            }
            if !custom {
                if built_in {
                    ui.separator();
                }
                chrome::section(ui, tr("My Templates", "Mine maler"));
                custom = true;
            }
            if chrome::menu_row(ui, &title).clicked() {
                return Some(path.as_os_str().to_owned());
            }
        }
        if !built_in && !custom {
            ui.label(tr("No matches", "Ingen treff"));
        }
        None
    }
}

impl Editor {
    pub(super) fn show_templates(&mut self, ctx: &egui::Context) {
        if let Some(chooser) = &mut self.templates_open {
            let mut query = chooser.query.clone();
            let modal = dialog::show(
                ctx,
                ("document-template", tr("New from Template", "Ny fra mal")),
                dialog::Size::Small,
                |ui| {
                    chrome::search_field(
                        ui,
                        &mut query,
                        tr("Search templates and styles", "Søk i maler og stiler"),
                    );
                },
                "templates",
                |ui| dialog::body_frame().show(ui, |ui| chooser.rows(ui)).inner,
                |ui, result| (ui.button(tr("Cancel", "Avbryt")).clicked(), result),
            );
            chooser.query = query;
            if modal.inner.0 || modal.should_close() {
                self.templates_open = None;
            }
            if let Some(key) = modal.inner.1 {
                self.templates_open = None;
                if let Err(error) = self.open_document(ctx, WriterWindow::Template(key)) {
                    self.error = Some(error);
                }
            }
        }
    }

    pub(super) fn show_tool_editor(&mut self, ctx: &egui::Context) {
        let Some(tab) = self.tab.markdown_mut() else {
            return;
        };
        let Some(apply) = self
            .tool_editor
            .as_mut()
            .and_then(|editor| editor.show(ctx, &tab.document.settings))
        else {
            return;
        };
        if apply
            && let Some(element_editor::Editor::Simple(draft)) = &self.tool_editor
            && draft.origin != (tab.serial, tab.source_revision)
        {
            self.error = Some(
                tr(
                    "The document changed. Select the element again.",
                    "Dokumentet er endret. Velg elementet på nytt.",
                )
                .into(),
            );
            self.tool_editor = None;
            ctx.memory_mut(|m| m.request_focus(Self::text_id()));
            return;
        }
        if apply
            && let Some(element_editor::Editor::Table(table, _)) = &self.tool_editor
            && (table.origin != (tab.serial, tab.source_revision)
                || !table.matches(&tab.document.text))
        {
            self.error = Some(
                tr(
                    "The document changed. Select the table again.",
                    "Dokumentet er endret. Velg tabellen på nytt.",
                )
                .into(),
            );
            self.tool_editor = None;
            ctx.memory_mut(|m| m.request_focus(Self::text_id()));
            return;
        }
        if apply && let Some(element_editor::Editor::Note(draft)) = &mut self.tool_editor {
            if !draft.is_current(tab.source_revision, &tab.document.settings.notes) {
                self.error = Some(
                    tr(
                        "The document changed. Open Notes again.",
                        "Dokumentet er endret. Åpne Noter på nytt.",
                    )
                    .into(),
                );
                self.tool_editor = None;
                ctx.memory_mut(|m| m.request_focus(Self::text_id()));
                return;
            }
            if !draft.prepare(&tab.document) {
                return;
            }
        }
        if apply
            && let Some(element_editor::Editor::Image(draft)) = &mut self.tool_editor
            && !draft.prepare(&tab.document, (tab.serial, tab.source_revision))
        {
            return;
        }
        let editor = self.tool_editor.take().unwrap();
        cover::folio::disconnect_linje(ctx);
        let id = Self::text_id();
        ctx.memory_mut(|m| m.request_focus(id));
        if let element_editor::Editor::Simple(draft) = &editor
            && draft.origin == (tab.serial, tab.source_revision)
        {
            let mut state = TextEditState::load(ctx, id).unwrap_or_default();
            state.cursor.set_char_range(Some(draft.selection));
            state.store(ctx, id);
            if !apply {
                let [start, end] = draft.selection.sorted_cursors();
                tab.select_in_document(ctx, start.index.0..end.index.0, true);
                self.window.focus_editor = true;
            }
        }
        if !apply {
            return;
        }
        if let Some(change) = editor.finish(&tab.document.text) {
            self.apply_element(ctx, change);
        }
    }

    pub(super) fn apply_element(
        &mut self,
        ctx: &egui::Context,
        mut change: element_editor::Change,
    ) {
        let Some(tab) = self.tab.markdown_mut() else {
            return;
        };
        let title = change.title.take().map(|(number, page)| {
            let imported = page.imported().is_some();
            *tab.document.settings.title_mut(number) = page;
            (number, imported)
        });
        let note_caret = change.notes.take().map(|(settings, caret)| {
            tab.document.settings.notes = settings;
            caret
        });
        let mut at = Self::caret(ctx);
        let changed = change.changes_text(&tab.document.text);
        if changed {
            writing::edit_with_undo(
                ctx,
                Self::text_id(),
                &mut tab.document.text,
                |text, before| {
                    let after = change.apply(text, before);
                    markdown::refresh_table_charts(text, after.primary.index.0);
                    if let Some(caret) = note_caret {
                        at = caret;
                        return writing::cursors(at..at);
                    }
                    at = after.primary.index.0;
                    after
                },
            );
            tab.selected_heading = None;
            tab.select_in_document(ctx, at..at, true);
        }
        tab.document_changed(changed, self.preferences.auto_save);
        if let Some((number, imported)) = title {
            if imported {
                tab.split = true;
            }
            if tab.split {
                tab.scroll_sync.preview_movement = Some(PreviewMovement::TitlePage(number));
                tab.layout_document(&self.preferences);
            }
        }
    }

    pub(super) fn insert_markdown(&mut self, ctx: &egui::Context, action: toolbar::InsertAction) {
        let Some(tab) = self.tab.markdown_mut() else {
            return;
        };
        let id = Self::text_id();
        let editor = match action {
            toolbar::InsertAction::Editor(
                kind @ (markdown::Element::Code
                | markdown::Element::Callout
                | markdown::Element::Link),
                _,
            ) => {
                tab.parse_document(
                    tab.needs_paper(self.page_layout_open, self.preferences.outline),
                );
                let selection = TextEditState::load(ctx, id)
                    .and_then(|s| s.cursor.char_range())
                    .unwrap_or_else(|| writing::cursors(0..0));
                let target = tab
                    .editor_content
                    .targets
                    .iter()
                    .find(|t| t.kind == kind && t.contains(selection.primary.index.0));
                Some(
                    element_editor::simple::Draft::new(
                        kind,
                        &tab.document.text,
                        selection,
                        target,
                        (tab.serial, tab.source_revision),
                    )
                    .map(|d| element_editor::Editor::Simple(Box::new(d))),
                )
            }
            toolbar::InsertAction::Editor(kind, template) => {
                tab.parse_document(
                    tab.needs_paper(self.page_layout_open, self.preferences.outline),
                );
                Some(element_editor::Editor::open(
                    kind,
                    template,
                    &tab.document,
                    &tab.blocks,
                    Self::caret(ctx),
                    tab.target(ctx),
                ))
            }
            toolbar::InsertAction::EditNote | toolbar::InsertAction::NoteSettings => {
                let caret = Self::caret(ctx);
                let note = if matches!(action, toolbar::InsertAction::EditNote) {
                    let Some((note, _)) = tab.note_at(caret) else {
                        return;
                    };
                    Some(note)
                } else {
                    None
                };
                Some(
                    element_editor::note::Draft::new(
                        &tab.document,
                        tab.source_revision,
                        note,
                        caret,
                    )
                    .map(|draft| element_editor::Editor::Note(Box::new(draft))),
                )
            }
            _ => None,
        };
        if let Some(editor) = editor {
            match editor {
                Ok(mut editor) => {
                    if let element_editor::Editor::Image(draft) = &mut editor {
                        draft.origin = (tab.serial, tab.source_revision);
                    }
                    if let element_editor::Editor::Table(table, _) = &mut editor {
                        table.origin = (tab.serial, tab.source_revision);
                    }
                    self.tool_editor = Some(editor);
                    ctx.memory_mut(|m| m.stop_text_input());
                    ctx.request_repaint();
                }
                Err(message) => self.error = Some(message.into()),
            }
            return;
        }
        let mut selection = 0..0;
        let mut edit = |insert: &dyn Fn(&mut String, CCursorRange) -> CCursorRange| {
            writing::edit_with_undo(ctx, id, &mut tab.document.text, |text, before| {
                let after = insert(text, before);
                let [start, end] = after.sorted_cursors();
                selection = start.index.0..end.index.0;
                after
            });
        };
        match action {
            toolbar::InsertAction::Editor(..)
            | toolbar::InsertAction::EditNote
            | toolbar::InsertAction::NoteSettings => unreachable!(),
            toolbar::InsertAction::Markdown(insertion) => {
                edit(&|text, before| insertion.apply(text, before))
            }
            toolbar::InsertAction::List(task) => edit(&|text, before| list(text, before, task)),
            toolbar::InsertAction::Note(placement) => {
                selection = writing::insert_note(ctx, id, &mut tab.document, placement);
            }
        }
        tab.selected_heading = None;
        tab.document_changed(true, self.preferences.auto_save);
        tab.select_in_document(ctx, selection, true);
    }
}

impl MarkdownTab {
    pub(super) fn target(&self, ctx: &egui::Context) -> Option<&markdown::EditTarget> {
        if self.source_revision != self.parsed_revision {
            return None;
        }
        let caret = Editor::caret(ctx);
        self.editor_content
            .targets
            .iter()
            .find(|t| t.contains(caret))
    }
}

fn list(text: &mut String, before: CCursorRange, task: bool) -> CCursorRange {
    let mark = if task { "- [ ] " } else { "- " };
    if before.is_empty() {
        return writing::Insertion::Block(
            mark,
            if task {
                tr("Task", "Oppgave")
            } else {
                tr("Item", "Punkt")
            },
            "",
        )
        .apply(text, before);
    }
    let [a, b] = before.sorted_cursors();
    let byte = |c: CCursor| {
        text.char_indices()
            .nth(c.index.0)
            .map_or(text.len(), |p| p.0)
    };
    let start = text[..byte(a)].rfind('\n').map_or(0, |i| i + 1);
    let end = byte(b);
    let end = if text[..end].ends_with('\n') {
        end - 1
    } else {
        end + text[end..].find('\n').unwrap_or(text.len() - end)
    };
    let next = text[start..end]
        .split('\n')
        .map(|line| {
            let body = line.trim_start();
            if body.is_empty() {
                return line.to_string();
            }
            let indent = &line[..line.len() - body.len()];
            let plain = ["- ", "* ", "+ "]
                .iter()
                .find_map(|m| body.strip_prefix(m))
                .unwrap_or(body);
            let checked = ["[ ] ", "[x] ", "[X] "]
                .iter()
                .find_map(|m| plain.strip_prefix(m));
            if task && checked.is_some() {
                format!("{indent}- {plain}")
            } else {
                format!("{indent}{mark}{}", checked.unwrap_or(plain))
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let at = text[..start].chars().count();
    text.replace_range(start..end, &next);
    writing::cursors(at..at + next.chars().count())
}

#[test]
fn list_preserves_indent_unicode_checks_and_following_line() {
    let mut s = String::from("æ\n  to\n- [x] 三\nnext");
    let end = s.chars().count() - 4;
    let selected = list(&mut s, writing::cursors(0..end), true);
    assert_eq!(s, "- [ ] æ\n  - [ ] to\n- [x] 三\nnext");
    list(&mut s, selected, false);
    assert_eq!(s, "- æ\n  - to\n- 三\nnext");
}
