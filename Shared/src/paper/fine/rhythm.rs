//! Page planning runs after the normal compositor has measured actual content.
//! Every winning path is replayed through the original compositor before use.
use super::*;
use ark_core::composition::{Cache, MAX_PIECES, Piece, Rules};
use relations::Relation;

#[derive(Default, Clone, Copy)]
pub(super) struct Metrics {
    first_page: usize,
    pub(super) first_lines: usize,
    pub(super) text_lines: usize,
    offset: f64,
    height: f64,
    pub(super) image: f64,
    uniform: bool,
}

impl Metrics {
    pub(super) fn record(
        &mut self,
        c: &Composer<'_>,
        start: &Start,
        block: &Block,
        measured: &[&Line],
        split: bool,
        moved: bool,
    ) {
        self.first_page = if split { start.flow.0 } else { c.pages.len() };
        self.offset = if moved && !split {
            0.
        } else {
            start.y - c.flow_top()
        };
        let leading = c.prose_metrics(block).2;
        self.uniform = !measured.is_empty()
            && measured
                .iter()
                .all(|l| (line_height(leading, l) - leading).abs() < 0.001);
        self.height = if split && self.uniform {
            measured.len() as f64 * leading + c.prose_gap(block)
        } else {
            c.y - c.flow_top() - self.offset
                + (c.note_height - if moved { 0. } else { start.notes }).max(0.)
        };
    }
}

#[derive(Default, Clone, Copy)]
pub(super) struct Adjustment {
    turn: bool,
    line: Option<usize>,
    leading: f64,
    pad: f64,
    image: f64,
}

impl Plan {
    fn correction(&self, block: &Block) -> Adjustment {
        if self.vertical.is_empty() {
            return Adjustment::default();
        }
        self.vertical
            .get(&std::ptr::from_ref(block))
            .copied()
            .unwrap_or_default()
    }
    pub(in crate::paper) fn turn_before(&self, block: &Block) -> bool {
        self.correction(block).turn
    }
    pub(in crate::paper) fn break_line(&self, block: &Block) -> Option<usize> {
        self.correction(block).line
    }
    pub(in crate::paper) fn leading_scale(&self, block: &Block) -> f64 {
        1. + self.correction(block).leading
    }
    pub(in crate::paper) fn figure_gap(&self, block: &Block) -> f64 {
        1. - self.correction(block).pad
    }
    pub(in crate::paper) fn image_scale(&self, block: &Block) -> f64 {
        1. - self.correction(block).image
    }
}

#[derive(Clone, Copy)]
pub(super) struct Alternative {
    pub(super) tracking: i16,
    pub(super) loss: f64,
}

pub(super) struct Proposal {
    pub(super) plan: Plan,
    pub(super) strain: f64,
}

#[derive(Clone, Copy, Default)]
struct Elastic {
    gap: f64,
    leading: f64,
    pad: f64,
    image: f64,
}

impl Elastic {
    fn limits(c: &Composer<'_>) -> Self {
        let layout = &c.settings.layout;
        let (gap, leading, pad, image) = match layout.fine_tuning_step() {
            -2 => return Self::default(),
            -1 => (0.015, 0., 0.02, 0.),
            0 => (0.03, 0.005, 0.05, 0.01),
            1 => (0.06, 0.01, 0.08, 0.03),
            _ => (0.09, 0.015, 0.12, 0.05),
        };
        Self {
            gap,
            leading,
            pad,
            image,
        }
    }

    fn for_block(self, c: &Composer<'_>, block: &Block, row: &Placement) -> Self {
        let mut allowed = Self::default();
        let layout = &c.settings.layout;
        if block.tracking.is_some_and(|t| t.value.is_some()) {
            return allowed;
        }
        if adjustable(block) {
            if layout.paragraph_gap.is_none()
                && c.gaps.paragraph == 1.
                && c.tuning.gap_scale(block) == 1.
            {
                allowed.gap = self.gap;
            }
            if layout.leading_percent.is_none() && row.lines >= 3 && row.metrics.uniform {
                allowed.leading = self.leading;
            }
        } else if matches!(block.kind, BlockKind::Heading(_))
            // A custom paragraph gap also sets the rhythm before headings.
            // Leave its separate, explicit maximum-fill trial to select_fill.
            && layout.paragraph_gap.is_none()
            && block.tracking.is_some()
            && c.gaps.heading == 1.
            && c.tuning.gap_scale(block) == 1.
        {
            allowed.gap = self.gap * 4. / 3.;
        } else if let [image] = block.spans.as_slice()
            && image.image.is_some()
            && row.metrics.image > 0.
            && !block.item
            && block.quote_depth == 0
        {
            allowed.pad = self.pad;
            if image.image_width.is_none() {
                allowed.image = self.image;
            }
        }
        allowed
    }
}

