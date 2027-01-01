//! Reuse the body of independently paged chapters in an open book. The
//! compositor still compares full-book trials, rebuilds the outline and
//! resolves contents, running fields and destinations on every pass.
use super::*;
use crate::markdown::Tracking;

// Bound retained text, structural keys and native lines separately. A miss
// always uses the same block loop as publication.
const MAX_BYTES: usize = 2 * 1024 * 1024;
const MAX_RUNS: usize = 64 * 1024;
const MAX_MARKS: usize = 40 * 1024;

#[derive(Default)]
pub(super) struct Cache {
    settings: Option<Box<Settings>>,
    language: Option<String>,
    chapters: Vec<Option<Chapter>>,
    marks: usize,
    #[cfg(test)]
    pub(super) hits: usize,
}

struct Chapter {
    input: Input,
    // A chapter can be laid out first with native wrapping and then with
    // alternate word breaks. Never reuse one trial's placement for another.
    layouts: Vec<Body>,
}

#[derive(PartialEq)]
struct Input {
    last: bool,
    text: String,
    blocks: Vec<Paragraph>,
    runs: Vec<Run>,
}

#[derive(PartialEq)]
struct Paragraph {
    level: Option<usize>,
    number: Option<String>,
    start: Option<usize>,
    tracking: Option<Tracking>,
    runs: usize,
}

#[derive(PartialEq)]
struct Run {
    end: usize,
    source: Option<Range<usize>>,
    bold: bool,
    italic: bool,
    code: bool,
}

impl Input {
    fn new(
        blocks: &[Block],
        range: Range<usize>,
        numbered: bool,
        bytes: usize,
        runs: usize,
    ) -> Option<Self> {
        let last = range.end == blocks.len();
        let chapter = blocks.get(range.clone())?;
        if chapter.is_empty()
            || chapter.len() > runs
            || (range.start > 0 && !matches!(blocks[range.start - 1].kind, BlockKind::PageBreak))
            || (!last && !matches!(blocks[range.end].kind, BlockKind::PageBreak))
        {
            return None;
        }
        let mut input = Self {
            last,
            text: String::new(),
            blocks: Vec::with_capacity(chapter.len()),
            runs: vec![],
        };
        for b in chapter {
            let level = match b.kind {
                BlockKind::Text => None,
                BlockKind::Heading(n) => Some(n),
                _ => return None,
            };
            // Keep this exhaustive so new layout features require an explicit
            // decision. The outline and resolved heading numbers are produced
            // before placement. Only the visible number affects the body.
            if !matches!(
                b,
                Block {
                    kind: _,
                    spans: _,
                    source_start: _,
                    tracking: _,
                    heading_number: _,
                    omit_heading_number: _,
                    omit_from_contents: _,
                    note_id: None,
                    note_end: None,
                    note_placement: None,
                    sheet: None,
                    calculation_table: false,
                    bar: None,
                    calculation_error: None,
                    indent: 0,
                    quote_depth: 0,
                    quote_id: None,
                    item: false,
                    list_id: None,
                    definition_term: false,
                    definition: false,
                    marker: None,
                    task: None,
                    alert: None,
                    language: None,
                    diagram: _,
                }
            ) {
                return None;
            }
            if b.spans.is_empty() || input.runs.len() + b.spans.len() > runs {
                return None;
            }
            for s in &b.spans {
                if !s.simple_text() || input.text.len() + s.text.len() > bytes {
                    return None;
                }
                input.text.push_str(&s.text);
                input.runs.push(Run {
                    end: input.text.len(),
                    source: s.source.clone(),
                    bold: s.bold,
                    italic: s.italic,
                    code: s.code,
                });
            }
            input.blocks.push(Paragraph {
                level,
                number: if numbered {
                    b.heading_number.clone()
                } else {
                    None
                },
                start: b.source_start,
                tracking: b.tracking,
                runs: input.runs.len(),
            });
        }
        Some(input)
    }
}

