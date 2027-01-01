use super::{LayoutJob, WrappedText};
use crate::chrome::Theme;
use crate::markdown::{Block, BlockKind, EditTarget, Element, Span};
use crate::syntax::{Token, tokens};
use std::ops::Range;

// Native parsers can leave paired Markdown delimiters outside the span.
fn with_delimiters(text: &str, span: &Span, mut range: Range<usize>) -> Range<usize> {
    let bytes = text.as_bytes();
    while range.start > 0 && range.end < bytes.len() {
        let marker = bytes[range.start - 1];
        let paired = match marker {
            b'`' => span.code,
            b'*' | b'_' => span.bold || span.italic,
            b'~' => span.strike,
            _ => false,
        };
        if !paired || bytes[range.end] != marker {
            break;
        }
        range.start -= 1;
        range.end += 1;
    }
    range
}

impl WrappedText {
    /// A keystroke already laid out the new text with provisional colours.
    /// Keep those rows only if the parser confirmed every styled range.
    pub fn apply_markdown(&mut self, parsed: Self, text: &str) {
        // Compare the ranges used to paint this text directly. Building
        // another full layout job just to compare its colours doubles the
        // storage for styled sections on the UI thread.
        let confirmed = self.cached.as_ref().is_some_and(|g| g.text() == text)
            && self.ranges_for(text).eq(parsed.syntax.iter().cloned());
        if !confirmed {
            // The next layout checks the exact text and styles of each
            // paragraph before reusing its rows.
            self.cached = None;
            self.paragraphs.pending = false;
        }
        self.syntax = parsed.syntax;
        self.syntax_source = parsed.syntax_source;
    }

    /// Parser locations count Unicode characters, but layout sections index UTF-8.
    pub fn markdown(&mut self, text: &str, blocks: &[Block], targets: &[EditTarget]) {
        self.cached = None;
        self.syntax.clear();
        self.syntax_source.clear();
        self.source_markup(text, targets);
        // Most spans need no colour. Avoid allocating a full character index
        // for plain text, and use character positions directly for ASCII.
        let ascii = text.is_ascii();
        let mut offsets = None;
        let mut byte = |pos: usize| {
            if ascii {
                return (pos <= text.len()).then_some(pos);
            }
            let bytes = offsets.get_or_insert_with(|| {
                let mut bytes = crate::markdown::character_offsets(text);
                bytes.push(text.len());
                bytes
            });
            bytes.get(pos).copied()
        };
        for block in blocks {
            if matches!(block.kind, BlockKind::Heading(_))
                && let Some(at) = block.source_start.and_then(&mut byte)
                && let Some(line) = text[at..].lines().next()
                && line.trim_start().starts_with('#')
            {
                self.syntax.push((at..at + line.len(), "definition"));
                continue;
            }
            if block.note_id.is_some()
                && let Some(at) = block.source_start.and_then(&mut byte)
                && let Some(line) = text[at..].lines().next()
                && line.trim_start().starts_with("[^")
                && let Some(end) = line.find("]:")
            {
                self.syntax.push((at..at + end + 1, "reference"));
            }
            if let Some((at, _)) = block.task
                && let Some(start) = at.checked_sub(1).and_then(&mut byte)
                && let Some(end) = byte(at + 2)
            {
                self.syntax.push((start..end, "keyword"));
            }
            let cells = match &block.kind {
                BlockKind::TableRow { cells, .. } => cells.as_slice(),
                _ => &[],
            };
            for span in block.spans.iter().chain(cells.iter().flatten()) {
                let Some(range) = &span.source else {
                    continue;
                };
                let key = match block.kind {
                    BlockKind::Code | BlockKind::Math => "property",
                    BlockKind::Heading(_) => "definition",
                    _ if span.code || span.math.is_some() => "property",
                    _ if span.link.is_some() || span.image.is_some() || span.footnote.is_some() => {
                        "reference"
                    }
                    _ if span.bold
                        || span.italic
                        || span.strike
                        || span.underline
                        || span.highlight
                        || span.script != 0 =>
                    {
                        "keyword"
                    }
                    _ => continue,
                };
                if !range.is_empty()
                    && let (Some(start), Some(end)) = (byte(range.start), byte(range.end))
                {
                    let range = with_delimiters(text, span, start..end);
                    self.syntax.push((range, key));
                }
            }
        }
        if !self.syntax.is_empty() {
            self.syntax_source.push_str(text);
            // Outer elements own their delimiters and any nested spans.
            self.syntax.sort_by_key(|(range, _)| range.start);
            let mut end = 0;
            self.syntax.retain(|(range, _)| {
                if range.start < end || range.is_empty() {
                    return false;
                }
                end = range.end;
                true
            });
        }
    }

