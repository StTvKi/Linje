//! Text-based tools with a single, revision-checked edit on confirmation.
use super::*;

#[derive(Clone, PartialEq, Default)]
struct Fields {
    body: String,
    detail: String,
}

pub struct Draft {
    pub origin: (u64, u64),
    pub selection: CCursorRange,
    kind: Element,
    range: Range<usize>,
    original: String,
    existing: bool,
    fields: Fields,
    initial: Fields,
    focus: bool,
    pending: dialog::PendingEdit,
}

fn callouts() -> [(&'static str, &'static str); 5] {
    [
        ("NOTE", tr("Note", "Merknad")),
        ("TIP", tr("Tip", "Tips")),
        ("IMPORTANT", tr("Important", "Viktig")),
        ("WARNING", tr("Warning", "Advarsel")),
        ("CAUTION", tr("Caution", "Forsiktig")),
    ]
}

fn link_parts(raw: &str) -> Option<(&str, &str, &str)> {
    let label = raw.strip_prefix('[')?;
    let end = markdown::image_label_end(label)?;
    let target = label[end..].strip_prefix("](")?.strip_suffix(')')?;
    let at = if target.starts_with('<') {
        target.find('>')? + 1
    } else {
        target.find(char::is_whitespace).unwrap_or(target.len())
    };
    Some((&label[..end], &target[..at], &target[at..]))
}

