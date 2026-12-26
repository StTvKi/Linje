//! Note identities belong to the source. Handles belong to a parse (or book),
//! and visible labels belong to one pagination.
use super::*;
use crate::document::{NoteNumbering, NotePlacement, NoteSettings};

#[derive(Default)]
pub(super) struct Plan {
    pub entries: HashMap<usize, Entry>,
    // Definition offsets do not follow page order. Keep them separate from
    // body anchors, which are also searched in visual reading order.
    pub sources: std::collections::BTreeMap<usize, (usize, usize)>,
    // Insert these groups before the given block, or at blocks.len().
    ends: HashMap<usize, Vec<usize>>,
    // A fixed marker width breaks a cycle when a shorter number would
    // pull its own reference back onto the previous page.
    fixed_width: usize,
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
        let mut plan = Self::default();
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
                matches!(block.kind, BlockKind::Heading(1)) && block.quote_depth == 0 && !block.item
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

    fn number(&mut self, numbering: NoteNumbering, pages: &HashMap<usize, usize>) {
        let mut counts = HashMap::new();
        // Handles follow first mention, including table cells, regardless
        // of where the author chose to write the definitions.
        let mut keys = self.entries.keys().copied().collect::<Vec<_>>();
        keys.sort_unstable();
        for key in keys {
            let entry = self.entries.get_mut(&key).unwrap();
            let end = entry.placement != NotePlacement::Page;
            entry.scope = match numbering {
                NoteNumbering::Continuous => 0,
                NoteNumbering::Chapter => entry.chapter,
                NoteNumbering::Page => pages.get(&key).copied().unwrap_or(1),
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
    let mut pages = HashMap::new();
    let mut prepared = std::borrow::Cow::Borrowed(blocks);
    // Reflow only if page-local labels changed. Usually the second pass
    // is final. Bound pathological cases (e.g. viii wrapping to i).
    for pass in 0..=5 {
        if pass == 4 {
            let digits = plan.entries.len().to_string().len();
            let romans = plan
                .entries
                .values()
                .filter(|n| n.placement != NotePlacement::Page)
                .count();
            plan.fixed_width = (1..=romans.min(3999))
                .map(|i| roman(i).len())
                .max()
                .unwrap_or(0)
                .max(digits);
        }
        plan.number(settings.numbering, &pages);
        if settings.numbering != NoteNumbering::Continuous || !plan.ends.is_empty() {
            for block in prepared.to_mut() {
                let cells = match &mut block.kind {
                    BlockKind::TableRow { cells, .. } => cells.as_mut_slice(),
                    _ => &mut [],
                };
                for span in block.spans.iter_mut().chain(cells.iter_mut().flatten()) {
                    if let Some(entry) = span.footnote.and_then(|key| plan.entries.get(&key)) {
                        span.text.clone_from(&entry.label);
                        if plan.fixed_width > 0 {
                            span.code = true;
                            span.text.extend(std::iter::repeat_n(
                                '\u{a0}',
                                plan.fixed_width.saturating_sub(entry.label.len()),
                            ));
                        }
                    }
                }
            }
        }
        let paper = render(&prepared, Rc::new(plan));
        if settings.numbering != NoteNumbering::Page || pass >= 5 {
            return paper;
        }
        let mut changed = false;
        for (&key, entry) in &paper.notes.entries {
            if let Some(dest) = paper.destinations.get(&format!("linje-reference-{key}")) {
                pages.insert(key, dest.page + 1);
                changed |= entry.scope != dest.page + 1;
            }
        }
        if !changed {
            return paper;
        }
        plan = Rc::into_inner(paper.notes).expect("finished page model owns its note plan");
    }
    unreachable!()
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
        style.hang |= self.notes.fixed_width > 0;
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
        if self.notes.fixed_width > 0 {
            self.note_insets = [notes.size * (self.notes.fixed_width + 5) as f64 * 0.75; 2];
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
