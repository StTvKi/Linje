use std::{collections::HashMap, ops::Range, path::Path};

use crate::markdown::{Block, BlockKind, Span};

fn definition<'a>(
    spans: &'a [Span],
    source: &str,
    characters: &[usize],
) -> Option<(&'a str, usize)> {
    let first = spans.first()?;
    if first.code || first.link.is_some() || first.image.is_some() {
        return None;
    }
    let (label, tail) = first.text.strip_prefix("[^")?.split_once("]:")?;
    if !valid_label(label) {
        return None;
    }
    marker_range(first, 0..label.len() + 4, source, characters)?;
    Some((
        label,
        first.text.len() - tail.trim_start_matches([' ', '\t']).len(),
    ))
}

// A parser may start the span at the escaped bracket (pulldown-cmark)
// or keep the escape in the source range but omit it in the text (Foundation).
pub(crate) fn marker_range(
    span: &Span,
    marker: Range<usize>,
    source: &str,
    characters: &[usize],
) -> Option<Range<usize>> {
    let range = span.source.as_ref()?;
    let prefix = &span.text[..marker.start];
    let mut start = range.start + prefix.chars().count();
    if range.len() > span.text.chars().count() {
        let mut raw = source[*characters.get(range.start)?..].chars().peekable();
        for visible in prefix.chars() {
            let mut ch = raw.next()?;
            if ch == '\\' && raw.peek().is_some_and(char::is_ascii_punctuation) {
                ch = raw.next()?;
                start += 1;
            }
            if ch != visible {
                return None;
            }
        }
    }
    let byte = *characters.get(start)?;
    let text = &span.text[marker];
    let end = start + text.chars().count();
    let slashes = source.as_bytes()[..byte]
        .iter()
        .rev()
        .take_while(|&&b| b == b'\\')
        .count();
    (end <= range.end && source[byte..].starts_with(text) && slashes.is_multiple_of(2))
        .then_some(start..end)
}

pub(crate) fn valid_label(label: &str) -> bool {
    !label.is_empty() && !label.contains(['[', ']']) && !label.chars().any(char::is_whitespace)
}

pub fn reserved_note_labels(doc: &crate::document::Document) -> impl Iterator<Item = &str> {
    // Scan the current source, including orphan references and unused definitions.
    // The parsed blocks can lag behind the editor or omit incomplete notes.
    let markers = doc
        .text
        .split("[^")
        .skip(1)
        .filter_map(|tail| tail.split_once(']').map(|(label, _)| label));
    // Keep saved keys reserved even when a newer placement value is unknown
    // to this build and the settings reader has left it in the metadata.
    let saved = doc
        .metadata_field("notes")
        .and_then(|notes| notes.get("overrides"))
        .and_then(|map| map.as_object())
        .into_iter()
        .flat_map(|map| map.keys());
    let reserved = doc.settings.notes.overrides.keys().chain(saved);
    markers.chain(reserved.map(String::as_str))
}

pub(crate) fn unused_label(doc: &crate::document::Document) -> String {
    let used: std::collections::HashSet<_> = reserved_note_labels(doc)
        .filter_map(|label| {
            let digits = label.strip_prefix(['n', 'N'])?;
            if digits.starts_with(['0', '+']) {
                return None;
            }
            digits.parse::<usize>().ok()
        })
        .collect();
    // Continue the short sequence. Long user labels and old all-decimal
    // random IDs reserve their own numbers without making new labels long.
    let mut next = used
        .iter()
        .copied()
        .filter(|&n| n < 10_000)
        .max()
        .unwrap_or(0)
        + 1;
    while used.contains(&next) {
        next += 1;
    }
    format!("n{next}")
}

pub fn resolve(blocks: &mut Vec<Block>, source: &str, path: Option<&Path>) {
    if source.contains("[^") {
        resolve_indexed(
            blocks,
            source,
            &crate::markdown::character_offsets(source),
            path,
        );
    }
}

