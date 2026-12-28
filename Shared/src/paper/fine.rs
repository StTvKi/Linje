//! Build on accepted adjustments one slider stop at a time.
//! The plan belongs to one immutable slice in one note-numbering pass. Block
//! addresses distinguish repeated text and identical offsets in Binder chapters.
use super::*;
use crate::document::DocumentStyle;

// Compare finished documents, including generated pages, column balancing
// and the final numbering of notes. A stronger preference for filling pages
// can keep any weaker result. The default and Keep together take one pass.
pub(super) fn select_fill(settings: &Settings, render: impl Fn(&Settings) -> Paper) -> Paper {
    let target = settings.layout.balance();
    if target <= 0 {
        return render(settings);
    }
    let mut trial = settings.clone();
    trial.layout.pagination_balance = 0;
    let mut best = render(&trial);
    for step in 1..=target {
        if best.page_count() <= 1 {
            break;
        }
        trial.layout.pagination_balance = step;
        let candidate = render(&trial);
        if candidate.page_count() < best.page_count()
            || (candidate.page_count() == best.page_count()
                && fill_cost(&candidate) + 0.01 < fill_cost(&best))
        {
            best = candidate;
        }
    }
    // At maximum fill also try one consistent, tighter paragraph rhythm.
    // Only use the chosen tuning budget on default gaps. Setting the trial
    // gap explicitly prevents the local pass from tightening it a second time.
    if target == 2
        && best.page_count() > 1
        && !settings.layout.disable_fine_tuning
        && settings.layout.paragraph_gap.is_none()
    {
        let (_, line, gap) = settings.body_metrics();
        if gap > 0. {
            let reduction = Limits::new(settings).paragraph_reduction();
            trial.layout.paragraph_gap = Some(gap * (1. - reduction));
            let compact = render(&trial);
            if compact.page_count() < best.page_count()
                || (compact.page_count() == best.page_count()
                    && compact.changed_page_breaks(&best) > 0
                    && fill_cost(&compact) + line * line < fill_cost(&best))
            {
                best = compact;
            }
        }
    }
    best
}

// Measure visible content, excluding running headers and footers. Penalize
// large holes more than small ones. A section can end naturally with a
// partial page. Penalize a very short tail, but allow short lists to split.
fn fill_cost(paper: &Paper) -> f64 {
    let g = &paper.geometry;
    let mut cost = 0.;
    for (index, page) in paper.pages.iter().enumerate() {
        let mut bottom = g.top;
        for mark in &page.0 {
            let (top, end) = match mark {
                Mark::Text { baseline, line, .. } => {
                    (baseline - line.ascent, baseline + line.descent)
                }
                Mark::Rect { y, h, .. } | Mark::Image { y, h, .. } => (*y, y + h),
                Mark::Diagram {
                    y, scale, diagram, ..
                } => (*y, y + scale * diagram.height),
                _ => continue,
            };
            if top < g.bottom && end > g.top {
                bottom = bottom.max(end);
            }
        }
        let target = if page.2 || index + 1 == paper.page_count() {
            g.top + (g.bottom - g.top) / 6.
        } else {
            g.bottom
        };
        cost += (target - bottom).max(0.).powi(2);
    }
    cost
}

/// Both layouts use the same note plan, image snapshot and column balancing.
/// Never reuse a decision when the text or its surroundings change.
pub(super) fn compose<'a>(
    make: impl Fn() -> Composer<'a>,
    blocks: &'a [Block],
    title: &str,
    date: &str,
) -> Paper {
    let (mut paper, mut columns, mut trace) = Composer::balanced(&make, blocks, title, date);
    if trace.0.is_empty() {
        return paper;
    }
    let mut probe = make();
    // Each stop sees the actual breaks of the previous winner. A new
    // candidate near the foot of the page cannot displace an earlier fix.
    for step in -1..=probe.settings.layout.fine_tuning_step() {
        let limits = Limits::for_step(probe.settings, step);
        let mut extra = trace.propose(&mut probe, blocks, &limits);
        // At most one retry per stop, regardless of document length.
        // Prune only additions, never inherited decisions.
        for attempt in 0..=1 {
            if extra.is_empty() {
                break;
            }
            let plan = Rc::new(probe.tuning.with_additions(&extra));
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
                break;
            }
            if trace.prune_sections(&result, &probe, blocks, &mut extra) {
                if attempt == 0 {
                    continue;
                }
                break;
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
                // At maximum fill do not trade a short line for a larger hole.
                && (probe.settings.layout.balance() != 2
                    || trial.page_count() < paper.page_count()
                    || trial.changed_page_breaks(&paper) == 0
                    || fill_cost(&trial) <= fill_cost(&paper) + 0.01)
            {
                paper = trial;
                columns = bands;
                trace = result;
                probe.tuning = plan;
                break;
            }
            // A failed page move need not veto independent line wrapping.
            if extra.widths.is_empty() || (extra.tracking.is_empty() && extra.gaps.is_empty()) {
                break;
            }
            extra.tracking.clear();
            extra.gaps.clear();
        }
    }
    paper
}

