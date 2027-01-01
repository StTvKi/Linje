//! Measure the opening that must fit before placing a heading, divider or
//! lead-in. This is local lookahead. Only block placement advances the flow.
use super::*;

const MAX_COMPACT_ITEMS: usize = 12;

impl<'a> Composer<'a> {
    pub(super) fn group_space(&self, preceding: f64, before: f64) -> Space {
        let page = self.geometry.bottom - self.geometry.top;
        Space {
            groups: Groups::for_balance(self.settings.layout.balance()),
            weights: self
                .settings
                .style_id()
                .pagination(self.settings.layout.balance()),
            page,
            capacity: page - preceding - if preceding > 0.0 { before } else { 0.0 },
            available: self.body_bottom()
                - self.y
                - if self.y > self.flow_top() {
                    before
                } else {
                    0.0
                },
        }
    }

    /// Reserve a heading and its lead-in as a unit. A full-width heading
    /// needs the following text measured at the upcoming column width.
    pub(super) fn heading_reservation(
        &mut self,
        blocks: &'a [Block],
        preceding: f64,
        before: f64,
        height: f64,
        after: f64,
    ) -> f64 {
        let heading = height + after;
        let space = self.group_space(preceding, before).after(heading);
        let previous_top = self.columns.top;
        if self.columns.resume_after_heading {
            self.columns.top = Some(self.y);
        }
        let following = &blocks[1..];
        let mut keep = heading + self.opening_height(following, space, after);
        if keep > space.page {
            keep = heading;
        }
        if matches!(blocks[0].kind, BlockKind::Heading(1 | 2))
            && let Some(section) = self.closing_checklist(following, space)
        {
            keep = keep.max(heading + section);
        }
        if preceding == 0.
            && let Some(tail) = self.final_sections(blocks, self.group_space(0., before), heading)
        {
            keep = keep.max(tail);
        }
        self.columns.top = previous_top;
        keep
    }

    pub(super) fn measure_alert(
        &mut self,
        blocks: &[Block],
        title: &'static str,
        width: f64,
    ) -> f64 {
        let inset = self.style.quote.alert_padding + 2.5;
        let rows = self.alert_lines(
            blocks,
            title,
            (self.reading_width(width) - 2. * inset).max(1.),
        );
        self.alert_opening(&rows)
    }

    pub(super) fn opening_height(
        &mut self,
        blocks: &'a [Block],
        space: Space,
        mut previous_gap: f64,
    ) -> f64 {
        let mut total = 0.0;
        for (index, block) in blocks.iter().enumerate() {
            let indent = self.inset(block);
            let width = self.measurement_width(&blocks[index..], indent);
            let gap = (self.block_gap(block) - previous_gap).max(0.0);
            let opening = match block.kind {
                BlockKind::Footnote(_) => continue,
                BlockKind::PageBreak | BlockKind::Contents { .. } | BlockKind::Title(_) => break,
                BlockKind::Heading(_) if self.forced_chapter(block) => break,
                BlockKind::Heading(level) => {
                    let metrics = self.heading_metrics(block, level);
                    let lines = self.heading_lines(block, metrics, width).lines;
                    total += (metrics.before - previous_gap).max(0.0)
                        + self.measured_opening(&lines, metrics.line, lines.len())
                        + metrics.after;
                    previous_gap = metrics.after;
                    if total > space.page {
                        break;
                    }
                    continue;
                }
                BlockKind::Rule => {
                    total += self.style.rule_space;
                    continue;
                }
                BlockKind::Text => {
                    if let Some(title) = block.alert
                        && block.spans.iter().all(|span| span.image.is_none())
                    {
                        let next = &blocks[index..];
                        self.measure_alert(&next[..alert_len(next)], title, width)
                    } else {
                        let remaining = space.after(total + gap);
                        self.text_group_height(blocks, index, remaining)
                            .unwrap_or_else(|| {
                                self.measure_prose_opening(&blocks[..index], block, Some(remaining))
                                    .0
                            })
                    }
                }
                BlockKind::Math => {
                    let (_, width) =
                        self.math_area(block, self.geometry.left + indent, width, indent);
                    let lines = self.math_lines(block, width);
                    self.text_opening(&lines, self.body_line, lines.len())
                }
                BlockKind::Code => {
                    if let Some(scene) = block.diagram() {
                        scene.height * self.diagram_layout(scene, width, indent).1
                    } else {
                        let code = self.style.code;
                        let lines = self
                            .typesetter
                            .code_lines(&block.spans, width - 2.0 * code.x_pad);
                        self.code_opening(&lines, block.language.is_some())
                    }
                }
                BlockKind::TableRow { .. } => {
                    let end = tables::end(blocks, index);
                    let rows = &blocks[index..end];
                    let chart = self.table_chart_height(block, blocks.get(end), width, indent);
                    let (_, width) =
                        self.table_area(rows, self.geometry.left + indent, width, indent);
                    self.table_opening_height(rows, width, space.after(total + gap), chart)
                }
            };
            return total + gap + opening;
        }
        total
    }

