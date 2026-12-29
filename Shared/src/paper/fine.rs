//! Compare complete layouts. A stronger stop can replace an earlier wrap.
//! The plan belongs to one immutable slice in one note-numbering pass. Block
//! addresses distinguish repeated text and identical offsets in Binder chapters.
use super::*;
use crate::document::DocumentStyle;

// Compare finished documents, including generated pages, column balancing
// and the final numbering of notes. A stronger preference for filling pages
// can keep any weaker result. The default and Keep together take one pass.
pub(super) fn select_fill(settings: &Settings, render: impl Fn(&Settings, f64) -> Paper) -> Paper {
    let target = settings.layout.balance();
    if target <= 0 {
        return render(settings, 1.);
    }
    let mut trial = settings.clone();
    trial.layout.pagination_balance = 0;
    let mut best = render(&trial, 1.);
    for step in 1..=target {
        if best.page_count() <= 1 {
            break;
        }
        trial.layout.pagination_balance = step;
        let candidate = render(&trial, 1.);
        if candidate.page_count() < best.page_count()
            || (candidate.page_count() == best.page_count()
                && fill_cost(&candidate, settings) + 0.01 < fill_cost(&best, settings))
        {
            best = candidate;
        }
    }
    // A short final section may be the result of a missed opening several
    // pages earlier. Try consistent spacing across the entire document before
    // accepting another page. Never compact an explicit paragraph gap.
    if target == 2 && best.page_count() > 1 && !settings.layout.disable_fine_tuning {
        let (_, line, gap) = settings.body_metrics();
        let limits = Limits::new(settings);
        let paragraphs = gap > 0. && settings.layout.paragraph_gap.is_none();
        let headings = settings.layout.fine_tuning_step() == 2;
        for fraction in [0.5, 1.] {
            if best.page_count() == 1 || !(paragraphs || headings) {
                break;
            }
            if paragraphs {
                trial.layout.paragraph_gap =
                    Some(gap * (1. - fraction * limits.paragraph_reduction()));
            }
            let scale = if headings {
                1. - 0.04 * limits.factor * fraction
            } else {
                1.
            };
            let compact = render(&trial, scale);
            if compact.page_count() < best.page_count()
                || (compact.page_count() == best.page_count()
                    && compact.changed_page_breaks(&best) > 0
                    && fill_cost(&compact, settings) + line * line < fill_cost(&best, settings))
            {
                best = compact;
            }
        }
    }
    best
}

// Measure the two vertical flows as content is emitted. A spanning block
// advances both. This preserves holes above it even when it ends at the
// bottom margin. Running fields are added later, outside Composer::mark.
#[derive(Default)]
pub(super) struct Coverage([Flow; 2]);

#[derive(Default)]
struct Flow {
    end: f64,
    holes: f64,
    notes: f64,
}

impl Coverage {
    fn columns(&mut self, columns: &Columns, shared: bool) -> &mut [Flow] {
        if columns.top.is_some() && !shared {
            let side = usize::from(columns.left_end.is_some());
            &mut self.0[side..=side]
        } else {
            &mut self.0
        }
    }

    pub(super) fn footnotes(&mut self, columns: &Columns, height: f64) {
        for flow in self.columns(columns, columns.shared_notes) {
            // The reserved area counts, not the absolute bottom of the last
            // note. Otherwise one footnote always makes its page look full.
            flow.notes = height;
        }
    }

    pub(super) fn mark(&mut self, mark: &Mark, columns: &Columns, top: f64, allowance: f64) {
        let (start, end) = match mark {
            Mark::Text { baseline, line, .. } => (baseline - line.ascent, baseline + line.descent),
            Mark::Rect { y, h, .. } | Mark::Image { y, h, .. } => (*y, y + h),
            Mark::Diagram {
                y, scale, diagram, ..
            } => (*y, y + scale * diagram.height),
            _ => return,
        };
        for flow in self.columns(columns, false) {
            if flow.notes == 0. {
                // The allowance absorbs normal leading, paragraph spacing
                // and heading margins. Overlapping marks cost nothing.
                flow.holes += (start - top - flow.end - allowance).max(0.).powi(2);
                flow.end = flow.end.max(end - top);
            }
        }
    }

