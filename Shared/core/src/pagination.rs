//! Measured in paper points, independent of fonts and the drawing backend.

/// Relative cost of unused space, a continued group and a sparse ending.
/// Unit weights retain the baseline page model.
#[derive(Clone, Copy)]
pub struct Weights {
    pub gap: f64,
    pub continuation: f64,
    pub ending: f64,
}

impl Default for Weights {
    fn default() -> Self {
        Self {
            gap: 1.0,
            continuation: 1.0,
            ending: 1.0,
        }
    }
}

impl Weights {
    /// Keep the requested preference for a fuller penultimate page but
    /// moderate its cost when the next page is the end of the document.
    pub fn at_document_end(mut self, standard: Self) -> Self {
        if self.gap > standard.gap {
            self.gap = (self.gap * standard.gap).sqrt();
        }
        self
    }
}

/// Use the same edge protection for lookahead and actual placement.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Groups {
    Standard,
    Fuller,
    Fullest,
}

impl Groups {
    pub fn for_balance(balance: i16) -> Self {
        match balance {
            1 => Self::Fuller,
            2 => Self::Fullest,
            _ => Self::Standard,
        }
    }

    fn edge(self) -> usize {
        if self == Self::Fullest { 2 } else { 3 }
    }

    /// A voluntary split must leave a substantial group on both pages.
    pub fn permits_split(self, before: usize, after: usize) -> bool {
        before.min(after) >= self.edge()
    }
}

/// A lead-in already placed or measured consumes space on both alternatives.
/// Only the current flow loses space to earlier, unrelated content.
#[derive(Clone, Copy)]
pub struct Space {
    pub weights: Weights,
    pub groups: Groups,
    pub page: f64,
    pub capacity: f64,
    pub available: f64,
}

impl Space {
    /// Minimum desired fraction of an ending page. A later section can
    /// still occupy the space after a section ending.
    pub fn ending_target(document_end: bool) -> f64 {
        if document_end { 1.0 / 3.0 } else { 1.0 / 6.0 }
    }

    /// Extra cost for an unforced last page below one sixth of a page.
    /// The fourth power starts with zero slope and curvature at that boundary.
    pub fn sparse_tail(fraction: f64) -> f64 {
        let limit = Self::ending_target(false);
        0.30 * (1. - fraction / limit).max(0.).powi(4)
    }

    pub fn after(self, height: f64) -> Self {
        Self {
            capacity: self.capacity - height,
            available: self.available - height,
            ..self
        }
    }

    /// At a paragraph boundary near the end, compare the space left here
    /// with the shortfall on a sparse final page. Only consider a break when
    /// the last page is unavoidable and the entire remainder fits there.
    pub fn move_ending(self, first: f64, total: f64, document_end: bool) -> bool {
        if total <= self.available || total > self.capacity || first > self.available {
            return false;
        }
        let target = Self::ending_target(document_end);
        let cost = |used: f64| {
            let gap = (self.available - used) / self.page;
            let remaining = (total - used) / self.page;
            let mut tail = (target - remaining).max(0.).powi(2);
            if document_end {
                tail += Self::sparse_tail(remaining);
            }
            self.weights.gap * gap.powi(2) + self.weights.ending * tail
        };
        // Costs are convex as more paragraphs stay here.
        cost(0.0) < cost(first)
    }

    /// Compare moving an intact group with breaking between complete entries.
    /// Use squared fractions of a page so the trade-off scales with the paper.
    pub fn prefers_split(self, heights: &[f64]) -> bool {
        let edge = self.groups.edge();
        if heights.len() < 2 * edge || self.available <= 0.0 || self.available >= self.capacity {
            return false;
        }
        let mut total = 0.0;
        let mut used = 0.0;
        for (i, &height) in heights.iter().enumerate() {
            total += height;
            if total > self.capacity {
                return false; // A split is already mandatory.
            }
            if total <= self.available && self.groups.permits_split(i + 1, heights.len() - i - 1) {
                used = total;
            }
        }
        if used == 0.0 || total <= self.available {
            return false;
        }
        let gap_if_moved = (self.available + self.page - self.capacity) / self.page;
        let gap_if_split = (self.available - used) / self.page;
        // A continuation should save roughly a quarter of a page even for a
        // long group. A half-page group needs a gap close to half a page.
        let separation = 0.28_f64.powi(2) + 0.55 * (1.0 - total / self.page).powi(2);
        // The normal continuation cost approaches half a page for short groups.
        // At the two fuller settings cap it relative to the group's own height,
        // so a small table can use a gap that is large enough for several rows.
        let fraction = total / self.page;
        let separation = match self.groups {
            Groups::Standard => separation,
            Groups::Fuller => separation.min((1.2 * fraction).powi(2)),
            Groups::Fullest => separation.min(fraction.powi(2)),
        };
        self.weights.continuation * separation
            < self.weights.gap * (gap_if_moved.powi(2) - gap_if_split.powi(2))
    }
}

impl Groups {
    /// Space to reserve before placing a list item or data row. The caller deducts
    /// the introduction and any repeated column header from a fresh page's capacity.
    /// A zero reservation leaves an oversized item to the line breaker.
    pub fn keep_height(self, remaining: &[f64], prior: usize, capacity: f64) -> f64 {
        self.measured_opening(remaining.iter().copied(), prior, capacity, false)
    }

