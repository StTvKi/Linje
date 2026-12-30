use super::*;
use crate::document::{Document, NoteNumbering, NotePlacement, NoteSettings};
use std::collections::HashSet;

pub struct Draft {
    revision: u64,
    original: NoteSettings,
    settings: NoteSettings,
    selected: Option<Selected>,
    caret: usize,
    initial: bool,
    renamed: Option<String>,
}

struct Selected {
    id: String,
    original: String,
    name: String,
    preview: String,
    unknown_position: bool,
    reserved: HashSet<String>,
    rejected: bool,
    // Only the labels inside parsed markers, in source order.
    labels: Vec<Range<usize>>,
}

impl Selected {
    fn new(doc: &Document, note: &markdown::EditorNote) -> Result<Self, &'static str> {
        let invalid = tr(
            "Check the note markers before editing.",
            "Kontroller notemerkene før du redigerer.",
        );
        let mut starts: Vec<_> = note.references.iter().map(|r| r.start).collect();
        starts.push(note.definition.start);
        starts.sort_unstable();
        let mut labels = Vec::with_capacity(starts.len());
        let mut original = None;
        let mut chars = doc.text.char_indices().enumerate();
        for start in starts {
            let (_, (byte, _)) = chars.find(|(i, _)| *i == start).ok_or(invalid)?;
            let definition = start == note.definition.start;
            let tail = &doc.text[byte..];
            let marker = if definition {
                tail.trim_start_matches([' ', '\t'])
            } else {
                tail
            };
            let (label, rest) = marker
                .strip_prefix("[^")
                .and_then(|s| s.split_once(']'))
                .ok_or(invalid)?;
            if label.to_lowercase() != note.id || (definition && !rest.starts_with(':')) {
                return Err(invalid);
            }
            if definition {
                original = Some(label.to_owned());
            }
            let at = doc.text.len() - marker.len() + 2;
            labels.push(at..at + label.len());
        }
        let original = original.ok_or(invalid)?;
        let reserved = writing::reserved_note_labels(doc)
            .map(str::to_lowercase)
            .collect();
        Ok(Self {
            id: note.id.clone(),
            preview: note
                .preview
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
            unknown_position: doc.has_unknown_note_position(&note.id),
            name: original.clone(),
            original,
            reserved,
            rejected: false,
            labels,
        })
    }

    fn error(&self) -> Option<&'static str> {
        if self.name == self.original {
            return None;
        }
        if self.unknown_position {
            return Some(tr(
                "Cannot rename a note with an unrecognized saved position.",
                "Kan ikke gi nytt navn til en note med ukjent lagret plassering.",
            ));
        }
        if self.rejected {
            return Some(tr(
                "This name breaks a reference. Try another name.",
                "Navnet bryter en henvisning. Prøv et annet navn.",
            ));
        }
        if self.name.is_empty() {
            return Some(tr("Enter a note name.", "Skriv inn et notenavn."));
        }
        if !self
            .name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
        {
            return Some(tr(
                "Use letters, numbers, hyphens or underscores.",
                "Bruk bokstaver, tall, bindestrek eller understrek.",
            ));
        }
        let id = self.name.to_lowercase();
        (id != self.id && self.reserved.contains(&id))
            .then(|| tr("This name is already in use.", "Navnet er allerede i bruk."))
    }

    fn rename(&self, text: &str, caret: &mut usize) -> String {
        // Move the caret with the text even if the definition precedes a reference.
        let mut source = String::with_capacity(text.len());
        let mut previous = 0;
        let mut position = 0;
        let length = self.name.chars().count();
        for range in &self.labels {
            let gap = &text[previous..range.start];
            source.push_str(gap);
            source.push_str(&self.name);
            position += gap.chars().count();
            if *caret > position {
                let old = text[range.clone()].chars().count();
                *caret = if *caret >= position + old {
                    *caret - old + length
                } else {
                    (*caret).min(position + length)
                };
            }
            position += length;
            previous = range.end;
        }
        source.push_str(&text[previous..]);
        source
    }
}