    // These ranges are already in bytes. Reuse the editor's parsed element
    // boundaries so literal examples inside code stay the colour of code.
    fn source_markup(&mut self, text: &str, targets: &[EditTarget]) {
        for target in targets {
            let range = target.bytes.clone();
            let key = match target.kind {
                Element::Link | Element::Image => "reference",
                Element::Code | Element::DisplayMath | Element::InlineMath => "property",
                Element::Diagram => {
                    let mut at = range.start;
                    for line in text[range].split_inclusive('\n') {
                        let key = if line.trim_start().starts_with("%% linje:") {
                            "directive"
                        } else {
                            "property"
                        };
                        self.syntax.push((at..at + line.len(), key));
                        at += line.len();
                    }
                    continue;
                }
                _ => continue,
            };
            self.syntax.push((range, key));
        }

        // Page controls have no printable spans. Local spacing comments may
        // also stand alone while the adjacent paragraph is being edited.
        if text.contains("<!-- linje:") {
            let mut at = 0;
            let mut document = None;
            for raw in text.split_inclusive('\n') {
                let line = raw.trim_end();
                let start = at;
                at += raw.len();
                if line == "<!-- linje:document" {
                    document = Some(start);
                } else if line == "-->"
                    && let Some(open) = document.take()
                {
                    self.syntax.push((open..start + line.len(), "directive"));
                } else if line.trim_start().starts_with("<!-- linje:")
                    && !line.starts_with("    ")
                    && !line.starts_with('\t')
                    && line.ends_with("-->")
                {
                    self.syntax.push((start..start + line.len(), "directive"));
                }
            }
        }
    }

    fn ranges_for(&self, new: &str) -> impl Iterator<Item = (Range<usize>, &'static str)> {
        // Parsing is debounced. Keep complete ranges in unchanged text on
        // either side of an edit until the new parse replaces this one.
        let old = self.syntax_source.as_str();
        let (prefix, suffix) = if old == new {
            (old.len(), 0)
        } else {
            let prefix = old
                .bytes()
                .zip(new.bytes())
                .take_while(|(a, b)| a == b)
                .count();
            let suffix = old
                .bytes()
                .rev()
                .zip(new.bytes().rev())
                .take(old.len().min(new.len()) - prefix)
                .take_while(|(a, b)| a == b)
                .count();
            (prefix, suffix)
        };
        self.syntax.iter().filter_map(move |(range, key)| {
            let range = if range.end <= prefix {
                range.clone()
            } else if range.start >= old.len() - suffix {
                new.len() - (old.len() - range.start)..new.len() - (old.len() - range.end)
            } else {
                return None;
            };
            Some((range, *key))
        })
    }

