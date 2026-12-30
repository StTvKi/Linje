use super::*;
use crate::markdown;
use source::{Kind, TYPE_KEYS, TypeSizes, fonts::Family, structure::scan};

fn keys() -> impl Iterator<Item = &'static str> {
    TYPE_KEYS.into_iter().chain(["body", "headings"])
}

fn points(size: f64) -> String {
    let rounded = format!("{size:.2}");
    format!("{} pt", rounded.trim_end_matches('0').trim_end_matches('.'))
}

impl Editor {
    pub(super) fn type_status(&self) -> Option<String> {
        let entry = self.outline.get(self.line.checked_sub(1)?)?;
        if !matches!(entry.kind, Kind::Markdown | Kind::Fenced) {
            return None;
        }
        let frame = &self
            .paper
            .blocks
            .iter()
            .find(|b| b.frame.line == entry.owner)?
            .frame;
        let byte = entry.story_offset + self.column.saturating_sub(entry.prefix);
        let (level, style) = self.paper.markup.get(&entry.owner)?.at(byte);
        let size = markdown::metrics(frame.sizes, level, false).0;
        let (family, bold, italic, size) = style.resolve(frame, level, size);
        let role = if style.code {
            tr("Code", "Kode").to_owned()
        } else if level == 0 {
            tr("Body", "Brødtekst").to_owned()
        } else {
            ark_desktop::tr_format!("Heading {level}", "Overskrift {level}")
        };
        let weight = if bold && family.face(true, italic) != family.face(false, italic) {
            tr(" Bold", " Fet")
        } else {
            ""
        };
        let slant = if italic && family.face(bold, true) != family.face(bold, false) {
            tr(" Italic", " Kursiv")
        } else {
            ""
        };
        Some(format!(
            "{role}  ·  {}{weight}{slant}  ·  {}",
            family.name,
            points(size)
        ))
    }

    pub(super) fn type_at_caret(&mut self) {
        use Kind::*;
        let owner = self.owner();
        let target = if owner > 0
            && matches!(
                self.outline[owner - 1].kind,
                Defaults | Style | Row | Layers | Box
            ) {
            owner
        } else {
            self.defaults_line().unwrap_or(0)
        };
        self.open_type(target);
    }

    pub(super) fn open_type(&mut self, line: usize) {
        if self
            .typography
            .as_ref()
            .is_some_and(|dialog| dialog.line == line || dialog.fields != dialog.original)
        {
            #[cfg(target_os = "macos")]
            if let Some(menu) = &self.menu {
                menu.raise_type();
            }
            return;
        }
        self.completion = None;
        let dialog = Dialog::new(&self.doc.text, line);
        self.typography = Some(dialog);
        self.present_type();
    }

    // Reuse the working fields when switching UI language.
    pub(super) fn present_type(&self) {
        if let (Some(dialog), Some(menu)) = (&self.typography, &self.menu) {
            let hints = std::array::from_fn(|i| {
                if i == 7 {
                    dialog.body.name.into()
                } else if i == 8 {
                    dialog.headings.map_or("auto", |f| f.name).into()
                } else if i == 0 {
                    dialog.inherited.body.to_string()
                } else {
                    dialog.inherited.headings[i - 1]
                        .map_or_else(|| "auto".into(), |n| n.to_string())
                }
            });
            menu.open_type(&dialog.title(self), &dialog.fields, hints);
            dialog.report(menu);
        }
    }

    // A modeless inspector must never apply a stale line number after
    // the underlying document has changed or been replaced.
    pub(super) fn invalidate_type(&mut self) {
        if let Some(d) = self.typography.as_mut()
            && d.fields != d.original
        {
            d.stale = true;
            if let Some(menu) = &self.menu {
                d.report(menu);
            }
        } else {
            self.close_type();
        }
    }
    pub(super) fn close_type(&mut self) {
        if self.typography.take().is_some()
            && let Some(menu) = &self.menu
        {
            menu.close_type();
        }
    }

    pub(super) fn show_type(&mut self, ctx: &Context) {
        let (Some(menu), Some(_)) = (&self.menu, &self.typography) else {
            return;
        };
        if let Some((fields, apply)) = menu.type_input() {
            self.edit_type(ctx, fields, apply);
        } else {
            self.close_type();
        }
    }

    pub(super) fn edit_type(&mut self, ctx: &Context, fields: [String; 9], apply: bool) {
        let Some(dialog) = &mut self.typography else {
            return;
        };
        if fields != dialog.fields {
            dialog.fields = fields;
            dialog.error = None;
        } else if !apply {
            return;
        }
        if apply && dialog.status().2 {
            let next = dialog.rewrite(&self.doc.text);
            let page = self.layout(&next);
            if let Some(issue) = page.issues.first()
                && self.paper.issues.is_empty()
            {
                self.typography.as_mut().unwrap().error = Some(issue.to_string());
            } else {
                self.close_type();
                self.transaction(ctx, next, page, None);
                return;
            }
        }
        if let (Some(dialog), Some(menu)) = (&self.typography, &self.menu) {
            dialog.report(menu);
        }
    }
}

