//! Reuse Foundation's result for independent prose separated by blank lines.
//! The native parser still interprets the entire changed paragraph, including
//! emphasis, escapes, code and links inferred from plain text.
use super::{Block, BlockKind, Path, parse};

pub(super) fn reparse(
    old: &str,
    blocks: &[Block],
    new: &str,
    path: Option<&Path>,
) -> Option<Vec<Block>> {
    let (index, start, before, after) = changed_paragraph(old, blocks, new)?;
    let [mut replacement]: [Block; 1] = parse(after, path).try_into().ok()?;
    if !matches!(replacement.kind, BlockKind::Text) || replacement.source_start != Some(0) {
        return None;
    }
    relocate(&mut replacement, 0, start)?;
    let mut result = blocks.to_vec();
    result[index] = replacement;
    let from = start + before.chars().count();
    let to = start + after.chars().count();
    if from != to {
        for block in &mut result[index + 1..] {
            relocate(block, from, to)?;
        }
    }
    Some(result)
}

// Account for every line and every native block. The blank lines isolate
// them, and the changed line must remain ordinary prose. No HTML, reference
// definitions, notes or math that could affect parsing across paragraphs.
fn changed_paragraph<'a>(
    old: &'a str,
    blocks: &[Block],
    new: &'a str,
) -> Option<(usize, usize, &'a str, &'a str)> {
    const SPECIAL: [char; 5] = ['<', '[', '$', '\r', '\0'];
    if blocks.len() < 2 || old.contains(SPECIAL) {
        return None;
    }
    let mut lines = new.split_inclusive('\n');
    let mut changed = None;
    let mut start = 0;
    let mut index = 0;
    let mut separated = true;
    for line in old.split_inclusive('\n') {
        let next = lines.next()?;
        if line == "\n" {
            if next != line {
                return None;
            }
            separated = true;
            start += 1;
            continue;
        }
        let block = blocks.get(index)?;
        if !separated || block.source_start != Some(start) || block.tracking.is_none() {
            return None;
        }
        if !matches!(block.kind, BlockKind::Text | BlockKind::Heading(_)) {
            return None;
        }
        if line != next {
            if changed.is_some()
                || !matches!(block.kind, BlockKind::Text)
                || !line.starts_with(char::is_alphabetic)
                || !next.starts_with(char::is_alphabetic)
                || next.contains(SPECIAL)
            {
                return None;
            }
            changed = Some((index, start, line, next));
        }
        start += line.chars().count();
        separated = false;
        index += 1;
    }
    if lines.next().is_some() || index != blocks.len() {
        return None;
    }

    changed
}