#[derive(Default, Clone)]
pub(super) struct Plan {
    tracking: HashMap<*const Block, i16>,
    gaps: HashMap<*const Block, f64>,
    widths: HashMap<*const Block, f64>,
}

impl Plan {
    fn is_empty(&self) -> bool {
        self.tracking.is_empty() && self.gaps.is_empty() && self.widths.is_empty()
    }

    fn with_additions(&self, extra: &Self) -> Self {
        let mut plan = self.clone();
        plan.tracking.extend(&extra.tracking);
        plan.gaps.extend(&extra.gaps);
        plan.widths.extend(&extra.widths);
        plan
    }

    pub(super) fn wrap_width(&self, block: &Block, width: f64) -> f64 {
        self.widths
            .get(&std::ptr::from_ref(block))
            .map_or(width, |w| width.min(*w))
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
    // Increasing the search range must never raise the bar for success.
    fn better_end(&self, last: f64) -> bool {
        last >= 0.25 * self.width && last >= self.last + 0.10 * self.width
    }

    // A stranded word or fragment may be too long to pull up. Bring
    // words down instead, keeping all preceding lines reasonably full.
    fn earlier_wrap(
        &self,
        c: &mut Composer<'_>,
        block: &Block,
        indent: f64,
        fractions: &[f64],
    ) -> Option<f64> {
        for fraction in fractions {
            let width = self.width * fraction;
            let lines = c.typesetter.prose_lines(
                &block.spans,
                c.body_face,
                c.body_size,
                width,
                indent.min(width * 0.15),
                c.settings.layout.body_spacing(),
            );
            if lines.len() != self.lines || !self.better_end(lines[self.lines - 1].width) {
                continue;
            }
            let result = Measure::new(&lines, width);
            if result.fits
                && result.hyphens <= self.hyphens
                && !lines[self.lines - 2].ends_with_hyphen()
                && lines[..self.lines - 1]
                    .iter()
                    .all(|l| l.width >= 0.80 * self.width)
            {
                return Some(width);
            }
        }
        None
    }

    fn short_end(&self, fraction: f64) -> bool {
        self.lines >= 2 && self.last <= fraction * self.width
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

// Higher levels can also rescue longer tails. Keep the checks for regressions.
// The middle stop keeps each style's original limits. Tracking is in 1/1000 em.
struct Limits {
    tracking: i16,
    joint_tracking: i16,
    expansion: i16,
    factor: f64,
    short_line: f64,
    attempts: usize,
    wrap_fractions: &'static [f64],
}

impl Limits {
    fn paragraph_reduction(&self) -> f64 {
        0.03 * self.factor
    }

    fn new(settings: &Settings) -> Self {
        Self::for_step(settings, settings.layout.fine_tuning_step())
    }

    fn for_step(settings: &Settings, step: i16) -> Self {
        let (base, joint) = match settings.style_id() {
            DocumentStyle::Literary => (2, 2),
            DocumentStyle::Technical | DocumentStyle::Corporate => (4, 4),
            _ => (3, 4),
        };
        let (extra, factor, short_line, attempts) = match step {
            -2 => (0, 0., 0., 0),
            -1 => (-1, 0.5, 0.15, 3),
            0 => (0, 1., 0.15, 3),
            1 => (2, 2., 0.20, 4),
            _ => (5, 3., 0.25, 6),
        };
        Self {
            tracking: base + extra,
            joint_tracking: joint + extra,
            expansion: 2 + extra,
            factor,
            short_line,
            attempts,
            wrap_fractions: match step {
                1 => &[0.96, 0.94],
                2 => &[0.96, 0.94, 0.92, 0.90],
                _ => &[],
            },
        }
    }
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

    fn propose(&self, c: &mut Composer<'_>, blocks: &[Block], limits: &Limits) -> Plan {
        let mut plan = Plan::default();
        let layout = &c.settings.layout;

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
                && missing <= (c.body_line * 0.25).min(4.) * limits.factor
                && (row.gap.is_some() || row.split)
                && self.tighten_gap(i, c, blocks, missing, &mut plan, limits)
            {
                chosen = true;
                continue;
            }
            if c.tuning.tracking(b).is_some()
                || c.tuning.widths.contains_key(&std::ptr::from_ref(b))
                || tried >= limits.attempts
                || !(2..=12).contains(&row.lines)
                || row.last > row.width * 0.30
            {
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
            let short = row.short_end(limits.short_line);
            if !short && !near_break {
                continue;
            }
            tried += 1;
            let base = layout.body_spacing();
            let indent = paragraph_indent(c.style, c.body_size, &blocks[..row.index], b)
                .min(row.width * 0.15);
            let mut wider = None;
            // Compare actual wrapping. A tiny change can move a whole word,
            // and different fonts do not respond monotonically to tracking.
            let joint = self.heading_after(i, c, blocks, limits);
            let max = if joint.is_some() {
                limits.joint_tracking
            } else {
                limits.tracking
            };
            for amount in 1..=max {
                for delta in [-amount, amount] {
                    if delta > 0 && (amount > limits.expansion || !short) {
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
                        if let Some((heading, missing)) = joint
                            && missing > 0.
                            && (layout.balance() <= 0
                                || !self
                                    .fit_heading(heading, c, blocks, missing, &mut plan, limits))
                            && amount > limits.tracking
                        {
                            continue;
                        }
                        plan.tracking.insert(b, value);
                        chosen = true;
                        break;
                    }
                    if amount <= limits.tracking
                        && result.count == row.lines
                        && short
                        && row.better_end(result.last)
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
            // Earlier wraps keep the same line count, so they do not
            // consume the page's opportunity to fix a vertical break.
            if !chosen
                && short
                && row.lines <= 5
                && let Some(width) = row.earlier_wrap(c, b, indent, limits.wrap_fractions)
            {
                plan.widths.insert(b, width);
            }
        }
        plan
    }

    // If removing one line almost makes room for a heading and its
    // opening, use the residual shortfall, not the full line, for spacing.
    fn heading_after(
        &self,
        i: usize,
        c: &Composer<'_>,
        blocks: &[Block],
        limits: &Limits,
    ) -> Option<(usize, f64)> {
        if c.columns.width.is_some() || self.0[i].split {
            return None;
        }
        for (offset, next) in self.0[i + 1..].iter().take(3).enumerate() {
            let block = &blocks[next.index];
            if next.index != self.0[i].index + 1 + offset || next.split {
                break;
            }
            if next.gap.is_some() {
                let missing = next.shortfall? - c.body_line;
                return (matches!(block.kind, BlockKind::Heading(_))
                    && !c.forced_chapter(block)
                    && block.tracking.is_some_and(|t| t.value.is_none())
                    && missing <= 2. * limits.factor)
                    .then_some((i + 1 + offset, missing));
            }
            if !adjustable(block) {
                break;
            }
        }
        None
    }

    fn fit_heading(
        &self,
        i: usize,
        c: &Composer<'_>,
        blocks: &[Block],
        missing: f64,
        plan: &mut Plan,
        limits: &Limits,
    ) -> bool {
        let row = &self.0[i];
        let block = &blocks[row.index];
        let BlockKind::Heading(level) = block.kind else {
            return false;
        };
        if row.split
            || c.tuning.gap_scale(block) != 1.
            || plan.gap_scale(block) != 1.
            || missing > 2. * limits.factor
            || block.tracking.is_none_or(|t| t.value.is_some())
        {
            return false;
        }
        let metrics = c.style.headings[level - 1];
        let before = if c.preceding_gap(&blocks[..row.index]) < 0.96 * metrics.before {
            metrics.before
        } else {
            0.
        };
        // The final paragraph gap overlaps the heading's own space before it.
        // Only gaps between consecutive ordinary paragraphs can be borrowed.
        let last = i.saturating_sub(1);
        let mut first = last;
        if c.settings.layout.balance() > 0
            && c.settings.layout.paragraph_gap.is_none()
            && c.columns.width.is_none()
        {
            while first > 0 {
                let here = &self.0[first];
                let prev = &self.0[first - 1];
                if here.gap.is_some()
                    || here.split
                    || prev.index + 1 != here.index
                    || !adjustable(&blocks[prev.index])
                    || !adjustable(&blocks[here.index])
                    || c.tuning.gap_scale(&blocks[prev.index]) != 1.
                    || plan.gap_scale(&blocks[prev.index]) != 1.
                {
                    break;
                }
                first -= 1;
            }
        }
        let budget =
            0.04 * (before + metrics.after) + 0.03 * c.paragraph_gap * (last - first) as f64;
        if missing + 0.001 > budget * limits.factor {
            return false;
        }
        let fraction = (missing + 0.001) / budget;
        plan.gaps.insert(block, 1. - 0.04 * fraction);
        for previous in &self.0[first..last] {
            plan.gaps
                .insert(&blocks[previous.index], 1. - 0.03 * fraction);
        }
        true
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
        limits: &Limits,
    ) -> bool {
        let row = &self.0[i];
        let block = &blocks[row.index];
        let needed = missing + 0.001;
        if matches!(block.kind, BlockKind::Heading(_)) {
            return self.fit_heading(i, c, blocks, missing, plan, limits);
        }
        if c.settings.layout.paragraph_gap.is_some() || !adjustable(block) {
            return false;
        }
        let mut first = i;
        while first > 0 {
            let previous = &self.0[first - 1];
            if previous.index + 1 != self.0[first].index
                || !adjustable(&blocks[previous.index])
                || c.tuning.gap_scale(&blocks[previous.index]) != 1.
                || plan.gap_scale(&blocks[previous.index]) != 1.
            {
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
        if needed > limits.paragraph_reduction() * available
            || self.0[i..last].iter().any(|r| {
                c.tuning.gap_scale(&blocks[r.index]) != 1. || plan.gap_scale(&blocks[r.index]) != 1.
            })
        {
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
                    changed |= plan.widths.remove(&key).is_some();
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
                || (b.short_end(0.25) && (!a.short_end(0.25) || b.last + 0.01 < a.last))
                || b.hyphens > a.hyphens
            {
                return false;
            }
            better |= a.short_end(0.25) && (b.lines < a.lines || a.better_end(b.last))
                || a.split && !b.split
                // A previous stop may already have saved a line. Credit
                // the next stop for fitting the whole opening in that space.
                || (b.page - previous.1 < a.page - previous.0 && a.gap.is_some_and(|g| g >= line));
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
    fn fine_tuning_preserves_style_limits_at_the_middle_stop() {
        for style in DocumentStyle::ALL {
            let mut settings = Settings {
                document_style: Some(style),
                ..Default::default()
            };
            let original = Limits::new(&settings);
            let base = match style {
                DocumentStyle::Literary => 2,
                DocumentStyle::Technical | DocumentStyle::Corporate => 4,
                _ => 3,
            };
            assert_eq!(original.tracking, base);
            assert_eq!(original.expansion, 2);
            assert_eq!(original.factor, 1.);
            let mut last = 0.;
            for (step, extra) in [(-1, -1), (0, 0), (1, 2), (2, 5)] {
                settings.layout.fine_tuning_strength = step;
                let limits = Limits::new(&settings);
                assert_eq!(limits.tracking, base + extra);
                assert!(limits.factor > last);
                assert!(limits.tracking <= limits.joint_tracking && limits.joint_tracking <= 9);
                last = limits.factor;
            }
        }
    }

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
