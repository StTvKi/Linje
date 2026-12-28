//! Try one bounded set of small changes against a fully laid out document.
//! The plan belongs to one immutable slice in one note-numbering pass. Block
//! addresses distinguish repeated text and identical offsets in Binder chapters.
use super::*;
use crate::document::DocumentStyle;

/// Both layouts use the same note plan, image snapshot and column balancing.
/// Never reuse a decision when the text or its surroundings change.
pub(super) fn compose<'a>(
    make: impl Fn() -> Composer<'a>,
    blocks: &'a [Block],
    title: &str,
    date: &str,
) -> Paper {
    let (paper, columns, trace) = Composer::balanced(&make, blocks, title, date);
    if trace.0.is_empty() {
        return paper;
    }
    let mut probe = make();
    let plan = trace.propose(&mut probe, blocks);
    if plan.is_empty() {
        return paper;
    }
    let mut plan = Rc::new(plan);
    // A rejected change in one chapter need not veto independent gains in
    // others. At most one extra layout, regardless of the number of chapters.
    for attempt in 0..=1 {
        let (trial, bands, result) = Composer::balanced(
            || {
                let mut c = make();
                c.tuning = Rc::clone(&plan);
                c
            },
            blocks,
            title,
            date,
        );
        if trace.0.len() != result.0.len() {
            return paper;
        }
        if trace.prune_sections(&result, &probe, blocks, Rc::make_mut(&mut plan)) {
            if attempt == 1 || plan.is_empty() {
                return paper;
            }
            continue;
        }
        if trial.page_count() <= paper.page_count()
            && bands.len() == columns.len()
            && bands
                .iter()
                .zip(&columns)
                .all(|(new, old)| new.difference() <= old.difference() + 0.01)
            && trace.accepts(
                &result,
                trial.page_count() < paper.page_count(),
                probe.body_line,
            )
        {
            return trial;
        }
        break;
    }
    paper
}

#[derive(Default, Clone)]
pub(super) struct Plan {
    tracking: HashMap<*const Block, i16>,
    gaps: HashMap<*const Block, f64>,
}

impl Plan {
    fn is_empty(&self) -> bool {
        self.tracking.is_empty() && self.gaps.is_empty()
    }
    pub(super) fn tracking(&self, block: &Block) -> Option<i16> {
        self.tracking.get(&std::ptr::from_ref(block)).copied()
    }
    pub(super) fn gap_scale(&self, block: &Block) -> f64 {
        self.gaps
            .get(&std::ptr::from_ref(block))
            .copied()
            .unwrap_or(1.)
    }
}

pub(super) struct Start {
    flow: (usize, bool),
    marks: usize,
    remaining: f64,
    width: f64,
}

