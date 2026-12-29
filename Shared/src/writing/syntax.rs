use super::{LayoutJob, WrappedText};
use crate::markdown::{Block, BlockKind, EditTarget, Element, Span};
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

    pub(super) fn color_sections(&self, job: &mut LayoutJob, dark: bool) {
        if self.syntax.is_empty() {
            return;
        }
        // Parsing is debounced. Keep complete ranges in unchanged text on
        // either side of an edit until the new parse replaces this one.
        let old = self.syntax_source.as_str();
        let new = job.text.as_str();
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
        let mut base = job.sections[0].clone();
        job.sections.clear();
        let mut at = 0;
        for (range, key) in &self.syntax {
            let range = if range.end <= prefix {
                range.clone()
            } else if range.start >= old.len() - suffix {
                new.len() - (old.len() - range.start)..new.len() - (old.len() - range.end)
            } else {
                continue;
            };
            if range.start > at {
                base.byte_range = at.into()..range.start.into();
                job.sections.push(base.clone());
            }
            let mut item = base.clone();
            item.byte_range = range.start.into()..range.end.into();
            item.format.color = crate::chrome::color(key, dark);
            job.sections.push(item);
            at = range.end;
        }
        if at < job.text.len() || job.sections.is_empty() {
            base.byte_range = at.into()..job.text.len().into();
            job.sections.push(base);
        }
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

    fn check(job: &LayoutJob, dark: bool, fragment: &str, key: &str) {
        let start = job.text.find(fragment).unwrap();
        let end = start + fragment.len();
        let section = job
            .sections
            .iter()
            .find(|s| s.byte_range.start.0 <= start && end <= s.byte_range.end.0)
            .unwrap_or_else(|| panic!("No section covers {fragment:?}"));
        assert_eq!(section.format.color, color(key, dark), "{fragment:?}");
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
            layout.color_sections(&mut job, false);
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
