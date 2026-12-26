//! Checks on the same parsed blocks and page layout used for output.
use crate::{
    assets,
    document::Document,
    locale::{pick as tr, tr_format},
    markdown::{self, ImageSource},
    paper::Paper,
};
use std::{collections::BTreeSet, path::Path};

/// Keep a single confirmation readable even when many rows are affected.
pub fn summary(lines: impl ExactSizeIterator<Item = String>) -> String {
    let remaining = lines.len().saturating_sub(6);
    let mut message = lines.take(6).collect::<Vec<_>>().join("\n");
    if remaining > 0 {
        message.push_str(&tr_format!(
            "\n… and {remaining} more",
            "\n… og {remaining} til"
        ));
    }
    message
}

pub fn issues(
    doc: &Document,
    blocks: &[markdown::Block],
    images: Option<&dyn assets::RemoteImages>,
) -> BTreeSet<String> {
    located(doc, blocks, images)
        .into_iter()
        .map(|issue| issue.message)
        .collect()
}

pub struct Issue {
    pub message: String,
    pub source: Option<std::ops::Range<usize>>,
}

pub fn located(
    doc: &Document,
    blocks: &[markdown::Block],
    images: Option<&dyn assets::RemoteImages>,
) -> Vec<Issue> {
    let mut issues = vec![];
    let mut local_images = std::collections::HashMap::new();
    let mut report = |source: Option<std::ops::Range<usize>>, message: String| {
        issues.push(Issue { message, source })
    };
    if doc.text.trim().is_empty() {
        report(Some(0..0), tr("Empty document", "Tomt dokument").into());
    }
    if doc.text.starts_with("<!-- linje:document") {
        report(
            Some(0..0),
            tr(
                "Invalid document settings",
                "Ugyldige dokumentinnstillinger",
            )
            .into(),
        );
    }
    for notice in markdown::DiagramNotice::all(blocks, &doc.text) {
        report(notice.source, notice.message);
    }
    let offsets = doc
        .text
        .contains("[^")
        .then(|| markdown::character_offsets(&doc.text));
    for block in blocks {
        let source = block
            .source_start
            .map(|i| i..i)
            .or_else(|| block.spans.iter().find_map(|s| s.source.clone()));
        if let markdown::BlockKind::Footnote(number) = block.kind
            && block
                .spans
                .iter()
                .all(|s| s.text.trim().is_empty() && s.image.is_none())
        {
            let id = block.note_id.clone().unwrap_or_else(|| number.to_string());
            report(
                source.clone(),
                tr_format!("Empty note · [^{id}]", "Tom note · [^{id}]"),
            );
        }
        if let Some(problem) = &block.calculation_error {
            report(
                source.clone(),
                tr_format!(
                    "Calculation error · {problem}",
                    "Beregningsfeil · {problem}"
                ),
            );
        }
        let cells = match &block.kind {
            markdown::BlockKind::TableRow { cells, .. } => cells.as_slice(),
            _ => &[],
        };
        for span in block.spans.iter().chain(cells.iter().flatten()) {
            let source = span.source.clone().or_else(|| source.clone());
            if let Some(offsets) = &offsets
                && !span.code
                && span.link.is_none()
                && span.image.is_none()
                && !matches!(block.kind, markdown::BlockKind::Code)
            {
                for (i, _) in span.text.match_indices("[^") {
                    let Some((key, tail)) = span.text[i + 2..].split_once(']') else {
                        continue;
                    };
                    if !crate::footnotes::valid_label(key) {
                        continue;
                    }
                    if let Some(range) = &span.source
                        && let Some(&byte) =
                            offsets.get(range.start + span.text[..i].chars().count())
                        && (!doc.text[byte..].starts_with("[^") || doc.text[..byte].ends_with('\\'))
                    {
                        continue;
                    }
                    let marker = span
                        .source
                        .as_ref()
                        .map(|range| {
                            let start = range.start + span.text[..i].chars().count();
                            start..start + key.chars().count() + 3
                        })
                        .or_else(|| source.clone());
                    report(
                        marker,
                        if tail.starts_with(':') {
                            tr_format!(
                                "Unused or duplicate footnote · [^{key}]",
                                "Ubrukt eller duplisert fotnote · [^{key}]"
                            )
                        } else {
                            tr_format!("Missing footnote · [^{key}]", "Mangler fotnote · [^{key}]")
                        },
                    );
                }
            }
            // A one-word definition may be consumed as a Markdown reference link.
            if span.link.is_some()
                && span.text.starts_with('^')
                && doc
                    .text
                    .lines()
                    .any(|line| line.starts_with(&format!("[{}]:", span.text)))
            {
                report(
                    source.clone(),
                    tr_format!(
                        "Footnote [{}] became a link. Use a longer definition.",
                        "Fotnote [{}] ble en lenke. Bruk en lengre definisjon.",
                        span.text
                    ),
                );
            }
            let Some(image) = &span.image else { continue };

            match image {
                ImageSource::Local(path)
                    if *local_images.entry(path).or_insert_with(|| {
                        path.is_file() && assets::local_image(path).is_some()
                    }) => {}
                ImageSource::Remote(url) => {
                    let message = match images
                        .map(|set| set.status(url))
                        .unwrap_or(assets::Status::Blocked)
                    {
                        assets::Status::Loaded => continue,
                        assets::Status::Loading => tr(
                            "External images are still loading",
                            "Eksterne bilder lastes fortsatt",
                        ),
                        assets::Status::Failed => tr(
                            "External images could not be loaded",
                            "Eksterne bilder kunne ikke lastes",
                        ),
                        assets::Status::Blocked => {
                            tr("External images are blocked", "Eksterne bilder er blokkert")
                        }
                    };
                    report(source.clone(), message.into());
                }
                ImageSource::Local(path) => {
                    let name = doc
                        .path
                        .as_deref()
                        .and_then(Path::parent)
                        .and_then(|parent| path.strip_prefix(parent).ok())
                        .unwrap_or(path);
                    report(
                        source.clone(),
                        tr_format!(
                            "Missing or unsupported image · {}",
                            "Manglende eller ustøttet bilde · {}",
                            name.display()
                        ),
                    );
                }
                ImageSource::Unavailable => {
                    report(
                        source.clone(),
                        tr(
                            "Missing or unsupported image",
                            "Manglende eller ustøttet bilde",
                        )
                        .into(),
                    );
                }
            }
        }
    }
    issues
}

