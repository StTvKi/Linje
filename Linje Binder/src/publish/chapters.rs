//! Reuse Markdown only within the open book. Book-wide links, numbering,
//! note placement and title IDs must never be written back to the parse.
use ark_desktop::{locale, markdown, platform};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub(super) fn parse(text: &str, path: &Path) -> Vec<markdown::Block> {
    // Release the native parser's temporary objects between chapters.
    platform::pool(|| markdown::parse(text, Some(path)))
}

struct Chapter {
    text: String,
    blocks: Vec<markdown::Block>,
    cost: usize,
}

#[derive(Default)]
pub(super) struct Chapters {
    entries: HashMap<PathBuf, Chapter>,
    bokmal: bool,
    #[cfg(test)]
    hits: usize,
}

impl Chapters {
    pub(super) fn refresh(&mut self) -> impl FnMut(&str, &Path) -> Vec<markdown::Block> + '_ {
        self.with_budget(24 * 1024 * 1024)
    }

    fn with_budget(
        &mut self,
        mut remaining: usize,
    ) -> impl FnMut(&str, &Path) -> Vec<markdown::Block> + '_ {
        // As in parse_shared, diagnostics can depend on the display language.
        // Move hits into the new set, dropping removed chapters at the end.
        let mut previous = std::mem::take(self);
        self.bokmal = locale::bokmal();
        if previous.bokmal != self.bokmal {
            previous.entries.clear();
        }
        move |text, path| {
            if let Some((key, chapter)) = previous.entries.remove_entry(path)
                && chapter.text == text
            {
                #[cfg(test)]
                {
                    self.hits += 1;
                }
                // A change in reading order can put a previous hit over budget.
                if chapter.cost > remaining {
                    return chapter.blocks;
                }
                remaining -= chapter.cost;
                let blocks = chapter.blocks.clone();
                self.entries.insert(key, chapter);
                return blocks;
            }
            let blocks = parse(text, path);
            let cost = weight(text, path, &blocks);
            if cost <= remaining {
                remaining -= cost;
                self.entries.insert(
                    path.to_owned(),
                    Chapter {
                        text: text.to_owned(),
                        blocks: blocks.clone(),
                        cost,
                    },
                );
            }
            blocks
        }
    }
}

// Estimate the main allocations. Code tokens, table cells and repeated
// reference links can occupy much more space than their Markdown source.
fn weight(text: &str, path: &Path, blocks: &[markdown::Block]) -> usize {
    fn spans(items: &[markdown::Span]) -> usize {
        let mut bytes = size_of_val(items);
        for span in items {
            bytes += span.text.len() + size_of_val(span.tokens.as_slice());
            bytes += span.link.as_ref().map_or(0, String::len);
            bytes += span.title.as_ref().map_or(0, String::len);
            bytes += match &span.image {
                Some(markdown::ImageSource::Local(path)) => path.as_os_str().len(),
                Some(markdown::ImageSource::Remote(url)) => url.len(),
                _ => 0,
            };
        }
        bytes
    }
    let mut bytes =
        size_of::<Chapter>() + text.len() + path.as_os_str().len() + size_of_val(blocks);
    for block in blocks {
        bytes += spans(&block.spans);
        if let markdown::BlockKind::TableRow { cells, .. } = &block.kind {
            bytes += size_of_val(cells.as_slice());
            bytes += cells.iter().map(|cell| spans(cell)).sum::<usize>();
        }
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reuse_requires_the_same_path_rendered_text_and_language() {
        let root = std::env::temp_dir();
        let a = root.join("A/Chapter.md");
        let b = root.join("B/Chapter.md");
        let mut cache = Chapters::default();
        let text = "# Heading\n\n![Photo](Photo.png)";
        let mut first = cache.refresh()(text, &a);
        first[0].spans.clear();
        {
            let mut parse = cache.refresh();
            let moved = parse(text, &b);
            assert!(
                matches!(&moved[1].spans[0].image, Some(markdown::ImageSource::Local(p)) if *p == root.join("B/Photo.png"))
            );
            assert_eq!(parse(text, &a)[0].heading().unwrap().1, "Heading");
        }
        assert_eq!(cache.hits, 1);
        let revised = cache.refresh()("# Changed", &a);
        assert_eq!(revised[0].heading().unwrap().1, "Changed");
        assert_eq!(cache.hits, 0);
        assert!(!cache.entries.contains_key(&b));
        // Simulate a language change without altering global test settings.
        cache.bokmal = !locale::bokmal();
        cache.refresh()("# Changed", &a);
        assert_eq!(cache.hits, 0);
    }

    #[test]
    fn reading_order_can_change_which_chapters_fit_the_budget() {
        let root = std::env::temp_dir();
        let a = root.join("A.md");
        let b = root.join("B.md");
        let mut cache = Chapters::default();
        cache.refresh()("# First", &a);
        let budget = cache.entries[&a].cost;
        {
            let mut parse = cache.with_budget(budget);
            assert_eq!(parse("# Other", &b)[0].heading().unwrap().1, "Other");
            assert_eq!(parse("# First", &a)[0].heading().unwrap().1, "First");
        }
        assert_eq!(cache.entries.len(), 1);
        assert!(cache.entries.contains_key(&b));
        assert_eq!(
            cache.with_budget(0)("# First", &a)[0].heading().unwrap().1,
            "First"
        );
        assert!(cache.entries.is_empty());
    }
}