    pub(super) fn text_group_height(
        &mut self,
        blocks: &'a [Block],
        index: usize,
        space: Space,
    ) -> Option<f64> {
        let block = &blocks[index];
        if lists::is_item(block) {
            return Some(self.list_opening(&blocks[index..], space));
        }
        if block.spans.len() > 1 && Block::has_figure_text(block, None) {
            return Some(self.prose_opening(&blocks[..index], block).0);
        }
        if let Some(next) = blocks.get(index + 1)
            && Block::image_caption(block, next)
            && let Some(image) = self.image(&block.spans[0])
        {
            let width = self.flow_width() - self.inset(block);
            let explicit = Block::has_figure_text(block, Some(next));
            let (_, _, lines, height) =
                self.image_layout(block, &block.spans[0], &image, width, explicit);
            let (caption, count) = self.prose_opening(&blocks[..=index], next);
            let combined = height
                + if explicit {
                    0.0
                } else {
                    6.0 * self.tuning.figure_gap(block)
                }
                + caption;
            if lines.len() <= 3 && (explicit || count <= 2) && combined <= space.capacity {
                return Some(combined);
            }
        }
        if index > 0
            && Block::image_caption(&blocks[index - 1], block)
            && (Block::has_figure_text(&blocks[index - 1], Some(block))
                || self.prose_opening(&blocks[..index], block).1 <= 2)
        {
            return None;
        }
        self.compact_text_group(blocks, index)
            .or_else(|| self.ending_height(blocks, index, space))
            .or_else(|| self.lead_in_height(blocks, index, space))
    }

    fn lead_in_height(&mut self, blocks: &'a [Block], index: usize, space: Space) -> Option<f64> {
        let block = &blocks[index];
        let next = blocks.get(index + 1)?;
        let definition = block.definition_term && next.definition;
        let intro = !block.item
            && !block.definition
            && !block.definition_term
            && block.alert.is_none()
            && !block.spans.iter().any(|span| span.image.is_some())
            && block.quote_depth == next.quote_depth;
        let colon = intro
            && block
                .spans
                .iter()
                .rev()
                .map(|span| span.text.trim_end())
                .find(|text| !text.is_empty())
                .is_some_and(|text| text.ends_with(':'));
        let label = intro
            && block
                .spans
                .iter()
                .all(|s| s.bold || s.text.trim().is_empty())
            && block
                .spans
                .iter()
                .map(|s| s.text.chars().count())
                .sum::<usize>()
                <= 90;
        // A heading can introduce a group with two short paragraphs. Look
        // through the second one before placing the first at the page foot.
        let leads_group = (label || colon || space.capacity < space.page)
            && !next.item
            && blocks.get(index + 2).is_some_and(|b| {
                lists::is_item(b) || matches!(b.kind, BlockKind::TableRow { header: true, .. })
            });
        // The column balancer owns the two-column path. Apply the same
        // editorial relationships locally while it measures each opening.
        let column_pair =
            self.columns.width.is_some() && intro && fine::connection(block, next) >= 65;
        let related = match next.kind {
            BlockKind::Text => {
                column_pair
                    || next.item
                    || colon
                    || label
                    || leads_group
                    || next.spans.first().is_some_and(|s| s.image.is_some())
            }
            BlockKind::Math | BlockKind::TableRow { header: true, .. } => true,
            BlockKind::Code => colon || label || column_pair,
            _ => false,
        };
        if !(definition || intro && related) {
            return None;
        }
        let (height, lines) = self.prose_opening(&blocks[..index], block);
        if !(1..=ParagraphBreaks::BODY.keep_lines).contains(&lines) {
            return None;
        }
        let gap = self.prose_gap(block);
        let before = height + gap;
        let opening = if lists::is_item(next) {
            self.list_opening(&blocks[index + 1..], space.after(before))
        } else if matches!(next.kind, BlockKind::Text) && next.alert.is_none() {
            if leads_group {
                self.text_group_height(blocks, index + 1, space.after(before))
                    .unwrap_or_else(|| self.prose_opening(&blocks[..index + 1], next).0)
            } else {
                self.prose_opening(&blocks[..index + 1], next).0
            }
        } else {
            self.opening_height(&blocks[index + 1..], space.after(before), gap)
        };
        let total = before + opening;
        if column_pair && !label && !colon && !next.item && total > space.page * 0.3 {
            return None;
        }
        (total <= space.page).then_some(total)
    }

