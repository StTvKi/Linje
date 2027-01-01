//! Bounded lookahead for short endings. Forced breaks, complete closing
//! sections and trailing prose have different legal break points.
use super::*;

// Limit work per candidate even for long runs of headings and short lines.
const MAX_CHECKLIST_BLOCKS: usize = 16;
const MAX_FINAL_BLOCKS: usize = 18;
pub(super) const MAX_ENDING_PARAGRAPHS: usize = 8;

fn simple_block(block: &Block) -> bool {
    !block.item
        && block.quote_depth == 0
        && block.alert.is_none()
        && !block.definition
        && !block.definition_term
        && block
            .spans
            .iter()
            .all(|s| s.image.is_none() && s.footnote.is_none())
}

impl<'a> Composer<'a> {
    fn near_page_end(&self, space: Space) -> bool {
        self.columns.top.is_none() && space.available < space.page / 3.
    }

    pub(super) fn closing_checklist(&mut self, blocks: &'a [Block], space: Space) -> Option<f64> {
        let end = blocks
            .iter()
            .take(MAX_CHECKLIST_BLOCKS + 1)
            .position(|block| {
                matches!(block.kind, BlockKind::PageBreak) || self.forced_chapter(block)
            })?;
        let body = &blocks[..end];
        if !body.iter().any(|block| block.task.is_some()) {
            return None;
        }
        let mut sum = 0.0;
        let mut index = 0;
        while index < end {
            let block = &body[index];
            sum += match block.kind {
                BlockKind::Heading(level @ 3..=6) => {
                    let metrics = self.heading_metrics(block, level);
                    let width = self.flow_width() - self.inset(block);
                    let lines = self.heading_lines(block, metrics, width).lines;
                    metrics.before
                        + lines
                            .iter()
                            .map(|line| line_height(metrics.line, line))
                            .sum::<f64>()
                        + metrics.after
                }
                BlockKind::Text if block.spans.iter().all(|span| span.image.is_none()) => {
                    if let Some(title) = block.alert {
                        let count = alert_len(&body[index..]);
                        let width = self.flow_width() - self.inset(block);
                        let opening = self.measure_alert(&body[index..index + count], title, width);
                        index += count - 1;
                        self.style.blocks.alert * 2.0 + opening
                    } else {
                        let height = self.short_height(&body[..index], block)?;
                        height + self.prose_gap(block)
                    }
                }
                BlockKind::Rule => self.style.rule_space,
                _ => return None,
            };
            index += 1;
        }
        // Score the body after reserving the same heading on either page.
        // A forced break already ends the checklist, so prefer keeping a
        // compact section together unless that would leave a large gap.
        let gap = space.available.max(0.0) / space.page;
        (sum <= space.capacity && gap.powi(2) + (sum / space.page).powi(2) < 0.5).then_some(sum)
    }

    // Compare complete short sections at the end, using the actual heading
    // metrics and paragraph gaps. Never pull content across a forced break.
    pub(super) fn final_sections(
        &mut self,
        blocks: &'a [Block],
        space: Space,
        heading: f64,
    ) -> Option<f64> {
        if !self.near_page_end(space)
            || space.available <= heading
            || blocks.len() > MAX_FINAL_BLOCKS
        {
            return None;
        }
        let mut first = None;
        let mut total = heading;
        let mut gap = 0.0;
        let mut has_body = false;
        for (i, block) in blocks.iter().enumerate().skip(1) {
            if block.indent != 0 || !simple_block(block) {
                return None;
            }
            match block.kind {
                BlockKind::Heading(_) if self.forced_chapter(block) => return None,
                BlockKind::Heading(_) if has_body => {
                    first.get_or_insert(total - gap);
                    total += self.opening_height(&blocks[i..=i], space, gap);
                    gap = 0.0;
                    has_body = false;
                }
                BlockKind::Text => {
                    let height = self.short_height(&blocks[..i], block)?;
                    gap = self.prose_gap(block);
                    total += height + gap;
                    has_body = true;
                }
                BlockKind::Rule if has_body => {
                    // A separator travels with the following section.
                    first.get_or_insert(total - gap);
                    total += self.style.rule_space;
                    gap = self.style.rule_space;
                }
                BlockKind::Footnote(_) => continue,
                _ => return None,
            }
            if total - gap > space.capacity {
                return None;
            }
        }
        let total = total - gap;
        (has_body && self.ending_space(space).move_ending(first?, total, true)).then_some(total)
    }

    pub(super) fn ending_space(&self, mut space: Space) -> Space {
        let base = self.settings.style_id().pagination(0);
        space.weights = space.weights.at_document_end(base);
        space
    }

    // Only inspect a bounded suffix of ordinary, short paragraphs. Avoid
    // remeasuring long prose or interfering with columns, notes and lead-ins.
    pub(super) fn ending_height(
        &mut self,
        blocks: &'a [Block],
        index: usize,
        space: Space,
    ) -> Option<f64> {
        if space.capacity != space.page || !self.near_page_end(space) {
            return None;
        }
        // A section can end in a single stray line too. Footnote definitions
        // consume no body space here, their references already reserved it.
        let tail = &blocks[index..];
        let end = tail
            .iter()
            .take(MAX_ENDING_PARAGRAPHS + 1)
            .position(|b| {
                matches!(
                    b.kind,
                    BlockKind::Heading(_) | BlockKind::PageBreak | BlockKind::Footnote(_)
                )
            })
            .unwrap_or(tail.len());
        let tail = &tail[..end];
        if !(2..=MAX_ENDING_PARAGRAPHS).contains(&tail.len())
            || tail
                .iter()
                .any(|b| !matches!(b.kind, BlockKind::Text) || !simple_block(b))
        {
            return None;
        }
        let mut first = 0.0;
        let mut total = 0.0;
        for (i, block) in tail.iter().enumerate() {
            let height = self.short_height(&blocks[..index + i], block)?;
            if i == 0 {
                first = height + self.prose_gap(block);
            } else {
                total += self.prose_gap(&tail[i - 1]);
            }
            total += height;
        }
        let last = index + end == blocks.len();
        let space = if last && self.settings.layout.balance() > 0 {
            // A trailing gap need not fit below the last line on a page.
            // Count only the portion of it that fits when scoring this break.
            first = first.min(space.available.max(first - self.prose_gap(&tail[0])));
            self.ending_space(space)
        } else {
            space
        };
        space.move_ending(first, total, last).then_some(total)
    }
}
