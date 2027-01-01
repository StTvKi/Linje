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
    pub(super) fn text_opening(&self, lines: &[Line], height: f64, count: usize) -> f64 {
        let opening = &lines[..count.min(lines.len())];
        let height = opening
            .iter()
            .map(|line| line_height(height, line))
            .sum::<f64>();
        let note = opening
            .iter()
            .flat_map(|line| &line.decorations)
            .filter_map(|decoration| decoration.footnote)
            .any(|number| self.footnotes.needs_note(number));
        height
            + if note && self.footnotes.lines.is_empty() {
                self.style.notes.gap + self.style.notes.line
            } else {
                0.0
            }
    }

    // Lookahead must include wrapped definitions before committing the
    // heading or introduction. Individual lines can still defer long notes.
    pub(super) fn measured_opening(&mut self, lines: &[Line], height: f64, count: usize) -> f64 {
        let opening = &lines[..count.min(lines.len())];
        let notes: Vec<_> = opening
            .iter()
            .flat_map(|line| &line.decorations)
            .filter_map(|decoration| decoration.footnote)
            .collect();
        opening
            .iter()
            .map(|line| line_height(height, line))
            .sum::<f64>()
            + self.new_notes_height(&notes, self.footnotes.height)
    }

    pub(super) fn prose_opening(&mut self, preceding: &[Block], block: &Block) -> (f64, usize) {
        self.measure_prose_opening(preceding, block, None)
    }

    pub(super) fn measure_prose_opening(
        &mut self,
        preceding: &[Block],
        block: &Block,
        after_lead: Option<Space>,
    ) -> (f64, usize) {
        let width = self.flow_width() - self.inset(block);
        if let Some((span, image)) = block
            .spans
            .first()
            .and_then(|span| self.image(span).map(|image| (span, image)))
        {
            let explicit = Block::has_figure_text(block, None);
            let mut height = self.image_layout(block, span, &image, width, explicit).3;
            if explicit {
                let (face, size, line, gap) = self.prose_metrics(block);
                let lines = self.typesetter.prose_lines(
                    &block.spans[1..],
                    face,
                    size,
                    self.reading_width(width),
                    0.0,
                    0,
                );
                height += gap
                    + self.measured_opening(
                        &lines,
                        line,
                        ParagraphBreaks::BODY.opening(lines.len()),
                    );
            }
            return (height, 1);
        }
        let (face, size, line, quote_gap) = self.prose_metrics(block);
        let width = self.reading_width(width);
        let indent =
            paragraph_indent(self.style, self.body_size, preceding, block).min(width * 0.15);
        let variant = self.tuning.variant(block).cloned();
        let shaped;
        let lines = match variant.as_ref().and_then(|v| v.for_measurement(width)) {
            Some(lines) => lines,
            None => {
                shaped = self.typesetter.prose_lines(
                    &block.spans,
                    face,
                    size,
                    width,
                    indent,
                    self.tracking(preceding, block),
                );
                &shaped
            }
        };
        let before = quote_gap;
        let alert = if block.alert.is_some() {
            self.alert_line() + 3.0
        } else {
            0.0
        };
        // At maximum cohesion, keep a heading with its whole first
        // paragraph when it is short enough to move as a single unit.
        let count = ParagraphBreaks::minimum(self.column_edges(block)).opening(lines.len());
        if let Some(space) = after_lead
            && self.settings.layout.balance() == -2
            && block.tracking.is_some()
            && lines.len() <= 12
            && lines.len() > count
            && block
                .spans
                .iter()
                .all(|s| s.footnote.is_none() && s.math.is_none() && s.image.is_none())
        {
            let whole = self.measured_opening(lines, line, lines.len());
            if whole <= 0.25 * space.page && whole + before + alert <= space.capacity {
                return (before + alert + whole, lines.len());
            }
        }
        (
            before + alert + self.measured_opening(lines, line, count),
            lines.len(),
        )
    }

    // Only a fully measured, short paragraph can be added to a compact group.
    pub(super) fn short_height(&mut self, preceding: &[Block], block: &Block) -> Option<f64> {
        let (height, lines) = self.prose_opening(preceding, block);
        (lines <= ParagraphBreaks::BODY.keep_lines).then_some(height)
    }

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
