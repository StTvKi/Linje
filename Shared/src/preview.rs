//! Virtualized page display for both editors. Each view owns its zoom and textures.
use crate::locale::tr_format;
use crate::{
    READING_HEIGHT, native,
    page_layout::Change,
    paper::{self, Paper, ReadingLine},
    toolbar::Zoom,
};
use eframe::egui::{self, Vec2};
use std::collections::HashMap;

const PANE_MARGIN: i8 = 18;

fn page_frame(root: &egui::Ui) -> egui::Frame {
    egui::Frame::side_top_panel(&root.ctx().global_style())
        .fill(crate::chrome::ink(root, "workspace"))
        .inner_margin(PANE_MARGIN)
}

fn default_page_width(width: f32, outline: bool) -> f32 {
    let margin = f32::from(PANE_MARGIN);
    let preferred = width * 0.56 - margin;
    let editor_min = if outline {
        185.0_f32.min(width * 0.60) + margin
    } else {
        355.0_f32.min(width * 0.66)
    };
    preferred.min(width - editor_min)
}

pub fn page_panel(root: &mut egui::Ui, id: &'static str, outline: bool) -> egui::Panel {
    egui::Panel::right(id)
        .exact_size(default_page_width(root.available_width(), outline))
        .resizable(false)
        .frame(page_frame(root))
}

pub fn split_panel(root: &mut egui::Ui, outline: bool, draw: impl FnOnce(&mut egui::Ui)) {
    // Measure only the space that remains after tools, navigation and layout.
    let width = root.available_width();
    let page_min = (width * 0.32).min(210.);
    let editor_min = (width * 0.56).min(230.);
    crate::chrome::Divider::Split.show(
        root,
        "preview",
        page_frame(root),
        default_page_width(width, outline),
        page_min..=width - editor_min,
        draw,
    );
}

pub fn full_page(root: &mut egui::Ui, draw: impl FnOnce(&mut egui::Ui)) {
    egui::CentralPanel::default()
        .frame(
            egui::Frame::central_panel(&root.ctx().global_style())
                .fill(crate::chrome::ink(root, "workspace"))
                .inner_margin(PANE_MARGIN),
        )
        .show(root, draw);
}

pub fn source_frame(root: &egui::Ui, margin: i8) -> egui::Frame {
    egui::Frame::central_panel(&root.ctx().global_style())
        .fill(crate::chrome::ink(root, "source"))
        .inner_margin(margin)
}

pub fn editor_panel<T>(
    root: &mut egui::Ui,
    editor: &mut T,
    tools: impl FnOnce(&mut T, &mut egui::Ui),
    edit: impl FnOnce(&mut T, &mut egui::Ui),
) {
    egui::CentralPanel::default()
        .frame(source_frame(root, 0))
        .show(root, |ui| {
            let spacing = ui.spacing().item_spacing.y;
            ui.spacing_mut().item_spacing.y = 0.;
            tools(editor, ui);
            egui::Frame::new().inner_margin(PANE_MARGIN).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = spacing;
                edit(editor, ui);
            });
        });
}

pub fn text_margin(ui: &egui::Ui, font: &egui::FontId, lines: Option<usize>) -> egui::Margin {
    let mut margin = egui::Margin::symmetric(4, 2);
    if let Some(lines) = lines {
        let digits = 1 + lines.max(1).ilog10();
        // Line numbers stay monospaced even with proportional source text.
        let gutter = egui::FontId::monospace(font.size);
        let width = ui.fonts_mut(|fonts| fonts.glyph_width(&gutter, '0'));
        margin.left = (digits as f32 * width + 18.).ceil() as i8;
    }
    margin
}

#[derive(Default)]
pub struct ScrollSync {
    pub edit_source: Option<usize>,
    pub caret: Option<usize>,
    pub line_column: (usize, usize),
    pub source: Option<usize>,
    pub paused: bool,
    editor_target: Option<ReadingLine>,
    editor_click: bool,
    pub editor_anchor: Option<usize>,
    pub editor_width: Option<f32>,
    pub preview_movement: Option<PreviewMovement>,
    pub reset_editor: bool,
    pub reset_preview: bool,
    pub destination: Option<paper::PagePosition>,
    /// A transient reading marker, independent of the cached and printed pages.
    pub highlight: Option<(paper::PagePosition, f32)>,
}

#[derive(Clone, Copy, PartialEq)]
pub struct PreviewGeometry {
    viewport: Vec2,
    sheet: Vec2,
    stride: f32,
    fit: bool,
}