    fn cost(&self, target: f64, weight: f64) -> f64 {
        self.0
            .iter()
            .map(|f| f.holes + weight * (target - f.end - f.notes).max(0.).powi(2))
            .sum::<f64>()
            * 0.5
    }
}

fn fill_cost(paper: &Paper, settings: &Settings) -> f64 {
    let height = paper.geometry.bottom - paper.geometry.top;
    // Match the relative cost used by ending_space for the requested
    // preference, identical for all candidates including weaker stops.
    let base = settings.style_id().pagination(0);
    let fill = settings.style_id().pagination(settings.layout.balance());
    let mut titles = paper
        .generated_pages
        .titles
        .iter()
        .flat_map(|(range, _)| range.clone())
        .peekable();
    let mut cost = paper.short_line_cost;
    let mut continuing = false;
    for (index, page) in paper.pages.iter().enumerate() {
        // A fixed sheet or title can have intentional, unchangeable whitespace.
        if titles.next_if_eq(&index).is_some()
            || page.1.is_some()
            || index < paper.generated_pages.cover_count
        {
            continuing = false;
            continue;
        }
        let last = index + 1 == paper.page_count();
        let (fraction, weight) = if last || page.2 {
            let w = if last {
                fill.at_document_end(base)
            } else {
                fill
            };
            (Space::ending_target(last), w.ending / w.gap)
        } else {
            (1., 1.)
        };
        cost += page.3.cost(height * fraction, weight);
        if last && continuing {
            // A deliberately short closing page after a forced break is
            // exempt. For two columns measure the page as a whole.
            let used = page.3.0.iter().map(|f| f.end + f.notes).sum::<f64>() * 0.5;
            cost += weight * height.powi(2) * Space::sparse_tail(used / height);
        }
        continuing = !page.2;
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
    // Keep the original line counts. After a successful rewrap the last line
    // is no longer short, but tighter tracking may still save a whole line.
    let original = trace.0.clone();
    let scale = probe.body_line.powi(2);
    let score = |trace: &Trace| trace.0.iter().map(Placement::tail_cost).sum::<f64>() * scale;
    paper.short_line_cost = score(&trace);
    let target = probe.settings.layout.fine_tuning_step();
    // Settle text first, then measure vertical shortfalls on the resulting
    // pages. Never shrink a gap for a page break that has already disappeared.
    for step in (-1..=target).map(Some).chain([None]) {
        let mut extra = if let Some(step) = step {
            let limits = Limits::for_step(probe.settings, step);
            trace.propose(&mut probe, blocks, &original, &limits)
        } else {
            trace.close_gaps(&probe, blocks, &Limits::new(probe.settings))
        };
        // At most two retries per stop, regardless of document length.
        // Prune only additions, never inherited decisions.
        for _ in 0..=2 {
            if extra.is_empty() {
                break;
            }
            let plan = Rc::new(probe.tuning.with_additions(&extra));
            let (mut trial, bands, result) = Composer::balanced(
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
                continue;
            }
            trial.short_line_cost = score(&result);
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
                    probe.settings.layout.balance(),
                )
                // At maximum fill check the finished pages as well as the break trace.
                && (probe.settings.layout.balance() != 2
                    || trial.page_count() < paper.page_count()
                    || trial.changed_page_breaks(&paper) == 0
                    || fill_cost(&trial, probe.settings) <= fill_cost(&paper, probe.settings) + 0.01)
            {
                paper = trial;
                columns = bands;
                trace = result;
                probe.tuning = plan;
                break;
            }
            // Keep independent improvements to line endings even when
            // shortening other paragraphs disturbed the following pages.
            if extra.shortened.is_empty() {
                break;
            }
            for key in extra.shortened.drain() {
                extra.tracking.remove(&key);
            }
            extra.gaps.clear();
        }
    }
    paper.adjusted_paragraphs += probe.tuning.tracking.len();
    paper
}

#[derive(Default, Clone)]
pub(super) struct Plan {
    tracking: HashMap<*const Block, i16>,
    shortened: HashSet<*const Block>,
    gaps: HashMap<*const Block, f64>,
    widths: HashMap<*const Block, f64>,
}