// Prose anchors count Unicode scalar values, independently of Foundation's
// UTF-16 ranges and the byte indices used to split the Markdown.
fn relocate(block: &mut Block, from: usize, to: usize) -> Option<()> {
    let shift = |at: usize| at.checked_sub(from)?.checked_add(to);
    block.source_start = Some(shift(block.source_start?)?);
    let tracking = block.tracking.as_mut()?;
    tracking.start = shift(tracking.start)?;
    tracking.end = shift(tracking.end)?;
    for span in &mut block.spans {
        if let Some(range) = &mut span.source {
            *range = shift(range.start)?..shift(range.end)?;
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::EditorContent;

    fn compare(actual: &[Block], source: &str) {
        let expected = parse(source, None);
        assert_eq!(actual.len(), expected.len());
        for (a, b) in actual.iter().zip(&expected) {
            assert_eq!(a.source_start, b.source_start);
            assert_eq!(a.heading(), b.heading());
            assert_eq!(a.heading_number, b.heading_number);
            let tracking = |b: &Block| b.tracking.map(|t| (t.start, t.end, t.value));
            assert_eq!(tracking(a), tracking(b));
            assert_eq!(
                format!("{:?}", a.spans),
                format!("{:?}", b.spans),
                "{source:?}"
            );
        }
        assert_eq!(
            EditorContent::from_blocks(actual).word_count,
            EditorContent::from_blocks(&expected).word_count
        );
    }

    #[test]
    fn successive_prose_edits_match_a_full_native_parse() {
        let mut old = "Første **ord**.\n\n# Overskrift\n\nMidt i teksten. \n\nSiste avsnitt.\n\n## Slutt {-}\n".to_string();
        let mut blocks = parse(&old, None);
        for (before, after) in [
            ("Første", "Å🌿"),
            ("Midt", "Øvelse med **trykk** og *kursiv*"),
            ("Siste avsnitt.", "På https://example.org"),
            ("Å🌿", "År"),
            ("Øvelse med **trykk** og *kursiv*", "漢字"),
            (
                "På https://example.org",
                "E\u{301}n `kode` med &amp; tegn  ",
            ),
        ] {
            let new = old.replace(before, after);
            blocks = reparse(&old, &blocks, &new, None).expect("isolated edit");
            compare(&blocks, &new);
            old = new;
        }
    }

    #[test]
    fn paragraph_boundaries_match_foundation_at_eof_and_between_blank_lines() {
        for (prefix, suffix) in [
            ("", "\n\nSiste avsnitt"),
            ("Innledning\n\n", ""),
            ("# Tittel\n\n", "\n"),
            ("\n\n– Først\n\n\n", "\n\n\n## Neste\n"),
        ] {
            let old = format!("{prefix}Ord{suffix}");
            let blocks = parse(&old, None);
            for body in [
                "Blåbær og **epler** 🍎. ",
                "नमस्ते *κόσμε*",
                "Kort  ",
                "Løs *markør",
                "E-post post@example.org",
                "Tekst med tabulator\t og &amp; avslutning",
            ] {
                let new = format!("{prefix}{body}{suffix}");
                compare(&reparse(&old, &blocks, &new, None).unwrap(), &new);
            }
        }
    }

    #[test]
    fn edited_preview_agrees_with_fresh_parsing_and_pagination() {
        use crate::document::Document;
        use crate::paper::{Paper, PreviewLayout};

        let mut source = String::from("# Brev\n\n");
        for n in 0..80 {
            source.push_str(&format!(
                "Avsnitt {n}. {}\n\n",
                "Flere **ord** med *vekt* og mening. ".repeat(4)
            ));
        }
        let mut document = Document::from_markdown(&source);
        let blocks = parse(&source, None);
        let mut preview = PreviewLayout::default();
        preview.compose(&document, &blocks, "", None, Some("nb"));
        document.text =
            source.replace("Avsnitt 20.", "Endret 🦀 **avsnitt** med mange flere ord. ");
        let edited = reparse(&source, &blocks, &document.text, None).unwrap();
        let warm = preview.compose(&document, &edited, "", None, Some("nb"));
        let fresh = Paper::compose(
            &document,
            &parse(&document.text, None),
            "",
            None,
            Some("nb"),
        );
        assert!(fresh.page_count() > 1);
        assert_eq!(warm.page_count(), fresh.page_count());
        for page in 1..=fresh.page_count() {
            assert_eq!(
                warm.inspect_layout(page).unwrap(),
                fresh.inspect_layout(page).unwrap()
            );
        }
    }

    #[test]
    fn ambiguous_changes_require_the_full_document() {
        let old = "Første\n\nAndre\n\nTredje";
        let blocks = parse(old, None);
        for next in [
            "# Tittel",
            "Ny\nlinje",
            "[^a]: note",
            "<em>",
            "$a$",
            "Ny [lenke][ref]",
            "Nytt\rord",
            "",
            "- Punkt",
            "~~~",
        ] {
            assert!(
                reparse(old, &blocks, &old.replace("Andre", next), None).is_none(),
                "{next:?}"
            );
        }
        assert!(reparse(old, &blocks, "Først\n\nNy\n\nTredje", None).is_none());
        for context in [
            "<strong>",
            "Formel $x$",
            "Se [lenke][ref]",
            "[^a]: note",
            "En\nlinje",
            "> Sitat",
            "### Tittel\nFortsetter",
        ] {
            let old = format!("{context}\n\n{old}");
            assert!(
                reparse(&old, &parse(&old, None), &old.replace("Andre", "Ny"), None).is_none(),
                "{context}"
            );
        }
    }
}