impl Start {
    pub(super) fn capture(c: &Composer<'_>) -> Self {
        Self {
            flow: c.flow_index(),
            marks: c.pages.last().unwrap().0.len(),
            remaining: c.body_bottom() - c.y,
            width: c.reading_width(c.flow_width()),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Measure {
    count: usize,
    last: f64,
    hyphens: usize,
    fits: bool,
    even: bool,
}

impl Measure {
    pub(super) fn new(lines: &[Line], width: f64) -> Self {
        Self {
            count: lines.len(),
            last: lines.last().map_or(0., |l| l.width),
            hyphens: lines.iter().filter(|l| l.ends_with_hyphen()).count(),
            fits: lines.iter().all(|l| l.width + l.inset <= width + 0.1),
            even: lines.iter().rev().skip(1).all(|l| l.width >= width * 0.7),
        }
    }
}

struct Placement {
    index: usize,
    page: usize,
    width: f64,
    lines: usize,
    last: f64,
    hyphens: usize,
    split: bool,
    gap: Option<f64>,
    shortfall: Option<f64>,
}

impl Placement {
    fn short_end(&self) -> bool {
        self.lines >= 2 && self.last <= 0.15 * self.width
    }
}

#[derive(Default)]
pub(super) struct Trace(Vec<Placement>);

fn adjustable(block: &Block) -> bool {
    block.tracking.is_some_and(|t| t.value.is_none())
        && matches!(block.kind, BlockKind::Text)
        && block.spans.len() <= 16
        && block.spans.iter().map(|s| s.text.len()).sum::<usize>() <= 8192
        && block.spans.iter().all(|s| {
            s.footnote.is_none()
                && s.math.is_none()
                && !s.code
                && s.image.is_none()
                && s.script == 0
                && !s.text.contains(['\r', '\n'])
        })
}

impl Trace {
    pub(super) fn record(&mut self, c: &Composer<'_>, start: Start, index: usize, block: &Block) {
        let end = c.flow_index();
        let moved = end != start.flow && !matches!(block.kind, BlockKind::PageBreak);
        let mut placement = Placement {
            index,
            page: end.0,
            width: start.width,
            lines: 0,
            last: 0.,
            hyphens: 0,
            split: false,
            gap: moved.then_some(start.remaining.max(0.)),
            shortfall: c.shortfall,
        };
        let measure = adjustable(block);
        if measure || moved {
            for (n, page) in c.pages[start.flow.0 - 1..].iter().enumerate() {
                for mark in page.0.iter().skip(if n == 0 { start.marks } else { 0 }) {
                    if let Mark::Text {
                        line,
                        ink: Ink::Body | Ink::Accent,
                        x,
                        ..
                    } = mark
                    {
                        if measure {
                            placement.lines += 1;
                            placement.last = line.width;
                            placement.hyphens += usize::from(line.ends_with_hyphen());
                        }
                        if moved && n == 0 && (end.0 > start.flow.0 || *x < c.geometry.width * 0.5)
                        {
                            placement.split = true;
                        }
                    }
                }
            }
            if placement.split {
                // The part of the paragraph on the first page filled the gap.
                placement.gap = None;
                // Only recover a split when the entire tail is the closing
                // pair kept together by flow_lines. A shortfall earlier in a
                // long paragraph says nothing about the rest of its lines.
                if c.columns.width.is_some()
                    || end.0 != start.flow.0 + 1
                    || c.y - c.flow_top() > 2. * c.body_line + c.paragraph_gap + 0.01
                {
                    placement.shortfall = None;
                }
            }
        }
        self.0.push(placement);
    }

    fn propose(&self, c: &mut Composer<'_>, blocks: &[Block]) -> Plan {
        let mut plan = Plan::default();
        let layout = &c.settings.layout;
        let balance = layout.balance();
        let limit = match c.settings.style_id() {
            DocumentStyle::Literary => 2,
            DocumentStyle::Technical | DocumentStyle::Corporate => 4,
            _ => 3,
        };
        let limit = (limit + balance).clamp(1, 4);
        let mut page = 0;
        let mut tried = 0;
        let mut chosen = false;
        // Prefer the end of a page. Bound the number of native shaping calls
        // independently of the number of short paragraphs on a page.
        for (i, row) in self.0.iter().enumerate().rev() {
            if page != row.page {
                page = row.page;
                tried = 0;
                chosen = false;
            }
            if chosen {
                continue;
            }
            let b = &blocks[row.index];
            if let Some(missing) = row.shortfall
                && missing <= (c.body_line * 0.25).min(4.)
                && (row.gap.is_some() || row.split)
                && self.tighten_gap(i, c, blocks, missing, &mut plan)
            {
                chosen = true;
                continue;
            }
            if tried >= 3 || !(2..=12).contains(&row.lines) || row.last > row.width * 0.30 {
                continue;
            }
            let near_break = row.split
                || row.gap.is_some()
                || self.0[i + 1..]
                    .iter()
                    .take(3)
                    .take_while(|r| {
                        !matches!(blocks[r.index].kind, BlockKind::PageBreak)
                            && !c.forced_chapter(&blocks[r.index])
                    })
                    .any(|r| r.gap.is_some() || r.split);
            if !row.short_end() && !near_break {
                continue;
            }
            tried += 1;
            let base = layout.body_spacing();
            let indent = paragraph_indent(c.style, c.body_size, &blocks[..row.index], b)
                .min(row.width * 0.15);
            let mut wider = None;
            // Compare actual wrapping. A tiny change can move a whole word,
            // and different fonts do not respond monotonically to tracking.
            for amount in 1..=limit {
                for delta in [-amount, amount] {
                    if delta > 0 && (amount > 2 || !row.short_end()) {
                        continue;
                    }
                    let value = base + delta;
                    if !crate::document::PageLayout::BODY_TRACKING.contains(&value) {
                        continue;
                    }
                    let result = c.typesetter.measure_variant(
                        &b.spans,
                        c.body_face,
                        c.body_size,
                        row.width,
                        indent,
                        base,
                        value,
                    );
                    if !result.fits || result.hyphens > row.hyphens {
                        continue;
                    }
                    if result.count + 1 == row.lines && result.last >= 0.35 * row.width {
                        plan.tracking.insert(b, value);
                        chosen = true;
                        break;
                    }
                    if result.count == row.lines
                        && row.short_end()
                        && result.last >= 0.25 * row.width
                        && result.even
                    {
                        wider.get_or_insert(value);
                    }
                }
                if chosen || (!near_break && wider.is_some()) {
                    break;
                }
            }
            if !chosen && let Some(value) = wider {
                plan.tracking.insert(b, value);
                chosen = true;
            }
        }
        plan
    }

    // Share a small shortfall evenly across adjacent default paragraph gaps
    // in this flow. Never change a user-set measurement or line height.
    fn tighten_gap(
        &self,
        i: usize,
        c: &Composer<'_>,
        blocks: &[Block],
        missing: f64,
        plan: &mut Plan,
    ) -> bool {
        let row = &self.0[i];
        let block = &blocks[row.index];
        let needed = missing + 0.001;
        if let BlockKind::Heading(level) = block.kind {
            if row.split || missing > 2. || block.tracking.is_none_or(|t| t.value.is_some()) {
                return false;
            }
            let metrics = c.style.headings[level - 1];
            let gap = c.preceding_gap(&blocks[..row.index]);
            let before = if gap < 0.96 * metrics.before {
                metrics.before
            } else {
                0.
            };
            let available = before + metrics.after;
            if needed > 0.04 * available {
                return false;
            }
            plan.gaps.insert(block, 1. - needed / available);
            return true;
        }
        if c.settings.layout.paragraph_gap.is_some() || !adjustable(block) {
            return false;
        }
        let mut first = i;
        while first > 0 {
            let previous = &self.0[first - 1];
            if previous.index + 1 != self.0[first].index || !adjustable(&blocks[previous.index]) {
                break;
            }
            first -= 1;
            // Its trailing gap belongs here, but nothing before the page or
            // column transition can help fit this paragraph.
            if previous.gap.is_some() || previous.split {
                break;
            }
        }
        // ending_height can move several short paragraphs as a unit. Include
        // their internal gaps only if they account for the entire measured
        // opening, so the recovered page has one consistent spacing.
        let mut last = i;
        if let Some(remaining) = row.gap {
            let mut height = 0.;
            for (offset, next) in self.0[i..].iter().take(8).enumerate() {
                if next.index != row.index + offset
                    || !(1..=3).contains(&next.lines)
                    || next.page != row.page
                    || next.split
                    || (offset > 0 && next.gap.is_some())
                {
                    break;
                }
                height += next.lines as f64 * c.body_line;
                if (height - remaining - missing).abs() < 0.001 {
                    last = i + offset;
                    break;
                }
                height += c.paragraph_gap;
            }
        }
        let available = (last - first) as f64 * c.paragraph_gap;
        if needed > 0.03 * available {
            return false;
        }
        let scale = 1. - needed / available;
        for previous in &self.0[first..last] {
            plan.gaps.insert(&blocks[previous.index], scale);
        }
        true
    }

    // Only hard boundaries isolate the two flows. A preferred break can
    // disappear when the preceding prose rewraps, so keep it in the same run.
    fn prune_sections(
        &self,
        trial: &Trace,
        c: &Composer<'_>,
        blocks: &[Block],
        plan: &mut Plan,
    ) -> bool {
        let mut changed = false;
        let mut start = 0;
        let mut previous = (0, 0);
        for end in 1..=self.0.len() {
            if let Some(next) = self.0.get(end) {
                let block = &blocks[next.index];
                if !matches!(block.kind, BlockKind::PageBreak) && !c.forced_chapter(block) {
                    continue;
                }
            } else if start == 0 {
                // With no boundaries, the complete document check suffices.
                return false;
            }
            let old = &self.0[start..end];
            let new = &trial.0[start..end];
            let last = (self.0[end - 1].page, trial.0[end - 1].page);
            let shorter = last.1 - previous.1 < last.0 - previous.0;
            if !Self::improves(old, new, previous, shorter, c.body_line) {
                for row in old {
                    let key = std::ptr::from_ref(&blocks[row.index]);
                    changed |= plan.tracking.remove(&key).is_some();
                    changed |= plan.gaps.remove(&key).is_some();
                }
            }
            previous = last;
            start = end;
        }
        changed
    }

    fn accepts(&self, trial: &Trace, fewer_pages: bool, line: f64) -> bool {
        Self::improves(&self.0, &trial.0, (0, 0), fewer_pages, line)
    }

    fn improves(
        old: &[Placement],
        new: &[Placement],
        previous: (usize, usize),
        fewer_pages: bool,
        line: f64,
    ) -> bool {
        let mut better = fewer_pages;
        // Ignore small differences at otherwise full page bottoms. Penalize
        // conspicuous holes in line units and veto a substantially worse break
        // even if another chapter improves by a larger amount.
        let penalty = |gap: Option<f64>| (gap.unwrap_or_default() / line - 3.).max(0.).powi(2);
        let mut old_gaps = 0.;
        let mut new_gaps = 0.;
        let mut old_worst: f64 = 0.;
        let mut new_worst: f64 = 0.;
        for (a, b) in old.iter().zip(new) {
            if a.index != b.index
                || b.page - previous.1 > a.page - previous.0
                || (b.split && !a.split)
                || (b.short_end() && !a.short_end())
                || b.hyphens > a.hyphens
            {
                return false;
            }
            better |= a.short_end() && !b.short_end() || a.split && !b.split;
            old_gaps += penalty(a.gap);
            new_gaps += penalty(b.gap);
            old_worst = old_worst.max(a.gap.unwrap_or_default());
            new_worst = new_worst.max(b.gap.unwrap_or_default());
        }
        new_worst <= old_worst + line
            && new_gaps <= old_gaps + 1.
            && (better || old_gaps - new_gaps > 4.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fine_tuning_keeps_independent_gains_and_detects_relative_page_loss() {
        use crate::document::Heading1Break;
        for mode in [Heading1Break::Always, Heading1Break::Automatic] {
            let mut settings = Settings::default();
            settings.layout.heading1_break = mode;
            let boundary = if mode == Heading1Break::Always {
                "# Chapter"
            } else {
                "<!-- linje:pagebreak -->"
            };
            let blocks = crate::markdown::parse(
                &format!("Body.\n\n{boundary}\n\nBody.\n\n{boundary}\n\nBody."),
                None,
            );
            assert_eq!(blocks.len(), 5);
            let c = Composer::new(&settings, None, None);
            let placements = |pages: [usize; 5]| {
                Trace(
                    pages
                        .into_iter()
                        .enumerate()
                        .map(|(index, page)| Placement {
                            index,
                            page,
                            width: 300.,
                            lines: 4,
                            last: 100.,
                            hyphens: 0,
                            split: false,
                            gap: None,
                            shortfall: None,
                        })
                        .collect(),
                )
            };
            let original = placements([2, 3, 3, 4, 4]);
            // The first section saves a page. The second takes it back, so
            // its last paragraph still ends on page 3 in absolute terms.
            let mut trial = placements([1, 2, 3, 4, 4]);
            trial.0[4].last = 10.;
            let mut plan = Plan::default();
            for i in [0, 2, 4] {
                plan.tracking.insert(&blocks[i], -2);
            }
            assert!(original.prune_sections(&trial, &c, &blocks, &mut plan));
            assert_eq!(plan.tracking.len(), 1);
            assert_eq!(plan.tracking(&blocks[0]), Some(-2));
            let retry = placements([1, 2, 2, 3, 3]);
            assert!(!original.prune_sections(&retry, &c, &blocks, &mut plan));
            assert!(original.accepts(&retry, true, c.body_line));
        }
    }

    #[test]
    fn fine_tuning_rejects_worse_following_breaks_and_insignificant_gains() {
        let pair = |split, gap| {
            Trace(vec![
                Placement {
                    index: 0,
                    page: 1,
                    width: 300.,
                    lines: 3,
                    last: 20.,
                    hyphens: 0,
                    split: false,
                    gap: None,
                    shortfall: None,
                },
                Placement {
                    index: 1,
                    page: 2,
                    width: 300.,
                    lines: 5,
                    last: 105.,
                    hyphens: 0,
                    split,
                    gap: Some(gap),
                    shortfall: None,
                },
            ])
        };
        let base = pair(false, 55.);
        let mut trial = pair(false, 54.);
        assert!(!base.accepts(&trial, false, 15.));
        trial.0[0].last = 90.;
        assert!(base.accepts(&trial, false, 15.));
        trial.0[1].split = true;
        assert!(!base.accepts(&trial, false, 15.));
        trial.0[1].split = false;
        trial.0[1].gap = Some(120.);
        assert!(!base.accepts(&trial, false, 15.));
    }
}