impl Plan {
    fn is_empty(&self) -> bool {
        self.tracking.is_empty() && self.gaps.is_empty() && self.widths.is_empty()
    }

    fn with_additions(&self, extra: &Self) -> Self {
        let mut plan = self.clone();
        // A saved line must use the full measure again, even if the
        // previous stop combined an earlier break with extra spacing.
        for key in &extra.shortened {
            plan.widths.remove(key);
        }
        plan.shortened.extend(&extra.shortened);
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
    shortest: f64,
    mean: f64,
    hyphen_before_last: bool,
}

impl Measure {
    pub(super) fn new(lines: &[Line], width: f64) -> Self {
        Self {
            count: lines.len(),
            last: lines.last().map_or(0., |l| l.width),
            hyphens: lines.iter().filter(|l| l.ends_with_hyphen()).count(),
            fits: lines.iter().all(|l| l.width + l.inset <= width + 0.1),
            shortest: lines
                .iter()
                .rev()
                .skip(1)
                .map(|l| l.width)
                .fold(width, f64::min),
            mean: lines.iter().rev().skip(1).map(|l| l.width).sum::<f64>()
                / lines.len().saturating_sub(1).max(1) as f64,
            hyphen_before_last: lines
                .iter()
                .rev()
                .nth(1)
                .is_some_and(Line::ends_with_hyphen),
        }
    }
}

#[derive(Clone, Copy)]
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

enum Spacing {
    Shorten(i16),
    Rewrap { width: f64, value: i16 },
}

impl Placement {
    // Increasing the search range must never raise the bar for success.
    fn better_end(&self, last: f64) -> bool {
        last >= 0.25 * self.width && last >= self.last + 0.10 * self.width
    }

    // Compare earlier breaks in the original text column. Reward a fuller
    // last line up to one third of the measure, then prefer even right edges.
    // Expansion has to earn its cost by filling the preceding lines.
    fn wrap_cost(&self, result: Measure, expansion: i16) -> Option<f64> {
        if result.count != self.lines
            || !self.better_end(result.last)
            || !result.fits
            || result.hyphens > self.hyphens
            || result.hyphen_before_last
            || result.shortest < self.width * 0.80
        {
            return None;
        }
        let tail = (1. / 3. - result.last / self.width).max(0.);
        let ragged = (0.96 - result.mean / self.width).max(0.);
        let uneven = (0.94 - result.shortest / self.width).max(0.);
        Some(
            tail.powi(2) + ragged.powi(2) + uneven.powi(2) + (f64::from(expansion) * 0.008).powi(2),
        )
    }

    fn choose_spacing(
        &self,
        limits: &Limits,
        base: i16,
        max: i16,
        rebalance: bool,
        measure: &mut dyn FnMut(f64, i16) -> Measure,
    ) -> Option<Spacing> {
        use crate::document::PageLayout;
        let mut reflow = None;
        // Prefer the smallest reduction that removes a line. Shaping
        // isn't monotonic, so check each tenth of a percent in order.
        for amount in 1..=max.min(base - PageLayout::BODY_TRACKING.start()) {
            let value = base - amount;
            let result = measure(self.width, value);
            if !result.fits || result.hyphens > self.hyphens {
                continue;
            }
            if result.count + 1 == self.lines && result.last >= 0.35 * self.width {
                return Some(Spacing::Shorten(value));
            }
            if rebalance && amount <= limits.tracking && self.wrap_cost(result, 0).is_some() {
                reflow.get_or_insert(value);
            }
        }
        if !rebalance {
            return None;
        }
        let expansion = limits.expansion.min(PageLayout::BODY_TRACKING.end() - base);
        for delta in 1..=expansion {
            if reflow.is_some_and(|value| base - value <= delta) {
                break;
            }
            if self
                .wrap_cost(measure(self.width, base + delta), delta)
                .is_some()
            {
                reflow = Some(base + delta);
                break;
            }
        }
        if let Some(value) = reflow {
            return Some(Spacing::Rewrap {
                width: self.width,
                value,
            });
        }
        // Last resort. Try an earlier break, then a small expansion to
        // recover lost width. Measure both before accepting either one.
        let mut best = None;
        for &fraction in limits.wrap_fractions {
            let width = self.width * fraction;
            for delta in (0..=expansion.min(4)).step_by(2) {
                let result = measure(width, base + delta);
                if let Some(cost) = self.wrap_cost(result, delta)
                    && best.as_ref().is_none_or(|(score, _)| cost < *score)
                {
                    best = Some((
                        cost,
                        Spacing::Rewrap {
                            width,
                            value: base + delta,
                        },
                    ));
                }
            }
        }
        best.map(|(_, choice)| choice)
    }

