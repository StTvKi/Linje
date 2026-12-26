//! Map the shared editor's Unicode offsets to Linje Layout boxes. A flowing story
//! retains one source header across pages, so interpolate within its measured
//! fragments. No extra layout pass or changes to the document are needed.
use super::*;
use ark_desktop::{READING_HEIGHT, paper::ReadingLine, preview::PreviewMovement};

impl Editor {
    pub(super) fn source_start(&self, line: usize) -> usize {
        self.outline
            .get(line.saturating_sub(1))
            .map_or_else(|| self.doc.text.chars().count(), |entry| entry.start)
    }

    fn story_span(&self, line: usize) -> (usize, usize) {
        let start = self.source_start(line);
        let end = self
            .outline
            .iter()
            .skip(line)
            .find(|e| e.owner != line)
            .map_or_else(|| self.doc.text.chars().count(), |e| e.start);
        (start, end.saturating_sub(start).max(1))
    }

    fn page_position(&self, index: usize, stride: f32, scale: f32) -> Option<f32> {
        let line = self.outline.partition_point(|e| e.start <= index);
        let entry = self.outline.get(line.checked_sub(1)?)?;
        let owner = entry.owner;
        let blocks = &self.paper.blocks;
        let first = blocks
            .iter()
            .position(|b| b.frame.line == owner || b.group_line == owner)?;
        let (start, length) = self.story_span(owner);
        let fraction = (index.saturating_sub(start) as f64 / length as f64).min(1.);
        let story = || {
            blocks[first..]
                .iter()
                .take_while(|b| b.frame.line == blocks[first].frame.line)
        };
        let mut distance = fraction * story().map(|b| b.frame.rect.h).sum::<f64>();
        let mut position = None;
        for b in story() {
            let r = b.frame.rect;
            position = Some(b.page as f32 * stride + (r.y + distance.min(r.h)) as f32 * scale);
            if distance <= r.h {
                break;
            }
            distance -= r.h;
        }
        position
    }

    pub(super) fn preview_target(
        &mut self,
        ui: &Ui,
        stride: f32,
        scale: f32,
        height: f32,
    ) -> Option<f32> {
        let movement = self.sync.preview_movement.take()?;
        let index = self.sync.source?;
        if index == 0 {
            return Some(0.);
        }
        if matches!(movement, PreviewMovement::Scroll(_)) && index >= self.doc.text.chars().count()
        {
            return Some(self.paper.pages as f32 * stride);
        }
        let y = self.page_position(index, stride, scale)?;
        if matches!(movement, PreviewMovement::Reveal) {
            let id = ui.make_persistent_id(egui::IdSalt::new(("preview", self.generation)));
            let top = egui::scroll_area::State::load(ui.ctx(), id)
                .unwrap_or_default()
                .clamped_offset()
                .y;
            if (top + 8. ..=top + height - 8.).contains(&y) {
                return None;
            }
        }
        Some((y - height * READING_HEIGHT).max(0.))
    }

    fn source_position(&self, page: usize, y: f64) -> Option<usize> {
        let blocks = &self.paper.blocks;
        let distance = |b: &crate::paper::Block| {
            let r = b.frame.rect;
            (r.y - y).max(y - r.y - r.h).max(0.)
        };
        let b = blocks
            .iter()
            .filter(|b| b.page == page)
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))?;
        let line = b.frame.line;
        let (start, length) = self.story_span(line);
        let mut before = 0.;
        let mut total = 0.;
        for part in blocks.iter().filter(|part| part.frame.line == line) {
            total += part.frame.rect.h;
            if part.page < page {
                before += part.frame.rect.h;
            }
        }
        let r = b.frame.rect;
        let progress = (before + (y - r.y).max(0.).min(r.h)) / total.max(1.);
        Some(start + (progress * length.saturating_sub(1) as f64) as usize)
    }

    pub(super) fn follow_preview_scroll(
        &mut self,
        ui: &Ui,
        scroll: &egui::scroll_area::ScrollAreaOutput<f32>,
        stride: f32,
        scale: f32,
    ) {
        let height = scroll.inner_rect.height();
        let max = (scroll.content_size.y - height).max(0.);
        let offset = scroll.state.clamped_offset().y;
        // Compare with the requested offset, including programmatic jumps and
        // resize clamping, so the two panes never feed back into each other.
        if self.sync.paused || (offset - scroll.inner.clamp(0., max)).abs() <= 0.5 {
            return;
        }
        let source = if offset <= 0.5 {
            Some(0)
        } else if offset >= max - 0.5 {
            Some(self.doc.text.chars().count())
        } else {
            let y = offset + height * READING_HEIGHT;
            self.source_position((y / stride) as usize, (y % stride / scale) as f64)
        };
        if let Some(source) = source {
            self.sync.preview_scrolled(Some(ReadingLine::at(source)));
            ui.ctx().request_repaint();
        }
    }
}
