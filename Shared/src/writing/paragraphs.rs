//! Hard line breaks isolate shaping and word wrapping. Keep each paragraph's
//! rows at just one width so a resize can replace them in bounded steps.
use super::{LAYOUT_BYTES, LayoutJob, egui};
use egui::{Galley, epaint::text::FontsView};
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Paragraphs {
    parts: Vec<Arc<Galley>>,
    pub(super) pending: bool,
}

impl Paragraphs {
    pub(super) fn supports(text: &str) -> bool {
        text.len() > LAYOUT_BYTES && text.split('\n').all(|line| line.len() <= LAYOUT_BYTES)
    }

    pub(super) fn layout(
        &mut self,
        fonts: &mut FontsView<'_>,
        job: LayoutJob,
        scale: f32,
        viewport: Option<egui::Rect>,
        settled: bool,
    ) -> Galley {
        let width = job.wrap.max_width;
        // During a resize the text and styles are unchanged. An edit, theme
        // change or new atlas always produces a complete current layout.
        self.pending = false;
        if let Some(view) = viewport {
            let mut top = 0.;
            // While dragging, spend work only near the viewport. Once
            // the width stabilizes, converge in bounded batches.
            const BUDGET: usize = 256 * 1024;
            let mut budget = if settled || job.text.len() <= BUDGET {
                BUDGET
            } else {
                0
            };
            for g in &mut self.parts {
                let start = top;
                top += g.rect.height();
                if g.job.wrap.max_width == width {
                    continue;
                }
                let visible =
                    top >= view.top() - view.height() && start <= view.bottom() + view.height();
                if visible || budget > 0 {
                    let mut part = (*g.job).clone();
                    part.wrap.max_width = width;
                    budget = budget.saturating_sub(part.text.len() + 1);
                    *g = fonts.layout_job(part);
                    top = start + g.rect.height();
                } else {
                    self.pending = true;
                }
            }
        } else {
            let count = job.text.split('\n').count();
            let mut offset = 0;
            let mut parts = Vec::with_capacity(count);
            for (i, text) in job.text.split('\n').enumerate() {
                let part = super::section(&job, offset..offset + text.len());
                // Try both ends. Inserting a newline shifts the paragraph
                // indices that follow, while their text and colours can match.
                let from_end = self.parts.len().checked_sub(count - i);
                let previous = self
                    .parts
                    .get(i)
                    .filter(|g| *g.job == part)
                    .or_else(|| self.parts.get(from_end?).filter(|g| *g.job == part));
                parts.push(previous.cloned().unwrap_or_else(|| fonts.layout_job(part)));
                offset += text.len() + 1;
            }
            self.parts = parts;
        }
        let mut galley = Galley::concat(Arc::new(job), &self.parts, scale);
        super::indent(&mut galley);
        galley
    }
}