impl PreviewGeometry {
    pub fn new(viewport: Vec2, paper: Vec2, zoom: Zoom, gap: f32) -> Self {
        let sheet = paper * zoom.scale();
        Self {
            viewport,
            sheet,
            stride: sheet.y + gap,
            fit: matches!(zoom, Zoom::Fit(_)),
        }
    }

    // Keep the same point on the same sheet under the pointer. Page gaps
    // and the workspace around a centered sheet do not scale with the paper.
    pub fn reanchor(self, old: Self, offset: Vec2, pointer: Option<Vec2>) -> Vec2 {
        if self.fit && old.fit {
            return Vec2::new(0.0, offset.y / old.stride * self.stride);
        }
        let before = pointer.unwrap_or(old.viewport * 0.5);
        let after = pointer.unwrap_or(self.viewport * 0.5);
        let left = ((old.viewport.x - old.sheet.x) * 0.5).max(0.0);
        let x = ((offset.x + before.x - left) / old.sheet.x).clamp(0.0, 1.0);
        let y = offset.y + before.y;
        let page = (y / old.stride).floor();
        let fraction = ((y - page * old.stride) / old.sheet.y).min(1.0);
        let top = if self.fit {
            page * self.stride
        } else if pointer.is_none() && offset.y <= 0.5 {
            0.0
        } else {
            page * self.stride + fraction * self.sheet.y - after.y
        };
        Vec2::new(x * self.sheet.x - after.x, top)
    }
}

pub enum PreviewMovement {
    Reveal,
    Align,
    Scroll(ReadingLine),
    TitlePage(u32),
    Contents,
}

impl PreviewMovement {
    fn position(&self, paper: &Paper, source: Option<usize>) -> Option<paper::PagePosition> {
        match self {
            Self::Contents => paper
                .contents_page()
                .map(|page| paper::PagePosition { page, y: 0. }),
            Self::TitlePage(number) => Some(paper::PagePosition {
                page: paper.title_page_index(*number),
                y: 0.0,
            }),
            Self::Scroll(line) => {
                let mut position = paper.position_for_source(line.start)?;
                if let Some(next) = paper.position_for_source(line.next)
                    && next.page == position.page
                    && next.y > position.y
                {
                    position.y += f64::from(line.fraction) * (next.y - position.y);
                }
                Some(position)
            }
            Self::Reveal | Self::Align => {
                source.and_then(|source| paper.position_for_source(source))
            }
        }
    }
}

impl ScrollSync {
    pub fn new(paused: bool) -> Self {
        Self {
            paused,
            ..Default::default()
        }
    }

    pub fn reset_document(&mut self) {
        *self = Self {
            paused: self.paused,
            reset_preview: true,
            reset_editor: true,
            ..Default::default()
        };
    }

    pub fn toggle(&mut self) {
        self.paused = !self.paused;
        self.editor_target = None;
        self.editor_click = false;
        self.preview_movement = None;
        if !self.paused
            && let Some(anchor) = self.editor_anchor
        {
            self.editor_moved(anchor, PreviewMovement::Align);
        }
    }

    pub fn layout_changed(&mut self, change: Change) {
        if self.paused {
            return;
        }
        match change {
            Change::TitlePage => {
                self.preview_movement = Some(PreviewMovement::TitlePage(
                    crate::document::TitlePage::FRONT,
                ))
            }
            Change::ContentsTitle => self.preview_movement = Some(PreviewMovement::Contents),
            Change::Layout => {
                if let Some(anchor) = self.source.or(self.editor_anchor) {
                    self.editor_moved(anchor, PreviewMovement::Align);
                } else {
                    self.preview_movement = None;
                }
            }
        }
    }

    pub fn layout_rebuilt(&mut self, has_title_page: bool) {
        self.destination = None;
        if self.paused {
            return;
        }
        if !has_title_page && matches!(self.preview_movement, Some(PreviewMovement::TitlePage(_))) {
            self.preview_movement = Some(PreviewMovement::Reveal);
        } else {
            self.preview_movement.get_or_insert(PreviewMovement::Reveal);
        }
    }

    pub fn editor_moved(&mut self, source: usize, movement: PreviewMovement) {
        if self.paused {
            return;
        }
        self.request_preview(source, movement);
    }

    fn request_preview(&mut self, source: usize, movement: PreviewMovement) {
        self.source = Some(source);
        self.preview_movement = Some(movement);
        self.destination = None;
    }

    pub fn preview_scrolled(&mut self, source: Option<ReadingLine>) {
        if self.paused || self.editor_click {
            return;
        }
        self.source = source.map(|line| line.start);
        self.editor_target = source;
    }

    pub fn preview_clicked(&mut self, source: usize) {
        self.source = Some(source);
        self.editor_target = Some(ReadingLine::at(source));
        self.editor_click = true;
        self.preview_movement = None;
    }

