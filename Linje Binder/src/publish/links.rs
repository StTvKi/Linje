//! Resolve links within this publication only. Paths are lookup keys, never files to open.
use super::*;
use ark_desktop::{
    markdown::{Block, BlockKind, BookTarget},
    native, paper,
};
use std::{collections::HashMap, ops::Range};

struct Chapter {
    start: Option<usize>,
    headings: HashMap<String, usize>,
}

impl Chapter {
    fn heading(&self, fragment: &str) -> Option<BookTarget> {
        self.headings
            .get(&fragment.to_lowercase())
            .copied()
            .map(BookTarget::Heading)
    }
}

fn path_key(path: &Path) -> Option<String> {
    let name = path.to_str()?;
    // Canonical drive paths have a verbatim prefix that file URLs do not keep.
    #[cfg(windows)]
    let name = name.strip_prefix(r"\\?\").unwrap_or(name);
    Some(native::portable_name(name))
}

pub(super) fn resolve(
    files: &[(&Source, Range<usize>)],
    blocks: &mut [Block],
    issues: &mut BTreeSet<String>,
) {
    let mut paths = HashMap::new();
    let mut chapters = Vec::with_capacity(files.len());
    let mut previous = 0;
    let mut offset = 0;
    for (source, range) in files {
        // Inserted pages can contribute headings of their own.
        offset += blocks[previous..range.start]
            .iter()
            .filter(|b| matches!(b.kind, BlockKind::Heading(_)))
            .count();
        let body = &blocks[range.clone()];
        let mut headings = paper::heading_anchors(
            body.iter()
                .filter_map(|b| b.heading().map(|(_, text)| text)),
        );
        for index in headings.values_mut() {
            *index += offset;
        }
        offset += headings.len();
        previous = range.end;
        if let Some(key) = path_key(&source.path) {
            // Never guess between names that are indistinguishable after normalization.
            paths
                .entry(key)
                .and_modify(|v| *v = None)
                .or_insert(Some(chapters.len()));
        }
        let has_body = body
            .iter()
            .any(|b| !matches!(b.kind, BlockKind::PageBreak | BlockKind::Footnote(_)));
        chapters.push(Chapter {
            start: has_body.then_some(range.start),
            headings,
        });
    }
    for ((source, range), chapter) in files.iter().zip(&chapters) {
        for block in &mut blocks[range.clone()] {
            let cells = match &mut block.kind {
                BlockKind::TableRow { cells, .. } => cells.as_mut_slice(),
                _ => &mut [],
            };
            for span in block.spans.iter_mut().chain(cells.iter_mut().flatten()) {
                let Some(link) = span.link.as_deref().filter(|_| span.footnote.is_none()) else {
                    continue;
                };
                if let Some(fragment) = link.strip_prefix('#') {
                    // Prefer the original file. Keep existing book-wide anchors as fallback.
                    span.book_target = chapter.heading(fragment);
                    continue;
                }
                let Some((path, fragment)) = markdown::local_link(link, &source.path) else {
                    continue;
                };
                if !crate::library::markdown(&path) {
                    continue;
                }
                let target = path_key(&path)
                    .and_then(|key| paths.get(&key).copied().flatten())
                    .map(|i| &chapters[i]);
                span.book_target = match target {
                    Some(chapter) if fragment.is_empty() => chapter.start.map(BookTarget::Chapter),
                    Some(chapter) => chapter.heading(&fragment),
                    None => None,
                };
                if span.book_target.is_none() {
                    let file = path.file_name().unwrap_or_default().to_string_lossy();
                    let problem = if target.is_some_and(|c| c.start.is_some()) {
                        tr_format!(
                            "Heading not found. Check the link to {file}#{fragment}.",
                            "Fant ikke overskriften. Kontroller lenken til {file}#{fragment}."
                        )
                    } else {
                        tr_format!(
                            "Check the path to {file} and include the chapter in the book.",
                            "Kontroller filstien til {file} og ta med kapittelet i boka."
                        )
                    };
                    issues.insert(format!("{} · {problem}", source.relative.display()));
                }
            }
        }
    }
}
