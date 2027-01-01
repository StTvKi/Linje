//! Line reservations shared by heading lookahead, paragraph placement and
//! section planning. Keep stronger preferences conditional on measured space.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct ParagraphBreaks {
    /// Paragraphs this short should remain intact.
    pub(super) keep_lines: usize,
    /// Minimum lines at each end of a longer paragraph.
    pub(super) edge: usize,
    /// Upper bound on extra space reserved by Keep together.
    max_fraction: f64,
}

impl ParagraphBreaks {
    pub(super) const BODY: Self = Self {
        keep_lines: 3,
        edge: 2,
        max_fraction: 0.,
    };

    pub(super) fn minimum(column_edges: bool) -> Self {
        if column_edges {
            Self {
                keep_lines: 5,
                edge: 3,
                ..Self::BODY
            }
        } else {
            Self::BODY
        }
    }

    pub(super) fn for_balance(balance: i16) -> Self {
        match balance {
            -2 => Self {
                keep_lines: 20,
                edge: 4,
                max_fraction: 0.60,
            },
            -1 => Self {
                keep_lines: 6,
                edge: 3,
                max_fraction: 0.35,
            },
            _ => Self::BODY,
        }
    }

    pub(super) fn opening(self, count: usize) -> usize {
        if count <= self.keep_lines {
            count
        } else {
            self.edge
        }
    }
}

// Only plain body paragraphs can take stronger edge protection. Notes,
// figures and definitions have their own measured opening requirements.
pub(super) fn ordinary(block: &Block) -> bool {
    !block.item
        && block.quote_depth == 0
        && block.alert.is_none()
        && !block.definition
        && !block.definition_term
        && block
            .spans
            .iter()
            .all(|s| s.image.is_none() && s.footnote.is_none() && s.math.is_none())
}

impl Composer<'_> {
    pub(super) fn column_edges(&self, block: &Block) -> bool {
        self.columns.refine
            && self.settings.layout.balance() < 2
            && self.columns.top.is_some()
            && ordinary(block)
    }

    pub(super) fn paragraph_opening(
        &mut self,
        lines: &[Line],
        height: f64,
        prose: &Prose,
    ) -> (f64, usize) {
        let minimum = ParagraphBreaks::minimum(prose.column_edges);
        if prose.keep_short && lines.len() > ParagraphBreaks::BODY.keep_lines {
            let preferred = ParagraphBreaks::for_balance(self.settings.layout.balance());
            let limit = (self.geometry.bottom - self.geometry.top) * preferred.max_fraction;
            let count = preferred.opening(lines.len());
            let start = self.measured_opening(lines, height, count);
            if count == lines.len() {
                if start <= limit {
                    return (start, minimum.edge);
                }
            } else if start <= limit {
                let end = self.measured_opening(&lines[lines.len() - count..], height, count);
                if end <= limit {
                    return (start, preferred.edge);
                }
            }
        }
        (
            self.measured_opening(lines, height, minimum.opening(lines.len())),
            minimum.edge,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paragraph_splits_leave_both_edges_intact() {
        for policy in [
            ParagraphBreaks::minimum(true),
            ParagraphBreaks::BODY,
            ParagraphBreaks::for_balance(-1),
            ParagraphBreaks::for_balance(-2),
        ] {
            for count in 1..=48 {
                let opening = policy.opening(count);
                if count <= policy.keep_lines {
                    assert_eq!(opening, count);
                } else {
                    assert_eq!(opening, policy.edge);
                    assert!(count - opening >= policy.edge);
                }
            }
        }
    }
}