pub(super) struct Dialog {
    stale: bool,
    values: source::values::Values,
    line: usize,
    inherited: TypeSizes,
    body: Family,
    headings: Option<Family>,
    original: [String; 9],
    pub(super) fields: [String; 9],
    error: Option<String>,
}

fn property(line: &str) -> Option<(usize, &str)> {
    let (key, value) = line.split_once(':')?;
    let index = keys().position(|k| k.eq_ignore_ascii_case(key.trim()))?;
    Some((index, value.trim()))
}

impl Dialog {
    fn new(text: &str, line: usize) -> Self {
        let mut fields = [const { String::new() }; 9];
        if line > 0 {
            let entries = scan(text).skip(line);
            for entry in entries.take_while(|e| e.kind == Kind::Property) {
                if let Some((level, value)) = property(entry.raw) {
                    fields[level] = value.to_owned();
                }
            }
        }
        let (inherited, body, headings) = source::inherited_type(text, line);
        Self {
            stale: false,
            values: source::values::Values::read(text),
            line,
            inherited,
            body,
            headings,
            original: fields.clone(),
            fields,
            error: None,
        }
    }

    fn title(&self, editor: &Editor) -> String {
        let text = &editor.doc.text;
        let line = self.line;
        if line > 0
            && let Some(header) = scan(text).nth(line - 1)
            && header.kind != Kind::Defaults
        {
            if header.kind == Kind::Box && header.group.is_some() {
                return editor.element_target(line);
            }
            ark_desktop::tr_format!(
                "{}  ·  Line {line}",
                "{}  ·  Linje {line}",
                header.content.trim()
            )
        } else {
            tr("Document fonts", "Skrift for dokumentet").into()
        }
    }

    fn report(&self, menu: &native::Menu) {
        let (labels, error, ready) = self.status();
        let field_error = !self.stale && self.error.is_none() && !error.is_empty();
        menu.type_status(labels, &error, ready, field_error);
    }

    pub(super) fn status(&self) -> ([String; 9], String, bool) {
        let mut sizes = self.inherited;
        let mut invalid_body = false;
        let mut error = if self.stale {
            Some(
                tr(
                    "Source changed. Copy your edits, close and select the box again.",
                    "Kilden er endret. Kopier valgene, lukk og velg boksen på nytt.",
                )
                .to_owned(),
            )
        } else {
            self.error.clone()
        };
        let resolve = |i: usize, inherited: Option<Family>| match self
            .values
            .resolve(self.fields[i].trim())?
        {
            "" => Ok(inherited),
            v if i == 8 && v.eq_ignore_ascii_case("auto") => Ok(None),
            v => Family::parse(v).map(Some),
        };
        let body = resolve(7, Some(self.body));
        let headings = resolve(8, self.headings).and_then(|f| match f {
            Some(_) => Ok(f),
            None => body.clone(),
        });
        let labels = std::array::from_fn(|level| {
            if level >= TYPE_KEYS.len() {
                return match if level == 7 { &body } else { &headings } {
                    Ok(Some(family)) => family.face(level == 8, false).into(),
                    Ok(None) => String::new(),
                    Err(message) => {
                        error.get_or_insert_with(|| message.clone());
                        String::new()
                    }
                };
            }
            let value = self.fields[level].trim();
            if !value.is_empty()
                && let Err(message) = self.values.resolve(value).and_then(|v| sizes.set(level, v))
            {
                invalid_body |= level == 0;
                error.get_or_insert(message);
                "—".into()
            } else if level > 0 && invalid_body && sizes.headings[level - 1].is_none() {
                "—".into()
            } else {
                points(markdown::metrics(sizes, level, false).0)
            }
        });
        let ready = error.is_none()
            && self
                .fields
                .iter()
                .zip(&self.original)
                .any(|(s, old)| s.trim() != old);
        (labels, error.unwrap_or_default(), ready)
    }