impl Draft {
    pub fn new(
        doc: &Document,
        revision: u64,
        note: Option<&markdown::EditorNote>,
        caret: usize,
    ) -> Result<Self, &'static str> {
        Ok(Self {
            revision,
            original: doc.settings.notes.clone(),
            settings: doc.settings.notes.clone(),
            selected: note.map(|note| Selected::new(doc, note)).transpose()?,
            caret,
            initial: true,
            renamed: None,
        })
    }

    pub fn is_current(&self, revision: u64, notes: &NoteSettings) -> bool {
        self.revision == revision && self.original == *notes
    }

    // Reparse only on confirmation. Markdown punctuation can turn a label
    // into formatting, and each platform uses its own Markdown reader.
    pub fn prepare(&mut self, doc: &Document) -> bool {
        let Some(note) = self.selected.as_mut().filter(|n| n.name != n.original) else {
            return true;
        };
        if note.error().is_some() {
            return false;
        }
        let mut caret = self.caret;
        let source = note.rename(&doc.text, &mut caret);
        let blocks = markdown::parse_shared(&source, doc.path.as_deref());
        let content = markdown::EditorContent::from_blocks(&blocks);
        let id = note.name.to_lowercase();
        if !content
            .notes
            .iter()
            .any(|n| n.id == id && n.references.len() + 1 == note.labels.len())
        {
            note.rejected = true;
            return false;
        }
        self.renamed = Some(source);
        self.caret = caret;
        true
    }

    pub(super) fn finish(mut self, text: &str) -> Option<Change> {
        let (range, source) = if let Some(note) = self.selected.filter(|n| n.name != n.original) {
            if let Some(position) = self.settings.overrides.remove(&note.id) {
                self.settings
                    .overrides
                    .insert(note.name.to_lowercase(), position);
            }
            (0..text.len(), self.renamed?)
        } else if self.settings != self.original {
            (0..0, String::new())
        } else {
            return None;
        };
        Some(Change {
            notes: Some((self.settings, self.caret)),
            title: None,
            range: Some(range),
            source,
            block: false,
        })
    }

    pub(super) fn show(&mut self, ctx: &egui::Context) -> Option<bool> {
        if !egui::Popup::is_any_open(ctx)
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
        {
            return Some(false);
        }
        let title = if self.selected.is_some() {
            tr("Edit Note", "Rediger note")
        } else {
            tr("Note Settings", "Noteinnstillinger")
        };
        let mut done = None;
        dialog::editor(ctx, title, dialog::Size::Small, |ui| {
            dialog::editor_title(ui, title, "");
            let mut body = dialog::editor_body(ui);
            let mut editing = false;
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(&mut body, |ui| {
                    ui.spacing_mut().item_spacing.y = 7.;
                    if let Some(note) = &mut self.selected {
                        if !note.preview.is_empty() {
                            ui.add(
                                egui::Label::new(RichText::new(&note.preview).italics()).truncate(),
                            );
                        }
                        let id = ui.make_persistent_id("note-name");
                        if self.initial && !ui.is_sizing_pass() {
                            let mut state = TextEditState::default();
                            writing::set_selection(&mut state, 0..note.name.chars().count());
                            state.store(ctx, id);
                            ctx.memory_mut(|m| m.request_focus(id));
                            self.initial = false;
                        }
                        chrome::setting_row(ui, tr("Note name", "Notenavn"), |ui| {
                            let response = ui.add(
                                TextEdit::singleline(&mut note.name)
                                    .id(id)
                                    .desired_width(228.),
                            );
                            editing = response.has_focus();
                            if response.changed() {
                                note.rejected = false;
                            }
                            (response, false)
                        });
                        let default = self.settings.placement.label();
                        let inherited = tr_format!("Default · {default}", "Standard · {default}");
                        let mut placement = self.settings.overrides.get(&note.id).copied();
                        if picker(
                            ui,
                            tr("Position", "Plassering"),
                            &mut placement,
                            std::iter::once((None, inherited.as_str()))
                                .chain(NotePlacement::ALL.map(|p| (Some(p), p.label()))),
                        ) {
                            if let Some(value) = placement {
                                self.settings.overrides.insert(note.id.clone(), value);
                            } else {
                                self.settings.overrides.remove(&note.id);
                            }
                        }
                        ui.separator();
                    }
                    chrome::section(ui, tr("Entire document", "Hele dokumentet"));
                    picker(
                        ui,
                        tr("Default position", "Standardplassering"),
                        &mut self.settings.placement,
                        NotePlacement::ALL.map(|p| (p, p.label())).into_iter(),
                    );
                    picker(
                        ui,
                        tr("Numbering", "Nummerering"),
                        &mut self.settings.numbering,
                        [
                            NoteNumbering::Continuous,
                            NoteNumbering::Page,
                            NoteNumbering::Chapter,
                        ]
                        .into_iter()
                        .map(|value| (value, value.label())),
                    );
                    if !self.settings.overrides.is_empty()
                        && ui
                            .button(tr(
                                "Use default for all notes",
                                "Bruk standard for alle noter",
                            ))
                            .clicked()
                    {
                        self.settings.overrides.clear();
                    }
                });
            let problem = self.selected.as_ref().and_then(Selected::error);
            let pending =
                problem.is_some() && editing && !self.selected.as_ref().is_some_and(|n| n.rejected);
            let message = if pending {
                tr("Editing note name…", "Redigerer notenavn …")
            } else {
                problem.unwrap_or_default()
            };
            done = dialog::editor_actions_with_status(
                ui,
                tr("Update", "Oppdater"),
                problem.is_none(),
                message,
                problem.is_some() && !pending,
            );
        });
        done
    }
}