    fn tail_cost(&self) -> f64 {
        if self.lines < 2 {
            0.
        } else {
            ((0.35 - self.last / self.width).max(0.) / 0.15).powi(2)
        }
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

#[derive(Clone, Copy)]
pub(super) struct LineFill {
    pub width: f64,
    pub limit: i16,
}

impl LineFill {
    pub(super) fn new(settings: &Settings, block: &Block, width: f64) -> Option<Self> {
        let layout = &settings.layout;
        let extra = match layout.fine_tuning_step() {
            -2 => return None,
            -1 => 2,
            0 => 8,
            1 => 16,
            _ => 30,
        };
        if !adjustable(block)
            || block
                .spans
                .iter()
                .any(|s| s.link.is_some() || !s.tokens.is_empty() || s.text.contains('\t'))
        {
            return None;
        }
        Some(Self {
            width,
            limit: (layout.body_spacing() + extra)
                .min(*crate::document::PageLayout::BODY_TRACKING.end()),
        })
    }
}

// Higher levels can also rescue longer tails. Keep the checks for regressions.
// Tracking is relative to the document value in 1/1000 em.
struct Limits {
    tracking: i16,
    joint_tracking: i16,
    expansion: i16,
    factor: f64,
    short_line: f64,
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
        let (extra, factor, short_line, wrap_fractions): (_, _, _, &[f64]) = match step {
            -2 => (0, 0., 0., &[]),
            -1 => (-1, 0.5, 0.15, &[]),
            0 => (2, 1., 0.20, &[0.98, 0.96, 0.94]),
            1 => (4, 2., 0.25, &[0.98, 0.96, 0.94, 0.92]),
            _ => (7, 3., 0.30, &[0.98, 0.96, 0.94, 0.92, 0.90, 0.88]),
        };
        Self {
            tracking: base + extra,
            joint_tracking: joint + extra,
            expansion: 2 + extra,
            factor,
            short_line,
            wrap_fractions,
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

    fn close_gaps(&self, c: &Composer<'_>, blocks: &[Block], limits: &Limits) -> Plan {
        let mut plan = Plan::default();
        for (i, row) in self.0.iter().enumerate().rev() {
            if let Some(missing) = row.shortfall
                && missing <= (c.body_line * 0.25).min(4.) * limits.factor
                && (row.gap.is_some() || row.split)
            {
                self.tighten_gap(i, c, blocks, missing, &mut plan, limits);
            }
        }
        plan
    }

    fn propose(
        &self,
        c: &mut Composer<'_>,
        blocks: &[Block],
        original: &[Placement],
        limits: &Limits,
    ) -> Plan {
        let mut plan = Plan::default();
        let layout = &c.settings.layout;
        let base = layout.body_spacing();
        // One proposal per eligible paragraph, one shared pagination trial.
        // Neither reading order nor the number of other candidates on the
        // page should decide whether an isolated word receives attention.
        for (i, row) in self.0.iter().enumerate() {
            let b = &blocks[row.index];
            let key = std::ptr::from_ref(b);
            let initial = &original[i];
            if c.tuning.shortened.contains(&key)
                || initial.index != row.index
                || initial.lines != row.lines
                || !(2..=24).contains(&row.lines)
                || initial.last > row.width * 0.30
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
            let short = initial.short_end(limits.short_line);
            if !short && !near_break {
                continue;
            }
            let indent = paragraph_indent(c.style, c.body_size, &blocks[..row.index], b)
                .min(row.width * 0.15);
            let joint = self.heading_after(i, c, blocks, limits);
            let max = if joint.is_some() {
                limits.joint_tracking
            } else {
                limits.tracking
            };
            let rebalance =
                short && c.tuning.tracking(b).is_none() && !c.tuning.widths.contains_key(&key);
            let choice = c.typesetter.measure_variants(
                &b.spans,
                c.body_face,
                c.body_size,
                row.width,
                indent,
                base,
                |measure| row.choose_spacing(limits, base, max, rebalance, measure),
            );
            match choice {
                Some(Spacing::Shorten(value)) => {
                    if let Some((heading, missing)) = joint
                        && missing > 0.
                        && (layout.balance() <= 0
                            || !self.fit_heading(heading, c, blocks, missing, &mut plan, limits))
                        && base - value > limits.tracking
                    {
                        continue;
                    }
                    plan.shortened.insert(key);
                    plan.tracking.insert(key, value);
                }
                Some(Spacing::Rewrap { width, value }) => {
                    if width < row.width {
                        plan.widths.insert(key, width);
                    }
                    if value != base {
                        plan.tracking.insert(key, value);
                    }
                }
                None => {}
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
            || c.heading_gap_scale != 1.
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
            if !Self::improves(
                old,
                new,
                previous,
                shorter,
                c.body_line,
                c.settings.layout.balance(),
            ) {
                for row in old {
                    let key = std::ptr::from_ref(&blocks[row.index]);
                    changed |= plan.tracking.remove(&key).is_some();
                    plan.shortened.remove(&key);
                    changed |= plan.widths.remove(&key).is_some();
                    changed |= plan.gaps.remove(&key).is_some();
                }
            }
            previous = last;
            start = end;
        }
        changed
    }

    fn accepts(&self, trial: &Trace, fewer_pages: bool, line: f64, balance: i16) -> bool {
        Self::improves(&self.0, &trial.0, (0, 0), fewer_pages, line, balance)
    }

    fn improves(
        old: &[Placement],
        new: &[Placement],
        previous: (usize, usize),
        fewer_pages: bool,
        line: f64,
        balance: i16,
    ) -> bool {
        // Compare all endings, continuations and page bottoms in line units.
        // At the left stops an extra split is never a way to save space.
        // Towards Fill pages it must earn back its cost across the document.
        let split_cost = match balance {
            -2 => 12.,
            -1 => 8.,
            0 => 4.,
            1 => 2.,
            _ => 1.,
        };
        // Moving an intact paragraph often leaves several unused lines.
        // Respect the space requested by Keep together in the final check too.
        let free_lines = match balance {
            -2 => 6.,
            -1 => 4.,
            _ => 3.,
        };
        let gap_cost = |gap: f64| (gap / line - free_lines).max(0.).powi(2);
        let mut gain = if fewer_pages { 16. } else { 0. };
        let mut old_gaps = 0.;
        let mut new_gaps = 0.;
        let mut old_worst: f64 = 0.;
        let mut new_worst: f64 = 0.;
        for (a, b) in old.iter().zip(new) {
            if a.index != b.index
                || b.page - previous.1 > a.page - previous.0
                || (balance < 0 && b.split && !a.split)
                || (b.short_end(0.30) && (!a.short_end(0.30) || b.last + 0.01 < a.last))
                || b.hyphens > a.hyphens
            {
                return false;
            }
            gain += a.tail_cost() - b.tail_cost();
            gain += a.lines as f64 - b.lines as f64;
            if a.split != b.split {
                gain += if b.split { -split_cost } else { split_cost };
            }
            if b.page - previous.1 < a.page - previous.0 && a.gap.is_some_and(|g| g >= line) {
                gain += 1.;
            }
            let before = a.gap.unwrap_or_default();
            let after = b.gap.unwrap_or_default();
            old_gaps += gap_cost(before);
            new_gaps += gap_cost(after);
            old_worst = old_worst.max(before);
            new_worst = new_worst.max(after);
        }
        new_worst <= (old_worst + line).max(free_lines * line)
            && new_gaps <= old_gaps + 1.
            && (gain > 0.01 || old_gaps - new_gaps > 4.)
            && gain + (old_gaps - new_gaps) * 0.1 > 0.01
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_cost_uses_the_same_ending_as_paragraph_lookahead() {
        let settings = Settings::default();
        let c = Composer::new(&settings, None, None);
        let mut space = c.group_space(0., 0.);
        let h = space.page;
        space.available = h * 0.10;
        let first = h * 0.05;
        let total = h * 0.20;
        let cost = |keep: f64| {
            let mut c = Composer::new(&settings, None, None);
            let top = c.geometry.top;
            c.rect(0., top, 100., h - space.available + keep, Ink::Code);
            c.start_page();
            c.rect(0., top, 100., total - keep, Ink::Code);
            fill_cost(
                &c.finish_document(String::new(), &[], GeneratedPages::default(), "", ""),
                &settings,
            )
        };
        assert!(space.move_ending(first, total, true));
        assert!(cost(0.) < cost(first));
    }

    #[test]
    fn fill_cost_only_penalizes_sparse_continuations() {
        let settings = Settings::default();
        let cost = |forced, fraction: f64| {
            let mut c = Composer::new(&settings, None, None);
            let g = c.geometry;
            let h = g.bottom - g.top;
            c.rect(g.left, g.top, g.content(), h, Ink::Code);
            if forced {
                c.start_section();
            } else {
                c.start_page();
            }
            c.rect(g.left, g.top, g.content(), fraction * h, Ink::Code);
            let p = c.finish_document(String::new(), &[], GeneratedPages::default(), "", "");
            fill_cost(&p, &settings)
        };
        assert!(cost(false, 0.07) > cost(true, 0.07));
        assert_eq!(cost(false, 0.20), cost(true, 0.20));
    }

    #[test]
    fn fill_cost_keeps_each_column_visible_above_a_spanning_block() {
        let settings = Settings {
            document_style: Some(DocumentStyle::Editorial),
            ..Settings::default()
        };
        let cost = |left, right| {
            let mut c = Composer::new(&settings, None, None);
            let g = c.geometry;
            c.begin_columns();
            c.rect(g.left, g.top, c.flow_width(), left, Ink::Code);
            c.advance_flow();
            c.rect(g.left, g.top, c.flow_width(), right, Ink::Code);
            c.start_wide_band();
            c.rect(
                g.left,
                g.top + 300.,
                g.content(),
                g.bottom - g.top - 300.,
                Ink::Code,
            );
            c.pages[0].3.cost(g.bottom - g.top, 1.)
        };
        assert_eq!(cost(300., 300.), 0.);
        assert_eq!(cost(290., 300.), 0.);
        let short = cost(160., 300.);
        assert!(short > 0.);
        assert_eq!(short, cost(300., 160.));
        assert_eq!(2. * short, cost(160., 160.));
    }

    #[test]
    fn fill_cost_measures_the_space_above_a_bottom_note() {
        let cost = |n| {
            let text = format!("{}Ref[^n].\n\n[^n]: Note.", "Body.\n\n".repeat(n));
            let doc = Document::from_markdown(&text);
            let blocks = crate::markdown::parse(&doc.text, None);
            let paper = Paper::compose(&doc, &blocks, "", None, None);
            assert_eq!(paper.page_count(), 1);
            assert!(paper.pages[0].3.0[0].notes > 0.);
            fill_cost(&paper, &doc.settings)
        };
        assert!(cost(1) > cost(5));
    }

    #[test]
    fn fine_tuning_scales_style_limits_at_every_stop() {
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
            assert_eq!(original.tracking, base + 2);
            assert_eq!(original.expansion, 4);
            assert_eq!(original.factor, 1.);
            let mut last = 0.;
            for (step, extra) in [(-1, -1), (0, 2), (1, 4), (2, 7)] {
                settings.layout.fine_tuning_strength = step;
                let limits = Limits::new(&settings);
                assert_eq!(limits.tracking, base + extra);
                assert!(limits.factor > last);
                assert!(limits.tracking <= limits.joint_tracking && limits.joint_tracking <= 11);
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
            assert!(original.accepts(&retry, true, c.body_line, 0));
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
        assert!(!base.accepts(&trial, false, 15., 0));
        trial.0[0].last = 90.;
        assert!(base.accepts(&trial, false, 15., 0));
        trial.0[1].split = true;
        assert!(!base.accepts(&trial, false, 15., 0));
        assert!(base.accepts(&trial, false, 15., 2));
        assert!(!base.accepts(&trial, true, 15., -2));
        trial.0[1].split = false;
        trial.0[1].gap = Some(120.);
        assert!(!base.accepts(&trial, false, 15., 0));
    }
}