pub(super) fn gap_weight(settings: &Settings) -> f64 {
    0.18 * settings
        .style_id()
        .pagination(settings.layout.balance())
        .gap
        .sqrt()
}

fn rules(c: &Composer<'_>, last: bool) -> Rules {
    let weights = c
        .settings
        .style_id()
        .pagination(c.settings.layout.balance());
    Rules {
        height: c.geometry.bottom - c.geometry.top,
        line: c.body_line,
        gap_weight: gap_weight(c.settings),
        end_weight: weights.ending,
        final_page: last,
        max_space: (c.body_line * 0.25).min(4.) * Limits::new(c.settings).factor,
    }
}

fn separation(c: &Composer<'_>, weight: u8) -> f64 {
    let weights = c
        .settings
        .style_id()
        .pagination(c.settings.layout.balance());
    10. * weights.continuation * (f64::from(weight) / 100.).powi(2)
}

pub(super) fn split_base(balance: i16) -> f64 {
    match balance {
        -2 => 12.,
        -1 => 8.,
        0 => 4.,
        1 => 2.,
        _ => 1.,
    }
}

struct Address {
    row: usize,
    line: usize,
    limits: Elastic,
}

struct Section<'a> {
    rows: &'a [Placement],
    pieces: Vec<Piece>,
    address: Vec<Address>,
}

impl<'a> Section<'a> {
    fn measure(
        c: &Composer<'_>,
        blocks: &[Block],
        rows: &'a [Placement],
        relations: &'a [Relation],
        alternatives: &HashMap<usize, Alternative>,
    ) -> Option<Self> {
        let mut pieces = Vec::with_capacity(rows.len());
        let mut address = Vec::with_capacity(rows.len());
        let budget = Elastic::limits(c);
        let mut trailing = 0.;
        let mut flexible = 0.;
        for (i, row) in rows.iter().enumerate() {
            let b = &blocks[row.index];
            let m = row.metrics;
            let limits = budget.for_block(c, b, row);
            let (before, after) = match b.kind {
                BlockKind::Heading(level) => {
                    let h = c.heading_metrics(b, level);
                    ((h.before - trailing).max(0.), h.after)
                }
                BlockKind::Text if m.image > 0. => (
                    0.,
                    if Block::has_figure_text(b, blocks.get(row.index + 1)) {
                        0.
                    } else {
                        6.
                    },
                ),
                BlockKind::Text if b.alert.is_none() => (0., c.prose_gap(b)),
                _ => (0., 0.),
            };
            let mut height = m.height - after;
            if m.offset > 0. {
                height -= before;
            }
            if height <= 0. || !height.is_finite() {
                return None;
            }
            let join = trailing + before;
            // Heading space overlaps the previous paragraph gap. Only the
            // larger amount is visible, so never borrow from both.
            let flex = if before > 0. {
                join * limits.gap
            } else {
                flexible
            };
            let shorter = alternatives.get(&row.index).filter(|_| {
                m.uniform
                    && row.lines >= 2
                    && c.tuning.tracking(b).is_none()
                    && c.tuning.variant(b).is_none()
            });
            // Represent legal paragraph cuts as indivisible first/last
            // groups. A short alternative is always a whole paragraph.
            let (keep, edge) = match c.settings.layout.balance() {
                -2 => (20, 4),
                -1 => (6, 3),
                _ => (3, 2),
            };
            let split = m.uniform
                && row.lines > keep
                && row.lines <= 48
                && row.hyphens == 0
                && shorter.is_none()
                && (height - row.lines as f64 * c.body_line).abs() < 0.01;
            let mut line = 0;
            loop {
                let count = if split && row.lines - line > edge {
                    if line == 0 { edge } else { 1 }
                } else {
                    row.lines - line
                };
                let last = line + count == row.lines;
                let cost = if last {
                    relations.get(i + 1).map_or(Some(0.), |next| {
                        (next.before < 100).then(|| separation(c, next.before))
                    })
                } else {
                    Some(
                        split_base(c.settings.layout.balance())
                            + separation(c, relations[i].inside),
                    )
                };
                let mut piece = Piece {
                    height: if split {
                        count as f64 * c.body_line
                    } else {
                        height
                    },
                    cut: cost,
                    leading: count as f64 * c.body_line * limits.leading,
                    ..Piece::default()
                };
                if line == 0 {
                    if i == 0 {
                        piece.height += m.offset;
                    }
                    piece.join = join;
                    piece.flexible_join = flex;
                    piece.internal_space = limits.pad * 5.;
                    piece.image = limits.image * m.image;
                    piece.shorter = shorter.map(|a| (c.body_line, 0.45 + a.loss.max(0.)));
                }
                if pieces.len() == MAX_PIECES {
                    return None;
                }
                pieces.push(piece);
                address.push(Address {
                    row: i,
                    line,
                    limits,
                });
                if last {
                    break;
                }
                line += count;
            }
            trailing = after;
            flexible = after * if m.image > 0. { limits.pad } else { limits.gap };
        }
        Some(Self {
            rows,
            pieces,
            address,
        })
    }
}

