//! Note identities belong to the source. Handles belong to a parse (or book),
//! and visible labels belong to one pagination.
use super::*;
use crate::document::{NoteNumbering, NotePlacement, NoteSettings};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Plan {
    // Handles are assigned in first-mention order, including table cells.
    pub entries: BTreeMap<usize, Entry>,
    numbering: NoteNumbering,
    // Definition offsets do not follow page order. Keep them separate from
    // body anchors, which are also searched in visual reading order.
    pub sources: BTreeMap<usize, (usize, usize)>,
    // Insert these groups before the given block, or at blocks.len().
    ends: HashMap<usize, Vec<usize>>,
    // A fixed marker width breaks a cycle when a shorter number would
    // pull its own reference back onto the previous page.
    fixed_width: Option<[usize; 2]>,
}

pub(super) struct Entry {
    pub id: String,
    pub placement: NotePlacement,
    pub label: String,
    pub reference: Option<usize>,
    pub definition: Option<usize>,
    pub preview: String,
    block: usize,
    chapter: usize,
    scope: usize,
}

impl Entry {
    fn mismatch(&self) -> std::io::Error {
        std::io::Error::other(crate::tr_format!(
            "Could not verify the page and numbering of note [^{}]. Check its first reference and nearby page breaks.",
            "Kunne ikke bekrefte side og nummer for noten [^{}]. Kontroller første henvisning og sideskiftene rundt den.",
            self.id
        ))
    }
}

pub fn roman(mut n: usize) -> String {
    let mut out = String::new();
    for (value, digits) in [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ] {
        while n >= value {
            out.push_str(digits);
            n -= value;
        }
    }
    out
}

impl Plan {
    pub(super) fn ends_at(&self, index: usize) -> bool {
        self.ends.contains_key(&index)
    }

    fn collect(blocks: &[Block], settings: &NoteSettings, chapters: &[ChapterMargins]) -> Self {
        let mut plan = Self {
            numbering: settings.numbering,
            ..Self::default()
        };
        for (index, block) in blocks.iter().enumerate() {
            let BlockKind::Footnote(key) = block.kind else {
                continue;
            };
            let id = block.note_id.clone().unwrap_or_else(|| key.to_string());
            let placement = block
                .note_placement
                .unwrap_or_else(|| settings.placement_for(&id));
            let mut chars = block.spans.iter().flat_map(|s| s.text.chars());
            let mut preview = chars.by_ref().take(480).collect::<String>();
            if chars.next().is_some() {
                preview.push('…');
            }
            if chapters.is_empty()
                && let Some(range) = block.note_range()
            {
                plan.sources.insert(range.start, (range.end, key));
            }
            plan.entries.insert(
                key,
                Entry {
                    id,
                    placement,
                    preview,
                    block: index,
                    definition: block.source_start,
                    label: key.to_string(),
                    reference: None,
                    chapter: 0,
                    scope: 0,
                },
            );
        }
        if plan.entries.is_empty() {
            return plan;
        }

        let mut chapter = 0;
        let mut pending = Vec::new();
        let mut seen = HashSet::new();
        let mut boundary = 0;
        for (i, block) in blocks.iter().enumerate() {
            // Book files are already chapters, even without a heading.
            let start = if chapters.is_empty() {
                block.is_chapter_heading()
            } else {
                chapters.binary_search_by_key(&i, |c| c.start_block).is_ok()
            };
            if start {
                if !pending.is_empty() {
                    plan.ends.insert(boundary, std::mem::take(&mut pending));
                }
                chapter += 1;
            }
            if !matches!(block.kind, BlockKind::Footnote(_) | BlockKind::PageBreak) {
                // Keep an explicit break with the next chapter.
                boundary = i + 1;
            }
            let cells = match &block.kind {
                BlockKind::TableRow { cells, .. } => cells.as_slice(),
                _ => &[],
            };
            for span in block.spans.iter().chain(cells.iter().flatten()) {
                let Some(key) = span.footnote else { continue };
                if !seen.insert(key) {
                    continue;
                }
                let Some(entry) = plan.entries.get_mut(&key) else {
                    continue;
                };
                entry.reference = span.source.as_ref().map(|r| r.start).or(block.source_start);
                entry.chapter = chapter;
                match entry.placement {
                    NotePlacement::Page => {}
                    NotePlacement::Chapter => pending.push(key),
                    NotePlacement::Document => plan.ends.entry(blocks.len()).or_default().push(key),
                }
            }
        }
        if !pending.is_empty() {
            plan.ends
                .entry(blocks.len())
                .or_default()
                .splice(0..0, pending);
        }
        plan
    }