#[derive(Clone, Copy)]
struct Origin {
    block: usize,
    page: usize,
}

struct Body {
    origin: Origin,
    wraps: Vec<(usize, usize)>,
    pages: Vec<Page>,
    sources: Vec<(Option<usize>, SourceAnchor)>,
    trace: fine::Trace,
    expanded: usize,
    y: f64,
}

pub(super) struct Capture {
    pub(super) end: usize,
    chapter: usize,
    origin: Origin,
    wraps: Vec<(usize, usize)>,
    pub(super) sources: Vec<(Option<usize>, SourceAnchor)>,
    rows: usize,
    expanded: usize,
}

impl Cache {
    pub(super) fn prepare(
        &mut self,
        settings: &Settings,
        language: Option<&str>,
        chapters: &[ChapterMargins],
        blocks: &[Block],
    ) -> bool {
        // Multiple fill profiles and column balancing have different opening
        // geometry. Notes can carry content across an explicit page break.
        if chapters.len() < 2
            || settings.layout.balance() > 0
            || Geometry::new(settings).column_width(settings).is_some()
            || blocks
                .iter()
                .any(|b| matches!(b.kind, BlockKind::Footnote(_)))
        {
            *self = Self::default();
            return false;
        }
        if self.settings.as_deref() != Some(settings) || self.language.as_deref() != language {
            *self = Self {
                settings: Some(Box::new(settings.clone())),
                language: language.map(str::to_owned),
                ..Default::default()
            };
        }
        #[cfg(test)]
        {
            self.hits = 0;
        }
        let mut bytes = MAX_BYTES;
        let mut runs = MAX_RUNS;
        let mut old = std::mem::take(&mut self.chapters).into_iter();
        self.marks = 0;
        for (n, ch) in chapters.iter().enumerate() {
            let previous = old.next().flatten();
            let start = ch.start_block;
            let next = chapters.get(n + 1);
            let end = next.map_or(blocks.len(), |ch| ch.start_block.saturating_sub(1));
            let input = Input::new(blocks, start..end, settings.numbered_headings, bytes, runs);
            let chapter = input.map(|input| {
                bytes -= input.text.len();
                runs -= input.runs.len();
                if let Some(chapter) = previous.filter(|ch| ch.input == input) {
                    self.marks += chapter
                        .layouts
                        .iter()
                        .flat_map(|body| &body.pages)
                        .map(|p| p.0.len())
                        .sum::<usize>();
                    chapter
                } else {
                    Chapter {
                        input,
                        layouts: vec![],
                    }
                }
            });
            self.chapters.push(chapter);
        }
        true
    }

    pub(super) fn begin(
        &mut self,
        c: &mut Composer<'_>,
        blocks: &[Block],
        flow: &mut blocks::BlockFlow,
        headings: &mut [Heading],
        trace: &mut fine::Trace,
    ) -> Option<Capture> {
        // A shared contents page or a pending continuation owns this space.
        if c.y != c.geometry.top
            || !c.pages.last()?.0.is_empty()
            || flow.lead != 0.
            || !c.notes.entries.is_empty()
        {
            return None;
        }
        let chapter = c.chapter_pages.len() - 1;
        let entry = self.chapters.get(chapter)?.as_ref()?;
        let block = c.chapter_pages[chapter].2.start_block;
        let end = block + entry.input.blocks.len();
        let wraps = c.tuning.wraps(&blocks[block..end])?;
        let origin = Origin {
            block,
            page: c.pages.len() - 1,
        };
        if let Some(body) = entry.layouts.iter().find(|b| b.wraps == wraps) {
            body.restore(origin, c, headings, flow, trace);
            flow.group_end = end;
            #[cfg(test)]
            {
                self.hits += 1;
            }
            return None;
        }
        (entry.layouts.len() < 2 && self.marks < MAX_MARKS).then(|| Capture {
            end,
            chapter,
            origin,
            wraps,
            sources: Vec::new(),
            rows: trace.len(),
            expanded: c.expanded_paragraphs,
        })
    }

