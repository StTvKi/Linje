//! Template dialogs and the element insertion tools.
use super::*;
impl Editor {
    pub(super) fn show_templates(&mut self, ctx: &egui::Context) {
        if let Some(list) = &self.templates_open {
            let modal = dialog::show(
                ctx,
                ("document-template", tr("New from Template", "Ny fra mal")),
                [490.0, 420.0],
                |_| {},
                "templates",
                |ui| {
                    dialog::body_frame()
                        .show(ui, |ui| {
                            chrome::section(ui, tr("Built-in Templates", "Innebygde maler"));
                            for template in templates::Template::ALL {
                                let label =
                                    format!("{}  ·  {}", template.name(), template.style().label());
                                if chrome::menu_row(ui, &label).clicked() {
                                    return Some(Ok(template.document()));
                                }
                            }
                            if !list.is_empty() {
                                ui.separator();
                                chrome::section(ui, tr("My Templates", "Mine maler"));
                                for path in list {
                                    let title =
                                        path.file_stem().unwrap_or_default().to_string_lossy();
                                    if chrome::menu_row(ui, &title).clicked() {
                                        return Some(Document::load(path.clone()).map(|doc| {
                                            Document::from_template(
                                                doc.settings_with_absolute_cover(),
                                                doc.text,
                                            )
                                        }));
                                    }
                                }
                            }
                            None
                        })
                        .inner
                },
                |ui, result| (ui.button(tr("Cancel", "Avbryt")).clicked(), result),
            );
            if modal.inner.0 || modal.should_close() {
                self.templates_open = None;
            }
            if let Some(result) = modal.inner.1 {
                self.templates_open = None;
                let result = result
                    .map_err(|error| {
                        tr_format!(
                            "Could not open the template. {error}",
                            "Kunne ikke åpne malen. {error}"
                        )
                    })
                    .and_then(|document| {
                        self.open_document(ctx, Replacement::Template(Box::new(document)))
                    });
                if let Err(error) = result {
                    self.error = Some(error);
                }
            }
        }
    }

    pub(super) fn target(&self, ctx: &egui::Context) -> Option<&markdown::EditTarget> {
        if self.tab.source_revision != self.tab.parsed_revision {
            return None;
        }
        let caret = Self::caret(ctx);
        self.tab
            .editor_content
            .targets
            .iter()
            .find(|t| t.contains(caret))
    }