impl Section<'_> {
    fn apply(
        &self,
        c: &Composer<'_>,
        blocks: &[Block],
        alternatives: &HashMap<usize, Alternative>,
        rules: Rules,
        proposal: &mut Proposal,
    ) -> bool {
        let solution = if let Some(cache) = &c.typesetter.paragraphs {
            cache.borrow_mut().pages.search(&self.pieces, rules)
        } else {
            Cache::default().search(&self.pieces, rules)
        };
        let Some(solution) = solution else {
            return false;
        };
        let pages = self.rows.last().unwrap().page - self.rows[0].metrics.first_page + 1;
        if solution.pages.len() > pages {
            return false;
        }
        let mut at = 0;
        let changed = solution.pages.iter().enumerate().any(|(p, page)| {
            let address = &self.address[at];
            at += page.count;
            let row = &self.rows[address.row];
            page.shorter.is_some()
                || page.pressure.abs() > 0.15
                || solution.leading != 0.
                || (p > 0
                    && if address.line == 0 {
                        row.metrics.first_page != self.rows[0].metrics.first_page + p
                    } else {
                        !row.split || address.line != row.metrics.first_lines
                    })
        });
        if !changed && solution.pages.len() == pages {
            return false;
        }
        decision!(
            "section start={} pages={}->{} estimate={:.2} leading={}",
            self.rows[0].index,
            pages,
            solution.pages.len(),
            solution.cost,
            solution.leading
        );
        let plan = &mut proposal.plan;
        at = 0;
        for page in solution.pages {
            let range = at..at + page.count;
            proposal.strain += page.strain(solution.leading);
            for (offset, address) in self.address[range.clone()].iter().enumerate() {
                let row = &self.rows[address.row];
                let b = &blocks[row.index];
                let key = std::ptr::from_ref(b);
                let limits = address.limits;
                let mut change = plan.correction(b);
                if at > 0 && offset == 0 {
                    if address.line == 0 {
                        change.turn = true;
                    } else {
                        change.line = Some(address.line);
                    }
                }
                change.leading = limits.leading * solution.leading;
                change.pad = limits.pad * page.pressure;
                change.image = limits.image * page.image;
                if change.turn
                    || change.line.is_some()
                    || change.leading != 0.
                    || change.pad != 0.
                    || change.image != 0.
                {
                    plan.vertical.insert(key, change);
                }
                if limits.gap > 0.
                    && page.pressure != 0.
                    && (offset + 1 < page.count || matches!(b.kind, BlockKind::Heading(_)))
                {
                    plan.gaps.insert(key, 1. - limits.gap * page.pressure);
                }
                if page.shorter == Some(offset) {
                    let alternative = alternatives[&row.index];
                    plan.tracking.insert(key, alternative.tracking);
                    proposal.strain += 0.45;
                }
            }
            at = range.end;
        }
        true
    }
}

fn barrier(row: &Placement, b: &Block) -> bool {
    b.sheet.is_some()
        || b.bar.is_some()
        || matches!(b.kind, BlockKind::PageBreak | BlockKind::Footnote(_))
        || row.metrics.height <= 0.
        || row.split && (!row.metrics.uniform || row.lines > 48)
}