    fn symbol_paragraph(block: &Block) -> bool {
        block.quote_depth == 0
            && !block.item
            && matches!(block.kind, BlockKind::Text)
            && block
                .spans
                .iter()
                .all(|span| span.image.is_none() && span.math.is_none())
            && block
                .spans
                .iter()
                .flat_map(|span| span.text.chars())
                .all(|ch| !ch.is_alphanumeric())
            && block
                .spans
                .iter()
                .any(|span| span.text.chars().any(|ch| !ch.is_whitespace()))
    }

    fn compact_text_group(&mut self, blocks: &'a [Block], index: usize) -> Option<f64> {
        let block = &blocks[index];
        let next = blocks.get(index + 1)?;
        let follows = |other: &Block| {
            if block.task.is_some() {
                other.task.is_some()
                    && block.indent == other.indent
                    && block.quote_depth == other.quote_depth
            } else if block.quote_id.is_some() {
                block.quote_id == other.quote_id
                    && block.indent == other.indent
                    && matches!(other.kind, BlockKind::Text)
                    && other.alert.is_none()
                    && other.spans.iter().all(|span| span.image.is_none())
            } else {
                Self::symbol_paragraph(other)
            }
        };
        let start =
            if block.task.is_some() || block.quote_id.is_some() || Self::symbol_paragraph(block) {
                if index > 0 && follows(&blocks[index - 1]) {
                    return None;
                }
                index
            } else if Self::symbol_paragraph(next)
                && block
                    .spans
                    .last()
                    .is_some_and(|span| span.text.trim_end().ends_with(':'))
            {
                index + 1
            } else {
                return None;
            };
        if !follows(next) {
            return None;
        }
        let count = blocks[start..]
            .iter()
            .take(MAX_COMPACT_ITEMS + 1)
            .take_while(|next| follows(next))
            .count();
        if !(2..=MAX_COMPACT_ITEMS).contains(&count) {
            return None;
        }
        let end = start + count;
        let mut height = 0.0;
        for i in index..end {
            let opening = self.short_height(&blocks[..i], &blocks[i])?;
            height += opening + self.prose_gap(&blocks[i]);
        }
        if block.task.is_some() && matches!(blocks.get(end).map(|b| &b.kind), Some(BlockKind::Rule))
        {
            height += self.style.rule_space;
        }
        // Keep short checklists and quotes intact. Larger groups can flow
        // earlier when filling the page is more important.
        let limit = match self.settings.layout.balance() {
            -2 => 0.64,
            2 => 0.08,
            step => 0.32 - 0.06 * f64::from(step),
        };
        (height <= (self.geometry.bottom - self.geometry.top) * limit).then_some(height)
    }
}