    pub(super) fn show_tool_editor(&mut self, ctx: &egui::Context) {
        let Some(apply) = self
            .tool_editor
            .as_mut()
            .and_then(|editor| editor.show(ctx, &self.tab.document.settings))
        else {
            return;
        };
        if apply && let Some(element_editor::Editor::Note(draft)) = &mut self.tool_editor {
            if !draft.is_current(self.tab.source_revision, &self.tab.document.settings.notes) {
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
            if !draft.prepare(&self.tab.document) {
                return;
            }
        }
        let editor = self.tool_editor.take().unwrap();
        cover::folio::disconnect_linje(ctx);
        let id = Self::text_id();
        ctx.memory_mut(|m| m.request_focus(id));
        if !apply {
            return;
        }
        if let Some(change) = editor.finish(&self.tab.document.text) {
            self.apply_element(ctx, change);
        }
    }

    pub(super) fn apply_element(
        &mut self,
        ctx: &egui::Context,
        mut change: element_editor::Change,
    ) {
        let title = change.title.take().map(|(number, page)| {
            let imported = page.imported().is_some();
            *self.tab.document.settings.title_mut(number) = page;
            (number, imported)
        });
        let note_caret = change.notes.take().map(|(settings, caret)| {
            self.tab.document.settings.notes = settings;
            caret
        });
        let mut at = Self::caret(ctx);
        let changed = change.changes_text(&self.tab.document.text);
        if changed {
            writing::edit_with_undo(
                ctx,
                Self::text_id(),
                &mut self.tab.document.text,
                |text, before| {
                    let after = change.apply(text, before);
                    if let Some(caret) = note_caret {
                        at = caret;
                        return writing::cursors(at..at);
                    }
                    at = after.primary.index.0;
                    after
                },
            );
            self.tab.selected_heading = None;
            self.select_in_document(ctx, at..at, true);
        }
        self.document_changed(changed);
        if let Some((number, imported)) = title {
            if imported {
                self.tab.split = true;
            }
            if self.tab.split {
                self.tab.scroll_sync.preview_movement = Some(PreviewMovement::TitlePage(number));
                self.layout_document();
            }
        }
    }

    pub(super) fn insert_markdown(&mut self, ctx: &egui::Context, action: toolbar::InsertAction) {
        let id = Self::text_id();
        let editor = match action {
            toolbar::InsertAction::Editor(kind, template) => {
                self.parse_document();
                Some(element_editor::Editor::open(
                    kind,
                    template,
                    &self.tab.document,
                    &self.tab.blocks,
                    Self::caret(ctx),
                    self.target(ctx),
                ))
            }
            toolbar::InsertAction::EditNote | toolbar::InsertAction::NoteSettings => {
                let caret = Self::caret(ctx);
                let note = if matches!(action, toolbar::InsertAction::EditNote) {
                    let Some((note, _)) = self.note_at(caret) else {
                        return;
                    };
                    Some(note)
                } else {
                    None
                };
                Some(
                    element_editor::note::Draft::new(
                        &self.tab.document,
                        self.tab.source_revision,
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
                Ok(editor) => {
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
            writing::edit_with_undo(ctx, id, &mut self.tab.document.text, |text, before| {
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
            toolbar::InsertAction::Link => edit(&link),
            toolbar::InsertAction::List(task) => edit(&|text, before| list(text, before, task)),
            toolbar::InsertAction::Note(placement) => {
                selection = writing::insert_note(ctx, id, &mut self.tab.document, placement);
            }
            toolbar::InsertAction::LocalImage { copy } => {
                if copy && self.tab.document.path.is_none() {
                    self.error = Some(
                        tr(
                            "Save the document first to create its images folder.",
                            "Lagre dokumentet først for å opprette bildemappen.",
                        )
                        .into(),
                    );
                    return;
                }
                ctx.memory_mut(|memory| memory.stop_text_input());
                let Some(path) = native::image_panel() else {
                    ctx.memory_mut(|memory| memory.request_focus(id));
                    return;
                };
                let path = if copy {
                    match copy_image(self.tab.document.path.as_deref().unwrap(), &path) {
                        Ok(path) => path,
                        Err(error) => {
                            self.error = Some(error.to_string());
                            return;
                        }
                    }
                } else {
                    path
                };
                let destination =
                    writing::image_destination(&path, self.tab.document.path.as_deref());
                edit(&|text, before| writing::insert_image(text, before, &destination));
            }
        }
        self.tab.selected_heading = None;
        self.document_changed(true);
        self.select_in_document(ctx, selection, true);
    }
}

fn copy_image(document: &std::path::Path, source: &std::path::Path) -> std::io::Result<PathBuf> {
    use std::{fs, io};
    let folder = document.with_file_name("images");
    if ark_desktop::assets::local_image(source).is_none() {
        return Err(io::Error::other(tr(
            "Cannot read this image.",
            "Kan ikke lese dette bildet.",
        )));
    }
    match fs::create_dir(&folder) {
        Ok(()) => (),
        Err(e)
            if e.kind() == io::ErrorKind::AlreadyExists && folder.symlink_metadata()?.is_dir() => {}
        Err(e) => return Err(e),
    }
    let original = file_io::image_revision(source)?;
    let bytes = fs::read(source)?;
    if original.confirm_contents(source, &[&bytes])?.is_none() {
        return Err(file_io::changed());
    }
    let stem = source
        .file_stem()
        .ok_or_else(file_io::changed)?
        .to_string_lossy();
    let ext = source
        .extension()
        .ok_or_else(file_io::changed)?
        .to_string_lossy();
    for i in 1..=10000 {
        let target = folder.join(if i == 1 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem} {i}.{ext}")
        });
        if target == source {
            return Ok(target);
        }
        match file_io::write_checked(&target, &bytes, None) {
            Ok(_) => return Ok(target),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(file_io::changed())
}

#[test]
fn copied_image_uses_a_relative_link_and_preserves_existing_files() {
    use std::fs;
    let root = std::env::temp_dir().join(format!("ark-copy-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let doc = root.join("Æ prøve.md");
    let source = root.join("Blå.png");
    fs::write(&source, include_bytes!("../../../Shared/assets/Writer.png")).unwrap();
    let first = copy_image(&doc, &source).unwrap();
    fs::write(&first, b"preserve").unwrap();
    let second = copy_image(&doc, &source).unwrap();
    assert_eq!(second, root.join("images/Blå 2.png"));
    assert!(writing::image_destination(&second, Some(&doc)).starts_with("images/"));
    assert_eq!(fs::read(first).unwrap(), b"preserve");
    fs::remove_dir_all(root).unwrap();
}

fn link(text: &mut String, before: CCursorRange) -> CCursorRange {
    const ADDRESS: &str = "https://example.com";
    let [a, b] = before.sorted_cursors();
    let byte = |c: CCursor| {
        text.char_indices()
            .nth(c.index.0)
            .map_or(text.len(), |p| p.0)
    };
    let (start, end) = (byte(a), byte(b));
    let selected = &text[start..end];
    if selected.trim().is_empty() || selected.contains('\n') {
        return writing::Insertion::Inline(
            "[",
            tr("Link text", "Lenketekst"),
            "](https://example.com)",
        )
        .apply(text, before);
    }
    let label = selected
        .replace('\\', "\\\\")
        .replace('[', "\\[")
        .replace(']', "\\]");
    let address = a.index.0 + label.chars().count() + 3;
    text.replace_range(start..end, &format!("[{label}]({ADDRESS})"));
    writing::cursors(address..address + ADDRESS.len())
}

#[test]
fn link_wraps_unicode_and_selects_the_address_or_the_placeholder() {
    let mut text = "Å se [ø] her".to_string();
    let range = link(&mut text, writing::cursors(2..8));
    assert_eq!(text, r"Å [se \[ø\]](https://example.com) her");
    let [a, b] = range.sorted_cursors();
    assert_eq!(
        text.chars()
            .skip(a.index.0)
            .take(b.index.0 - a.index.0)
            .collect::<String>(),
        "https://example.com"
    );
    assert!(
        markdown::parse(&text, None)[0]
            .spans
            .iter()
            .any(|s| s.link.as_deref() == Some("https://example.com"))
    );
    let mut text = String::new();
    let after = link(&mut text, writing::cursors(0..0));
    assert_eq!(text, "[Link text](https://example.com)");
    assert_eq!(after, writing::cursors(1..10));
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