    /// Measure only entries that can affect this break. Their note costs can
    /// depend on the current page. A parent also protects its first child.
    pub fn measured_opening(
        self,
        heights: impl ExactSizeIterator<Item = f64>,
        prior: usize,
        capacity: f64,
        keep_pair: bool,
    ) -> f64 {
        let count = heights.len();
        let whole = prior == 0 || count <= self.edge().min(prior);
        // Reduce the preferred opening symmetrically for short groups.
        let edge = if prior == 0 {
            self.edge().min(count / 2)
        } else {
            1
        };
        let protected = edge.max(if keep_pair { 2 } else { 1 });
        let mut total = 0.;
        let mut keep = 0.;
        for (i, height) in heights
            .take(if whole { count } else { protected })
            .enumerate()
        {
            total += height;
            if total > capacity {
                return keep;
            }
            if i < protected {
                keep = total;
            }
        }
        total
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_nested_opening_only_measures_the_entries_needed_for_this_break() {
        let groups = Groups::Standard;
        let mut measured = 0;
        let items = (0..1000).map(|_| {
            measured += 1;
            10.
        });
        assert_eq!(groups.measured_opening(items, 4, 50., true), 20.);
        assert_eq!(measured, 2);
        // The first child stays with its parent even in a three-item list,
        // unless the pair itself cannot fit on a page.
        let items = [10., 15., 10.];
        assert_eq!(
            groups.measured_opening(items.into_iter(), 0, 25., true),
            25.
        );
        assert_eq!(
            groups.measured_opening(items.into_iter(), 0, 24., true),
            10.
        );
    }

    #[test]
    fn split_candidates_and_reservations_protect_the_same_edges() {
        for balance in -2..=2 {
            let groups = Groups::for_balance(balance);
            let edge = if balance == 2 { 2 } else { 3 };
            let rows = [10.; 10];
            assert_eq!(groups.keep_height(&rows, 0, 90.), 10. * edge as f64);
            for before in 0..=rows.len() {
                let after = rows.len() - before;
                assert_eq!(
                    groups.permits_split(before, after),
                    before >= edge && after >= edge
                );
            }
        }
    }

    #[test]
    fn the_same_group_can_move_or_split_without_changing_scale() {
        for scale in [0.5, 1.0, 2.0] {
            let space = |left: f64| Space {
                weights: Weights::default(),
                groups: Groups::Standard,
                page: 100.0 * scale,
                capacity: 100.0 * scale,
                available: left * scale,
            };
            let items = [5.0 * scale; 14];
            assert!(!space(75.).prefers_split(&items)); // fits here
            assert!(space(55.).prefers_split(&items));
            assert!(!space(24.).prefers_split(&items));
            assert!(!space(29.).prefers_split(&items[..6]));
            assert!(!space(50.).prefers_split(&[
                21.0 * scale,
                21.0 * scale,
                10.0 * scale,
                10.0 * scale,
                10.0 * scale,
                10.0 * scale
            ]));
            assert!(space(58.).after(10.0 * scale).prefers_split(&items));
        }
    }

    #[test]
    fn fuller_pages_can_share_small_groups_without_isolating_an_entry() {
        let mut space = Space {
            page: 700.,
            capacity: 700.,
            available: 90.,
            weights: Weights::default(),
            groups: Groups::Standard,
        };
        let six = [16.; 6];
        let four = [25.; 4];
        assert!(!space.prefers_split(&six));
        space.groups = Groups::Fuller;
        space.weights.gap = 3.;
        assert!(space.prefers_split(&six));
        assert!(!space.prefers_split(&four));
        space.groups = Groups::Fullest;
        space.weights.gap = 8.;
        assert!(space.prefers_split(&four));
        assert_eq!(space.groups.keep_height(&six, 0, 80.), 32.);
        assert_eq!(space.groups.keep_height(&six[3..], 3, 700.), 16.);
        assert_eq!(space.groups.keep_height(&six[4..], 4, 700.), 32.);
        space.available = 49.;
        assert!(!space.prefers_split(&four));
        assert!(!space.prefers_split(&[20.; 3]));
    }

    #[test]
    fn avoid_sparse_final_pages_only_when_a_break_is_inevitable() {
        let space = Space {
            weights: Weights::default(),
            groups: Groups::Standard,
            page: 600.,
            capacity: 600.,
            available: 80.,
        };
        assert!(space.move_ending(20., 100., true));
        assert!(!space.move_ending(20., 100., false));
        assert!(!space.move_ending(20., 80., true));
        assert!(!space.move_ending(20., 240., true));
    }

    #[test]
    fn a_sparse_tail_matters_only_for_the_final_page() {
        let space = Space {
            weights: Weights {
                gap: 4.,
                ..Default::default()
            },
            groups: Groups::Fullest,
            page: 600.,
            capacity: 600.,
            available: 54.,
        };
        assert!(space.move_ending(36., 78., true));
        assert!(!space.move_ending(36., 78., false));
        assert_eq!(Space::sparse_tail(1. / 6.), 0.);
        assert_eq!(Space::sparse_tail(1. / 4.), 0.);
    }

    #[test]
    fn keep_whole_then_protect_both_edges_without_stranding_the_first_item() {
        assert_eq!(Groups::Standard.keep_height(&[10.; 8], 0, 80.), 80.);
        assert_eq!(Groups::Standard.keep_height(&[10.; 8], 0, 79.), 30.);
        assert_eq!(Groups::Standard.keep_height(&[10.; 5], 0, 49.), 20.);
        assert_eq!(Groups::Standard.keep_height(&[10.; 3], 1, 40.), 10.);
        assert_eq!(Groups::Standard.keep_height(&[10.; 3], 5, 40.), 30.);
        assert_eq!(Groups::Standard.keep_height(&[10.; 3], 5, 25.), 10.);
        assert_eq!(Groups::Standard.keep_height(&[60., 10.], 0, 50.), 0.);
    }
}
