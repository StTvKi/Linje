use crate::locale::pick as tr;
use std::sync::OnceLock;

use crate::markdown::{self, Block};
use ark_desktop::guide::document;
use eframe::egui;
const USER_GUIDE: &str = include_str!("../help/user-guide.md");
const CHEAT_SHEET: &str = include_str!("../help/markdown.md");

pub struct Guide {
    cheat_sheet: bool,
    query: String,
    results: Vec<usize>,
    bokmal: bool,
}

impl Guide {
    pub fn new(cheat_sheet: bool) -> Self {
        Self {
            cheat_sheet,
            query: String::new(),
            results: Vec::new(),
            bokmal: crate::locale::bokmal(),
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> bool {
        let page = self.cheat_sheet;
        let blocks = guide_blocks(page);
        if self.bokmal != crate::locale::bokmal() {
            self.bokmal = crate::locale::bokmal();
            self.results = matches(blocks, &self.query);
        }
        let filtered = !self.query.trim().is_empty();
        let mut changed = false;
        let closed = ark_desktop::guide::show(
            ctx,
            tr("Linje Writer Help", "Hjelp for Linje Writer"),
            ark_desktop::guide::cheat_sheet_title(),
            &mut self.cheat_sheet,
            |ui| {
                changed = crate::chrome::search_field(
                    ui,
                    &mut self.query,
                    tr("Search help", "Søk i hjelp"),
                )
                .changed();
            },
            |ui| {
                if !filtered {
                    document(ui, blocks);
                } else if self.results.is_empty() {
                    ui.label(tr("No matches", "Ingen treff"));
                } else {
                    document(ui, self.results.iter().map(|&i| &blocks[i]));
                }
            },
        );
        if page != self.cheat_sheet {
            self.query.clear();
            self.results.clear();
        } else if changed {
            self.results = matches(blocks, &self.query);
        }
        closed
    }
}

// Keep the section heading with each result and leave source examples intact.
fn matches(blocks: &[Block], query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    let mut found = Vec::new();
    if query.is_empty() {
        return found;
    }
    let mut heading = None;
    let mut include_section = false;
    for (index, block) in blocks.iter().enumerate() {
        let text: String = block.spans.iter().map(|s| s.text.as_str()).collect();
        let hit = text.to_lowercase().contains(&query);
        if matches!(block.kind, markdown::BlockKind::Heading(_)) {
            heading = Some(index);
            include_section = hit;
        }
        if include_section || hit {
            if let Some(title) = heading.take()
                && title != index
            {
                found.push(title);
            }
            found.push(index);
        }
    }
    found
}

fn guide_blocks(cheat_sheet: bool) -> &'static [Block] {
    static GUIDE: OnceLock<Vec<Block>> = OnceLock::new();
    static CHEAT: OnceLock<Vec<Block>> = OnceLock::new();
    static GUIDE_NB: OnceLock<Vec<Block>> = OnceLock::new();
    static CHEAT_NB: OnceLock<Vec<Block>> = OnceLock::new();
    let (cache, source) = match (crate::locale::bokmal(), cheat_sheet) {
        (true, true) => (&CHEAT_NB, include_str!("../help/markdown-nb.md")),
        (true, false) => (&GUIDE_NB, include_str!("../help/user-guide-nb.md")),
        (false, true) => (&CHEAT, CHEAT_SHEET),
        (false, false) => (&GUIDE, USER_GUIDE),
    };
    cache.get_or_init(|| {
        let source = if cheat_sheet {
            source.to_owned()
        } else {
            let format = |shortcut: egui::KeyboardShortcut| {
                if cfg!(windows) {
                    shortcut.format(&egui::ModifierNames::NAMES, false)
                } else {
                    shortcut.format(&egui::ModifierNames::SYMBOLS, true)
                }
            };
            source
                .replace("⇧⌘K", &format(crate::spelling::TOGGLE))
                .replace("⌘↑", &format(crate::spelling::PREVIOUS))
                .replace("⌘↓", &format(crate::spelling::NEXT))
        };
        let source = if cfg!(windows) {
            windows_shortcuts(&source)
        } else {
            source
        };
        crate::platform::pool(|| markdown::parse(&source, None))
    })
}

fn windows_shortcuts(source: &str) -> String {
    source
        .replace("⌘↑", "Ctrl+Up")
        .replace("⌘↓", "Ctrl+Down")
        .replace("Linje Writer → Settings", "Edit → Settings")
        .replace(
            "Linje Writer → About Linje Writer",
            "Help → About Linje Writer",
        )
        .replace(
            "Edit → Spelling → Spelling Review",
            "Edit → Spelling Review",
        )
        .replace("Control–⌘F", "F11")
        .replace("Window → Minimize** (⌘M)", "View → Minimize**")
        .replace("Edit → Find → Find and Replace", "Edit → Find and Replace")
        .replace("Linje Writer → Quit Linje Writer", "Close")
        .replace("⌘Q", "Alt+F4")
        .replace("⇧⌘W", "Alt+F4")
        .replace("⌥⌘F", "Ctrl+H")
        .replace("⇧⌘Z", "Ctrl+Y")
        .replace("⇧⌘", "Ctrl+Shift+")
        .replace("**⌘**", "**Ctrl**")
        .replace('⌘', "Ctrl+")
        .replace("Return", "Enter")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::BlockKind;

    #[test]
    fn windows_guide_matches_the_menu() {
        let guide = windows_shortcuts(USER_GUIDE);
        assert!(!guide.contains(['⌘', '⌥', '⇧']));
        for key in [
            "Help → About Linje Writer",
            "Edit → Spelling Review",
            "Ctrl+Shift+K",
            "Ctrl+Up",
            "Ctrl+Down",
            "Ctrl+H",
            "Ctrl+Shift+S",
            "Ctrl+Y",
            "Alt+F4",
            "F11",
            "Batch Update",
        ] {
            assert!(guide.contains(key));
        }
    }

    #[test]
    fn help_search_retains_the_heading_and_the_copyable_example() {
        let blocks = guide_blocks(true);
        let results = matches(blocks, "  MeRMaId  ");
        assert!(matches!(blocks[results[0]].kind, BlockKind::Heading(_)));
        assert!(
            results
                .iter()
                .any(|&i| matches!(blocks[i].kind, BlockKind::Code)
                    && blocks[i].spans.iter().any(|s| s.text.contains("mermaid")))
        );
        assert!(matches(blocks, "not-in-the-guide-3457").is_empty());
    }

    #[test]
    fn help_uses_markdown_headings_and_keeps_examples_copyable_as_source() {
        let title = ark_desktop::guide::cheat_sheet_title();
        assert_eq!(guide_blocks(true)[0].spans[0].text, title);
        assert!(USER_GUIDE.contains(&format!("Help → {title}")));
        assert!(include_str!("../help/markdown-nb.md").starts_with("# Hurtigguide\n"));
        let guide = guide_blocks(false);
        assert!(matches!(guide[0].kind, BlockKind::Heading(1)));
        assert!(
            guide
                .iter()
                .flat_map(|block| &block.spans)
                .any(|span| span.bold && span.text.contains("Number headings"))
        );
        for template in crate::templates::Template::ALL {
            assert!(
                guide.iter().any(|block| {
                    matches!(block.kind, BlockKind::Text)
                        && block
                            .spans
                            .iter()
                            .any(|span| span.bold && span.text == template.name())
                }),
                "missing {} from the visible guide",
                template.name()
            );
        }

        let code: Vec<String> = guide_blocks(true)
            .iter()
            .filter(|block| matches!(block.kind, BlockKind::Code))
            .map(|block| block.spans.iter().map(|span| span.text.as_str()).collect())
            .collect();
        for source in [
            "# Title",
            "```text\nCode goes here",
            "```mermaid\nflowchart TD",
            "```mermaid\nxychart",
            "\\frac{1}{2}",
            "<!-- linje:pagebreak -->",
        ] {
            assert!(
                code.iter().any(|example| example.contains(source)),
                "missing {source:?} from {code:?}"
            );
        }
    }
}