    pub fn editor_area(&mut self, _ui: &egui::Ui, id: &str) -> egui::ScrollArea {
        let area = egui::ScrollArea::vertical().id_salt(id).animated(false);
        if std::mem::take(&mut self.reset_editor) {
            area.vertical_scroll_offset(0.0)
        } else {
            area
        }
    }

    pub fn editor_target(&mut self, ui: &egui::Ui, id: egui::Id) -> Option<ReadingLine> {
        let resized = self
            .editor_width
            .replace(ui.available_width())
            .is_some_and(|old| (old - ui.available_width()).abs() > 0.5);
        let target = self.editor_target.take();
        if std::mem::take(&mut self.editor_click)
            && let Some(ReadingLine { start: source, .. }) = target
        {
            let mut state = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::one(line_cursor(source))));
            state.store(ui.ctx(), id);
            ui.memory_mut(|m| m.request_focus(id));
            self.caret = Some(source);
        }
        target.or_else(|| {
            resized
                .then_some(self.editor_anchor)
                .flatten()
                .map(ReadingLine::at)
        })
    }

    // Both editors and the preview align the reading line at the same relative
    // height. A passive scroll only moves the viewport, never the selection.
    pub fn editor_response(
        &mut self,
        ui: &egui::Ui,
        output: &egui::text_edit::TextEditOutput,
        viewport: egui::Rect,
        target: Option<ReadingLine>,
        jump: Option<usize>,
    ) -> bool {
        let caret = output.cursor_range.map(|range| range.primary.index.0);
        let clicked = output.response.clicked();
        let active = output.response.changed()
            || clicked
            || (output.response.has_focus() && caret != self.caret);
        self.caret = caret;
        if let Some(source) = jump.or(caret.filter(|_| active)) {
            if clicked {
                // A single click is an explicit navigation request even when paused.
                self.request_preview(source, PreviewMovement::Align);
            } else {
                self.editor_moved(source, PreviewMovement::Reveal);
            }
            ui.ctx().request_repaint();
            return true;
        }
        if let Some(line) = target {
            let at = |source| output.galley.pos_from_cursor(line_cursor(source));
            let start = at(line.start);
            let advance = if line.fraction > 0. {
                (at(line.next).top() - start.top()) * line.fraction
            } else {
                0.
            };
            let shift = advance + ui.spacing().item_spacing.y - viewport.height() * READING_HEIGHT;
            let rect = start.translate(output.galley_pos.to_vec2() + Vec2::new(0.0, shift));
            ui.scroll_to_rect(rect, Some(egui::Align::Min));
            return true;
        }
        false
    }

    pub fn editor_scrolled(
        &mut self,
        ui: &egui::Ui,
        scroll: &egui::scroll_area::ScrollAreaOutput<(egui::text_edit::TextEditOutput, f32, bool)>,
    ) {
        let (output, initial, handled) = &scroll.inner;
        let max = (scroll.content_size.y - scroll.inner_rect.height()).max(0.0);
        let offset = scroll.state.clamped_offset().y;
        let y = scroll.inner_rect.top() + scroll.inner_rect.height() * READING_HEIGHT + offset
            - initial
            - output.galley_pos.y;
        let line = if offset <= 0.5 {
            ReadingLine::at(0)
        } else if offset >= max - 0.5 {
            ReadingLine::at(output.galley.end().index.0)
        } else {
            let cursor = output.galley.cursor_from_pos(Vec2::new(0.0, y));
            let start = cursor.index.0;
            output
                .galley
                .rows
                .get(output.galley.layout_from_cursor(cursor).row)
                .map_or(ReadingLine::at(start), |row| {
                    let next = start + row.char_count_including_newline().0;
                    ReadingLine::between(
                        start,
                        next,
                        (y - row.rect().top()) / row.rect().height().max(1.),
                    )
                })
        };
        self.editor_anchor = Some(line.start);
        if !handled && !self.paused && (offset - initial.clamp(0.0, max)).abs() > 0.5 {
            self.editor_moved(line.start, PreviewMovement::Scroll(line));
            ui.ctx().request_repaint();
        }
    }

    fn preview_movement(&mut self, layout_current: bool, resized: bool) -> Option<PreviewMovement> {
        if layout_current {
            self.preview_movement
                .take()
                .or((resized && !self.paused).then_some(PreviewMovement::Align))
        } else {
            None
        }
    }
}

fn line_cursor(index: usize) -> egui::text::CCursor {
    egui::text::CCursor {
        index: index.into(),
        prefer_next_row: true,
    }
}

