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

/// A lead-in already placed or measured consumes space on both alternatives.
/// Only the current flow loses space to earlier, unrelated content.
#[derive(Clone, Copy)]
pub struct Space {
    pub weights: Weights,
    pub page: f64,
    pub capacity: f64,
    pub available: f64,
}

impl Space {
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
        // A following section can fill the rest of the next page.
        let target = if document_end { 1.0 / 3.0 } else { 1.0 / 6.0 };
        let cost = |used: f64| {
            let gap = (self.available - used) / self.page;
            let shortfall = (target - (total - used) / self.page).max(0.0);
            self.weights.gap * gap.powi(2) + self.weights.ending * shortfall.powi(2)
        };
        // Costs are convex as more paragraphs stay here.
        cost(0.0) < cost(first)
    }

    /// Compare moving an intact group with breaking between complete entries.
    /// Use squared fractions of a page so the trade-off scales with the paper.
    pub fn prefers_split(self, heights: &[f64]) -> bool {
        const EDGE: usize = 3;
        if heights.len() < 2 * EDGE || self.available <= 0.0 || self.available >= self.capacity {
            return false;
        }
        let mut total = 0.0;
        let mut used = 0.0;
        for (i, &height) in heights.iter().enumerate() {
            total += height;
            if total > self.capacity {
                return false; // A split is already mandatory.
            }
            if total <= self.available && (EDGE..=heights.len() - EDGE).contains(&(i + 1)) {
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
        self.weights.continuation * separation
            < self.weights.gap * (gap_if_moved.powi(2) - gap_if_split.powi(2))
    }
}

/// Space to reserve before placing a list item or data row. The caller deducts
/// the introduction and any repeated column header from a fresh page's capacity.
/// A zero reservation leaves an oversized item to the line breaker.
pub fn keep_height(remaining: &[f64], prior: usize, capacity: f64) -> f64 {
    let Some(&first) = remaining.first() else {
        return 0.0;
    };
    if prior == 0 {
        let mut whole = 0.0;
        for &height in remaining {
            whole += height;
            if whole > capacity {
                break;
            }
        }
        if whole <= capacity {
            return whole;
        }
        // Aim for three on either side, reducing symmetrically for short groups.
        for count in (2..=3.min(remaining.len() / 2)).rev() {
            let opening = remaining[..count].iter().sum::<f64>();
            if opening <= capacity {
                return opening;
            }
        }
    } else if remaining.len() <= 3 && remaining.len() <= prior {
        let tail = remaining.iter().sum::<f64>();
        if tail <= capacity {
            return tail;
        }
    }
    if first <= capacity { first } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_group_can_move_or_split_without_changing_scale() {
        for scale in [0.5, 1.0, 2.0] {
            let space = |left: f64| Space {
                weights: Weights::default(),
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
    fn avoid_sparse_final_pages_only_when_a_break_is_inevitable() {
        let space = Space {
            weights: Weights::default(),
            page: 600.,
            capacity: 600.,
            available: 80.,
        };
        assert!(space.move_ending(20., 100., true));
        assert!(!space.move_ending(20., 80., true));
        assert!(!space.move_ending(20., 240., true));
    }

    #[test]
    fn keep_whole_then_protect_both_edges_without_stranding_the_first_item() {
        assert_eq!(keep_height(&[10.; 8], 0, 80.), 80.);
        assert_eq!(keep_height(&[10.; 8], 0, 79.), 30.);
        assert_eq!(keep_height(&[10.; 5], 0, 49.), 20.);
        assert_eq!(keep_height(&[10.; 3], 1, 40.), 10.);
        assert_eq!(keep_height(&[10.; 3], 5, 40.), 30.);
        assert_eq!(keep_height(&[10.; 3], 5, 25.), 10.);
        assert_eq!(keep_height(&[60., 10.], 0, 50.), 0.);
    }
}