    pub(super) fn color_sections(&self, job: &mut LayoutJob, theme: Theme) {
        if self.syntax.is_empty() {
            return;
        }
        let new = job.text.as_str();
        let mut base = job.sections[0].clone();
        job.sections.clear();
        // Each styled range normally adds one plain gap and one coloured
        // section. Growing a multi-megabyte buffer in steps can leave all
        // the intermediate allocations resident after every keystroke.
        let sections = (2 * self.syntax.len() + 1).min(new.len());
        job.sections.reserve_exact(sections);
        let mut at = 0;
        for (range, key) in self.ranges_for(new) {
            if range.start > at {
                base.byte_range = at.into()..range.start.into();
                job.sections.push(base.clone());
            }
            let mut paint = |part: Range<usize>, name: &str| {
                if part.is_empty() {
                    return;
                }
                let mut item = base.clone();
                item.byte_range =
                    (range.start + part.start).into()..(range.start + part.end).into();
                item.format.color = theme.color(name);
                job.sections.push(item);
            };
            if theme == Theme::Midnight {
                midnight(&new[range.clone()], key, paint);
            } else {
                paint(0..range.len(), key);
            }
            at = range.end;
        }
        if at < job.text.len() || job.sections.is_empty() {
            base.byte_range = at.into()..job.text.len().into();
            job.sections.push(base);
        }
    }
}

