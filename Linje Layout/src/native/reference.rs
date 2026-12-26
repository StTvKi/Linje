//! A floating AppKit text view keeps native selection, Find and Copy independent
//! of the source editor and its undo history.
use super::*;
use objc2_app_kit::{NSColor, NSFont, NSPanel, NSTextView};
use objc2_foundation::{NSRange, NSSize};

#[cfg(test)]
const GUIDE: &str = include_str!("../../GUIDE.md");
#[cfg(test)]
const SHEET: &str = include_str!("../../SYNTAX.md");

#[derive(Clone, Copy)]
enum Face {
    Title,
    Heading,
    Body,
    Code,
}

// The same reference is readable in the repository. Strip the Markdown
// wrapper so selecting a complete example copies just its Linje Layout source.
fn content(source: &str) -> (String, Vec<(Face, NSRange)>) {
    let mut text = String::new();
    let mut spans = Vec::new();
    let mut start = 0;
    for (code, text_line) in crate::native::reference_lines(source, false) {
        let line = text_line.as_str();
        let (face, line) = if code {
            (Face::Code, line)
        } else if let Some(title) = line.strip_prefix("# ") {
            (Face::Title, title)
        } else if let Some(title) = line.strip_prefix("## ") {
            (Face::Heading, title)
        } else {
            (Face::Body, line)
        };
        text.push_str(line);
        text.push('\n');
        let length = line.encode_utf16().count() + 1;
        spans.push((face, NSRange::new(start, length)));
        start += length;
    }
    (text, spans)
}

pub(super) fn populate(panel: &NSPanel, source: &str) {
    let mtm = panel.mtm();
    let scroll = NSTextView::scrollableTextView(mtm);
    let view = scroll
        .documentView()
        .unwrap()
        .downcast::<NSTextView>()
        .unwrap();
    panel.setContentView(Some(&scroll));
    view.setEditable(false);
    view.setSelectable(true);
    view.setUsesFindBar(true);
    view.setTextContainerInset(NSSize::new(16., 16.));
    let (text, spans) = content(source);
    view.setString(&NSString::from_str(&text));
    let title = NSFont::boldSystemFontOfSize(21.);
    let heading = NSFont::boldSystemFontOfSize(16.);
    let body = NSFont::systemFontOfSize(13.);
    let mono = NSFont::monospacedSystemFontOfSize_weight(13., 0.);
    view.setTextColor(Some(&NSColor::textColor()));
    for (face, range) in spans {
        let font = match face {
            Face::Title => &title,
            Face::Heading => &heading,
            Face::Body => &body,
            Face::Code => &mono,
        };
        view.setFont_range(font, range);
        if matches!(face, Face::Heading) {
            view.setTextColor_range(Some(&NSColor::linkColor()), range);
        }
    }
    panel.makeFirstResponder(Some(&view));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source;

    #[test]
    fn searchable_guide_uses_the_reference_reader_without_code_blocks() {
        let (text, spans) = content(GUIDE);
        assert!(text.starts_with("Linje Layout User Guide"));
        assert!(text.contains("Start a document"));
        assert!(text.contains("File → Open Example"));
        assert!(!spans.iter().any(|(face, _)| matches!(face, Face::Code)));
    }

    #[test]
    fn copyable_examples_cover_the_language_and_parse_independently() {
        let examples = |s: &'static str| {
            s.split("```folio\n")
                .skip(1)
                .map(|part| part.split_once("\n```").unwrap().0)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            examples(SHEET),
            examples(include_str!("../../SYNTAX-nb.md"))
        );
        let (text, spans) = content(SHEET);
        assert!(!text.contains("```"));
        assert_eq!(
            spans.iter().map(|(_, r)| r.length).sum::<usize>(),
            text.encode_utf16().count()
        );
        let mut keys = std::collections::HashSet::new();
        for block in SHEET.split("```folio\n").skip(1) {
            let (example, _) = block.split_once("\n```").unwrap();
            assert!(text.contains(example));
            let (_, errors) = source::parse(example);
            assert!(errors.is_empty(), "{example}\n{errors:?}");
            if !example.contains("image:") {
                let paper = crate::paper::Paper::layout(example);
                assert!(paper.issues.is_empty(), "{example}\n{:?}", paper.issues);
            }
            for (kind, line) in source::lines(example) {
                if kind == source::Kind::Property {
                    keys.insert(line.split_once(':').unwrap().0.trim());
                }
            }
        }
        for key in source::PROPERTIES {
            assert!(keys.contains(key), "Missing {key}");
        }
        for name in source::COLORS
            .iter()
            .map(|p| p.0)
            .chain(source::SHAPES.iter().map(|p| p.0))
            .chain(source::fonts::LEGACY.iter().map(|f| f.name))
            .chain(source::PAPERS.iter().map(|p| p.name))
        {
            assert!(text.contains(name), "Missing {name}");
        }
    }
}
