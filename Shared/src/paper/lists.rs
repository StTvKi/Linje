//! Measure one Markdown list and reuse its shaped lines for placement.
//! A nested list belongs to its parent for opening measurements. An adjacent
//! list at the same depth starts a new group even without intervening prose.
use super::*;

pub(super) fn is_item(block: &Block) -> bool {
    block.item
        && matches!(block.kind, BlockKind::Text)
        && block.alert.is_none()
        && block.spans.iter().all(|s| s.image.is_none())
}

pub(super) fn same_list(first: &Block, item: &Block) -> bool {
    is_item(item) && item.list_id == first.list_id && item.quote_depth == first.quote_depth
}

pub(super) fn attached(previous: &Block, item: &Block) -> bool {
    item.quote_depth == previous.quote_depth
        && (item.indent > previous.indent
            || item.marker.is_none() && item.list_id == previous.list_id)
}

#[derive(Default)]
pub(super) struct PreparedList<'a> {
    suffix: &'a [Block],
    lines: Vec<Vec<Line>>,
    width: f64,
    heights: Vec<f64>,
    has_notes: bool,
}

impl PreparedList<'_> {
    fn index(&self, blocks: &[Block], width: f64) -> Option<usize> {
        let i = self.suffix.len().checked_sub(blocks.len())?;
        (self.width == width && i < self.lines.len() && std::ptr::eq(&self.suffix[i..], blocks))
            .then_some(i)
    }
}

impl<'a> Composer<'a> {
    fn measure_list(&mut self, blocks: &'a [Block], width: f64) -> PreparedList<'a> {
        let first = &blocks[0];
        let items = blocks.iter().take_while(|b| {
            if b.indent > first.indent {
                is_item(b) && b.quote_depth == first.quote_depth
            } else {
                same_list(first, b)
            }
        });
        let mut heights = Vec::new();
        let mut shaped = Vec::new();
        let mut has_notes = false;
        for item in items {
            let (face, size, line, before) = self.prose_metrics(item);
            let measure = self.reading_width(width - self.inset(item));
            let lines = self.typesetter.prose_lines(
                &item.spans,
                face,
                size,
                measure,
                0.0,
                self.tracking(&[], item),
            );
            has_notes |= item.spans.iter().any(|s| s.footnote.is_some());
            heights.push(
                before
                    + lines.iter().map(|l| line_height(line, l)).sum::<f64>()
                    + self.prose_gap(item),
            );
            shaped.push(lines);
        }
        // A trailing gap never has to fit at the foot of a page.
        if let Some(last) = heights.last_mut() {
            *last -= self.style.list_gap;
        }

        PreparedList {
            suffix: blocks,
            lines: shaped,
            width,
            heights,
            has_notes,
        }
    }

    pub(super) fn list_opening(&mut self, blocks: &'a [Block], space: Space) -> f64 {
        self.prepare_item(blocks, space).1
    }

    // Return the index and height together. Only placement consumes the lines.
    fn prepare_item(&mut self, blocks: &'a [Block], space: Space) -> (usize, f64) {
        let first = &blocks[0];
        let width = self.flow_width();
        let prior = self.prepared_list.index(blocks, width).unwrap_or_else(|| {
            self.prepared_list = self.measure_list(blocks, width);
            0
        });
        let list = &self.prepared_list;
        let remaining = &list.heights[prior..];
        let at_top = self.y == self.flow_top() && space.capacity == space.page;
        let capacity = if prior == 0 && !list.has_notes && space.prefers_split(remaining) {
            space.available
        } else {
            space.capacity
        };
        let pair = remaining.len() >= 2 && attached(first, &blocks[1]);
        // Shaping is stable at a given width. Footnotes are shared by all
        // lists in this flow and must be measured again after a page change.
        let mut seen = HashSet::new();
        let mut note_height = self.footnotes.height;
        let heights = (0..remaining.len()).map(|i| {
            let height = self.prepared_list.heights[prior + i];
            if !self.prepared_list.has_notes {
                return height;
            }
            let notes: Vec<_> = blocks[i]
                .spans
                .iter()
                .filter_map(|s| s.footnote)
                .filter(|n| seen.insert(*n))
                .collect();
            let extra = self.new_notes_height(&notes, note_height);
            note_height += extra;
            height + extra
        });
        let mut keep =
            space
                .groups
                .measured_opening(heights, if at_top { 0 } else { prior }, capacity, pair);
        if keep == 0.0 {
            let (_, _, line, before) = self.prose_metrics(first);
            let lines = &self.prepared_list.lines[prior];
            keep =
                before + self.text_opening(lines, line, ParagraphBreaks::BODY.opening(lines.len()));
        }
        (prior, keep)
    }

    pub(super) fn place_list_item(&mut self, blocks: &'a [Block], space: Space, x: f64, ink: Ink) {
        let (mut index, opening) = self.prepare_item(blocks, space);
        if self.room(opening) {
            // The new flow can have a different capacity or column width.
            let (next, opening) = self.prepare_item(blocks, self.group_space(0., 0.));
            index = next;
            self.room(opening);
        }
        let block = &blocks[0];
        let mut lines = std::mem::take(&mut self.prepared_list.lines[index]);
        for line in &mut lines {
            line.tag.member = crate::pdf::Member::Body(block.indent.max(1));
        }
        if !lines.is_empty() {
            let (_, _, height, before) = self.prose_metrics(block);
            self.y += before;
            self.text_lines(lines, height, x, ink, block.marker.as_deref());
            self.y += self.prose_gap(block);
        }
    }
}