fn raster_width(width: f32, aspect: f64, limit: usize) -> usize {
    let max_width = limit
        .min((limit as f64 * aspect).floor() as usize)
        .min(1600);
    ((width.ceil() as usize).div_ceil(64) * 64).clamp(64, max_width.max(64))
}

pub struct PageView {
    id: String,
    pub zoom: Zoom,
    geometry: Option<PreviewGeometry>,
    scroll_limit: Vec2,
    raster: usize,
    resize_until: f64,
    pages: HashMap<usize, egui::TextureHandle>,
}

impl PageView {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            zoom: Zoom::default(),
            geometry: None,
            scroll_limit: Vec2::ZERO,
            raster: 0,
            resize_until: 0.,
            pages: HashMap::new(),
        }
    }

    pub fn clear(&mut self) {
        self.pages.clear();
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        paper: &Paper,
        sync: &mut ScrollSync,
        interactive: bool,
        layout_current: bool,
    ) {
        let (page_width, page_height) = paper.dimensions();
        let viewport = ui.available_rect_before_wrap();
        let size = Vec2::new(page_width as f32, page_height as f32);
        self.zoom.update_fit(
            ((viewport.width() - 24.).max(1.) / size.x)
                .min((viewport.height() - 16.).max(1.) / size.y),
        );
        let pointer = if interactive && ui.rect_contains_pointer(viewport) && self.zoom.wheel(ui) {
            ui.input(|input| input.pointer.hover_pos().map(|p| p - viewport.min))
        } else {
            None
        };
        let spacing = ui.spacing().item_spacing.y;
        let geometry = PreviewGeometry::new(viewport.size(), size, self.zoom, 16. + spacing);
        let width = geometry.sheet.x;
        let height = geometry.sheet.y;
        let mut pixels = raster_width(
            width * ui.ctx().pixels_per_point(),
            page_width / page_height,
            ui.input(|input| input.max_texture_side),
        );
        // Scale the visible textures during resize or zoom. Redraw once at the
        // final resolution without accumulating a second set of page images.
        let now = ui.input(|i| i.time);
        if self
            .geometry
            .is_some_and(|old| old.viewport != geometry.viewport || old.sheet != geometry.sheet)
        {
            self.resize_until = now + 0.1;
        }
        if now < self.resize_until && !self.pages.is_empty() && self.raster != pixels {
            pixels = self.raster;
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(self.resize_until - now));
        }
        if self.raster != pixels {
            self.raster = pixels;
            self.clear();
        }
        let stride = geometry.stride;
        let row_height = stride - spacing;
        let viewport_height = ui.available_height();
        let max_offset = (stride * paper.page_count() as f32 - spacing - viewport_height).max(0.0);
        let reading_height = viewport_height * READING_HEIGHT;
        let id = ui.make_persistent_id(egui::IdSalt::new(self.id.as_str()));
        let mut origin = egui::scroll_area::State::load(ui.ctx(), id)
            .unwrap_or_default()
            .clamped_offset();
        let previous_geometry = self.geometry.replace(geometry);
        if let Some(old) = previous_geometry
            && old != geometry
        {
            origin = geometry.reanchor(old, origin, pointer);
        }
        let previous = origin.y;
        let horizontal = if sync.reset_preview {
            0.0
        } else {
            origin.x.clamp(0.0, (width - viewport.width()).max(0.0))
        };
        let paper_changed = previous_geometry
            .is_some_and(|old| (old.sheet.x / old.sheet.y - width / height).abs() > 0.001);
        let movement = sync.preview_movement(layout_current, paper_changed);
        let offset = if std::mem::take(&mut sync.reset_preview) {
            0.0
        } else if layout_current && let Some(position) = sync.destination.take() {
            (position.page as f32 * stride + height * (position.y / page_height) as f32
                - reading_height)
                .clamp(0.0, max_offset)
        } else {
            let y = movement
                .as_ref()
                .and_then(|movement| movement.position(paper, sync.source))
                .map(|position| {
                    position.page as f32 * stride + height * (position.y / page_height) as f32
                });
            match y {
                Some(y) if matches!(movement, Some(PreviewMovement::Contents)) => y,
                Some(y)
                    if matches!(
                        movement,
                        Some(
                            PreviewMovement::Align
                                | PreviewMovement::Scroll(_)
                                | PreviewMovement::TitlePage(_)
                        )
                    ) || y < previous + 16.0
                        || y > previous + viewport_height - 24.0 =>
                {
                    y - reading_height
                }
                _ => previous,
            }
            .clamp(0.0, max_offset)
        };
        // egui runs its overscroll spring against the previous frame's bounds
        // before measuring the rows. A zoom or reflow can legitimately put the
        // reading point beyond those bounds. Don't turn that into a fling.
        let skip_spring = (horizontal > self.scroll_limit.x || offset > self.scroll_limit.y)
            && ui.spacing().scroll.kinetic.rubber_band;
        if skip_spring {
            ui.spacing_mut().scroll.kinetic.rubber_band = false;
        }
        let scroll = egui::ScrollArea::both()
            .id_salt(self.id.as_str())
            // The dividers already bound the viewport. egui's 64-point minimum
            // would expand a compact preview into the neighbouring panel.
            .min_scrolled_width(0.)
            // Native save panels can consume a mouse-up event. Never pan the sheet
            // on desktop pointer movement. Keep touch, wheel and scrollbar input.
            .scroll_source(if interactive {
                Default::default()
            } else {
                egui::scroll_area::ScrollSource::NONE
            })
            .auto_shrink([false, false])
            .scroll_offset(Vec2::new(horizontal, offset))
            .show_rows(ui, row_height, paper.page_count(), |ui, visible| {
                ui.set_width(ui.available_width().max(width));
                self.pages.retain(|index, _| visible.contains(index));
                for page in visible {
                    ui.allocate_ui(Vec2::new(ui.available_width(), row_height), |ui| {
                        // Keep the actual page spacing equal to the virtual scroll stride.
                        ui.set_min_height(row_height);
                        // show_rows includes a spare row. Keep its place without
                        // rasterizing an entire page outside the scroll area.
                        let top = ui.max_rect().top();
                        if top >= ui.clip_rect().bottom() || top + height <= ui.clip_rect().top() {
                            return;
                        }
                        let texture = self.pages.entry(page).or_insert_with(|| {
                            ui.ctx().load_texture(
                                tr_format!("PDF page {}", "PDF-side {}", page + 1),
                                paper.preview(page, pixels),
                                egui::TextureOptions::LINEAR,
                            )
                        });
                        ui.vertical_centered(|ui| {
                            let response = ui.add(
                                egui::Image::new((texture.id(), Vec2::new(width, height)))
                                    .fit_to_exact_size(geometry.sheet)
                                    .alt_text(tr_format!("PDF page {}", "PDF-side {}", page + 1))
                                    .sense(egui::Sense::click()),
                            );
                            if layout_current
                                && let Some((position, line_height)) =
                                    sync.highlight.filter(|(p, _)| p.page == page)
                            {
                                let scale = height / page_height as f32;
                                let mut band = response.rect;
                                band.min.y += position.y as f32 * scale;
                                band.max.y =
                                    (band.min.y + line_height * scale).min(response.rect.bottom());
                                let color = crate::chrome::color("focus", false);
                                ui.painter()
                                    .rect_filled(band, 0., color.gamma_multiply(0.14));
                                band.max.x = band.min.x + 4.;
                                ui.painter().rect_filled(band, 0., color);
                            }
                            if !interactive || !layout_current {
                                return;
                            }
                            if let Some(pointer) = response
                                .interact_pointer_pos()
                                .or_else(|| response.hover_pos())
                            {
                                let x = f64::from((pointer.x - response.rect.left()) / width)
                                    * page_width;
                                let y = f64::from((pointer.y - response.rect.top()) / height)
                                    * page_height;
                                let Some(link) = paper.preview_link(page, x, y) else {
                                    if response.clicked()
                                        && let Some(source) = paper.source_at(page, x, y)
                                    {
                                        sync.preview_clicked(source);
                                        if response.double_clicked() {
                                            sync.edit_source = Some(source);
                                        }
                                        ui.ctx().request_repaint();
                                    }
                                    return;
                                };
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                let clicked = response.clicked();
                                let tooltip = match &link {
                                    paper::PreviewLink::External { title, .. } => title.as_deref(),
                                    paper::PreviewLink::Internal(dest) => paper.note_preview(dest),
                                };
                                if let Some(text) = tooltip {
                                    response.on_hover_text(text);
                                }
                                if clicked {
                                    match link {
                                        paper::PreviewLink::Internal(position) => {
                                            if let Some(source) = position.source {
                                                sync.preview_clicked(source);
                                            }
                                            sync.destination = Some(paper::PagePosition {
                                                page: position.page,
                                                y: position.y,
                                            });
                                            ui.ctx().request_repaint();
                                        }
                                        paper::PreviewLink::External { url, .. } => {
                                            #[cfg(windows)]
                                            native::open_url(&url);
                                            #[cfg(target_os = "macos")]
                                            if let Some(url) =
                                                objc2_foundation::NSURL::URLWithString(
                                                    &objc2_foundation::NSString::from_str(&url),
                                                )
                                            {
                                                native::open_url(&url);
                                            }
                                        }
                                    }
                                }
                            }
                        });
                    });
                }
            });
        if skip_spring {
            ui.spacing_mut().scroll.kinetic.rubber_band = true;
        }
        self.scroll_limit = (scroll.content_size - scroll.inner_rect.size()).max(Vec2::ZERO);
        let actual_offset = scroll.state.clamped_offset().y;
        let actual_max = self.scroll_limit.y;
        // Compare against the clamped request so a layout or viewport change cannot echo back.
        if interactive
            && layout_current
            && !sync.paused
            && (actual_offset - offset.clamp(0.0, actual_max)).abs() > 0.5
        {
            let (page, page_x, page_y) = if actual_offset <= 0.5 {
                (0, 0.0, 0.0)
            } else {
                let y = actual_offset + scroll.inner_rect.height() * READING_HEIGHT;
                let page_left = scroll.inner_rect.left()
                    + ((scroll.inner_rect.width() - width) * 0.5).max(0.0)
                    - scroll.state.clamped_offset().x;
                let page_x = ui.input(|input| {
                    input
                        .pointer
                        .hover_pos()
                        .map(|pos| (pos.x - page_left) / width)
                        .filter(|x| (0.0..=1.0).contains(x))
                        .map_or(0.0, |x| f64::from(x) * page_width)
                });
                (
                    (y / stride) as usize,
                    page_x,
                    f64::from((y % stride / height).min(1.0)) * page_height,
                )
            };
            let source = paper
                .reading_line_at(page, page_x, page_y)
                .and_then(|source| {
                    if actual_offset >= actual_max - 0.5 {
                        paper.reading_line_at(paper.page_count() - 1, page_width, page_height)
                    } else {
                        Some(source)
                    }
                });
            sync.preview_scrolled(source);
            if source.is_some() {
                ui.ctx().request_repaint();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        document::{self, Document},
        markdown,
    };

    #[test]
    fn paper_pixels_are_identical_in_all_themes() {
        use crate::chrome::Theme;
        let text =
            "# On paper\n\n```rust\nlet sample = 42;\n```\n\n| A | B |\n|---|---|\n| 1 | 2 |";
        let document = Document::from_markdown(text);
        let blocks = markdown::parse_shared(text, None);
        let paper = Paper::compose(&document, &blocks, "", None, None);
        let render = |theme: Theme| {
            let ctx = egui::Context::default();
            theme.apply(&ctx);
            let mut view = PageView::new("paper");
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(720., 600.),
                    )),
                    ..Default::default()
                },
                |root| {
                    full_page(root, |ui| {
                        assert_eq!(crate::chrome::theme(ui), theme);
                        view.show(ui, &paper, &mut ScrollSync::default(), true, true);
                    });
                },
            );
            let id = view.pages[&0].id();
            let egui::ImageData::Color(image) = &out.textures_delta.set[&id][0].image;
            let image = image.clone();
            out.textures_delta.clear();
            assert_eq!(image.pixels()[0], egui::Color32::WHITE);
            assert!(image.pixels().iter().any(|p| p.r() < 128));
            image
        };
        let light = render(Theme::Light);
        for theme in [
            Theme::Dark,
            Theme::HighContrast,
            Theme::Midnight,
            Theme::Office,
        ] {
            assert!(render(theme).pixels() == light.pixels(), "{theme:?}");
        }
    }

    #[test]
    fn pages_are_reused_during_zoom_and_resize_until_settled() {
        let text = "# Page\n\nText\n\n<!-- linje:pagebreak -->\n\n".repeat(24);
        let document = Document::from_template(Default::default(), text);
        let blocks = markdown::parse_shared(&document.text, None);
        let paper = Paper::compose(&document, &blocks, "", None, None);
        assert!(paper.page_count() >= 24);
        let ctx = egui::Context::default();
        let mut view = PageView::new("test-pages");
        let mut sync = ScrollSync::default();
        let mut frame = |dark, destination, width, time, zoom| {
            view.zoom = zoom;
            sync.destination = destination;
            let _ = crate::desktop::test_frame(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(width, 560.),
                    )),
                    time: Some(time),
                    ..Default::default()
                },
                |root| {
                    egui::CentralPanel::default().show(root, |ui| {
                        ui.visuals_mut().dark_mode = dark;
                        let kinetic = ui.spacing().scroll.kinetic;
                        view.show(ui, &paper, &mut sync, true, true);
                        assert_eq!(ui.spacing().scroll.kinetic, kinetic);
                        let id = ui.make_persistent_id(egui::IdSalt::new("test-pages"));
                        let state = egui::scroll_area::State::load(&ctx, id).unwrap();
                        assert_eq!(state.velocity(), Vec2::ZERO);
                    });
                },
            );
            assert!(!view.pages.is_empty() && view.pages.len() <= 4);
            view.pages
                .iter()
                .map(|(page, texture)| (*page, texture.id()))
                .collect::<HashMap<_, _>>()
        };
        let first = frame(false, None, 420., 0., Zoom::default());
        let during = frame(false, None, 330., 0.02, Zoom::default());
        for (page, id) in &first {
            assert_eq!(&during[page], id);
        }
        assert_eq!(
            first[&0],
            frame(false, None, 260., 0.08, Zoom::default())[&0]
        );
        let settled = frame(false, None, 260., 0.20, Zoom::default());
        assert_ne!(first[&0], settled[&0]);
        let zoom = |scale| Zoom::Fixed(scale);
        assert_eq!(settled[&0], frame(false, None, 260., 0.22, zoom(0.6))[&0]);
        assert_eq!(settled[&0], frame(false, None, 260., 0.30, zoom(0.9))[&0]);
        assert_eq!(settled[&0], frame(false, None, 260., 0.36, zoom(0.9))[&0]);
        let sharp = frame(false, None, 260., 0.42, zoom(0.9));
        assert_ne!(settled[&0], sharp[&0]);
        assert_eq!(
            sharp.len(),
            1,
            "the next page is entirely below the viewport"
        );
        assert_eq!(sharp[&0], frame(false, None, 260., 0.5, zoom(0.9))[&0]);
        let dark = frame(true, None, 260., 0.52, zoom(0.9));
        assert_eq!(
            sharp[&0], dark[&0],
            "theme changes never invalidate printed pages"
        );
        assert_eq!(sharp[&0], frame(true, None, 260., 0.54, zoom(1.))[&0]);
        assert_ne!(first[&0], dark[&0]);
        let last = frame(
            true,
            Some(paper::PagePosition {
                page: paper.page_count() - 1,
                y: 0.,
            }),
            260.,
            0.7,
            zoom(1.),
        );
        assert!(!last.contains_key(&0));
        assert!(last.contains_key(&(paper.page_count() - 1)));
        frame(true, None, 260., 0.72, zoom(1.2));
    }

    #[test]
    fn preview_respects_both_texture_dimensions() {
        for (w, h) in document::PaperSize::ALL.map(|p| p.dimensions()) {
            for aspect in [w / h, h / w] {
                let pixels = raster_width(5000., aspect, 2048);
                assert!(pixels <= 1600);
                assert!((pixels as f64 / aspect).ceil() <= 2048.);
            }
        }
        assert_eq!(raster_width(701., 1., 4096), raster_width(702., 1., 4096));
    }

    #[test]
    fn preview_zoom_tracks_the_pointer_and_fit_returns_to_the_current_page() {
        let paper = Vec2::new(595.0, 842.0);
        let viewport = Vec2::new(540.0, 680.0);
        let fit = PreviewGeometry::new(viewport, paper, Zoom::Fit(0.75), 5.0);
        assert!(fit.sheet.x < viewport.x && fit.sheet.y < viewport.y);
        let large = PreviewGeometry::new(viewport, paper, Zoom::Fixed(1.5), 5.0);
        let pointer = Vec2::new(300.0, 225.0);
        let at = large.reanchor(fit, Vec2::new(0.0, fit.stride * 3.0), Some(pointer));
        let left = (viewport.x - fit.sheet.x) * 0.5;
        assert!((at.x + pointer.x - (pointer.x - left) * 2.0).abs() < 0.01);
        assert!((at.y - large.stride * 3.0 - pointer.y).abs() < 0.01);
        let reset = fit.reanchor(large, at, None);
        assert_eq!(reset.y, 3.0 * fit.stride);
    }

    #[test]
    fn actual_size_is_not_fit_when_resizing() {
        let paper = Vec2::new(595., 842.);
        let page =
            |width| PreviewGeometry::new(Vec2::new(width, 600.), paper, Zoom::Fixed(1.), 21.);
        let offset = Vec2::new(80., 154.);
        let resized = page(300.).reanchor(page(400.), offset, None);
        assert!((resized - Vec2::new(130., 154.)).length() < 0.01);
    }

    #[test]
    fn opening_and_closing_layout_keeps_the_preview_reading_position() {
        let geometry = |width| {
            PreviewGeometry::new(
                Vec2::new(width, 684.0),
                Vec2::new(595.0, 842.0),
                Zoom::Fixed(1.5),
                21.0,
            )
        };
        let wide = geometry(600.0);
        let narrow = geometry(340.0);
        assert_eq!(wide.sheet, narrow.sheet);
        let start = Vec2::new(142.0, wide.stride * 5.0 + 256.0);
        let resized = narrow.reanchor(wide, start, None);
        let restored = wide.reanchor(narrow, resized, None);
        assert!((restored - start).length() < 0.01);
        assert_eq!(narrow.reanchor(wide, Vec2::ZERO, None).y, 0.0);
    }

    #[test]
    fn reading_point_tracks_adjacent_lines_in_both_directions() {
        let text = "# Tittel\n\nFørste linje.\n\nNeste linje.\n\nSlutt.";
        let document = Document::from_template(Default::default(), text.to_string());
        let blocks = markdown::parse_shared(text, None);
        let paper = Paper::compose(&document, &blocks, "", None, None);
        let a = text[..text.find("Første").unwrap()].chars().count();
        let b = text[..text.find("Neste").unwrap()].chars().count();
        let first = paper.position_for_source(a).unwrap();
        let next = paper.position_for_source(b).unwrap();
        for fraction in [0., 0.25, 0.5, 0.75] {
            let line = ReadingLine::between(a, b, fraction);
            let pos = PreviewMovement::Scroll(line)
                .position(&paper, None)
                .unwrap();
            let expected = first.y + (next.y - first.y) * f64::from(fraction);
            assert!((pos.y - expected).abs() < 0.01);
            let reverse = paper.reading_line_at(pos.page, 0., pos.y).unwrap();
            assert_eq!((reverse.start, reverse.next), (a, b));
            assert!((reverse.fraction - fraction).abs() < 0.001);
        }
    }

    #[test]
    fn title_page_relayout_uses_the_cover_even_with_contents_and_a_body_caret() {
        let mut document = Document::default();
        document.text = "# First chapter\n\nBody text.".into();
        document.settings.title_page.enabled = true;
        document.settings.title_page.details = "An author".into();
        document.settings.contents = true;
        let blocks = markdown::parse_shared(&document.text, None);
        let paper = Paper::compose(&document, &blocks, "", None, None);
        let mut sync = ScrollSync {
            source: Some(0),
            ..ScrollSync::default()
        };

        sync.layout_changed(Change::TitlePage);
        sync.layout_rebuilt(true);
        let cover = sync
            .preview_movement
            .take()
            .unwrap()
            .position(&paper, sync.source)
            .unwrap();
        assert_eq!((cover.page, cover.y), (0, 0.0));
        sync.layout_changed(Change::ContentsTitle);
        sync.layout_rebuilt(true);
        let contents = sync
            .preview_movement(true, false)
            .unwrap()
            .position(&paper, sync.source)
            .unwrap();
        assert_eq!(contents.page, 1);

        sync.layout_rebuilt(true);
        let body = sync
            .preview_movement
            .take()
            .unwrap()
            .position(&paper, sync.source)
            .unwrap();
        assert_eq!(body.page, 2);
    }

    #[test]
    fn scroll_sync_reanchors_after_relayout_and_does_not_echo_preview_scrolls() {
        let mut document = Document::default();
        document.text = "\n\n# Første kapittel\n\nBrødtekst.".into();
        let blocks = markdown::parse_shared(&document.text, None);
        let before = Paper::compose(&document, &blocks, "", None, None);
        let old_destination = before.position_for_source(0).unwrap();
        let mut sync = ScrollSync::default();
        sync.editor_moved(0, PreviewMovement::Align);
        sync.destination = Some(old_destination);
        assert!(sync.preview_movement(false, true).is_none());

        document.settings.title_page.enabled = true;
        document.settings.contents = true;
        document.settings.contents_own_page = true;
        document.settings.document_style = Some(document::DocumentStyle::Editorial);
        document.settings.layout.paper = document::PaperSize::A5;
        let after = Paper::compose(&document, &blocks, "", None, None);
        sync.layout_rebuilt(true);
        assert!(sync.destination.is_none());
        let movement = sync.preview_movement(true, false).unwrap();
        assert!(matches!(movement, PreviewMovement::Align));
        let body = movement.position(&after, sync.source).unwrap();
        assert!(body.page > old_destination.page);

        let source = after.source_at(body.page, 0.0, body.y).unwrap();
        sync.caret = Some(16);
        sync.preview_scrolled(Some(ReadingLine::at(source)));
        assert_eq!(sync.editor_target.take().unwrap().start, source);
        assert_eq!(sync.caret, Some(16));
        sync.preview_scrolled(after.reading_line_at(0, 0.0, 0.0));
        assert!(sync.editor_target.is_none());
        assert!(
            sync.preview_movement(true, true)
                .unwrap()
                .position(&after, sync.source)
                .is_none()
        );
    }
}