    fn number(&mut self, pages: &[usize]) {
        let mut counts = HashMap::new();
        for (i, entry) in self.entries.values_mut().enumerate() {
            let end = entry.placement != NotePlacement::Page;
            entry.scope = match self.numbering {
                NoteNumbering::Continuous => 0,
                NoteNumbering::Chapter => entry.chapter,
                NoteNumbering::Page => pages[i],
            };
            let count = counts.entry((entry.scope, end)).or_insert(0);
            *count += 1;
            entry.label = if end {
                roman(*count)
            } else {
                count.to_string()
            };
        }
    }

    fn fix_marker_widths(&mut self) {
        // Each series has its own bound. A long Roman label should never
        // force the same width on a single decimal footnote.
        let footnotes = self
            .entries
            .values()
            .filter(|e| e.placement == NotePlacement::Page)
            .count();
        let endnotes = self.entries.len() - footnotes;
        // Roman lengths repeat every thousand with one extra 'm'. Only
        // the last complete and partial thousand can contain the maximum.
        let prefix = (endnotes / 1000).saturating_sub(1);
        let longest = (1..=endnotes - prefix * 1000)
            .map(|n| prefix + roman(n).len())
            .max()
            .unwrap_or(0);
        self.fixed_width = Some([footnotes.to_string().len(), longest]);
    }
}

pub(super) fn paginate(
    blocks: &[Block],
    settings: &NoteSettings,
    chapters: &[ChapterMargins],
    render: impl Fn(&[Block], Rc<Plan>) -> Paper,
) -> Paper {
    let mut plan = Plan::collect(blocks, settings, chapters);
    if plan.entries.is_empty() {
        return render(blocks, Rc::new(plan));
    }
    let mut pages = vec![1; plan.entries.len()];
    let mut previous = Vec::new();
    let mut prepared = std::borrow::Cow::Borrowed(blocks);
    loop {
        plan.number(&pages);
        if settings.numbering != NoteNumbering::Continuous || !plan.ends.is_empty() {
            for block in prepared.to_mut() {
                let cells = match &mut block.kind {
                    BlockKind::TableRow { cells, .. } => cells.as_mut_slice(),
                    _ => &mut [],
                };
                for span in block.spans.iter_mut().chain(cells.iter_mut().flatten()) {
                    if let Some(entry) = span.footnote.and_then(|key| plan.entries.get(&key)) {
                        span.text.clone_from(&entry.label);
                        if let Some(widths) = plan.fixed_width {
                            let width = widths[usize::from(entry.placement != NotePlacement::Page)];
                            span.code = true;
                            span.text
                                .extend(std::iter::repeat_n('\u{a0}', width - entry.label.len()));
                        }
                    }
                }
            }
        }
        let paper = render(&prepared, Rc::new(plan));
        if settings.numbering != NoteNumbering::Page {
            return paper;
        }
        let actual: Vec<_> = paper
            .notes
            .entries
            .keys()
            .map(|key| paper.reference_page(*key).unwrap_or(0))
            .collect();
        if actual == pages {
            return paper;
        }
        previous.push(pages);
        // A repeated assignment will produce the same layout. Switch to
        // stable metrics immediately, also bounding non-repeating cascades.
        let retry_fixed = previous.len() >= 4 || previous.contains(&actual);
        if actual.contains(&0) || retry_fixed && paper.notes.fixed_width.is_some() {
            // Preserve the preview for editing. check_notes refuses output
            // until its first-reference pages and printed labels agree.
            return paper;
        }
        plan = Rc::into_inner(paper.notes).expect("finished page model owns its note plan");
        if retry_fixed {
            plan.fix_marker_widths();
            previous.clear();
        }
        pages = actual;
    }
}

impl Paper {
    fn reference_page(&self, key: usize) -> Option<usize> {
        self.destinations
            .get(&format!("linje-reference-{key}"))
            .map(|d| d.page + 1)
    }

    pub(crate) fn check_notes(&self) -> std::io::Result<()> {
        if self.notes.entries.is_empty() {
            return Ok(());
        }
        for (&key, entry) in &self.notes.entries {
            let reference = self.reference_page(key);
            let note = self.destinations.get(&format!("linje-footnote-{key}"));
            if reference.is_none()
                || note.is_none()
                || entry.placement == NotePlacement::Page && reference != note.map(|d| d.page + 1)
                || self.notes.numbering == NoteNumbering::Page && reference != Some(entry.scope)
            {
                return Err(entry.mismatch());
            }
        }
        // Both shapers retain the marker text on each link. A later mention
        // must keep the number of the first one, even on a different page.
        for mark in self.pages.iter().flat_map(|page| &page.0) {
            if let Mark::Text { line, .. } = mark {
                for decoration in &line.decorations {
                    if let Some(key) = decoration.footnote
                        && let Some(entry) = self.notes.entries.get(&key)
                        && decoration.link_label.as_deref().map(str::trim_end) != Some(&entry.label)
                    {
                        return Err(entry.mismatch());
                    }
                }
            }
        }
        Ok(())
    }
}