fn picker<'a, T: Copy + PartialEq + 'a>(
    ui: &mut Ui,
    label: &str,
    value: &mut T,
    choices: impl Iterator<Item = (T, &'a str)> + Clone,
) -> bool {
    chrome::setting_row(ui, label, |ui| {
        let before = *value;
        let selected = choices.clone().find(|(v, _)| *v == before).unwrap().1;
        let combo = egui::ComboBox::from_id_salt(label)
            .width(228.)
            .selected_text(selected)
            .show_ui(ui, |ui| {
                for (choice, name) in choices {
                    ui.selectable_value(value, choice, name);
                }
            });
        (combo.response, before != *value)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renaming_defers_errors_and_keeps_note_controls_in_place() {
        use super::super::test_window::{enter, form_frame, position};
        let ctx = egui::Context::default();
        let doc = Document::from_markdown("A[^n1].\n\n[^n1]: Text");
        let content = markdown::EditorContent::from_blocks(&markdown::parse(&doc.text, None));
        let mut draft = Draft::new(&doc, 1, Some(&content.notes[0]), 2).unwrap();
        let mut frame = |events| form_frame(&ctx, events, |ctx| draft.show(ctx));
        frame(vec![]);
        let initial = frame(vec![]);
        let before = position(&initial, "Position").unwrap();
        let focused = ctx.memory(|m| m.focused()).unwrap();
        let warning = "Use letters, numbers, hyphens or underscores.";
        frame(vec![egui::Event::Text("a ".into())]);
        let editing = frame(vec![egui::Event::Text("b".into())]);
        assert_eq!(position(&editing, "Position"), Some(before));
        assert!(position(&editing, warning).is_none());
        assert!(ctx.memory(|m| m.has_focus(focused)));
        frame(vec![enter()]);
        let after = frame(vec![]);
        assert_eq!(position(&after, "Position"), Some(before));
        assert!(
            (position(&after, warning).unwrap().y - position(&after, "Update").unwrap().y).abs()
                < 3.
        );
        assert_eq!(draft.selected.as_ref().unwrap().name, "a b");
        assert!(!draft.prepare(&doc));
    }

    #[test]
    fn note_names_reserve_unresolved_markers_and_saved_positions() {
        let mut doc = Document::from_markdown(
            "<!-- linje:document\n{\"notes\":{\"overrides\":{\"reserved\":\"future\"}}}\n-->\n\n[^Åse]: **Note**\n\nText[^ÅSE] and [^unused].",
        );
        doc.settings
            .notes
            .set_placement("taken", NotePlacement::Chapter);
        let content = markdown::EditorContent::from_blocks(&markdown::parse(&doc.text, None));
        let note = &content.notes[0];
        assert_eq!(note.definition.end, "[^Åse]: **Note**".chars().count() + 1);
        let mut draft = Draft::new(&doc, 4, Some(note), note.references[0].end).unwrap();
        assert!(!draft.is_current(5, &doc.settings.notes));
        let selected = draft.selected.as_mut().unwrap();
        assert_eq!(selected.name, "Åse");
        for invalid in ["", "a b", "[^x]", "TAKEN", "Unused", "Reserved"] {
            selected.name = invalid.into();
            assert!(selected.error().is_some(), "{invalid}");
        }
        selected.name = "ø".into();
        assert!(draft.prepare(&doc));
        let change = draft.finish(&doc.text).unwrap();
        let (_, caret) = change.notes.unwrap();
        assert_eq!(change.source, "[^ø]: **Note**\n\nText[^ø] and [^unused].");
        assert_eq!(caret, "[^ø]: **Note**\n\nText[^ø]".chars().count());
    }

    #[test]
    fn note_rename_preserves_unsupported_saved_placements() {
        let doc = Document::from_markdown(
            "<!-- linje:document\n{\"notes\":{\"overrides\":{\"n1\":\"future\"}}}\n-->\n\nText[^n1].\n\n[^n1]: Note",
        );
        let content = markdown::EditorContent::from_blocks(&markdown::parse(&doc.text, None));
        let mut draft = Draft::new(&doc, 1, Some(&content.notes[0]), 5).unwrap();
        draft.selected.as_mut().unwrap().name = "source".into();
        assert!(!draft.prepare(&doc));
        assert!(draft.finish(&doc.text).is_none());
        assert_eq!(
            doc.metadata_field("notes").unwrap()["overrides"]["n1"],
            "future"
        );
    }

    #[test]
    fn compact_note_windows_keep_positions_numbering_and_reset_reachable() {
        for dark in [false, true] {
            for edit in [false, true] {
                let ctx = egui::Context::default();
                crate::chrome::install(&ctx, dark);
                crate::fonts::install_fonts(&ctx);
                let mut doc = Document::from_markdown("A[^n1].\n\n[^n1]: Text");
                doc.settings
                    .notes
                    .set_placement("n1", NotePlacement::Document);
                let content =
                    markdown::EditorContent::from_blocks(&markdown::parse(&doc.text, None));
                let mut draft = Draft::new(&doc, 1, edit.then_some(&content.notes[0]), 2).unwrap();
                let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(640., 430.));
                let mut frame = |events| {
                    let mut result = None;
                    let output = ark_desktop::desktop::test_frame(
                        &ctx,
                        egui::RawInput {
                            screen_rect: Some(screen),
                            events,
                            ..Default::default()
                        },
                        |root| {
                            result = draft.show(root.ctx());
                        },
                    );
                    (output, result)
                };
                frame(vec![]);
                frame(vec![]);
                let mut click = |name: &str| {
                    let output = frame(vec![]).0;
                    let pos = output
                        .shapes
                        .iter()
                        .find_map(|item| {
                            let egui::Shape::Text(text) = &item.shape else {
                                return None;
                            };
                            let rect = egui::Rect::from_min_size(text.pos, text.galley.size());
                            (text.galley.text() == name
                                && item.clip_rect.contains_rect(rect)
                                && screen.contains_rect(rect))
                            .then(|| rect.center())
                        })
                        .unwrap_or_else(|| panic!("Missing {name}, edit={edit} dark={dark}"));
                    let button = |pressed| egui::Event::PointerButton {
                        pos,
                        pressed,
                        button: egui::PointerButton::Primary,
                        modifiers: Default::default(),
                    };
                    frame(vec![egui::Event::PointerMoved(pos), button(true)]);
                    frame(vec![button(false)]).1
                };
                if edit {
                    click("Document end");
                    click("Chapter end");
                }
                click("Continuous");
                click("Per page");
                click("Page bottom");
                click("Document end");
                if !edit {
                    click("Use default for all notes");
                }
                assert_eq!(click("Update"), Some(true));
                assert_eq!(doc.settings.notes.numbering, NoteNumbering::Continuous);
                let change = draft.finish(&doc.text).unwrap();
                assert!(!change.changes_text(&doc.text));
                let (settings, _) = change.notes.unwrap();
                assert_eq!(settings.numbering, NoteNumbering::Page);
                assert_eq!(settings.placement, NotePlacement::Document);
                assert_eq!(
                    settings.overrides.get("n1").copied(),
                    edit.then_some(NotePlacement::Chapter)
                );
            }
        }
    }
}