// Subdivide only complete parser ranges. In particular, a code sample may
// contain literal Markdown and the source can still have CRLF line endings.
fn midnight(text: &str, key: &str, mut paint: impl FnMut(Range<usize>, &str)) {
    let end = text.len();
    match key {
        "definition" if text.trim_start().starts_with('#') => {
            let title = end - text.trim_start().trim_start_matches('#').len();
            paint(0..title, "directive");
            paint(title..end, key);
        }
        "reference" if let Some((label, _)) = text.split_once("](") => {
            paint(0..label.len() + 1, key);
            paint(label.len() + 1..end, "value");
        }
        "property" if text.starts_with("```") || text.starts_with("~~~") => {
            let Some((opening, _)) = text.split_once('\n') else {
                return paint(0..end, "directive");
            };
            let start = opening.len() + 1;
            let close = text.rfind('\n').unwrap() + 1;
            let language = opening.trim_start_matches(['`', '~']).trim();
            paint(0..start, "directive");
            let mut offset = start;
            for (bytes, token) in tokens(&text[start..close], language) {
                paint(offset..start + bytes.start, "text");
                let name = match token {
                    Token::Plain => "text",
                    Token::Keyword => "keyword",
                    Token::String => "value",
                    Token::Number => "number",
                    Token::Comment => "muted",
                };
                paint(start + bytes.start..start + bytes.end, name);
                offset = start + bytes.end;
            }
            paint(offset..close, "text");
            paint(close..end, "directive");
        }
        "property" if text.starts_with('$') => {
            let mut at = 0;
            while let Some(index) = text[at..].find(|c: char| c == '\\' || c.is_ascii_digit()) {
                let start = at + index;
                paint(at..start, key);
                let rest = &text[start..];
                let (tail, name) = match rest.strip_prefix('\\') {
                    Some(command) => (
                        command.trim_start_matches(|c: char| c.is_ascii_alphabetic()),
                        "directive",
                    ),
                    None => (
                        rest.trim_start_matches(|c: char| c.is_ascii_digit()),
                        "number",
                    ),
                };
                at = end - tail.len();
                paint(start..at, name);
            }
            paint(at..end, key);
        }
        _ => paint(0..end, key),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{chrome::color, desktop::test_frame, markdown};
    use eframe::egui;
    use std::sync::Arc;

    fn styled(source: &str) -> WrappedText {
        let blocks = markdown::parse(source, None);
        let mut layout = WrappedText::default();
        layout.markdown(source, &blocks, &markdown::editor_targets(source, &blocks));
        layout
    }

    #[test]
    fn accepting_a_parse_preserves_only_confirmed_rows() {
        let ctx = egui::Context::default();
        let _ = test_frame(&ctx, Default::default(), |ui| {
            let font = egui::FontId::monospace(14.);
            let mut layout = styled("Før **fet**");
            let text = "Før ø **fet**";
            let provisional = layout.layout(ui, text, 300., &font);
            layout.apply_markdown(styled(text), text);
            assert!(Arc::ptr_eq(
                &provisional,
                &layout.layout(ui, text, 300., &font)
            ));

            let changed = "Før ø **fet** og **mer**";
            let provisional = layout.layout(ui, changed, 300., &font);
            layout.apply_markdown(styled(changed), changed);
            let actual = layout.layout(ui, changed, 300., &font);
            assert_ne!(provisional.job.sections, actual.job.sections);
            let expected = styled(changed).layout(ui, changed, 300., &font);
            assert_eq!(actual.job.sections, expected.job.sections);
            assert!(actual.rows == expected.rows);
        });
    }

    #[test]
    fn a_local_style_change_reuses_unaffected_rows_after_font_cache_eviction() {
        let ctx = egui::Context::default();
        let source = format!(
            "Først\n{}Midt **her**\nSist",
            "Tekst og *kursiv*\n".repeat(1200)
        );
        let text = source.replace("her", "øy 🌿");
        let mut layout = styled(&source);
        let font = egui::FontId::monospace(14.);
        let mut first = None;
        let _ = test_frame(&ctx, Default::default(), |ui| {
            let provisional = layout.layout(ui, &text, 300., &font);
            first = Some(provisional.rows[0].row.clone());
        });
        // Keep the atlas probe alive but let egui evict the paragraph jobs.
        let _ = test_frame(&ctx, Default::default(), |ui| {
            layout.layout(ui, &text, 300., &font);
        });
        layout.apply_markdown(styled(&text), &text);
        let _ = test_frame(&ctx, Default::default(), |ui| {
            let actual = layout.layout(ui, &text, 300., &font);
            assert!(Arc::ptr_eq(first.as_ref().unwrap(), &actual.rows[0].row));
            let expected = styled(&text).layout(ui, &text, 300., &font);
            assert_eq!(actual.job.sections, expected.job.sections);
            assert!(actual.rows == expected.rows);
        });
    }
    fn check(job: &LayoutJob, theme: impl Into<Theme>, fragment: &str, key: &str) {
        let start = job.text.find(fragment).unwrap();
        let end = start + fragment.len();
        let section = job
            .sections
            .iter()
            .find(|s| s.byte_range.start.0 <= start && end <= s.byte_range.end.0)
            .unwrap_or_else(|| panic!("No section covers {fragment:?}"));
        assert_eq!(
            section.format.color,
            theme.into().color(key),
            "{fragment:?}"
        );
    }

    #[test]
    fn source_colors_distinguish_controls_from_prose_and_code_in_both_themes() {
        let source = "<!-- linje:title 1 -->\n\n# Øya 🌿\n\n<!-- linje:contents local 3 | Innhold -->\n\n<!-- linje:pagebreak -->\n\n<!-- linje:tracking 0% -->\nVanlig **tekst** med [lenke](side.md) og `eksempel`.[^ø]\n\n[^ø]: Notat\n\n~~~text\n<!-- linje:title 2 -->\n~~~\n\n~~~mermaid\nflowchart LR\n%% linje:routing curved\nA --> B\n~~~\n\n<!-- vanlig -->";
        let mut layout = styled(source);
        let ctx = egui::Context::default();
        let _ = test_frame(&ctx, Default::default(), |ui| {
            let font = egui::FontId::monospace(14.);
            for dark in [false, true] {
                ui.visuals_mut().dark_mode = dark;
                ui.visuals_mut().override_text_color = Some(color("text", dark));
                let galley = layout.layout(ui, source, 240., &font);
                assert!(Arc::ptr_eq(
                    &galley,
                    &layout.layout(ui, source, 240., &font)
                ));
                assert_eq!(galley.text(), source);
                let definition = source.find("[^ø]:").unwrap();
                assert!(
                    galley
                        .job
                        .sections
                        .iter()
                        .any(|s| s.byte_range.contains(&definition.into())
                            && s.format.color == color("reference", dark))
                );
                for marker in [
                    "<!-- linje:title 1 -->",
                    "<!-- linje:contents local 3 | Innhold -->",
                    "<!-- linje:pagebreak -->",
                    "<!-- linje:tracking 0% -->",
                    "%% linje:routing curved",
                ] {
                    check(&galley.job, dark, marker, "directive");
                }
                for (fragment, key) in [
                    ("# Øya 🌿", "definition"),
                    ("Vanlig", "text"),
                    ("**tekst**", "keyword"),
                    ("[lenke](side.md)", "reference"),
                    ("`eksempel`", "property"),
                    ("[^ø]", "reference"),
                    ("Notat", "text"),
                    ("<!-- linje:title 2 -->", "property"),
                    ("<!-- vanlig -->", "text"),
                ] {
                    check(&galley.job, dark, fragment, key);
                }
            }
        });
    }

    #[test]
    fn switching_themes_recolors_cached_markdown_without_changing_utf8_offsets() {
        let source = "# Øya\r\n\r\n[Se](🎨.md) og $\\sum x^2$\r\n\r\n~~~rust\r\nlet ø = \"Æ\"; // Hei\r\nlet n = 42;\r\n~~~";
        let ctx = egui::Context::default();
        let mut layout = styled(source);
        for theme in [
            Theme::Dark,
            Theme::Midnight,
            Theme::HighContrast,
            Theme::Office,
            Theme::Dark,
        ] {
            theme.apply(&ctx);
            let _ = test_frame(&ctx, Default::default(), |ui| {
                let font = theme.source_font(16.);
                let galley = layout.layout(ui, source, 240., &font);
                let job = &galley.job;
                assert_eq!(galley.text(), source);
                let mut at = 0;
                for section in &job.sections {
                    assert_eq!(section.byte_range.start.0, at);
                    assert_eq!(section.format.font_id, font);
                    at = section.byte_range.end.0;
                    assert!(source.is_char_boundary(at));
                }
                assert_eq!(at, source.len());
                if theme == Theme::Midnight {
                    for (fragment, key) in [
                        ("#", "directive"),
                        ("Øya", "definition"),
                        ("[Se]", "reference"),
                        ("🎨.md", "value"),
                        ("\\sum", "directive"),
                        ("2", "number"),
                        ("let", "keyword"),
                        ("\"Æ\"", "value"),
                        ("// Hei", "muted"),
                        ("42", "number"),
                    ] {
                        check(job, theme, fragment, key);
                    }
                } else {
                    check(job, theme, "let ø", "property");
                    check(job, theme, "[Se](🎨.md)", "reference");
                }
            });
        }
    }

    #[test]
    fn source_colors_refresh_earlier_batches_when_a_long_code_block_changes() {
        let text = format!("~~~text\n{}\n~~~", "Tekst på norsk. ".repeat(1300));
        let mut layout = styled(&text);
        let ctx = egui::Context::default();
        let _ = test_frame(&ctx, Default::default(), |ui| {
            let font = egui::FontId::monospace(14.);
            let _ = layout.layout(ui, &text, 500., &font);
            let changed = text.replace("\n~~~", "\nslutt");
            let edited = layout.layout(ui, &changed, 500., &font);
            let full = WrappedText::default().layout(ui, &changed, 500., &font);
            assert!(edited.rows == full.rows);
        });
    }

    #[test]
    fn source_colors_survive_edits_on_either_side_of_unicode_and_crlf() {
        let source =
            "<!-- linje:contents 3 | ÆØÅ -->\r\n\r\nØvelse\r\n\r\n<!-- linje:pagebreak -->\r\n";
        let layout = styled(source);
        for edited in ["Øvelse", "Ö", "🛶\næ", "", "Å nytt avsnitt"] {
            let text = source.replace("Øvelse", edited);
            let mut job = LayoutJob::simple(
                text.clone(),
                egui::FontId::monospace(14.),
                color("text", false),
                220.,
            );
            layout.color_sections(&mut job, crate::chrome::Theme::Light);
            assert_eq!(text, job.text);
            check(&job, false, "<!-- linje:contents 3 | ÆØÅ -->", "directive");
            check(&job, false, "<!-- linje:pagebreak -->", "directive");
            let mut at = 0;
            for part in &job.sections {
                assert_eq!(part.byte_range.start.0, at);
                at = part.byte_range.end.0;
                assert!(text.is_char_boundary(at));
            }
            assert_eq!(at, text.len());
        }
    }
}
