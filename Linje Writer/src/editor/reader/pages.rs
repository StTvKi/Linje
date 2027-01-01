use super::*;
use egui::{Color32, Pos2, Stroke, StrokeKind};
use toolbar::Zoom;

/// Unknown pages start with the first page's measurements. Refine the virtual
/// scroll range as pages arrive, preserving the point under the pointer.
#[derive(Default)]
pub(super) struct Geometry {
    pub dirty: bool,
    pages: Vec<Rect>,
    size: Vec2,
    pub(super) offset: Vec2,
    fit: bool,
    width: bool,
}
impl Geometry {
    fn index(&self, y: f32) -> usize {
        self.pages
            .partition_point(|rect| rect.bottom() + 8. < y)
            .min(self.pages.len().saturating_sub(1))
    }
}

fn fit_scale(area: Vec2, page: Vec2, width: bool) -> f32 {
    let whole = (area.x / page.x).min(area.y / page.y);
    if !width {
        return whole;
    }
    // Use logical window points, independent of display density. Leave space
    // beside the page on wide monitors, without shrinking a full landscape page.
    let reading_width = area.x.min((area.y * 1.8).clamp(1100., 1600.));
    (reading_width / page.x).min(MAX_ZOOM).max(whole)
}

fn draw(ui: &egui::Ui, tile: Option<&Tile>, rect: Rect) {
    let p = ui.painter();
    p.rect_filled(rect, 0., Color32::WHITE);
    if let Some(texture) = tile.and_then(|t| t.texture.as_ref()) {
        p.image(
            texture.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
    } else if tile.is_some() {
        p.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            tr("Page unavailable", "Siden er utilgjengelig"),
            egui::FontId::proportional(12.),
            Color32::DARK_GRAY,
        );
    }
}

impl View {
    pub(super) fn sidebar_panel(
        &mut self,
        root: &mut egui::Ui,
        kind: Sidebar,
        nav: &Deferred<Navigation>,
        count: usize,
        job: &mut Option<Job>,
        serial: u64,
    ) {
        let frame = egui::Frame::side_top_panel(&root.ctx().global_style()).inner_margin(12);
        let max = (root.available_width() * 0.48).clamp(155., 440.);
        let (id, width, title) = match kind {
            Sidebar::Bookmarks => ("pdf-bookmarks", 284., tr("Bookmarks", "Bokmerker")),
            Sidebar::Pages => ("pdf-sidebar", 196., tr("Pages", "Sider")),
        };
        chrome::Divider::Left.show(root, id, frame, width, 154. ..=max, |ui| {
            chrome::section(ui, title);
            ui.separator();
            ui.add_space(4.);
            if kind == Sidebar::Bookmarks {
                if let Some(jump) = self.outline.show(ui, nav, serial) {
                    self.goto = Some(jump);
                }
                return;
            }
            let w = (ui.available_width() - 16.).clamp(72., 142.);
            let h = w * 1.28;
            let mut area = egui::ScrollArea::vertical().id_salt(("pdf-thumbnails", serial));
            if let Some(i) = self.goto.map(Jump::page) {
                area = area.vertical_scroll_offset(
                    (i as f32 * (h + 30. + ui.spacing().item_spacing.y) - 40.).max(0.),
                )
            }
            area.show_rows(ui, h + 30., count, |ui, range| {
                self.thumbs.retain(|n, _| range.contains(n));
                for i in range {
                    let (box_rect, response) = ui.allocate_exact_size(
                        vec2(ui.available_width(), h + 30.),
                        egui::Sense::click(),
                    );
                    let selected = i == self.current;
                    response.widget_info(|| {
                        let number = i + 1;
                        egui::WidgetInfo::selected(
                            egui::Role::Button,
                            response.enabled(),
                            selected,
                            tr_format!("Page {number} of {count}", "Side {number} av {count}"),
                        )
                    });
                    let content =
                        Rect::from_center_size(box_rect.center() - vec2(0., 10.), vec2(w, h));
                    if !self.thumbs.contains_key(&i) {
                        job.get_or_insert(Job::Page(i, 280, true));
                    }
                    let size = self.sizes.get(&i).copied().unwrap_or(vec2(1., 1.414));
                    let rect = Rect::from_center_size(
                        content.center(),
                        size * (w / size.x).min(h / size.y),
                    );
                    draw(ui, self.thumbs.get(&i), rect);
                    if selected || response.hovered() {
                        ui.painter().rect_stroke(
                            rect.expand(2.),
                            2.,
                            Stroke::new(2., ui.visuals().selection.stroke.color),
                            StrokeKind::Outside,
                        );
                    }
                    if response.has_focus() {
                        ui.painter().rect_stroke(
                            box_rect,
                            4.,
                            ui.visuals().widgets.active.bg_stroke,
                            StrokeKind::Inside,
                        );
                    }
                    ui.painter().text(
                        box_rect.center_bottom() - vec2(0., 10.),
                        egui::Align2::CENTER_CENTER,
                        (i + 1).to_string(),
                        egui::FontId::proportional(12.),
                        ui.visuals().text_color(),
                    );
                    if response.clicked() {
                        self.goto = Some(Jump::Page(i))
                    }
                }
            });
        });
    }

