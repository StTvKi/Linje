//! Placement of individual document blocks within the current page and column.
use super::*;
use crate::locale::pick as tr;

#[derive(Default)]
pub(super) struct BlockFlow {
    pub(super) group_end: usize,
    next_heading: usize,
    // Carry the height of the lead-in through the chain. Reconsidering a
    // near-page-sized group in isolation would strand the heading above it.
    pub(super) lead: f64,
}

struct Position {
    x: f64,
    width: f64,
    ink: Ink,
    preceding: f64,
}

impl<'a> Composer<'a> {
    pub(super) fn layout_block(
        &mut self,
        blocks: &'a [Block],
        index: usize,
        headings: &mut [Heading],
        flow: &mut BlockFlow,
    ) {
        let block = &blocks[index];
        let preceding = std::mem::take(&mut flow.lead);
        self.block_start = block.source_start;
        let indent = self.inset(block);
        let x = self.geometry.left + indent;
        let width = self.flow_width() - indent;
        let ink = if block.quote_depth > 0 {
            Ink::Muted
        } else if matches!(block.kind, BlockKind::Heading(level) if level <= self.style.accent_levels)
        {
            Ink::Accent
        } else {
            Ink::Body
        };
        let quote = self.style.quote;
        self.quote_rails = (0..block.quote_depth.min(7))
            .filter(|_| quote.rail > 0.0)
            .map(|depth| x - 12.0 - (quote.indent - 7.0) * depth as f64)
            .filter(|rail| *rail >= self.geometry.left)
            .collect();

        let position = Position {
            x,
            width,
            ink,
            preceding,
        };
        if let Some(sheet) = block.sheet {
            if self.pages.last().is_some_and(|p| !p.0.is_empty()) {
                self.start_page();
            }
            self.pages.last_mut().unwrap().1 = Some(sheet);
            // A mark keeps the page in the normal pagination and outline pass.
            if matches!(block.kind, BlockKind::Heading(_)) {
                headings[flow.next_heading].page_number = self.pages.len();
                self.mark(Mark::Destination {
                    heading: flow.next_heading,
                    x: 0.,
                    y: 0.,
                });
                flow.next_heading += 1;
            } else {
                self.rect(0., 0., 0., 0., Ink::Paper);
            }
            return;
        }
        if let Some((zero, end)) = block.bar {
            let lines =
                self.typesetter
                    .prose_lines(&block.spans, self.body_face, 10., width, 0., 0);
            let height = self.measured_opening(&lines, 14., lines.len());
            self.room(height + 20.);
            self.text_lines(lines, 14., x, Ink::Body, None);
            self.room(20.);
            self.rect(x, self.y + 2., width, 7., Ink::Code);
            if zero != end {
                self.rect(
                    x + width * zero.min(end),
                    self.y + 2.,
                    width * (end - zero).abs(),
                    7.,
                    Ink::Accent,
                );
            }
            self.rect(x + (width - 0.7) * zero, self.y, 0.7, 11., Ink::Muted);
            self.y += 20.;
            return;
        }
        match &block.kind {
            BlockKind::Heading(_) => {
                flow.lead = self.place_heading(
                    blocks,
                    index,
                    position,
                    &mut headings[flow.next_heading],
                    flow.next_heading,
                );
                flow.next_heading += 1;
            }
            BlockKind::Text => {
                (flow.group_end, flow.lead) = self.place_text(blocks, index, position)
            }
            BlockKind::Rule => flow.lead = self.place_rule(blocks, index, position),
            BlockKind::Math => {
                let (x, width) = self.math_area(block, x, width, indent);
                let lines = self.math_lines(block, width);
                let before =
                    (self.block_gap(block) - self.preceding_gap(&blocks[..index])).max(0.0);
                self.space_before(
                    before,
                    self.text_opening(&lines, self.body_line, lines.len()),
                );
                for mut line in lines {
                    if !line.formulas.is_empty() {
                        line.tag.role = crate::pdf::TextRole::Formula;
                    }
                    let inset = (width - line.width).max(0.0) / 2.0;
                    self.text_lines(vec![line], self.body_line, x + inset, Ink::Body, None);
                }
                self.y += self.block_gap(block);
            }
            BlockKind::Footnote(_) => flow.lead = preceding,
            BlockKind::Contents { .. } | BlockKind::Title(_) => unreachable!("handled by layout"),
            BlockKind::PageBreak => {
                if self.pages.last().is_some_and(|page| !page.0.is_empty())
                    && blocks[index + 1..].iter().any(|block| {
                        !matches!(block.kind, BlockKind::Footnote(_) | BlockKind::PageBreak)
                    })
                {
                    self.start_section();
                }
            }

            BlockKind::Code => self.place_code(blocks, index, position, indent),
            BlockKind::TableRow { .. } => {
                flow.group_end = tables::end(blocks, index);
                let chart =
                    self.table_chart_height(block, blocks.get(flow.group_end), width, indent);
                let (x, width) = self.table_area(&blocks[index..flow.group_end], x, width, indent);
                let before =
                    (self.block_gap(block) - self.preceding_gap(&blocks[..index])).max(0.0);
                self.table(
                    &blocks[index..flow.group_end],
                    x,
                    width,
                    before,
                    preceding,
                    chart,
                );
            }
        }
    }
    fn place_heading(
        &mut self,
        blocks: &'a [Block],
        index: usize,
        position: Position,
        heading: &mut Heading,
        next_heading: usize,
    ) -> f64 {
        let Position {
            x,
            width,
            ink,
            preceding,
        } = position;
        let level = heading.level;
        let block = &blocks[index];
        debug_assert_eq!(heading.block, index);
        let metrics = self.heading_metrics(block, level);
        let HeadingLines {
            mut lines,
            label,
            label_offset,
            gutter,
        } = self.heading_lines(block, metrics, width);
        let heading_height = self.measured_opening(&lines, metrics.line, lines.len());
        let before = (metrics.before - self.preceding_gap(&blocks[..index])).max(0.0);
        let lead =
            preceding + heading_height + metrics.after + if preceding > 0.0 { before } else { 0.0 };
        let space = self
            .group_space(preceding, before)
            .after(heading_height + metrics.after);
        // A full-width headline must reserve the opening at column width.
        let resume = self.columns.resume_after_heading;
        if resume {
            self.columns.top = Some(self.y);
        }
        let opening = self.opening_height(&blocks[index + 1..], space, metrics.after);
        let keep = heading_height + metrics.after + opening;
        let page_height = self.geometry.bottom - self.geometry.top;
        let keep = if keep <= page_height {
            keep
        } else {
            heading_height + metrics.after
        };
        let keep = if level <= 2 {
            self.closing_section(&blocks[index + 1..], space)
                .map_or(keep, |section| {
                    keep.max(heading_height + metrics.after + section)
                })
        } else {
            keep
        };
        let keep = if preceding == 0.0 {
            let space = self.group_space(0.0, before);
            self.final_sections(&blocks[index..], space, heading_height + metrics.after)
                .map_or(keep, |tail| keep.max(tail))
        } else {
            keep
        };
        if resume {
            self.columns.top = None;
        }
        self.space_before(before, keep);
        heading.page_number = self.pages.len();
        self.mark(Mark::Destination {
            heading: next_heading,
            x: self.geometry.left,
            y: self.y - 10.0,
        });
        for (index, line) in lines.iter_mut().enumerate() {
            line.tag = crate::pdf::TextTag::new(level, index > 0 || label.is_some());
        }
        if let Some(mut label) = label {
            label.tag = crate::pdf::TextTag::new(level, false);
            if let Some(first) = lines.first() {
                let baseline = self.y
                    + (line_height(metrics.line, first) + first.ascent - first.descent) / 2.0;
                self.mark(Mark::Text {
                    x: x + label_offset,
                    baseline,
                    line: label,
                    ink: if self.style.heading_numbers_in_margin {
                        Ink::Accent
                    } else {
                        ink
                    },
                });
            } else {
                self.line(
                    x + label_offset,
                    self.y + 2.0,
                    metrics.line,
                    label,
                    Ink::Accent,
                );
            }
        }
        self.text_lines(
            lines,
            metrics.line,
            x + gutter,
            ink,
            block.marker.as_deref(),
        );
        // A table directly below the heading already has a top rule.
        if level == 2
            && self.style.section_rule > 0.0
            && !matches!(
                blocks.get(index + 1).map(|b| &b.kind),
                Some(BlockKind::TableRow { .. })
            )
        {
            self.rect(x, self.y + 1.5, width, self.style.section_rule, Ink::Rule);
        }
        self.y += metrics.after;

        lead
    }
    fn place_text(
        &mut self,
        blocks: &'a [Block],
        index: usize,
        position: Position,
    ) -> (usize, f64) {
        let Position {
            x,
            width,
            ink,
            preceding,
        } = position;
        let block = &blocks[index];
        let space = self.group_space(preceding, 0.0);
        let keep = self.text_group_height(blocks, index, space);
        if let Some(height) = keep
            && self.room(height)
            && Self::list_item(block)
        {
            let opening = self.list_opening(&blocks[index..], self.group_space(0.0, 0.0));
            self.room(opening);
        }
        // A lead-in may already have reserved just the opening lines.
        let prose = Prose {
            variant: self.tuning.variant(block).cloned(),
            break_line: self.tuning.break_line(block),
            fill: fine::LineFill::new(self.settings, block, self.reading_width(width)),
            tracking: self.tracking(&blocks[..index], block),
            column_edges: self.column_edges(block) && keep.is_none(),
            keep_short: self.settings.layout.balance() < 0
                && preceding == 0.
                && keep.is_none()
                && !block.item
                && block.quote_depth == 0
                && block.alert.is_none()
                && !block.definition
                && !block.definition_term
                && block
                    .spans
                    .iter()
                    .all(|s| s.image.is_none() && s.footnote.is_none() && s.math.is_none())
                && !(index > 0 && Block::has_figure_text(&blocks[index - 1], Some(block))),
        };
        let start = self.y;
        let notes_before = self.note_height;
        let mut segment = Vec::new();
        let mut marker = block.marker.as_deref();
        let (face, size, line, quote_gap) = self.prose_metrics(block);
        let before = quote_gap;
        let after = self.prose_gap(block);
        if Self::list_item(block) {
            let list = self.prepared_list.as_mut().unwrap();
            let item = list.suffix_len - (blocks.len() - index);
            let mut lines = std::mem::take(&mut list.lines[item]);
            for line in &mut lines {
                line.tag.member = crate::pdf::Member::Body(block.indent.max(1));
            }
            if !lines.is_empty() {
                self.y += before;
                self.text_lines(lines, line, x, ink, marker);
                self.y += after;
            }
            return (index + 1, 0.0);
        }
        let mut first_indent =
            paragraph_indent(self.style, self.body_size, &blocks[..index], block);
        if let Some(alert) = block.alert {
            if !block.spans.iter().any(|span| span.image.is_some()) {
                let group_end = index + alert_len(&blocks[index..]);
                let before =
                    (self.style.blocks.alert - self.preceding_gap(&blocks[..index])).max(0.0);
                self.alert_block(&blocks[index..group_end], alert, x, width, before);
                return (group_end, 0.0);
            }
            self.room(self.body_line * 3.0);
            let accent = self.heading_face.with_emphasis(true, false);
            let alert = super::alert_title(self.alert_language, alert);
            let label = alert.to_owned();
            let label_size = self.style.table.size;
            let label_gap = 3.0;
            self.text_block(
                &[plain(label)],
                accent,
                label_size,
                self.alert_line(),
                0.0,
                label_gap,
                x,
                self.reading_width(width),
                Ink::Accent,
                marker.take(),
                0.0,
                Prose::default(),
            );
        }
        for span in &block.spans {
            if let Some(image) = self.image(span) {
                if !segment.is_empty() {
                    self.text_block(
                        &segment,
                        face,
                        size,
                        line,
                        before,
                        7.0,
                        x,
                        self.reading_width(width),
                        ink,
                        marker.take(),
                        first_indent,
                        prose.clone(),
                    );
                    segment.clear();
                    first_indent = 0.0;
                }
                let explicit = Block::has_figure_text(block, blocks.get(index + 1));
                let (w, h, caption_lines, keep) =
                    self.image_layout(block, span, &image, width, explicit);
                self.room(keep);
                let y = self.y;
                self.record_source(span.source.as_ref().map(|source| source.start), y, h);
                self.mark(Mark::Image {
                    x: x + (width - w) / 2.0,
                    y,
                    w,
                    h,
                    image,
                    alt: span.text.clone(),
                });
                self.y += h + 5.0 * self.tuning.figure_gap(block);
                self.text_lines(
                    caption_lines,
                    self.style.graphics.caption_line,
                    x,
                    Ink::Muted,
                    None,
                );
                if !explicit {
                    self.y += 6.0 * self.tuning.figure_gap(block);
                }
            } else if span.image.is_some() {
                segment.push(self.unavailable_image(span));
            } else {
                segment.push(span.clone());
            }
        }
        self.text_block(
            &segment,
            face,
            size,
            line,
            before,
            after,
            x,
            self.reading_width(width),
            ink,
            marker,
            first_indent,
            prose,
        );

        let lead = if keep.is_some() && !block.item {
            preceding + (self.y - start) + (self.note_height - notes_before)
        } else {
            0.0
        };
        (index + 1, lead)
    }
    fn unavailable_image(&self, span: &Span) -> Span {
        let description = if span.text.is_empty() {
            tr("Image", "Bilde")
        } else {
            &span.text
        };
        let (status, link) = match &span.image {
            Some(ImageSource::Remote(url)) => {
                let status = self
                    .remote_images
                    .map_or(crate::assets::Status::Blocked, |images| images.status(url));
                let label = match status {
                    crate::assets::Status::Blocked => tr(
                        "External image awaiting permission",
                        "Eksternt bilde venter på tillatelse",
                    ),
                    crate::assets::Status::Loading => tr("Loading image", "Laster inn bilde"),
                    _ => tr("Image unavailable", "Bildet er utilgjengelig"),
                };
                (label, Some(url.clone()))
            }
            _ => (tr("Image unavailable", "Bildet er utilgjengelig"), None),
        };
        Span {
            text: format!("{description} · {status}"),
            italic: true,
            link,
            source: span.source.clone(),
            ..Span::default()
        }
    }
    fn place_rule(&mut self, blocks: &'a [Block], index: usize, position: Position) -> f64 {
        let Position {
            x,
            width,
            preceding,
            ..
        } = position;
        let space = self.style.rule_space;
        let opening = self.opening_height(
            &blocks[index + 1..],
            self.group_space(preceding, 0.0).after(space),
            0.0,
        );
        // A page or column break already separates the two
        // passages. Don't carry a divider or its gap to the top.
        let at_break = self.y == self.flow_top()
            && (self.y == self.geometry.top || self.columns.left_end.is_some())
            && index > 0
            && !matches!(blocks[index - 1].kind, BlockKind::PageBreak);
        if at_break || (opening == 0.0 && self.y + space > self.body_bottom()) {
            return 0.0;
        }
        if self.room((space + opening).min(self.geometry.bottom - self.geometry.top)) {
            return 0.0;
        }
        let lead = preceding + space;
        let length = if self.style.rule_width == 0.0 {
            width
        } else {
            width.min(self.style.rule_width)
        };
        self.rect(
            x + (width - length) / 2.0,
            self.y + space / 3.0,
            length,
            self.style.rule_weight,
            Ink::Accent,
        );
        self.y += space;

        lead
    }
    fn place_code(&mut self, blocks: &'a [Block], index: usize, position: Position, indent: f64) {
        let Position { x, width, .. } = position;
        let block = &blocks[index];
        let before = (self.block_gap(block) - self.preceding_gap(&blocks[..index])).max(0.0);
        if let Some(scene) = block.diagram() {
            let (x, scale) = self.diagram_layout(scene, width, indent);
            let diagram = diagram::Diagram::prepare(
                scene.clone(),
                &mut self.typesetter,
                self.secondary_body_face,
                self.style.graphics.diagram_size,
            );
            let height = diagram.height * scale;
            self.space_before(before, height);
            self.record_source(block.source_start, self.y, height);
            self.mark(Mark::Diagram {
                x,
                y: self.y,
                scale,
                diagram,
            });
            self.y += height + self.block_gap(block);
        } else {
            self.code_block(block, x, width, before);
        }
    }
}
