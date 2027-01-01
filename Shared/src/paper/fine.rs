//! Compare complete layouts. A stronger stop can replace an earlier wrap.
//! The plan belongs to one immutable slice in one note-numbering pass. Block
//! addresses distinguish repeated text and identical offsets in Binder chapters.
use super::*;
use crate::document::DocumentStyle;

// Opt-in stderr trace for offline comparisons. Never print source text or file paths.
fn tracing() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var_os("LINJE_TRACE_BREAKS").as_deref() == Some(std::ffi::OsStr::new("1"))
    })
}

macro_rules! decision {
    ($($arg:tt)*) => {
        if tracing() { eprintln!($($arg)*); }
    };
}

mod relations;
pub(super) use relations::column_pair;
mod rhythm;

// Keep the saved gap (including an explicit default value) separate from
// a temporary reduction. Local spacing locks apply during whole-book trials.
#[derive(Clone, Copy)]
pub(super) struct GapScale {
    pub(super) paragraph: f64,
    pub(super) heading: f64,
}

impl GapScale {
    pub(super) const NORMAL: Self = Self {
        paragraph: 1.,
        heading: 1.,
    };
}

// Compare finished documents, including generated pages, column balancing
// and the final numbering of notes. A stronger preference for filling pages
// can keep any weaker result. The default and Keep together take one pass.
pub(super) fn select_fill(
    settings: &Settings,
    render: impl Fn(&Settings, GapScale) -> Paper,
) -> Paper {
    let target = settings.layout.balance();
    if target <= 0 {
        return render(settings, GapScale::NORMAL);
    }
    let mut trial = settings.clone();
    trial.layout.pagination_balance = 0;
    let mut best = render(&trial, GapScale::NORMAL);
    for step in 1..=target {
        if best.page_count() <= 1 {
            break;
        }
        trial.layout.pagination_balance = step;
        let candidate = render(&trial, GapScale::NORMAL);
        let accept = prefer(&candidate, &best, settings, 0.01);
        decision!(
            "fill step={step} pages={}->{} cost={:.2}->{:.2} accepted={accept}",
            best.page_count(),
            candidate.page_count(),
            fill_cost(&best, settings),
            fill_cost(&candidate, settings)
        );
        if accept {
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
            let mut gaps = GapScale::NORMAL;
            if paragraphs {
                gaps.paragraph -= fraction * limits.paragraph_reduction();
            }
            if headings {
                gaps.heading -= 0.04 * limits.factor * fraction;
            }
            let compact = render(&trial, gaps);
            let accept = (compact.page_count() < best.page_count()
                || compact.changed_page_breaks(&best) > 0)
                && prefer(&compact, &best, settings, line * line);
            decision!(
                "compact fraction={fraction} pages={}->{} cost={:.2}->{:.2} accepted={accept}",
                best.page_count(),
                compact.page_count(),
                fill_cost(&best, settings),
                fill_cost(&compact, settings)
            );
            if accept {
                best = compact;
            }
        }
    }
    best
}

// Measure the two vertical flows as content is emitted. A spanning block
// advances both. This preserves holes above it even when it ends at the
// bottom margin. Running fields are added later, outside Composer::mark.
#[derive(Default, Clone)]
pub(super) struct Coverage([Flow; 2]);

#[derive(Default, Clone)]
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

    fn worse_columns(&self, old: &Self, line: f64) -> bool {
        let heights = |coverage: &Self| coverage.0.each_ref().map(|f| f.end + f.notes);
        let [a, b] = heights(old);
        let [left, right] = heights(self);
        a.min(b).min(left).min(right) > 0.
            && left + right < a + b - 0.5 * line
            && (left - right).abs() > ((a - b).abs() + 0.5 * line).max(1.25 * line)
    }

    fn cost(&self, target: f64, weight: f64) -> f64 {
        self.0
            .iter()
            .map(|f| f.holes + weight * (target - f.end - f.notes).max(0.).powi(2))
            .sum::<f64>()
            * 0.5
    }
}