fn read(kind: Element, raw: &str) -> Option<Fields> {
    let (body, detail) = match kind {
        Element::Link => {
            let (label, url, _) = link_parts(raw)?;
            (
                label
                    .replace(r"\[", "[")
                    .replace(r"\]", "]")
                    .replace(r"\\", r"\"),
                url.to_owned(),
            )
        }
        Element::Callout => {
            let mut lines = raw.lines();
            let tag = lines
                .next()?
                .trim_end()
                .strip_prefix("> [!")?
                .strip_suffix(']')?;
            if !callouts().iter().any(|(token, _)| *token == tag) {
                return None;
            }
            (
                lines
                    .map(|line| line.strip_prefix("> ").unwrap_or(""))
                    .collect::<Vec<_>>()
                    .join("\n"),
                tag.into(),
            )
        }
        Element::Code => {
            let (opening, rest) = raw.split_once('\n')?;
            let marker = opening.chars().next()?;
            (
                rest.rsplit_once('\n').map_or("", |p| p.0).into(),
                opening.trim_start_matches(marker).trim().into(),
            )
        }
        _ => return None,
    };
    Some(Fields { body, detail })
}

impl Draft {
    pub fn new(
        kind: Element,
        text: &str,
        selection: CCursorRange,
        target: Option<&EditTarget>,
        origin: (u64, u64),
    ) -> Result<Self, &'static str> {
        let [a, b] = selection.sorted_cursors();
        let byte = |c: CCursor| {
            text.char_indices()
                .nth(c.index.0)
                .map_or(text.len(), |p| p.0)
        };
        let range = target.map_or_else(|| byte(a)..byte(b), |t| t.bytes.clone());
        let original = text[range.clone()].to_owned();
        let fields = if target.is_some() {
            read(kind, &original).ok_or(tr(
                "Edit this element in Markdown.",
                "Rediger dette elementet i Markdown.",
            ))?
        } else {
            if kind == Element::Link && original.contains('\n') {
                return Err(tr(
                    "Select link text on a single line.",
                    "Merk lenketekst på én linje.",
                ));
            }
            Fields {
                body: original.clone(),
                detail: if kind == Element::Callout {
                    "NOTE".into()
                } else {
                    String::new()
                },
            }
        };
        Ok(Self {
            origin,
            selection,
            kind,
            range,
            original,
            existing: target.is_some(),
            initial: fields.clone(),
            fields,
            focus: true,
            pending: Default::default(),
        })
    }

    fn problem(&self) -> Option<&'static str> {
        let detail = self.fields.detail.trim();
        if self.fields.body.trim().is_empty() {
            return Some(tr(
                "Enter text to continue.",
                "Skriv inn tekst for å fortsette.",
            ));
        }
        if self.kind == Element::Link {
            let mut depth = 0;
            for c in detail.chars() {
                match c {
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    _ => {}
                }
                if depth < 0 {
                    break;
                }
            }
            if depth != 0
                || detail.is_empty()
                || (detail.contains(char::is_whitespace)
                    && !(detail.starts_with('<') && detail.ends_with('>')))
            {
                return Some(tr(
                    "Enter an address. Use %20 for spaces.",
                    "Skriv inn en adresse. Bruk %20 for mellomrom.",
                ));
            }
        }
        if self.kind == Element::Code && detail.contains('\u{60}') {
            return Some(tr(
                "Remove backticks from the language name.",
                "Fjern gravis fra språknavnet.",
            ));
        }
        None
    }

    fn markdown(&self) -> String {
        let body = &self.fields.body;
        let detail = self.fields.detail.trim();
        match self.kind {
            Element::Link => {
                let original = self.existing.then(|| link_parts(&self.original)).flatten();
                let label = if body == &self.initial.body
                    && let Some((label, _, _)) = original
                {
                    label.into()
                } else {
                    body.replace('\\', r"\\")
                        .replace('[', r"\[")
                        .replace(']', r"\]")
                };
                let title = original.map_or("", |(_, _, t)| t);
                format!("[{label}]({detail}{title})")
            }
            Element::Callout => {
                let header = if self.existing && detail == self.initial.detail {
                    self.original.lines().next().unwrap().to_owned()
                } else {
                    format!("> [!{detail}]")
                };
                if self.existing
                    && body == &self.initial.body
                    && let Some((_, tail)) = self.original.split_once('\n')
                {
                    return format!("{header}\n{tail}");
                }
                format!("{header}\n> {}", body.replace('\n', "\n> "))
            }
            Element::Code => {
                let marker = if self.existing {
                    self.original.chars().next().unwrap()
                } else {
                    '\u{60}'
                };
                let min_len = if self.existing {
                    self.original.chars().take_while(|&c| c == marker).count()
                } else {
                    3
                };
                let count = body
                    .lines()
                    .map(str::trim)
                    .filter(|line| line.chars().all(|c| c == marker))
                    .map(|line| line.len() + 1)
                    .max()
                    .unwrap_or(0)
                    .max(min_len);
                let fence = marker.to_string().repeat(count);
                let info = if self.existing && detail == self.initial.detail {
                    &self.original.lines().next().unwrap()[min_len..]
                } else {
                    detail
                };
                let close = if self.existing && count == min_len {
                    self.original.lines().last().unwrap()
                } else {
                    &fence
                };
                format!("{fence}{info}\n{body}\n{close}")
            }
            _ => unreachable!(),
        }
    }

    pub(super) fn finish(self, text: &str) -> Option<Change> {
        if self.problem().is_some()
            || (self.existing && self.initial == self.fields)
            || text.get(self.range.clone())? != self.original
        {
            return None;
        }
        let block = self.kind != Element::Link;
        let mut source = self.markdown();
        if block && !self.existing && !self.range.is_empty() {
            let before = &text[..self.range.start];
            let after = &text[self.range.end..];
            for (side, prefix) in [(before, true), (after, false)] {
                if side.is_empty() {
                    continue;
                }
                let n = if prefix {
                    side.chars().rev().take_while(|&c| c == '\n').count()
                } else {
                    side.chars().take_while(|&c| c == '\n').count()
                };
                let space = "\n".repeat(2usize.saturating_sub(n));
                if prefix {
                    source.insert_str(0, &space);
                } else {
                    source.push_str(&space);
                }
            }
        }
        Some(Change {
            notes: None,
            title: None,
            range: Some(self.range),
            source,
            block,
        })
    }

    pub(super) fn show(&mut self, ctx: &egui::Context) -> Option<bool> {
        if !egui::Popup::is_any_open(ctx)
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
        {
            return Some(false);
        }
        let title = match self.kind {
            Element::Code => tr("Code block", "Kodeblokk"),
            Element::Link => tr("Link", "Lenke"),
            _ => tr("Callout", "Merknad"),
        };
        let link = self.kind == Element::Link;
        let mut done = None;
        dialog::editor(ctx, title, dialog::Size::Small, |ui| {
            dialog::editor_title(ui, title, "");
            let mut body = dialog::editor_body(ui);
            let mut changed = false;
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(&mut body, |ui| {
                    let focus = if link {
                        ui.label(tr("Link text", "Lenketekst"));
                        let label = ui.add(
                            TextEdit::singleline(&mut self.fields.body)
                                .desired_width(f32::INFINITY),
                        );
                        ui.label(tr("Address", "Adresse"));
                        let url = ui.add(
                            TextEdit::singleline(&mut self.fields.detail)
                                .hint_text("https://")
                                .desired_width(f32::INFINITY),
                        );
                        changed = label.changed() || url.changed();
                        if self.fields.body.is_empty() {
                            label
                        } else {
                            url
                        }
                    } else {
                        let code = self.kind == Element::Code;
                        if code {
                            ui.label(tr("Language (optional)", "Språk (valgfritt)"));
                            changed = ui
                                .add(
                                    TextEdit::singleline(&mut self.fields.detail)
                                        .hint_text("rust, python, json, sql")
                                        .desired_width(f32::INFINITY),
                                )
                                .changed();
                        } else {
                            ui.horizontal_wrapped(|ui| {
                                for (token, caption) in callouts() {
                                    ui.selectable_value(
                                        &mut self.fields.detail,
                                        token.to_owned(),
                                        caption,
                                    );
                                }
                            });
                        }
                        ui.label(if code {
                            tr("Code", "Kode")
                        } else {
                            tr("Text", "Tekst")
                        });
                        let edit = TextEdit::multiline(&mut self.fields.body)
                            .desired_rows(7)
                            .desired_width(f32::INFINITY);
                        ui.add(if code {
                            edit.code_editor().font(
                                crate::chrome::theme(ui).source_font(
                                    egui::TextStyle::Monospace.resolve(ui.style()).size,
                                ),
                            )
                        } else {
                            edit
                        })
                    };
                    changed |= focus.changed();
                    if self.focus && !ui.is_sizing_pass() {
                        focus.request_focus();
                        self.focus = false;
                    }
                    if link && !self.fields.body.is_empty() {
                        ui.label(
                            RichText::new(&self.fields.body)
                                .underline()
                                .color(ui.visuals().hyperlink_color),
                        );
                    }
                });
            let apply = if self.existing {
                tr("Update", "Oppdater")
            } else {
                tr("Insert", "Sett inn")
            };
            let editing = self.pending.active(ctx, changed);
            let problem = self.problem();
            let (hint, error) = match problem {
                Some(_) if editing => (tr("Editing…", "Redigerer …"), false),
                Some(message) => (message, self.existing || self.fields != self.initial),
                None => ("", false),
            };
            done = dialog::editor_actions_with_status(ui, apply, problem.is_none(), hint, error);
        });
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edit_preserves_source_and_siblings() {
        for (kind, raw, new, want) in [
            (
                Element::Link,
                r#"[Øy](https://example.com/a(b) "Båt")"#,
                "Å [b]",
                r#"[Å \[b\]](https://example.com/a(b) "Båt")"#,
            ),
            (
                Element::Code,
                "~~~~ rust\nlet ø = 1;\n~~~~",
                "a\n~~~~\nb",
                "~~~~~ rust\na\n~~~~\nb\n~~~~~",
            ),
            (
                Element::Callout,
                "> [!TIP]\n> Prøv",
                "Øy\nÅpne",
                "> [!TIP]\n> Øy\n> Åpne",
            ),
        ] {
            let mut source = format!("Æ\n\n{raw}\n\n尾");
            let blocks = markdown::parse(&source, None);
            let targets = markdown::editor_targets(&source, &blocks);
            let target = targets
                .iter()
                .find(|t| t.kind == kind)
                .unwrap_or_else(|| panic!("missing {kind:?} {raw:?}"));
            assert_eq!(&source[target.bytes.clone()], raw);
            let create =
                || Draft::new(kind, &source, writing::cursors(0..0), Some(target), (0, 0)).unwrap();
            assert!(create().finish(&source).is_none());
            let mut draft = create();
            draft.fields.body = new.into();
            draft
                .finish(&source)
                .unwrap()
                .apply(&mut source, writing::cursors(0..0));
            assert_eq!(source, format!("Æ\n\n{want}\n\n尾"));
        }
    }
    #[test]
    fn callout_types_are_english_in_source_and_unicode_labels_are_escaped() {
        for (tag, _) in callouts() {
            let mut d =
                Draft::new(Element::Callout, "", writing::cursors(0..0), None, (0, 0)).unwrap();
            d.fields.detail = tag.into();
            d.fields.body = "Å".into();
            assert_eq!(
                markdown::parse(&d.markdown(), None)[0]
                    .alert
                    .unwrap()
                    .to_ascii_uppercase(),
                tag
            );
        }
        let mut text = "Å se [ø] her".to_owned();
        let mut d = Draft::new(Element::Link, &text, writing::cursors(2..8), None, (1, 7)).unwrap();
        assert!(d.problem().is_some());
        d.fields.detail = "https://example.com".into();
        d.finish(&text)
            .unwrap()
            .apply(&mut text, writing::cursors(0..0));
        assert_eq!(text, r"Å [se \[ø\]](https://example.com) her");
        assert!(
            markdown::parse(&text, None)[0]
                .spans
                .iter()
                .any(|s| s.link.as_deref() == Some("https://example.com"))
        );
    }
}