impl Trace {
    pub(super) fn plan_pages(
        &self,
        c: &Composer<'_>,
        blocks: &[Block],
        paper: &Paper,
        alternatives: &HashMap<usize, Alternative>,
    ) -> Option<Proposal> {
        if c.columns.width.is_some() || paper.page_count() < 2 || self.0.len() < 2 {
            return None;
        }
        let rows = &self.0;
        let mut proposal = None;
        let mut changed = false;
        let mut i = 0;
        while i < rows.len() {
            if barrier(&rows[i], &blocks[rows[i].index]) {
                i += 1;
                continue;
            }
            let start = i;
            i += 1;
            while i < rows.len() {
                let b = &blocks[rows[i].index];
                let prev = &rows[i - 1];
                if barrier(&rows[i], b)
                    || c.forced_chapter(b)
                    || (prev.page < rows[i].metrics.first_page && paper.pages[prev.page - 1].2)
                    || blocks[prev.index + 1..rows[i].index].iter().any(|v| {
                        matches!(
                            v.kind,
                            BlockKind::Contents { .. } | BlockKind::Title(_) | BlockKind::PageBreak
                        )
                    })
                {
                    break;
                }
                i += 1;
            }
            let part = &rows[start..i];
            if part.len() > MAX_PIECES || part[0].metrics.first_page == part.last().unwrap().page {
                continue;
            }
            let relations = relations::classify(blocks, part, c.settings.layout.balance());
            // Preserve a sound native flow. A normal 2+2 paragraph split or
            // a small gap before a heading alone is not a reason to replan.
            let pressure = part.iter().zip(&relations).any(|(r, rel)| {
                (r.split && rel.inside > 35)
                    || r.gap.is_some_and(|g| {
                        rel.before > 10 || g > 4. * c.body_line || r.metrics.image > 0.
                    })
            });
            let recoverable = !c.settings.layout.disable_fine_tuning
                && part.iter().any(|r| {
                    r.metrics.image > 0.
                        || (r.lines >= 6 && r.metrics.uniform && (r.gap.is_some() || r.split))
                        || (r.shortfall.is_some() && alternatives.contains_key(&r.index))
                });
            if !(pressure || recoverable) {
                continue;
            }
            let section_rules = rules(c, part.last().unwrap().page == paper.page_count());
            if let Some(section) = Section::measure(c, blocks, part, &relations, alternatives) {
                let plan = proposal.get_or_insert_with(|| Proposal {
                    plan: (*c.tuning).clone(),
                    strain: 0.,
                });
                changed |= section.apply(c, blocks, alternatives, section_rules, plan);
            }
        }
        proposal.filter(|_| changed)
    }

    pub(super) fn connection_cost(&self, c: &Composer<'_>, blocks: &[Block], paper: &Paper) -> f64 {
        if paper.page_count() < 2 || c.columns.width.is_some() {
            return 0.;
        }
        let relations = relations::classify(blocks, &self.0, c.settings.layout.balance());
        self.separations(c, &relations, paper)
    }

    fn measured_cost(&self, c: &Composer<'_>, relations: &[Relation], paper: &Paper) -> f64 {
        let mut cost = 0.;
        for (i, page) in paper.pages.iter().enumerate() {
            if page.1.is_some()
                || i < paper.generated_pages.cover_count
                || paper
                    .generated_pages
                    .titles
                    .iter()
                    .any(|(range, _)| range.contains(&i))
            {
                continue;
            }
            let end = i + 1 == paper.page_count();
            let flow = &page.3.0[0];
            let weights = rules(c, end);
            cost += weights.page_cost(flow.end + flow.notes, end || page.2)
                + weights.gap_weight * flow.holes / c.body_line.powi(2);
        }
        cost + self.separations(c, relations, paper)
            + self
                .0
                .iter()
                .map(|row| {
                    row.tail_cost()
                        + if row.split {
                            split_base(c.settings.layout.balance())
                        } else {
                            0.
                        }
                })
                .sum::<f64>()
    }

    fn separations(&self, c: &Composer<'_>, relations: &[Relation], paper: &Paper) -> f64 {
        let mut cost = 0.;
        for (i, (row, rel)) in self.0.iter().zip(relations).enumerate() {
            if row.split {
                cost += separation(c, rel.inside);
            }
            if i > 0
                && self.0[i - 1].page < row.metrics.first_page
                && !paper.pages[self.0[i - 1].page - 1].2
            {
                cost += separation(c, rel.before);
            }
        }
        cost
    }

    pub(super) fn better_pages(
        &self,
        c: &Composer<'_>,
        blocks: &[Block],
        papers: (&Paper, &Paper),
        trial: &Trace,
        strain: f64,
    ) -> bool {
        let (old, new) = papers;
        if new.page_count() > old.page_count() || self.0.len() != trial.0.len() {
            return false;
        }
        let balance = c.settings.layout.balance();
        let relations = relations::classify(blocks, &self.0, balance);
        for (i, (a, b)) in self.0.iter().zip(&trial.0).enumerate() {
            if a.index != b.index
                || !a.permits_hyphens(b.hyphens, b.quality)
                || (b.quality.conflict && !a.quality.conflict)
                || (b.short_end(0.30) && b.tail_cost() > a.tail_cost() + 0.01)
                || (balance < 0 && b.split && !a.split)
                || (i > 0
                    && relations[i].before == 100
                    && self.0[i - 1].page == a.metrics.first_page
                    && trial.0[i - 1].page < b.metrics.first_page)
            {
                return false;
            }
        }
        let baseline = self.measured_cost(c, &relations, old);
        let actual = trial.measured_cost(c, &relations, new) + strain;
        decision!("global cost={baseline:.3}->{actual:.3} strain={strain:.3}");
        actual + 0.05 < baseline
    }
}