    fn controls(&mut self, ui: &egui::Ui, count: usize) {
        if !ui.is_enabled() || ui.ctx().text_edit_focused() {
            return;
        }
        // A focused button keeps its navigation keys. Page and zoom shortcuts
        // still belong to the document, even while browsing the sidebar.
        let focused = ui.ctx().egui_wants_keyboard_input();
        ui.input_mut(|i| {
            if i.key_pressed(Key::PageUp) || (!focused && i.key_pressed(Key::ArrowLeft)) {
                self.goto = Some(Jump::Page(self.current.saturating_sub(1)))
            }
            if i.key_pressed(Key::PageDown) || (!focused && i.key_pressed(Key::ArrowRight)) {
                self.goto = Some(Jump::Page((self.current + 1).min(count - 1)))
            }
            if i.consume_key(egui::Modifiers::COMMAND, Key::Num0) {
                self.zoom = Zoom::Fit(1.);
                self.width = false
            }
            if i.consume_key(egui::Modifiers::COMMAND, Key::Plus)
                || i.consume_key(egui::Modifiers::COMMAND, Key::Equals)
            {
                self.zoom.step(1)
            }
            if i.consume_key(egui::Modifiers::COMMAND, Key::Minus) {
                self.zoom.step(-1)
            }
            if focused {
                return;
            }
            if i.key_pressed(Key::Home) {
                self.goto = Some(Jump::Page(0))
            }
            if i.key_pressed(Key::End) {
                self.goto = Some(Jump::Page(count - 1))
            }
            if i.consume_key(egui::Modifiers::COMMAND, Key::A)
                && let Some(text) = self.text.get(&self.current)
            {
                self.selection = Some((self.current, 0, text.boxes.len().saturating_sub(1)));
            }
            if i.key_pressed(Key::Escape) {
                self.selection = None
            }
        });
        if !focused
            && ui.input(|i| i.events.contains(&egui::Event::Copy))
            && let Some((page, start, end)) = self.selection
            && let Some(text) = self.text.get(&page)
        {
            ui.ctx().copy_text(
                text.string
                    .chars()
                    .skip(start.min(end))
                    .take(start.abs_diff(end) + 1)
                    .collect(),
            );
        }
    }
    fn layout(&mut self, ui: &egui::Ui, doc: &worker::Document) -> bool {
        let viewport = ui.available_rect_before_wrap();
        let area = (viewport.size() - vec2(16., 12.)).max(Vec2::splat(1.));
        self.zoom.update_fit(fit_scale(
            area,
            self.sizes.get(&self.current).copied().unwrap_or(doc.first),
            self.width,
        ));
        let pointer = if ui.is_enabled() && ui.rect_contains_pointer(viewport) {
            let pinch = ui.input(|i| {
                i.events
                    .iter()
                    .filter_map(|e| {
                        if let egui::Event::Zoom(f) = e {
                            Some(*f)
                        } else {
                            None
                        }
                    })
                    .product::<f32>()
            });
            if pinch != 1. {
                self.zoom = Zoom::Fixed((self.zoom.scale() * pinch).clamp(MIN_ZOOM, MAX_ZOOM))
            }
            if self.zoom.wheel(ui) || pinch != 1. {
                ui.input(|i| i.pointer.hover_pos().map(|p| p - viewport.min))
            } else {
                None
            }
        } else {
            None
        };
        let auto = matches!(self.zoom, Zoom::Fit(_));
        if !auto {
            self.width = false
        }
        let g = &mut self.geometry;
        let resized = self.previous != area
            || g.fit != auto
            || g.width != self.width
            || (!auto && self.scale != self.zoom.scale());
        if !resized && !g.dirty && !g.pages.is_empty() {
            return false;
        }
        let anchor = pointer.unwrap_or(viewport.size() * 0.5);
        let point = g.offset + anchor;
        let idx = g.index(point.y);
        let old = g
            .pages
            .get(idx)
            .map(|r| (point - r.min.to_vec2()) / r.size());
        if resized && !g.pages.is_empty() {
            self.resize_until = ui.input(|i| i.time) + 0.10;
        }
        self.previous = area;
        self.scale = self.zoom.scale();
        g.dirty = false;
        g.fit = auto;
        g.width = self.width;
        g.pages.clear();
        let mut y = 4.;
        let mut w = viewport.width();
        for i in 0..doc.count {
            let s = self.sizes.get(&i).copied().unwrap_or(doc.first);
            let dims = s * if auto {
                fit_scale(area, s, self.width)
            } else {
                self.scale
            };
            g.pages.push(Rect::from_min_size(pos2(0., y), dims));
            y += dims.y + 16.;
            w = w.max(dims.x);
        }
        for page in &mut g.pages {
            *page = page.translate(vec2((w - page.width()) * 0.5, 0.))
        }
        g.size = vec2(w, y - 12.);
        if let Some(relative) = old {
            let page = g.pages[idx];
            g.offset = page.min.to_vec2() + relative * page.size() - anchor;
        }
        true
    }