// Use the requested stop to compare every candidate. A rescued page earns
// a finite credit, so serious damage to the rest of the book still vetoes it.
fn prefer(new: &Paper, old: &Paper, settings: &Settings, margin: f64) -> bool {
    if new.page_count() > old.page_count() {
        return false;
    }
    let saved = (old.page_count() - new.page_count()) as f64;
    let credit = 20. * saved * settings.body_metrics().1.powi(2) / rhythm::gap_weight(settings);
    fill_cost(new, settings) + margin < fill_cost(old, settings) + credit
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
    // Apply the full requested gap weight here, as for lists and tables.
    // The inner search uses its square root to moderate local changes.
    let mut cost = paper.short_line_cost + paper.separation_cost / (0.18 * fill.gap);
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
    let render = |plan: Option<&Rc<Plan>>| {
        let (paper, mut columns, trace) = Composer::balanced(
            || {
                let mut composer = make();
                if let Some(plan) = plan {
                    composer.tuning = Rc::clone(plan);
                }
                composer
            },
            blocks,
            title,
            date,
        );
        // Balance the last pair within each section. Only fixed bands can
        // be compared across spacing trials: a better wrap can fit a whole
        // section in the left column and remove a pair altogether.
        columns.retain(|end| end.section.is_none());
        (paper, columns, trace)
    };
    let (mut paper, mut columns, mut trace) = render(None);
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
    let mut alternatives = HashMap::new();
    for step in (-1..=target)
        .map(Some)
        .chain([None])
        .filter(|_| target != -2)
    {
        let mut extra = if let Some(step) = step {
            let limits = Limits::for_step(probe.settings, step);
            trace.propose(&mut probe, blocks, &original, &limits, &mut alternatives)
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
            let (mut trial, bands, result) = render(Some(&plan));
            if trace.0.len() != result.0.len() {
                break;
            }
            if trace.prune_sections(&result, &probe, blocks, &mut extra) {
                continue;
            }
            if probe.columns.width.is_some()
                && trial.page_count() == paper.page_count()
                && !extra.shortened.is_empty()
                && trace.restore_columns(&paper, &trial, blocks, probe.body_line, &mut extra)
            {
                continue;
            }
            trial.short_line_cost = score(&result);
            let accept = trial.page_count() <= paper.page_count()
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
                    || fill_cost(&trial, probe.settings) <= fill_cost(&paper, probe.settings) + 0.01);
            decision!(
                "trial step={step:?} pages={}->{} accepted={accept}",
                paper.page_count(),
                trial.page_count()
            );
            if accept {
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
            for (key, fallback) in std::mem::take(&mut extra.shortened) {
                extra.restore(key, fallback);
            }
            extra.gaps.clear();
        }
    }
    let mut strain = 0.;
    if let Some(proposal) = trace.plan_pages(&probe, blocks, &paper, &alternatives) {
        let plan = Rc::new(proposal.plan);
        let (mut trial, _, result) = render(Some(&plan));
        trial.short_line_cost = score(&result);
        if trace.better_pages(&probe, blocks, (&paper, &trial), &result, proposal.strain) {
            paper = trial;
            trace = result;
            strain = proposal.strain;
            probe.tuning = plan;
        }
    }
    paper.separation_cost = (trace.connection_cost(&probe, blocks, &paper) + strain) * scale;
    paper.adjusted_paragraphs += probe.tuning.tracking.len();
    paper
}

#[derive(Default, Clone)]
pub(super) struct Plan {
    tracking: HashMap<*const Block, i16>,
    // Keep a measured alternative at the original height while trialling
    // a shorter paragraph. Accepted plans need only remember the key.
    shortened: HashMap<*const Block, Option<Spacing>>,
    gaps: HashMap<*const Block, f64>,
    variants: HashMap<*const Block, breaks::Variant>,
    vertical: HashMap<*const Block, rhythm::Adjustment>,
}

impl Plan {
    // For a given paragraph geometry and base spacing, the break solver
    // has a single deterministic result per requested line count.
    pub(super) fn wraps(&self, blocks: &[Block]) -> Option<Vec<(usize, usize)>> {
        if self.is_empty() && self.vertical.is_empty() {
            return Some(Vec::new());
        }
        let mut wraps = Vec::new();
        for (i, block) in blocks.iter().enumerate() {
            let key = std::ptr::from_ref(block);
            if self.tracking.contains_key(&key)
                || self.gaps.contains_key(&key)
                || self.vertical.contains_key(&key)
            {
                return None;
            }
            if let Some(variant) = self.variant(block) {
                wraps.push((i, variant.line_count()));
            }
        }
        Some(wraps)
    }