impl Composer<'_> {
    pub(super) fn note_label(&self, key: usize) -> String {
        let Some(entry) = self.notes.entries.get(&key) else {
            return format!("{key}.");
        };
        let qualify = match self.settings.notes.numbering {
            NoteNumbering::Continuous => false,
            NoteNumbering::Page => entry.placement != NotePlacement::Page,
            NoteNumbering::Chapter => entry.placement != NotePlacement::Chapter,
        };
        if qualify && entry.scope > 0 {
            format!("{}·{}.", entry.scope, entry.label)
        } else {
            format!("{}.", entry.label)
        }
    }

    pub(super) fn note_style(&self) -> crate::document_style::Notes {
        let mut style = self.style.notes;
        style.hang |= self.notes.fixed_width.is_some();
        style.size = style.size.min(self.body_size * 0.9);
        style
    }

    // Measure the widest printed label in each series once, so entries
    // and continuations align even when Roman numerals vary in length.
    pub(super) fn measure_note_labels(&mut self) {
        let notes = self.note_style();
        if !notes.hang {
            return;
        }
        self.note_insets = [notes.size * 2.5; 2];
        if let Some(widths) = self.notes.fixed_width {
            self.note_insets = widths.map(|width| notes.size * (width + 5) as f64 * 0.75);
            return;
        }
        for (&key, entry) in &self.notes.entries {
            let series = usize::from(entry.placement != NotePlacement::Page);
            if let Some(label) =
                self.typesetter
                    .unwrapped(&self.note_label(key), self.body_face, notes.size)
            {
                self.note_insets[series] = self.note_insets[series].max(label.width + 4.);
            }
        }
    }

    pub(super) fn note_inset(&self, key: usize) -> f64 {
        let end = self
            .notes
            .entries
            .get(&key)
            .is_some_and(|n| n.placement != NotePlacement::Page);
        self.note_insets[usize::from(end)]
    }

    pub(super) fn layout_note(&mut self, number: usize, spans: &[Span]) -> Vec<Line> {
        let notes = self.note_style();
        let mut entry = Vec::new();
        if !notes.hang {
            entry.push(Span {
                link: Some(format!("#linje-reference-{number}")),
                ..plain(self.note_label(number))
            });
            entry.push(plain("  "));
        }
        entry.extend_from_slice(spans);
        // Empty definitions remain a navigable destination while typing.
        if entry.iter().all(|s| s.text.is_empty()) {
            entry.push(plain(" "));
        }
        let inset = self.note_inset(number);
        let normal_limit = self
            .typesetter
            .formula_height
            .replace((self.footnote_limit() - 24.0).max(8.0));
        let lines = self.typesetter.lines(
            &entry,
            self.body_face,
            notes.size,
            self.reading_width(self.flow_width()) - inset,
        );
        self.typesetter.formula_height = normal_limit;
        lines
    }

    pub(super) fn note_rule(&mut self, y: f64) {
        self.rect(
            self.geometry.left,
            y + 3.,
            self.flow_width().min(self.style.notes.rule_width),
            self.style.rule_weight,
            Ink::Rule,
        );
    }

    pub(super) fn place_note_line(
        &mut self,
        key: Option<usize>,
        line: Line,
        y: f64,
        inset: f64,
    ) -> f64 {
        let notes = self.note_style();
        let height = line_height(notes.line, &line);
        let baseline = y + (height + line.ascent - line.descent) / 2.;
        let x = self.geometry.left + inset;
        if let Some(number) = key {
            self.mark(Mark::NoteDestination {
                number,
                x: self.geometry.left,
                y,
            });
            if notes.hang
                && let Some(mut label) =
                    self.typesetter
                        .unwrapped(&self.note_label(number), self.body_face, notes.size)
            {
                label.decorations.push(Decoration {
                    left: 0.,
                    right: label.width,
                    strike: false,
                    underline: false,
                    highlight: false,
                    footnote: None,
                    book_target: None,
                    link: Some(format!("#linje-reference-{number}")),
                    link_label: Some(self.note_label(number).into()),
                    title: None,
                });
                self.mark(Mark::Text {
                    x: x - label.width - 4.,
                    baseline,
                    line: label,
                    ink: Ink::Muted,
                });
            }
        }
        self.mark(Mark::Text {
            x,
            baseline,
            line,
            ink: Ink::Muted,
        });
        height
    }

    pub(super) fn endnotes(&mut self, blocks: &[Block], before: usize) {
        if self.notes.ends.is_empty() {
            return;
        }
        let plan = Rc::clone(&self.notes);
        let Some(keys) = plan.ends.get(&before) else {
            return;
        };
        if self.pages.last().is_some_and(|page| page.1.is_some()) {
            self.start_page();
        }
        let style = self.style.notes;
        let mut group = None;
        for &key in keys {
            let entry = &plan.entries[&key];
            let lines = self.layout_note(key, &blocks[entry.block].spans);
            let inset = self.note_inset(key);
            for (index, line) in lines.into_iter().enumerate() {
                let first = index == 0;
                let height = line_height(style.line, &line);
                let new_group = group != Some(entry.placement);
                let gap = if new_group {
                    style.gap
                } else if first {
                    style.spacing
                } else {
                    0.
                };
                if self.room(gap + height) || new_group {
                    self.room(style.gap + height);
                    self.note_rule(self.y);
                    self.y += style.gap;
                } else {
                    self.y += gap;
                }
                group = Some(entry.placement);
                self.y += self.place_note_line(first.then_some(key), line, self.y, inset);
            }
        }
        self.y += self.paragraph_gap;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    // Reproduce the feedback loop without depending on a particular font's
    // advances. The third reference fits only as "i", which makes it "iii".
    fn oscillating(fixed_fits: bool) -> Paper {
        let mut settings = Settings::default();
        settings.notes.numbering = NoteNumbering::Page;
        settings.notes.placement = NotePlacement::Document;
        settings.notes.set_placement("f", NotePlacement::Page);
        let source = "One[^z] two[^a].\n\n<!-- linje:pagebreak -->\n\n| Name | Item |\n| --- | --- |\n| Three[^b] | Again[^a] here[^f] |\n\n[^f]: Foot.\n[^a]: Second.\n[^b]: Third.\n[^z]: First.";
        let blocks = crate::markdown::parse_shared(source, None);
        let passes = Cell::new(0);
        let paper = paginate(&blocks, &settings.notes, &[], |blocks, plan| {
            passes.set(passes.get() + 1);
            let mut trial = blocks.to_vec();
            if plan.entries[&3].label == "i" && (!fixed_fits || plan.fixed_width.is_none()) {
                trial
                    .iter_mut()
                    .find(|b| matches!(b.kind, BlockKind::PageBreak))
                    .unwrap()
                    .kind = BlockKind::Rule;
            }
            let mut composer = Composer::new(&settings, None, Some("en"));
            composer.notes = plan;
            composer.compose(&trial, "Notes", "").0
        });
        assert_eq!(passes.get(), 4);
        assert_eq!(paper.notes.fixed_width, Some([1, 3]));
        paper
    }

    #[test]
    fn cycle_uses_fixed_markers_and_preserves_first_mention_across_table_and_pdf() {
        let paper = oscillating(true);
        assert_eq!(paper.reference_page(2), Some(1));
        assert_eq!(paper.reference_page(3), Some(2));
        assert_eq!(paper.destinations["linje-footnote-4"].page, 1);
        let mut references = Vec::new();
        for mark in &paper.pages[1].0 {
            if let Mark::Text { line, .. } = mark {
                for d in &line.decorations {
                    if let Some(key) = d.footnote {
                        references.push((key, d.link_label.as_deref().unwrap().trim_end()));
                    }
                }
            }
        }
        references.sort_unstable();
        assert_eq!(references, [(2, "ii"), (3, "i"), (4, "1")]);
        let pdf = paper.pdf().unwrap();
        let text = crate::native::pdf_page_text(&pdf, 1);
        assert!(text.contains("1·ii.") && text.contains("2·i."), "{text}");
    }

    #[test]
    fn persistent_cycle_blocks_output_instead_of_using_the_last_guess() {
        let paper = oscillating(false);
        assert_ne!(paper.reference_page(3), Some(paper.notes.entries[&3].scope));
        assert!(paper.pdf().unwrap_err().to_string().contains("[^b]"));
    }

    #[test]
    fn an_incorrect_repeated_marker_blocks_output_even_with_valid_destinations() {
        let mut paper = oscillating(true);
        let marker = paper.pages[1]
            .0
            .iter_mut()
            .find_map(|mark| {
                let Mark::Text { line, .. } = mark else {
                    return None;
                };
                line.decorations.iter_mut().find(|d| d.footnote == Some(2))
            })
            .unwrap();
        marker.link_label = Some("i".into());
        assert!(paper.pdf().unwrap_err().to_string().contains("[^a]"));
    }

    #[test]
    fn output_requires_first_footnote_line_on_the_reference_page() {
        let mut paper = oscillating(true);
        paper.destinations.get_mut("linje-footnote-4").unwrap().page = 0;
        assert!(paper.pdf().unwrap_err().to_string().contains("[^f]"));
        paper.destinations.remove("linje-reference-2");
        assert!(paper.pdf().unwrap_err().to_string().contains("[^a]"));
    }
}