    pub(super) fn pages(
        &mut self,
        ui: &mut egui::Ui,
        serial: u64,
        doc: &worker::Document,
        nav: Option<&Navigation>,
        job: &mut Option<Job>,
    ) -> bool {
        self.controls(ui, doc.count);
        let changed = self.layout(ui, doc);
        let g = &mut self.geometry;
        let viewport = ui.available_size();
        let mut scroll = egui::ScrollArea::both()
            .id_salt(("saved-pdf", serial))
            .auto_shrink([false, false])
            .min_scrolled_width(0.);
        let jump = self.goto.take();
        if let Some(to) = jump {
            let i = to.page().min(doc.count - 1);
            let page = g.pages[i];
            g.offset.y = page.top() - 4.;
            self.waiting_for = None;
            self.outline.pinned = None;
            if let Jump::Destination(dest, selected) = to {
                self.outline.pinned = selected;
                if !self.sizes.contains_key(&i) {
                    self.waiting_for = Some(to);
                }
                if let Some(y) = dest.top
                    && page.height() > viewport.y
                {
                    // Keep a little context above the heading, without jumping
                    // into the next page for a destination near the foot.
                    let margin = viewport.y.min(page.height()) * 0.12;
                    g.offset.y += (y * page.height() - margin)
                        .clamp(0., (page.height() - viewport.y * 0.4).max(0.));
                }
            }
            if matches!(to, Jump::Hit(_)) && !self.text.contains_key(&i) {
                self.waiting_for = Some(to)
            }
            if matches!(to, Jump::Hit(_))
                && self.find.open
                && let Some((n, range)) = self.find.hits.get(self.find.active)
                && *n == i
                && let Some(r) = self.text.get(n).and_then(|t| t.boxes.get(range.start))
                && r.is_positive()
            {
                g.offset.y = page.top() + r.center().y * page.height() - viewport.y * 0.4;
                g.offset.x = page.left() + r.center().x * page.width() - viewport.x * 0.5;
            }
        }
        // egui checks overscroll against the previous frame's bounds. A valid
        // offset after zoom or reload must not start a fling back to the old page.
        let reposition = changed || jump.is_some();
        let rubber_band = ui.spacing().scroll.kinetic.rubber_band;
        if reposition {
            ui.spacing_mut().scroll.kinetic.rubber_band = false;
            scroll = scroll.scroll_offset(
                g.offset
                    .clamp(Vec2::ZERO, (g.size - viewport).max(Vec2::ZERO)),
            )
        }
        let now = ui.input(|i| i.time);
        if now < self.resize_until {
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f64(self.resize_until - now))
        }
        let limit = ui.input(|i| i.max_texture_side).min(5120);
        let mut requested = false;
        let out = scroll.show_viewport(ui, |ui, visible| {
            ui.set_min_size(self.geometry.size);
            let origin = ui.min_rect().min.to_vec2();
            let start = self.geometry.index(visible.top());
            let end = self.geometry.index(visible.bottom());
            let current = self.geometry.index(visible.top() + visible.height() * 0.36);
            if self.current != current {
                self.current = current;
                ui.ctx().request_repaint()
            }
            let keep = start.saturating_sub(1)..=(end + 1).min(doc.count - 1);
            self.images.retain(|i, _| keep.contains(i));
            self.text
                .retain(|i, _| keep.contains(i) || self.selection.is_some_and(|s| s.0 == *i));
            let pixels = |rect: Rect| {
                let max = (limit as f32 * (rect.width() / rect.height()).min(1.)) as usize;
                ((rect.width() * ui.ctx().pixels_per_point()).ceil() as usize)
                    .div_ceil(64)
                    .saturating_mul(64)
                    .clamp(1, max.max(1))
            };
            for i in std::iter::once(current).chain(start..=end) {
                let w = pixels(self.geometry.pages[i]);
                if self
                    .images
                    .get(&i)
                    .is_none_or(|t| t.width != w && now >= self.resize_until)
                {
                    job.get_or_insert(Job::Page(i, w, false));
                }
            }
            for i in start..=end {
                let rect = self.geometry.pages[i].translate(origin);
                draw(ui, self.images.get(&i), rect);
                let response = ui.interact(
                    rect,
                    ui.scope_id().with(("pdf-page", serial, i)),
                    egui::Sense::click_and_drag(),
                );
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::Role::Image,
                        ui.is_enabled(),
                        tr_format!("PDF page {}", "PDF-side {}", i + 1),
                    )
                });
                if !self.text.contains_key(&i) {
                    job.get_or_insert(Job::Text(i));
                }
                requested |= response.hovered() || response.clicked();
                self.interact(rect, &response, i, ui, nav);
            }
            if now >= self.resize_until {
                for i in keep {
                    if !self.images.contains_key(&i) {
                        let w = pixels(self.geometry.pages[i]).min(1200);
                        job.get_or_insert(Job::Page(i, w, false));
                    }
                }
            }
        });
        if reposition {
            ui.spacing_mut().scroll.kinetic.rubber_band = rubber_band;
        }
        let offset = out.state.clamped_offset();
        if !reposition && (offset.y - self.geometry.offset.y).abs() > 0.01 {
            self.outline.pinned = None;
            self.waiting_for = None;
        }
        self.geometry.offset = offset;
        let page = self.geometry.pages[self.current];
        let y = ((offset.y + viewport.y * 0.36 - page.top()) / page.height()).clamp(0., 1.);
        if let Some(nav) = nav
            && self.sidebar == Some(Sidebar::Bookmarks)
            && self.outline.follow(&nav.bookmarks, self.current, y)
        {
            ui.ctx().request_repaint();
        }
        if requested && nav.is_none() && ui.input(|i| i.pointer.any_pressed()) {
            ui.ctx().request_repaint()
        }
        requested
    }

    fn interact(
        &mut self,
        page: Rect,
        response: &egui::Response,
        index: usize,
        ui: &egui::Ui,
        nav: Option<&Navigation>,
    ) {
        let rect = |r: Rect| {
            Rect::from_min_max(
                page.min + r.min.to_vec2() * page.size(),
                page.min + r.max.to_vec2() * page.size(),
            )
        };
        let pointer = ui.input(|i| i.pointer.interact_pos());
        if response.hovered()
            && let Some(p) = pointer
            && let Some(links) = nav.and_then(|n| n.links.get(&index))
            && let Some((_, target)) = links
                .iter()
                .find(|(r, _)| r.is_positive() && rect(*r).contains(p))
        {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            match target {
                Target::Page(dest) => {
                    response
                        .clone()
                        .on_hover_text(tr_format!("Page {}", "Side {}", dest.page + 1));
                    if response.clicked() {
                        self.goto = Some(Jump::Destination(*dest, None));
                        ui.ctx().request_repaint()
                    }
                }
                Target::Url(url) => {
                    response.clone().on_hover_text(url);
                    if response.clicked() {
                        #[cfg(windows)]
                        native::open_url(url);
                        #[cfg(target_os = "macos")]
                        if let Some(url) = objc2_foundation::NSURL::URLWithString(
                            &objc2_foundation::NSString::from_str(url),
                        ) {
                            native::open_url(&url)
                        }
                    }
                }
            }
            if response.clicked() {
                return;
            }
        }
        let Some(text) = self.text.get(&index) else {
            return;
        };
        let char_at = |p: Pos2| {
            text.boxes
                .iter()
                .enumerate()
                .filter(|(_, b)| b.is_positive())
                .min_by(|(_, a), (_, b)| {
                    rect(**a)
                        .distance_sq_to_pos(p)
                        .total_cmp(&rect(**b).distance_sq_to_pos(p))
                })
                .map(|(i, _)| i)
        };
        if response.clicked() {
            self.selection = None
        }
        if response.drag_started()
            && let Some(p) = ui.input(|i| i.pointer.press_origin())
            && let Some(i) = char_at(p)
        {
            self.selection = Some((index, i, i))
        }
        if response.dragged()
            && let Some(p) = pointer
            && let Some((n, _, end)) = &mut self.selection
            && *n == index
            && let Some(i) = char_at(p)
        {
            *end = i
        }
        if response.double_clicked()
            && let Some(p) = pointer
            && let Some(i) = char_at(p)
        {
            let letters: Vec<_> = text.string.chars().collect();
            let (mut a, mut b) = (i, i);
            while a > 0 && letters[a - 1].is_alphanumeric() {
                a -= 1
            }
            while b + 1 < letters.len() && letters[b + 1].is_alphanumeric() {
                b += 1
            }
            self.selection = Some((index, a, b))
        }
        let highlight = |range: Range<usize>, color: Color32, alpha: u8| {
            for b in text
                .boxes
                .get(range)
                .unwrap_or_default()
                .iter()
                .filter(|b| b.is_positive())
            {
                ui.painter()
                    .rect_filled(rect(*b), 0., color.linear_multiply(alpha as f32 / 255.));
            }
        };
        if self.find.open {
            let first = self.find.hits.partition_point(|(i, _)| *i < index);
            for (k, (_, range)) in self
                .find
                .hits
                .iter()
                .enumerate()
                .skip(first)
                .take_while(|(_, v)| v.0 == index)
            {
                highlight(
                    range.clone(),
                    chrome::color("match", true),
                    if k == self.find.active { 170 } else { 86 },
                );
            }
        }
        if let Some((i, a, b)) = self.selection
            && i == index
        {
            highlight(
                a.min(b)..a.max(b) + 1,
                chrome::color("reference", false),
                82,
            )
        }
    }
}

#[test]
fn pdf_reader_width_respects_height_and_landscape_pages() {
    let wide = vec2(2560., 720.);
    let portrait = vec2(595., 842.);
    assert!((fit_scale(wide, portrait, true) * portrait.x - 1296.).abs() < 0.1);
    let panorama = vec2(1400., 500.);
    assert_eq!(
        fit_scale(wide, panorama, true),
        fit_scale(wide, panorama, false)
    );
    assert_eq!(
        fit_scale(vec2(800., 440.), portrait, true),
        800. / portrait.x
    );
}
