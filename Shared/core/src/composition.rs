//! Search measured page breaks backwards. The cache holds geometry and relative
//! decisions only. No document text, addresses, painted pages or clock input.
use crate::pagination::Space;

const MAX_SCAN: usize = 128;
pub const MAX_PIECES: usize = 16_384;

/// A legal line group or a whole object. All lengths are in points. Spaces
/// between neighbours belong to the second object and disappear at page top.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Piece {
    pub height: f64,
    pub join: f64,
    pub flexible_join: f64,
    pub internal_space: f64,
    pub image: f64,
    pub leading: f64,
    /// None forbids a cut, including before a protected list ending.
    pub cut: Option<f64>,
    /// One measured alternative that saves one line (height saved, cost).
    pub shorter: Option<(f64, f64)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rules {
    pub height: f64,
    pub line: f64,
    pub gap_weight: f64,
    pub end_weight: f64,
    pub final_page: bool,
    pub max_space: f64,
}

impl Rules {
    pub fn page_cost(self, used: f64, last: bool) -> f64 {
        if last {
            let target = Space::ending_target(self.final_page);
            let fraction = used / self.height;
            let sparse = if self.final_page {
                Space::sparse_tail(fraction)
            } else {
                0.
            };
            20. + self.end_weight * (6. * (1. - fraction / target).max(0.).powi(2) + 18. * sparse)
        } else {
            20. + self.gap_weight * ((self.height - used).max(0.) / self.line).powi(2)
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Page {
    pub count: usize,
    /// Positive for compression, negative for expansion.
    pub pressure: f64,
    pub image: f64,
    pub shorter: Option<usize>,
}

impl Page {
    pub fn strain(self, leading: f64) -> f64 {
        0.25 * self.pressure.powi(2) + 2. * self.image.powi(2) + 0.9 * leading.powi(2)
    }
}

#[derive(Debug)]
pub struct Solution {
    pub pages: Vec<Page>,
    pub leading: f64,
    pub cost: f64,
}

#[derive(Clone, Copy)]
struct Choice {
    page: Page,
    cost: f64,
}

#[derive(Default)]
pub struct Cache {
    rules: Option<Rules>,
    pieces: Vec<Piece>,
    // Indexed by remaining length. A changed prefix cannot invalidate an
    // identical suffix. A different leading profile has its own recurrence.
    profiles: [Vec<Choice>; 5],
}

#[derive(Default)]
struct Measure {
    used: f64,
    spaces: f64,
    images: f64,
    shorter: Option<(usize, f64, f64)>,
}

impl Measure {
    fn add(&mut self, piece: Piece, offset: usize, leading: f64) {
        if offset != 0 {
            self.used += piece.join;
            self.spaces += piece.flexible_join;
        }
        self.used += piece.height + leading * piece.leading;
        self.spaces += piece.internal_space;
        self.images += piece.image;
        if let Some((saved, cost)) = piece.shorter
            && self.shorter.is_none_or(|(_, _, best)| cost < best)
        {
            self.shorter = Some((offset, saved, cost));
        }
    }

    fn fit(&self, rules: Rules, count: usize, last: bool, leading: f64) -> Option<Choice> {
        let normal = self.adjust(rules, count, last, leading, None);
        if self.used <= rules.height || self.shorter.is_none() {
            return normal;
        }
        let short = self.adjust(rules, count, last, leading, self.shorter);
        match (normal, short) {
            (Some(a), Some(b)) if b.cost < a.cost => Some(b),
            (a, b) => a.or(b),
        }
    }

    fn adjust(
        &self,
        rules: Rules,
        count: usize,
        last: bool,
        leading: f64,
        alternative: Option<(usize, f64, f64)>,
    ) -> Option<Choice> {
        let mut used = self.used;
        let mut page = Page {
            count,
            ..Page::default()
        };
        let mut cost = 0.;
        let space = self.spaces.min(rules.max_space);
        if let Some((offset, saved, penalty)) = alternative {
            page.shorter = Some(offset);
            used -= saved;
            cost += penalty;
        }
        if used > rules.height {
            // Take the least intrusive adjustment first. Keep a tiny reserve
            // for the last floating-point addition in the actual composer.
            let missing = used - rules.height + 0.001;
            if missing > space + self.images {
                return None;
            }
            if space > 0. {
                page.pressure = missing.min(space) / self.spaces;
            }
            if missing > space {
                page.image = (missing - space) / self.images;
            }
            used = rules.height;
        } else if !last && space > 0. && rules.height - used < 1.5 * rules.line {
            // Minimise the sum of squared residual whitespace and strain.
            let k = rules.gap_weight / rules.line.powi(2);
            let stretch =
                k * self.spaces * (rules.height - used) / (0.25 + k * self.spaces.powi(2));
            page.pressure = -stretch.min(0.6).min(space / self.spaces);
            used -= page.pressure * self.spaces;
        }
        cost += rules.page_cost(used, last) + page.strain(leading);
        Some(Choice { page, cost })
    }
}

impl Cache {
    /// Compare all legal ends up to MAX_SCAN pieces away, plus the optimal
    /// continuation at each such boundary. No horizon limit in pages.
    pub fn search(&mut self, pieces: &[Piece], rules: Rules) -> Option<Solution> {
        if pieces.is_empty() || pieces.len() > MAX_PIECES || rules.line <= 0. || rules.height <= 0.
        {
            return None;
        }
        let shared = if self.rules == Some(rules) {
            self.pieces
                .iter()
                .rev()
                .zip(pieces.iter().rev())
                .take_while(|(a, b)| a == b)
                .count()
        } else {
            0
        };
        self.rules = Some(rules);
        self.pieces.clear();
        self.pieces.extend_from_slice(pieces);
        let leading_allowed = pieces.iter().any(|piece| piece.leading > 0.);
        let mut best = None;
        for (cache, leading) in self.profiles.iter_mut().zip([0., -0.5, 0.5, -1., 1.]) {
            cache.truncate(shared);
            if leading != 0. && !leading_allowed {
                continue;
            }
            for remaining in cache.len() + 1..=pieces.len() {
                let start = pieces.len() - remaining;
                let mut choice = Choice {
                    page: Page::default(),
                    cost: f64::INFINITY,
                };
                let mut measure = Measure::default();
                // Compute even unreachable starts so a changed predecessor
                // can legally expose this suffix on the next edit.
                for (offset, piece) in pieces[start..].iter().take(MAX_SCAN).enumerate() {
                    measure.add(*piece, offset, leading);
                    let rest = remaining - offset - 1;
                    let next = if rest == 0 {
                        0.
                    } else if let Some(cut) = piece.cut {
                        cache[rest - 1].cost + cut
                    } else {
                        continue;
                    };
                    if let Some(mut trial) = measure.fit(rules, offset + 1, rest == 0, leading) {
                        trial.cost += next;
                        if trial.cost <= choice.cost && trial.cost.is_finite() {
                            choice = trial;
                        }
                    } else if measure.used
                        > rules.height + rules.max_space + measure.images + rules.line * 2.
                    {
                        break;
                    }
                }
                cache.push(choice);
            }
            let cost = cache[pieces.len() - 1].cost;
            if !cost.is_finite() || best.as_ref().is_some_and(|s: &Solution| s.cost <= cost) {
                continue;
            }
            let mut remaining = pieces.len();
            let mut pages = Vec::new();
            while remaining != 0 {
                let page = cache[remaining - 1].page;
                remaining -= page.count;
                pages.push(page);
            }
            best = Some(Solution {
                pages,
                leading,
                cost,
            });
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules() -> Rules {
        Rules {
            height: 100.,
            line: 10.,
            gap_weight: 0.2,
            end_weight: 1.,
            final_page: true,
            max_space: 6.,
        }
    }
    fn piece(height: f64) -> Piece {
        Piece {
            height,
            cut: Some(0.),
            ..Piece::default()
        }
    }

    #[test]
    fn earlier_break_can_save_a_pair_several_pages_later() {
        let mut pieces = vec![piece(30.); 13];
        for i in [2, 5, 8] {
            pieces[i].cut = Some(0.3);
        }
        let mut cache = Cache::default();
        let counts = |s: Solution| s.pages.iter().map(|p| p.count).collect::<Vec<_>>();
        assert_eq!(
            counts(cache.search(&pieces, rules()).unwrap()),
            [3, 3, 3, 3, 1]
        );
        // Changing only the twelfth edge moves the first break on page one.
        pieces[11].cut = Some(9.);
        assert_eq!(
            counts(cache.search(&pieces, rules()).unwrap()),
            [2, 3, 3, 3, 2]
        );
        // A structural edge cannot be traded for whitespace.
        pieces[0].cut = None;
        pieces[1].cut = None;
        pieces[2].cut = None;
        assert!(cache.search(&pieces, rules()).is_none());
    }

    #[test]
    fn stretch_is_bounded_and_never_fills_a_deliberately_short_ending() {
        let mut pieces = [piece(90.), piece(75.)];
        for p in &mut pieces {
            p.internal_space = 12.;
        }
        let plan = Cache::default().search(&pieces, rules()).unwrap();
        assert!((-0.5..0.).contains(&plan.pages[0].pressure));
        assert_eq!(plan.pages[1].pressure, 0.);
        pieces[0].height = 74.;
        assert_eq!(
            Cache::default().search(&pieces, rules()).unwrap().pages[0].pressure,
            0.
        );
        assert!(
            Cache::default()
                .search(&vec![piece(1.); MAX_PIECES + 1], rules())
                .is_none()
        );
    }

    #[test]
    fn unchanged_suffix_has_the_same_optimum_as_a_fresh_search() {
        let mut cache = Cache::default();
        let mut pieces = vec![piece(15.); 175];
        pieces[12].internal_space = 2.;
        pieces[37].leading = 1.;
        pieces[41].shorter = Some((10., 0.6));
        for change in [0., 3., 11., 20., -5.] {
            pieces[0].height = 15. + change;
            let warm = cache.search(&pieces, rules()).unwrap();
            let fresh = Cache::default().search(&pieces, rules()).unwrap();
            assert_eq!(warm.cost, fresh.cost);
            assert_eq!(
                warm.pages.iter().map(|p| p.count).collect::<Vec<_>>(),
                fresh.pages.iter().map(|p| p.count).collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn try_measured_alternatives_and_use_space_before_scaling_an_image() {
        let mut pieces = [piece(62.), piece(41.)];
        pieces[0].internal_space = 2.;
        pieces[1].image = 3.;
        let mut cache = Cache::default();
        let plan = cache.search(&pieces, rules()).unwrap();
        assert_eq!(plan.pages.len(), 1);
        assert_eq!(plan.pages[0].pressure, 1.);
        assert!((0.33..0.34).contains(&plan.pages[0].image));
        pieces[1].image = 0.;
        pieces[0].shorter = Some((10., 0.4));
        assert_eq!(
            cache.search(&pieces, rules()).unwrap().pages[0].shorter,
            Some(0)
        );
        pieces[0].shorter = None;
        pieces[0].leading = 3.5;
        assert_eq!(cache.search(&pieces, rules()).unwrap().leading, -0.5);
    }
}