pub(crate) fn resolve_indexed(
    blocks: &mut Vec<Block>,
    source: &str,
    characters: &[usize],
    path: Option<&Path>,
) {
    let mut definitions = HashMap::new();
    for (index, block) in blocks.iter().enumerate() {
        if block.indent == 0
            && block.quote_depth == 0
            && matches!(block.kind, BlockKind::Text)
            && let Some((key, prefix)) = definition(&block.spans, source, characters)
        {
            definitions
                .entry(key.to_lowercase())
                .or_insert((index, prefix));
        }
    }
    if definitions.is_empty() {
        return;
    }
    let mut numbers = HashMap::new();
    for block in blocks.iter_mut() {
        if !matches!(
            block.kind,
            BlockKind::Text | BlockKind::Heading(_) | BlockKind::TableRow { .. }
        ) {
            continue;
        }
        // Keep duplicate definitions visible for export checks. They must
        // never turn into references to the first definition.
        if definition(&block.spans, source, characters).is_some() {
            continue;
        }
        if let BlockKind::TableRow { cells, .. } = &mut block.kind {
            for cell in cells {
                references(cell, source, characters, &definitions, &mut numbers);
            }
        } else {
            references(
                &mut block.spans,
                source,
                characters,
                &definitions,
                &mut numbers,
            );
        }
    }
    // Inline spans omit trailing spaces and Markdown delimiters. Include the
    // final caret position, even for a freshly inserted empty definition.
    let line_end = |block: &Block| {
        let end = block
            .spans
            .iter()
            .filter_map(|s| s.source.as_ref().map(|r| r.end))
            .max()
            .or(block.source_start)?;
        let mut at = end.saturating_sub(1);
        while characters
            .get(at)
            .is_some_and(|&byte| source.as_bytes()[byte] != b'\n')
        {
            at += 1;
        }
        Some(at)
    };
    for (key, (index, prefix)) in definitions {
        let Some(number) = numbers.get(&key) else {
            continue;
        };
        let block = &mut blocks[index];
        block.kind = BlockKind::Footnote(*number);
        block.note_id = Some(key);
        block.note_end = line_end(block);
        let first = &mut block.spans[0];
        let count = first.text[..prefix].chars().count();
        first.text.drain(..prefix);
        if let Some(range) = &mut first.source {
            range.start += count;
        }
    }
    let mut index = 0;
    while index + 1 < blocks.len() {
        if matches!(blocks[index].kind, BlockKind::Footnote(_))
            && matches!(blocks[index + 1].kind, BlockKind::Code)
            && blocks[index + 1].language.is_none()
            && blocks[index + 1]
                .source_start
                .and_then(|at| characters.get(at))
                .is_some_and(|&byte| {
                    source[byte..].starts_with("    ") || source[byte..].starts_with('\t')
                })
        {
            let continuation = blocks.remove(index + 1);
            blocks[index].note_end = blocks[index].note_end.max(line_end(&continuation));
            let content: String = continuation
                .spans
                .iter()
                .map(|span| span.text.as_str())
                .collect();
            for paragraph in crate::markdown::parse_fragment(&content, path) {
                blocks[index].spans.push(Span {
                    text: "\n\n".into(),
                    ..Span::default()
                });
                for mut span in paragraph.spans {
                    // The outer editor positions belong to the untouched indented source.
                    span.source = None;
                    blocks[index].spans.push(span);
                }
            }
            continue;
        }
        index += 1;
    }
}