    pub(super) fn save(&mut self, start: Capture, c: &Composer<'_>, trace: &fine::Trace) {
        let pages = &c.pages[start.origin.page..];
        let count = pages.iter().map(|p| p.0.len()).sum::<usize>();
        if count == 0 || self.marks + count > MAX_MARKS {
            return;
        }
        self.marks += count;
        self.chapters[start.chapter]
            .as_mut()
            .expect("capture starts in an eligible chapter")
            .layouts
            .push(Body {
                origin: start.origin,
                wraps: start.wraps,
                pages: pages.to_vec(),
                sources: start.sources,
                trace: trace.section(start.rows),
                expanded: c.expanded_paragraphs - start.expanded,
                y: c.y,
            });
    }
}

impl Body {
    fn restore(
        &self,
        to: Origin,
        c: &mut Composer<'_>,
        headings: &mut [Heading],
        flow: &mut blocks::BlockFlow,
        trace: &mut fine::Trace,
    ) {
        let from = self.origin;
        c.pages.pop();
        for mut page in self.pages.iter().cloned() {
            for mark in &mut page.0 {
                if let Mark::Destination { heading, .. } = mark {
                    *heading = flow.take_heading();
                    headings[*heading].page_number = c.pages.len() + 1;
                }
            }
            c.pages.push(page);
        }
        for &(start, mut anchor) in &self.sources {
            anchor.position.page = anchor.position.page - from.page + to.page;
            c.append_source(start, anchor);
        }
        trace.append_section(&self.trace, (from.block, from.page), (to.block, to.page));
        c.y = self.y;
        c.expanded_paragraphs += self.expanded;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::DocumentStyle;
    use crate::markdown;

    fn compare(preview: &mut PreviewLayout, doc: &Document, texts: &[&str], date: &str) -> usize {
        let mut chapters = Vec::new();
        let mut blocks = Vec::new();
        for (i, text) in texts.iter().enumerate() {
            if i > 0 {
                blocks.push(Block {
                    kind: BlockKind::PageBreak,
                    ..Block::default()
                });
            }
            chapters.push(ChapterMargins {
                start_block: blocks.len(),
                language: doc.callout_language(None),
                metadata: Default::default(),
                contents_path: vec![],
                filename: format!("Chapter {i}"),
                header: MarginFields {
                    left: format!("Updated {date}"),
                    ..Default::default()
                },
                footer: MarginFields {
                    right: "{page} / {pages}".into(),
                    ..Default::default()
                },
            });
            blocks.extend(markdown::parse(text, None));
        }
        markdown::number_headings(&mut blocks);
        let warm = preview.compose_with_chapters(doc, &blocks, date, None, Some("nb"), &chapters);
        let fresh = Paper::compose_with_chapters(doc, &blocks, date, None, Some("nb"), &chapters);
        assert_eq!(warm.page_count(), fresh.page_count());
        assert_eq!(warm.adjusted_paragraphs, fresh.adjusted_paragraphs);
        assert_eq!(warm.short_line_cost, fresh.short_line_cost);
        assert_eq!(warm.separation_cost, fresh.separation_cost);
        assert_eq!(warm.source_positions.len(), fresh.source_positions.len());
        for (a, b) in warm.source_positions.iter().zip(&fresh.source_positions) {
            assert_eq!(
                (a.offset, a.position.page, a.position.y, a.height),
                (b.offset, b.position.page, b.position.y, b.height)
            );
        }
        assert_eq!(warm.destinations.len(), fresh.destinations.len());
        for (name, b) in &fresh.destinations {
            let a = &warm.destinations[name];
            assert_eq!((a.page, a.y, a.source), (b.page, b.y, b.source), "{name}");
        }
        for i in 0..fresh.page_count() {
            assert_eq!(
                warm.inspect_layout(i + 1).unwrap(),
                fresh.inspect_layout(i + 1).unwrap()
            );
            assert!(
                warm.preview(i, 350).pixels() == fresh.preview(i, 350).pixels(),
                "page {}",
                i + 1
            );
        }
        warm.page_count()
    }

    #[test]
    fn chapter_pages_follow_earlier_edits_in_both_directions() {
        let mut layout = PreviewLayout::default();
        let mut doc = Document::default();
        doc.settings.numbered_headings = false;
        doc.settings.contents = true;
        doc.settings.contents_own_page = true;
        let body = "Ved brygga sto **fem** båter. Arbeidet var nesten ferdig. ".repeat(4);
        let long = format!(
            "# Åpning\n\n## Målinger\n\n{}",
            format!("{body}\n\n").repeat(34)
        );
        let short = "# Åpning\n\nEtt avsnitt.";
        let tail = format!("# Slutt\n\n{body}\n\n## Vedlegg\n\n{body}");
        let small = compare(&mut layout, &doc, &[short, &tail], "01");
        let large = compare(&mut layout, &doc, &[&long, &tail], "02");
        assert!(large > small);
        assert!(layout.book.borrow().hits > 0);
        assert_eq!(compare(&mut layout, &doc, &[short, &tail], "03"), small);
        assert!(layout.book.borrow().hits > 0);
    }

    #[test]
    fn numbered_headings_and_inline_formatting_invalidate_only_affected_chapters() {
        let mut layout = PreviewLayout::default();
        let mut doc = Document::default();
        doc.settings.numbered_headings = true;
        doc.settings.layout.fine_tuning_strength = 2;
        let first = "# Start\n\nInnledning.";
        let extra = "# Start\n\nInnledning.\n\n# Del to";
        let body = "\n\nEt kort avsnitt om vind og vær langs kysten. Vi målte vinden ved brygga."
            .repeat(16);
        let last = format!("# Slutt{body}");
        let normal = "# Midt\n\n**Vind** ved brygga.";
        let code = "# Midt\n\n`Vind` ved brygga.";
        let italic = "# Midt\n\n*Vind* ved brygga.";
        compare(&mut layout, &doc, &[first, normal, &last], "01");
        compare(&mut layout, &doc, &[extra, normal, &last], "02");
        compare(&mut layout, &doc, &[extra, code, &last], "03");
        compare(&mut layout, &doc, &[extra, italic, &last], "04");
        assert!(layout.book.borrow().hits >= 2);
    }

    #[test]
    fn layout_changes_and_complex_chapters_cannot_reuse_stale_pages() {
        let mut layout = PreviewLayout::default();
        let mut doc = Document::default();
        let a = "# Først\n\nHer er en **måling** fra brygga.";
        let b = "# Sist\n\nOrd i det siste kapittelet.";
        compare(&mut layout, &doc, &[a, b], "01");
        compare(&mut layout, &doc, &[a, b], "01");
        assert!(layout.book.borrow().hits >= 2);
        for style in [DocumentStyle::Literary, DocumentStyle::Editorial] {
            doc.settings.document_style = Some(style);
            compare(&mut layout, &doc, &[a, b], "02");
            assert_eq!(layout.book.borrow().hits, 0);
        }
        doc.settings.document_style = None;
        for fill in [2, 0, -1] {
            doc.settings.layout.pagination_balance = fill;
            for changed in [
                "# Nytt\n\n![Mangler](missing.png)",
                "# Tabell\n\n| A |\n| --- |\n| B |",
                "# Note\n\nLes[^n].\n\n[^n]: Tekst.",
                "# Tekst\n\n<!-- linje:tracking 0% -->\n\nOrd i det siste kapittelet.",
            ] {
                compare(&mut layout, &doc, &[a, changed], "03");
                compare(&mut layout, &doc, &[a, changed], "03");
                if fill > 0 || changed.contains("[^n]") {
                    assert_eq!(layout.book.borrow().hits, 0);
                }
            }
        }
    }
}