    // Preserve untouched properties and prose byte for byte. A new Defaults
    // header is needed only for plain Markdown without document settings.
    fn rewrite(&self, text: &str) -> String {
        let body = text.trim_start_matches('\u{feff}');
        let mut out = text[..text.len() - body.len()].to_owned();
        let mut entries = scan(body);
        let mut depth = 1;
        if self.line == 0 {
            out.push_str("Defaults\n");
        } else {
            for entry in entries.by_ref().take(self.line) {
                out.push_str(entry.raw);
                depth = entry.depth + 1;
            }
        }
        let mut present = [false; 9];
        let mut local = String::new();
        let mut end = out.len();
        if self.line > 0 {
            for entry in entries.take_while(|e| e.kind == Kind::Property) {
                end += entry.raw.len();
                if let Some((i, _)) = property(entry.raw) {
                    present[i] = true;
                    let value = self.fields[i].trim();
                    if value != self.original[i] {
                        if !value.is_empty() {
                            local.push_str(entry.raw.split_once(':').unwrap().0);
                            local.push_str(": ");
                            local.push_str(value);
                            if entry.raw.ends_with('\n') {
                                local.push('\n');
                            }
                        }
                        continue;
                    }
                }
                local.push_str(entry.raw);
            }
        }
        for (i, (key, value)) in keys().zip(&self.fields).enumerate() {
            if !present[i] && !value.trim().is_empty() {
                if !out.ends_with('\n') {
                    out.push('\n');
                }
                out.push_str(&format!(
                    "{}{}: {}\n",
                    "  ".repeat(depth),
                    key,
                    value.trim()
                ));
            }
        }
        out.push_str(&local);
        if self.line == 0 {
            out.push('\n');
            out.push_str(body);
        } else {
            out.push_str(&text[end..]);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_uses_markdown_ranges_and_the_local_typeface() {
        let ctx = Context::default();
        let mut editor = Editor::new(&ctx, None, None);
        let src = "Defaults\n  body: Georgia\n  headings: Baskerville\n  h2: 21,5\nRow\n  Box\n    font: 12\n\n    ## Key\n    Ø **bold** and `code`\n    ~~~\n    # Literal\n    ~~~\nEnd Row\nAfter\n=====\n\n    # Indented\n\n#Plain";
        editor.replace(
            &ctx,
            Document {
                text: src.into(),
                ..Default::default()
            },
        );
        assert!(editor.type_status().is_none());
        for (line, col, expected) in [
            (9, 0, "Heading 2  ·  Baskerville Bold  ·  21.5 pt"),
            (9, 10, "Heading 2  ·  Baskerville Bold  ·  21.5 pt"),
            (10, 4, "Body  ·  Georgia  ·  12 pt"),
            (10, 10, "Body  ·  Georgia Bold  ·  12 pt"),
            (10, 23, "Code  ·  Menlo  ·  11.04 pt"),
            (12, 5, "Code  ·  Menlo  ·  11.04 pt"),
            (15, 2, "Heading 1  ·  Baskerville Bold  ·  23 pt"),
            (18, 6, "Code  ·  Menlo  ·  10.12 pt"),
            (20, 3, "Body  ·  Georgia  ·  11 pt"),
        ] {
            editor.line = line;
            editor.column = col;
            assert_eq!(
                editor.type_status().as_deref(),
                Some(expected),
                "line {line}"
            );
        }
    }

    #[test]
    fn typography_resolves_shared_fields_and_preserves_untouched_references() {
        let src = "Defaults\n  $family: Avenir Next\n  $size: 14\nStyle Lead\n  font: $size\nBox Lead\n  body: $family\n  h1: $size\n\n# Title";
        let mut dialog = Dialog::new(src, 6);
        assert_eq!(dialog.inherited.body, 14.);
        assert_eq!(dialog.status().0[1], "14 pt");
        assert_eq!(
            dialog.status().0[7],
            Family::parse("Avenir Next").unwrap().face(false, false)
        );
        dialog.fields[2] = "$missing".into();
        assert!(!dialog.status().2);
        dialog.fields[2] = "18".into();
        assert!(dialog.status().2);
        assert_eq!(
            dialog.rewrite(src),
            src.replace("Box Lead", "Box Lead\n  h2: 18")
        );
    }

    #[test]
    fn type_targets_the_current_header_or_document_defaults() {
        let ctx = Context::default();
        let mut e = Editor::new(&ctx, None, None);
        let src = "Defaults\n  font: 12\nStyle Note\n  h2: 22\nRow\n  font: 14\n  Box Note\n\n    ## First\nEnd Row\n## Second";
        e.replace(
            &ctx,
            Document {
                text: src.into(),
                ..Default::default()
            },
        );
        for (line, header, body, heading) in [
            (2, 1, 11., None),
            (4, 3, 12., None),
            (6, 5, 12., None),
            (9, 7, 14., Some(22.)),
            (11, 1, 11., None),
        ] {
            e.line = line;
            e.perform(&ctx, Action::Typography).unwrap();
            let dialog = e.typography.take().unwrap();
            assert_eq!(dialog.line, header);
            assert_eq!(dialog.inherited.body, body);
            assert_eq!(dialog.inherited.headings[1], heading);
        }
    }

    #[test]
    fn editing_sizes_preserves_other_properties_and_markdown() {
        let src = "\u{feff}Defaults\n  h1: 26\nStyle Note\n  h1: 21\nRow\n  h1: 27\n  Box Note\n    fill: mint\n    H1: 17\n\n    # Here  \nEnd Row";
        let mut dialog = Dialog::new(src, 7);
        assert_eq!(dialog.inherited.headings[0], Some(21.));
        dialog.fields[0] = "12,5".into();
        dialog.fields[1].clear();
        let edited = dialog.rewrite(src);
        assert_eq!(
            edited,
            src.replace("    H1: 17\n", "")
                .replace("  Box Note\n", "  Box Note\n    font: 12,5\n")
        );
        let mut plain = Dialog::new("# Title", 0);
        plain.fields[2] = "18".into();
        assert_eq!(
            plain.rewrite("\u{feff}# Title"),
            "\u{feff}Defaults\n  h2: 18\n\n# Title"
        );
    }
}