fn references(
    spans: &mut Vec<Span>,
    source: &str,
    characters: &[usize],
    definitions: &HashMap<String, (usize, usize)>,
    numbers: &mut HashMap<String, usize>,
) {
    if !spans.iter().any(|span| span.text.contains("[^")) {
        return;
    }
    let original = std::mem::take(spans);
    for span in original {
        if span.code || span.link.is_some() || span.image.is_some() {
            spans.push(span);
            continue;
        }
        let mut emitted = 0;
        let mut remaining = span.source.clone();
        let mut search = 0;
        while let Some(open) = span.text[search..].find("[^") {
            let start = search + open;
            search = start + 2;
            let Some(close) = span.text[search..].find(']') else {
                break;
            };
            let end = search + close + 1;
            let key = span.text[search..end - 1].to_lowercase();
            if !definitions.contains_key(&key) {
                continue;
            }
            let (before, marker) = if let Some(rest) = &mut remaining {
                let Some(range) = marker_range(&span, start..end, source, characters) else {
                    continue;
                };
                let before = rest.start..range.start;
                rest.start = range.end;
                (Some(before), Some(range))
            } else {
                (None, None)
            };
            if emitted < start {
                spans.push(Span {
                    text: span.text[emitted..start].into(),
                    source: before,
                    ..span.clone()
                });
            }
            let next = numbers.len() + 1;
            let number = *numbers.entry(key).or_insert(next);
            spans.push(Span {
                text: number.to_string(),
                link: Some(format!("#linje-footnote-{number}")),
                script: 1,
                footnote: Some(number),
                source: marker,
                ..span.clone()
            });
            emitted = end;
            search = end;
        }
        if emitted == 0 {
            spans.push(span);
        } else if emitted < span.text.len() {
            spans.push(Span {
                text: span.text[emitted..].into(),
                source: remaining,
                ..span
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::unused_label;
    use crate::document::{Document, NotePlacement};
    use crate::{export, markdown};

    #[test]
    fn note_markers_follow_backslash_parity_and_keep_source_positions() {
        for count in 0..=5 {
            let prefix = format!("Ø 🦊 {}", "\\".repeat(count));
            let text = format!("{prefix}[^å] og [^å] og `[^å]`");
            let mut expected = vec![];
            if count % 2 == 0 {
                let at = prefix.chars().count();
                expected.push(at..at + 4);
            }
            let at = prefix.chars().count() + "[^å] og ".chars().count();
            expected.push(at..at + 4);

            let doc = Document::from_markdown(&text);
            let blocks = markdown::parse(&doc.text, None);
            let warnings = export::located(&doc, &blocks, None);
            let ranges: Vec<_> = warnings.into_iter().map(|w| w.source.unwrap()).collect();
            assert_eq!(ranges, expected, "{text}");

            let source = format!("{text}\n\n[^å]: Kilde.");
            let doc = Document::from_markdown(&source);
            let blocks = markdown::parse(&doc.text, None);
            let notes = markdown::EditorContent::from_blocks(&blocks).notes;
            assert_eq!(notes.len(), 1, "{source}");
            assert_eq!(notes[0].references, expected, "{source}");
            assert!(export::issues(&doc, &blocks, None).is_empty(), "{source}");
        }
    }

    #[test]
    fn note_names_reserve_orphans_definitions_and_saved_positions() {
        let mut doc = Document::from_markdown(
            "<!-- linje:document\n{\"notes\":{\"overrides\":{\"n1\":\"chapter\"}}}\n-->\n\nText[^source].\n\n[^source]: Original.",
        );
        assert_eq!(unused_label(&doc), "n2");
        doc.text.push_str("\n\nMissing[^N3].");
        assert_eq!(unused_label(&doc), "n4");
        doc.text.push_str("\n\n[^n4]: Unused.");
        assert_eq!(unused_label(&doc), "n5");
        doc.settings
            .notes
            .set_placement("n5", NotePlacement::Document);
        assert_eq!(unused_label(&doc), "n6");
        let future = Document::from_markdown(
            "<!-- linje:document\n{\"notes\":{\"overrides\":{\"N1\":\"future\"}}}\n-->\n\nText.",
        );
        assert_eq!(unused_label(&future), "n2");
    }

    #[test]
    fn note_names_stay_short_beside_old_and_custom_labels() {
        let mut doc = Document::from_markdown(
            "[^n8a3f92bc104e] [^n123456789012] [^n000000000003] [^n20260101] [^N1a] [^1] [^n18446744073709551615]",
        );
        assert_eq!(unused_label(&doc), "n1");
        doc.text.push_str(" [^n9999] [^N10000]");
        assert_eq!(unused_label(&doc), "n10001");
    }
}