pub fn margins(paper: &Paper, issues: &mut BTreeSet<String>) {
    for (name, list) in [
        (tr("Header", "Topptekst"), &paper.warnings.header),
        (tr("Footer", "Bunntekst"), &paper.warnings.footer),
    ] {
        if let Some(issue) = list.first() {
            issues.insert(tr_format!(
                "{name} does not fit on page {}",
                "{name} får ikke plass på side {}",
                issue.page
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duplicate_and_empty_notes_warn_but_code_and_escaped_markers_do_not() {
        for text in ["A[^a]\n\n[^a]: X\n\n[^a]: Y", "A[^a]\n\n[^a]:"] {
            let doc = Document::from_markdown(text);
            let blocks = markdown::parse(&doc.text, None);
            assert!(!issues(&doc, &blocks, None).is_empty(), "{text}");
        }
        let doc = Document::from_markdown("\\[^a] and `[^b]`\n\n```\n[^c]: hello\n```");
        assert!(issues(&doc, &markdown::parse(&doc.text, None), None).is_empty());
    }

    #[test]
    fn notes_and_images_are_checked_together() {
        let doc = Document::from_markdown(
            "Ø[^ok] x[^a]\n\n| V |\n|---|\n| y[^b] |\n\n[^ok]: Anslag\n\n`[^literal]`\n\n![x](nonexistent.png)",
        );
        let blocks = markdown::parse(&doc.text, None);
        let list = issues(&doc, &blocks, None);
        assert_eq!(list.len(), 3, "{list:?}");
        for key in ["[^a]", "[^b]"] {
            assert!(list.iter().any(|s| s.contains(key)), "{list:?}");
        }
    }
}

#[test]
fn located_warnings_keep_repeated_markers_and_every_diagram() {
    let doc = Document::from_markdown(
        "Blå 🫐 [^x]\n\nMore [^x]\n\n```mermaid\ninvalid\n```\n\n```mermaid\ninvalid\n```",
    );
    let blocks = markdown::parse(&doc.text, None);
    let notices = located(&doc, &blocks, None);
    assert_eq!(notices.len(), 4);
    for n in notices.iter().filter(|n| n.message.contains("[^x]")) {
        let range = n.source.clone().unwrap();
        assert_eq!(
            doc.text
                .chars()
                .skip(range.start)
                .take(range.len())
                .collect::<String>(),
            "[^x]"
        );
    }
}