    fn is_empty(&self) -> bool {
        self.tracking.is_empty() && self.gaps.is_empty() && self.variants.is_empty()
    }

    fn restore(&mut self, key: *const Block, spacing: Option<Spacing>) {
        self.tracking.remove(&key);
        match spacing {
            Some(Spacing::Rewrap(value)) => {
                self.tracking.insert(key, value);
            }
            Some(Spacing::Breaks(v)) => {
                self.variants.insert(key, v);
            }
            None => {}
        }
    }

    fn with_additions(&self, extra: &Self) -> Self {
        let mut plan = self.clone();
        // A saved line must use the full measure again, even if the
        // previous stop combined an earlier break with extra spacing.
        for key in extra.shortened.keys() {
            plan.variants.remove(key);
        }
        plan.shortened
            .extend(extra.shortened.keys().map(|&k| (k, None)));
        plan.tracking.extend(&extra.tracking);
        plan.gaps.extend(&extra.gaps);
        plan.variants
            .extend(extra.variants.iter().map(|(&k, v)| (k, v.clone())));
        plan
    }

    pub(super) fn variant(&self, block: &Block) -> Option<&breaks::Variant> {
        self.variants.get(&std::ptr::from_ref(block))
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
    y: f64,
    notes: f64,
    width: f64,
}

impl Start {
    pub(super) fn capture(c: &Composer<'_>) -> Self {
        Self {
            flow: c.flow_index(),
            marks: c.pages.last().unwrap().0.len(),
            remaining: c.body_bottom() - c.y,
            y: c.y,
            notes: c.footnotes.height,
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
    quality: breaks::Quality,
}

impl Measure {
    pub(super) fn new(lines: &[Line], width: f64, spans: &[Span]) -> Self {
        let text = breaks::text_of(spans);
        Self {
            count: lines.len(),
            last: lines.last().map_or(0., |l| l.width),
            hyphens: lines.iter().filter(|l| l.ends_with_hyphen()).count(),
            fits: lines.iter().all(|l| l.width + l.inset <= width + 0.1),
            quality: breaks::Quality::assess(lines.iter(), width, &text),
        }
    }
}

#[derive(Clone, Copy)]
struct Placement {
    metrics: rhythm::Metrics,
    quality: breaks::Quality,
    index: usize,
    page: usize,
    width: f64,
    lines: usize,
    last: f64,
    hyphens: usize,
    split: bool,
    column_split: bool,
    gap: Option<f64>,
    shortfall: Option<f64>,
}

#[derive(Clone)]
enum Spacing {
    Rewrap(i16),
    Breaks(breaks::Variant),
}

impl Placement {
    // One natural division can solve a stronger conflict. Confirm again
    // after composition, where a division may land at a page boundary.
    fn permits_hyphens(&self, count: usize, quality: breaks::Quality) -> bool {
        count <= self.hyphens || count == 1 && self.quality.conflict && !quality.conflict
    }

    // Both local spacing trials and section plans must pass these checks
    // after shaping. Gains elsewhere cannot pay for a worse short ending.
    fn permits_reflow(&self, trial: &Self, balance: i16) -> bool {
        self.index == trial.index
            && (balance >= 0 || self.split || !trial.split)
            && (!trial.short_end(0.30) || trial.tail_cost() <= self.tail_cost() + 0.01)
            && self.permits_hyphens(trial.hyphens, trial.quality)
    }

    fn tail_cost(&self) -> f64 {
        if self.lines < 2 {
            0.
        } else {
            breaks::tail(self.last / self.width) + self.quality.penalty
        }
    }

    fn choose_spacing(
        &self,
        setter: &mut Typesetter,
        req: breaks::Request<'_>,
        limits: &Limits,
        max: i16,
        rebalance: bool,
        near: bool,
    ) -> (Option<i16>, Option<Spacing>, Option<rhythm::Alternative>) {
        use crate::document::PageLayout;
        let breaks::Request { width, base, .. } = req;
        let mut best = self.tail_cost();
        // Fade out the benefit of correcting an ordinary short ending across
        // four percentage points. A nearby page break or a separate conflict
        // warrants its own comparison, irrespective of this threshold.
        let fade = if !rebalance || near || self.quality.conflict {
            0.
        } else {
            ((self.last / width - limits.short_line) / TAIL_BAND).clamp(0., 1.)
        };
        let margin = 0.035 + (best + 1.) * fade.powi(2);
        decision!(
            "block={} lines={} tail={:.3} cost={best:.3} margin={margin:.3} near_break={near}",
            self.index,
            self.lines,
            self.last / width
        );
        let mut alternative = None;
        let mut compact = None;
        let mut normal = None;
        let mut normal_cost = best;
        // Keep the unmodified paragraph in the competition. A line saved
        // carries a modest credit here, then has to survive page composition.
        let mut consider = |result: Measure, delta: i16, variant: Option<breaks::Variant>| {
            let method = if variant.is_some() {
                "dynamic"
            } else {
                "tracking"
            };
            let shorter = result.count < self.lines;
            let longer = result.count > self.lines;
            let reason = if !result.fits {
                "overflow"
            } else if !self.permits_hyphens(result.hyphens, result.quality) {
                "extra-hyphen"
            } else if result.count.abs_diff(self.lines) > 1 {
                "line-count"
            } else if shorter
                && self.quality.conflict
                && !self.split
                && !self.short_end(limits.short_line)
            {
                "preserve-height"
            } else if shorter && result.last < 0.35 * width {
                "compact-tail"
            } else if !shorter && !rebalance {
                "compact-only"
            } else if !shorter && delta < -limits.tracking {
                "spacing-limit"
            } else if longer && (!self.quality.conflict || near) {
                "extra-line"
            } else if result.quality.conflict && !self.quality.conflict {
                "new-conflict"
            } else {
                ""
            };
            if !reason.is_empty() {
                decision!("  {method} delta={delta} rejected={reason}");
                return;
            }
            let tail = if result.count == 1 {
                0.
            } else {
                breaks::tail(result.last / width)
            };
            let cost = result.quality.penalty
                + tail
                + f64::from(delta).powi(2) * 0.006
                + if shorter {
                    if near { -1. } else { -0.55 }
                } else if longer {
                    1.5
                } else {
                    0.
                };
            // Hysteresis depends on the natural layout, never edit history.
            // A locally second-best wrap can still remove a bad page break.
            if shorter && delta >= -limits.tracking && !result.quality.conflict {
                let loss = result.quality.penalty + tail + f64::from(delta).powi(2) * 0.006
                    - self.tail_cost();
                if loss <= 0.8 && alternative.is_none_or(|a: rhythm::Alternative| loss < a.loss) {
                    alternative = Some(rhythm::Alternative {
                        tracking: base + delta,
                        loss,
                    });
                }
            }
            let improves = cost < best && cost + margin < self.tail_cost();
            decision!(
                "  {method} delta={delta} lines={} tail={:.3} cost={cost:.3} new_best={improves}",
                result.count,
                result.last / width
            );
            if improves {
                best = cost;
                compact = shorter.then_some(base + delta);
            }
            if !shorter && cost < normal_cost && cost + margin < self.tail_cost() {
                normal_cost = cost;
                normal = Some(match variant {
                    Some(value) => Spacing::Breaks(value),
                    None => Spacing::Rewrap(base + delta),
                });
            }
        };
        setter.with_trials(req, |trials| {
            if rebalance {
                for n in self.lines..=self.lines + usize::from(self.quality.conflict && !near) {
                    if let Some(variant) = trials.variant(n) {
                        consider(variant.measure, 0, Some(variant));
                    }
                }
            }
            for amount in 1..=max.min(base - PageLayout::BODY_TRACKING.start()) {
                consider(trials.tracking(base - amount), -amount, None);
            }
            if rebalance {
                for amount in 1..=limits.expansion.min(PageLayout::BODY_TRACKING.end() - base) {
                    consider(trials.tracking(base + amount), amount, None);
                }
            }
        });
        (compact, normal, alternative)
    }

    fn short_end(&self, fraction: f64) -> bool {
        self.lines >= 2 && self.last <= fraction * self.width
    }
}

#[derive(Default)]
pub(super) struct Trace(Vec<Placement>);

impl Trace {
    pub(super) fn len(&self) -> usize {
        self.0.len()
    }

    pub(super) fn section(&self, first: usize) -> Self {
        Self(self.0[first..].to_vec())
    }

    pub(super) fn append_section(
        &mut self,
        other: &Self,
        from: (usize, usize),
        to: (usize, usize),
    ) {
        self.0.extend(other.0.iter().copied().map(|mut row| {
            row.index = row.index - from.0 + to.0;
            row.page = row.page - from.1 + to.1;
            row.metrics.first_page = row.metrics.first_page - from.1 + to.1;
            row
        }));
    }
}

fn adjustable(block: &Block) -> bool {
    block.tracking.is_some_and(|t| t.value.is_none())
        && matches!(block.kind, BlockKind::Text)
        && block.spans.len() <= 48
        && block.spans.iter().map(|s| s.text.len()).sum::<usize>() <= 16384
        && block.spans.iter().all(|s| {
            s.footnote.is_none()
                && s.math.is_none()
                && !s.code
                && s.image.is_none()
                && s.script == 0
                && !s.text.bytes().any(|b| matches!(b, b'\r' | b'\n' | b'\t'))
        })
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct LineFill {
    pub limit: i16,
    pub extra: i16,
}

impl LineFill {
    pub(super) fn new(settings: &Settings, block: &Block) -> Option<Self> {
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
                .any(|s| s.link.is_some() || !s.tokens.is_empty())
        {
            return None;
        }
        // Filling may ease a user's negative document tracking, but must
        // never turn a request for tighter type into widely spaced type.
        let base = layout.body_spacing();
        let max = if base < 0 {
            0
        } else {
            *crate::document::PageLayout::BODY_TRACKING.end()
        };
        Some(Self {
            extra,
            limit: (base + extra).min(max),
        })
    }
}

const TAIL_BAND: f64 = 0.04;

// Higher levels can also rescue longer tails. Keep the checks for regressions.
// Tracking is relative to the document value in 1/1000 em.
struct Limits {
    tracking: i16,
    joint_tracking: i16,
    expansion: i16,
    factor: f64,
    short_line: f64,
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
        let (extra, factor, short_line) = match step {
            -2 => (0, 0., 0.),
            -1 => (-1, 0.5, 0.15),
            0 => (2, 1., 0.20),
            1 => (4, 2., 0.25),
            _ => (7, 3., 0.30),
        };
        Self {
            tracking: base + extra,
            joint_tracking: joint + extra,
            expansion: 2 + extra,
            factor,
            short_line,
        }
    }
}

impl Trace {
    pub(super) fn record(&mut self, c: &Composer<'_>, start: Start, index: usize, block: &Block) {
        let end = c.flow_index();
        let moved = end != start.flow && !matches!(block.kind, BlockKind::PageBreak);
        let mut placement = Placement {
            metrics: rhythm::Metrics::default(),
            quality: Default::default(),
            index,
            page: end.0,
            width: start.width,
            lines: 0,
            last: 0.,
            hyphens: 0,
            split: false,
            column_split: false,
            gap: moved.then_some(start.remaining.max(0.)),
            shortfall: c.shortfall,
        };
        let measure = adjustable(block);
        let mut measured: Vec<&Line> = Vec::new();
        let mut prior_flow = None;
        let mut divided_at_break = false;
        let figure = block.spans.first().is_some_and(|s| s.image.is_some());
        // Count lines for structural hints independently of eligibility for
        // tracking. A locked or code paragraph may still be a long explanation.
        if measure || moved || figure || matches!(block.kind, BlockKind::Code | BlockKind::Text) {
            for (n, page) in c.pages[start.flow.0 - 1..].iter().enumerate() {
                for mark in page.0.iter().skip(if n == 0 { start.marks } else { 0 }) {
                    match mark {
                        Mark::Image { h, .. } => placement.metrics.image += h,
                        Mark::Text { .. } => placement.metrics.text_lines += 1,
                        _ => {}
                    }
                    if let Mark::Text {
                        line,
                        ink: Ink::Body | Ink::Accent,
                        x,
                        ..
                    } = mark
                    {
                        if measure {
                            let flow =
                                (n, c.columns.width.is_some() && *x > c.geometry.width * 0.5);
                            divided_at_break |= prior_flow != Some(flow)
                                && measured.last().is_some_and(|l| l.ends_with_hyphen());
                            prior_flow = Some(flow);
                            if n == 0 {
                                placement.metrics.first_lines += 1;
                            }
                            measured.push(line);
                            placement.lines += 1;
                            placement.last = line.width;
                            placement.hyphens += usize::from(line.ends_with_hyphen());
                        }
                        if moved && n == 0 && (end.0 > start.flow.0 || *x < c.geometry.width * 0.5)
                        {
                            placement.split = true;
                            placement.column_split = end.0 == start.flow.0;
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
        placement
            .metrics
            .record(c, &start, block, &measured, placement.split, moved);
        if measured.len() >= 2 {
            let text = breaks::text_of(&block.spans);
            placement.quality = breaks::Quality::assess(measured.into_iter(), start.width, &text);
            if divided_at_break {
                placement.quality.penalty += 2.;
                placement.quality.conflict = true;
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
        alternatives: &mut HashMap<usize, rhythm::Alternative>,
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
            if c.tuning.shortened.contains_key(&key)
                || initial.index != row.index
                || initial.lines != row.lines
                || !(2..=48).contains(&row.lines)
                || initial.last > row.width * 0.38 && !initial.quality.conflict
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
            let short = initial.short_end(limits.short_line + TAIL_BAND);
            if !short && !near_break && !initial.quality.conflict {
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
            // As paragraphs grow, narrow the tracking search before falling
            // back to native shaping. DP still considers the whole paragraph.
            let budget = (row.lines / 8)
                .max(b.spans.len() / 12)
                .max(b.spans.iter().map(|s| s.text.len()).sum::<usize>() / 4096);
            let max = max.min(match budget {
                0..=2 => max,
                3 => 4,
                4 => 2,
                _ => 1,
            });
            let rebalance = (short || row.quality.conflict)
                && c.tuning.tracking(b).is_none()
                && !c.tuning.variants.contains_key(&key);
            let req = breaks::Request {
                spans: &b.spans,
                face: c.body_face,
                size: c.body_size,
                width: row.width,
                indent,
                base,
                fill: LineFill::new(c.settings, b),
            };
            let (compact, normal, alternative) =
                row.choose_spacing(&mut c.typesetter, req, limits, max, rebalance, near_break);
            if let Some(alternative) = alternative {
                alternatives.insert(row.index, alternative);
            }
            if let Some(value) = compact {
                if let Some((heading, missing)) = joint
                    && missing > 0.
                    && (layout.balance() <= 0
                        || !self.fit_heading(heading, c, blocks, missing, &mut plan, limits))
                    && base - value > limits.tracking
                {
                    plan.restore(key, normal);
                    continue;
                }
                plan.shortened.insert(key, normal);
                plan.tracking.insert(key, value);
            } else if normal.is_some() {
                plan.restore(key, normal);
            }
        }
        plan
    }

    // The ordinary column balancer handles the end of a band. On a
    // continuing page, shortening an already split paragraph can leave
    // room on the left that the protected final lines cannot use. Restore
    // its best alternative before giving up improvements on other pages.
    fn restore_columns(
        &self,
        before: &Paper,
        after: &Paper,
        blocks: &[Block],
        line: f64,
        extra: &mut Plan,
    ) -> bool {
        let mut retry = false;
        for row in self
            .0
            .iter()
            .filter(|r| r.column_split && r.page < before.page_count())
        {
            let key = std::ptr::from_ref(&blocks[row.index]);
            if !extra.shortened.contains_key(&key) {
                continue;
            }
            let old = &before.pages[row.page - 1];
            let new = &after.pages[row.page - 1];
            if old.2 || new.2 || !new.3.worse_columns(&old.3, line) {
                continue;
            }
            if let Some(fallback) = extra.shortened.remove(&key) {
                decision!(
                    "  block={} page={} rejected=column-gap",
                    row.index,
                    row.page
                );
                extra.restore(key, fallback);
                retry = true;
            }
        }
        retry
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
            || c.gaps.heading != 1.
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
            && c.gaps.paragraph == 1.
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
        if c.settings.layout.paragraph_gap.is_some() || c.gaps.paragraph != 1. || !adjustable(block)
        {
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
            for (offset, next) in self.0[i..]
                .iter()
                .take(endings::MAX_ENDING_PARAGRAPHS)
                .enumerate()
            {
                if next.index != row.index + offset
                    || !(1..=ParagraphBreaks::BODY.keep_lines).contains(&next.lines)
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
                    changed |= plan.variants.remove(&key).is_some();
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
        let split_cost = rhythm::split_base(balance);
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
            if !a.permits_reflow(b, balance) || b.page - previous.1 > a.page - previous.0 {
                decision!(
                    "  rejected block={} page={}->{} split={}->{} quality={:.3}->{:.3} hyphens={}->{}",
                    b.index,
                    a.page,
                    b.page,
                    a.split,
                    b.split,
                    a.tail_cost(),
                    b.tail_cost(),
                    a.hyphens,
                    b.hyphens
                );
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
        let accept = new_worst <= (old_worst + line).max(free_lines * line)
            && new_gaps <= old_gaps + 1.
            && (gain > 0.01 || old_gaps - new_gaps > 4.)
            && gain + (old_gaps - new_gaps) * 0.1 > 0.01;
        decision!(
            "  accepted={accept} gain={gain:.3} gaps={old_gaps:.3}->{new_gaps:.3} worst={old_worst:.2}->{new_worst:.2}"
        );
        accept
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn column_retry_accounts_for_notes_and_keeps_other_paragraphs() {
        let settings = Settings::default();
        let paper = |left, notes| {
            let mut c = Composer::new(&settings, None, None);
            c.start_page();
            let mut p = c.finish_document(String::new(), &[], GeneratedPages::default(), "", "");
            p.pages[0].3 = Coverage([
                Flow {
                    end: left,
                    notes,
                    ..Default::default()
                },
                Flow {
                    end: 650.,
                    ..Default::default()
                },
            ]);
            p
        };
        let before = paper(642., 0.);
        let blocks = crate::markdown::parse("First.\n\nSecond.", None);
        let mut trace = Trace(vec![Placement {
            metrics: Default::default(),
            quality: Default::default(),
            index: 0,
            page: 1,
            width: 200.,
            lines: 10,
            last: 75.,
            hyphens: 0,
            split: true,
            column_split: false,
            gap: None,
            shortfall: None,
        }]);
        let mut extra = Plan::default();
        extra.tracking.insert(&blocks[0], -4);
        extra.tracking.insert(&blocks[1], -3);
        extra.shortened.insert(&blocks[0], Some(Spacing::Rewrap(2)));
        let trial = paper(616., 0.);
        // A paragraph crossing a physical page is handled separately.
        assert!(!trace.restore_columns(&before, &trial, &blocks, 17., &mut extra));
        trace.0[0].column_split = true;
        for ok in [paper(0., 0.), paper(630., 0.), paper(616., 26.)] {
            assert!(!trace.restore_columns(&before, &ok, &blocks, 17., &mut extra));
        }
        assert!(trace.restore_columns(&before, &trial, &blocks, 17., &mut extra));
        assert_eq!(extra.tracking(&blocks[0]), Some(2));
        assert_eq!(extra.tracking(&blocks[1]), Some(-3));
        assert!(!trace.restore_columns(&before, &trial, &blocks, 17., &mut extra));
    }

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
                            metrics: Default::default(),
                            quality: Default::default(),
                            index,
                            page,
                            width: 300.,
                            lines: 4,
                            last: 100.,
                            hyphens: 0,
                            split: false,
                            column_split: false,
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
                    metrics: Default::default(),
                    quality: Default::default(),
                    index: 0,
                    page: 1,
                    width: 300.,
                    lines: 3,
                    last: 20.,
                    hyphens: 0,
                    split: false,
                    column_split: false,
                    gap: None,
                    shortfall: None,
                },
                Placement {
                    metrics: Default::default(),
                    quality: Default::default(),
                    index: 1,
                    page: 2,
                    width: 300.,
                    lines: 5,
                    last: 105.,
                    hyphens: 0,
                    split,
                    column_split: false,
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
        // Even a saved page cannot justify a worse short ending or an
        // unnecessary new hyphen in the following paragraph.
        let following = trial.0[1];
        trial.0[1].last = 60.;
        assert!(!base.accepts(&trial, true, 15., 2));
        trial.0[1] = following;
        trial.0[1].hyphens = 1;
        assert!(!base.accepts(&trial, true, 15., 2));
        trial.0[1] = following;
        trial.0[1].split = true;
        assert!(!base.accepts(&trial, false, 15., 0));
        assert!(base.accepts(&trial, false, 15., 2));
        assert!(!base.accepts(&trial, true, 15., -2));
        trial.0[1].split = false;
        trial.0[1].gap = Some(120.);
        assert!(!base.accepts(&trial, false, 15., 0));
    }
}
