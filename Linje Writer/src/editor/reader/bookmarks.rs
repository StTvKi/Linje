use super::*;
use std::collections::HashSet;

#[derive(Default)]
pub(super) struct Outline {
    collapsed: HashSet<usize>,
    visible: Vec<usize>,
    tops: Vec<f32>,
    positions: Vec<(Destination, usize)>,
    active: Option<usize>,
    // Keep an explicit choice even when several headings fit in the same
    // viewport or the file gives them the same page-only destination.
    pub pinned: Option<usize>,
    pub reveal: bool,
}

impl Outline {
    // Keep the file's outline order for drawing. The reading order can be
    // different, particularly for named destinations and repeated entries.
    fn index(&mut self, entries: &[Bookmark]) {
        self.positions = entries
            .iter()
            .enumerate()
            .filter_map(|(i, b)| Some((b.destination?, i)))
            .collect();
        self.positions.sort_by(|(a, _), (b, _)| {
            a.page
                .cmp(&b.page)
                .then_with(|| a.top.unwrap_or(0.).total_cmp(&b.top.unwrap_or(0.)))
        });
        self.positions.dedup_by(|(a, _), (b, _)| a == b);
        self.filter(entries);
    }

    fn filter(&mut self, entries: &[Bookmark]) {
        self.visible.clear();
        let mut hidden = None;
        for (i, b) in entries.iter().enumerate() {
            if hidden.is_some_and(|level| b.depth > level) {
                continue;
            }
            hidden = self.collapsed.contains(&i).then_some(b.depth);
            self.visible.push(i);
        }
        // Estimate single-line rows until we measure them in the viewport.
        self.tops = (0..=self.visible.len()).map(|n| n as f32 * 28.).collect();
    }

    pub fn follow(&mut self, entries: &[Bookmark], page: usize, y: f32) -> bool {
        if self.visible.is_empty() && !entries.is_empty() {
            self.index(entries);
        }
        let next = self.pinned.or_else(|| {
            let at = self.positions.partition_point(|(dest, _)| {
                dest.page < page || (dest.page == page && dest.top.unwrap_or(0.) <= y)
            });
            let prev = at.checked_sub(1).and_then(|i| self.positions.get(i));
            if prev.is_none_or(|(dest, _)| dest.page < page)
                && let Some((dest, i)) = self.positions.get(at)
                && dest.page == page
            {
                return Some(*i);
            }
            prev.map(|&(_, i)| i)
        });
        if next == self.active {
            return false;
        }
        self.active = next;
        self.reveal = true;
        true
    }

    // A folded branch represents its currently hidden descendants.
    pub(super) fn selected(&self) -> Option<usize> {
        let i = self.active?;
        self.visible.partition_point(|&row| row <= i).checked_sub(1)
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        nav: &Deferred<Navigation>,
        serial: u64,
    ) -> Option<Jump> {
        let entries = match &nav.value {
            Some(Ok(nav)) if !nav.bookmarks.is_empty() => &nav.bookmarks,
            Some(Ok(_)) => {
                ui.label(tr("No bookmarks.", "Ingen bokmerker."));
                return None;
            }
            Some(Err(_)) => {
                ui.label(tr(
                    "Bookmarks unavailable.",
                    "Bokmerkene er utilgjengelige.",
                ));
                return None;
            }
            None => {
                ui.spinner();
                return None;
            }
        };
        if self.visible.is_empty() {
            self.index(entries);
        }
        let selected = self.selected();
        let salt = ("bookmark-list", serial);
        let mut area = egui::ScrollArea::vertical().id_salt(salt);
        let mut toggle = None;
        let mut jump = None;
        ui.spacing_mut().item_spacing.y = 2.;
        if std::mem::take(&mut self.reveal)
            && let Some(row) = selected
        {
            let y = self.tops[row];
            let offset = egui::scroll_area::State::load(ui.ctx(), ui.make_persistent_id(salt))
                .map_or(0., |state| state.clamped_offset().y);
            if y < offset || self.tops[row + 1] > offset + ui.available_height() {
                area = area.vertical_scroll_offset((y - ui.available_height() * 0.35).max(0.));
            }
        }
        // Only shape visible titles. Wrapped titles change the offsets of
        // subsequent rows, including those that have yet to be measured.
        area.show_viewport(ui, |ui, viewport| {
            let mut row = self
                .tops
                .partition_point(|&y| y <= viewport.top())
                .saturating_sub(1);
            let mut y = self.tops[row];
            ui.add_space(y);
            while row < self.visible.len() && y < viewport.bottom() {
                let i = self.visible[row];
                let b = &entries[i];
                let branch = entries
                    .get(i + 1)
                    .is_some_and(|child| child.depth > b.depth);
                let open = branch.then(|| !self.collapsed.contains(&i));
                let id = ui.scope_id().with((serial, i));
                self.tops[row] = y;
                let start = ui.cursor().top();
                if b.depth == 0 && row > 0 {
                    ui.add_space(6.);
                }
                match item(ui, id, b, open, selected == Some(row)) {
                    Some(Action::Toggle) => toggle = Some(i),
                    Some(Action::Visit(dest)) => jump = Some(Jump::Destination(dest, Some(i))),
                    None => {}
                }
                y += ui.cursor().top() - start;
                row += 1;
            }
            let delta = y - self.tops[row];
            if delta.abs() > 0.01 {
                for top in &mut self.tops[row..] {
                    *top += delta;
                }
            }
            ui.set_min_height(self.tops[self.visible.len()]);
        });
        if let Some(i) = toggle {
            if !self.collapsed.remove(&i) {
                self.collapsed.insert(i);
            }
            self.filter(entries);
            ui.ctx().request_repaint();
        }
        jump
    }
}

enum Action {
    Toggle,
    Visit(Destination),
}

fn item(
    ui: &mut egui::Ui,
    id: egui::Id,
    b: &Bookmark,
    open: Option<bool>,
    selected: bool,
) -> Option<Action> {
    let width = ui.available_width();
    let indent = (b.depth as f32 * 16.).min(width * 0.38);
    let page = b.destination.map(|d| (d.page + 1).to_string());
    let number = page.as_ref().map(|n| {
        ui.painter().layout_no_wrap(
            n.clone(),
            FontId::proportional(12.),
            egui::Color32::PLACEHOLDER,
        )
    });
    let gutter = number.as_ref().map_or(0., |n| n.size().x + 9.);
    let mut font = if b.depth < 2 {
        egui::TextStyle::Heading.resolve(ui.style())
    } else {
        egui::TextStyle::Button.resolve(ui.style())
    };
    font.size = if b.depth == 0 { 14. } else { 13. };
    let mut job = egui::text::LayoutJob::simple(
        b.title.clone(),
        font,
        egui::Color32::PLACEHOLDER,
        (width - indent - 28. - gutter).max(1.),
    );
    job.wrap.max_rows = 2;
    let title = ui.painter().layout_job(job);
    let height = (title.size().y + 10.).max(26.);
    let (area, _) = ui.allocate_exact_size(vec2(width, height), egui::Sense::hover());
    let top = area.center().y - title.size().y * 0.5;
    let middle = top + title.rows.first().map_or(8., |r| r.rect().height() * 0.5);
    let mut arrow = area;
    arrow.min.x += indent;
    arrow.max.x = arrow.min.x + 20.;
    let mut body = area;
    if open.is_some() {
        body.min.x = arrow.right();
    }
    let visit = ui.interact(body, id, egui::Sense::click());
    let hint = page.as_ref().map_or_else(
        || b.title.clone(),
        |n| tr_format!("{} · Page {n}", "{} · Side {n}", b.title),
    );
    visit.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, &hint)
    });
    let style = ui.style().interact_selectable(&visit, selected);
    let muted = chrome::color("muted", ui.visuals().dark_mode);
    let p = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
    if selected || visit.hovered() || visit.has_focus() {
        p.rect_filled(area, 4., style.weak_bg_fill);
    }
    if visit.has_focus() {
        p.rect_stroke(
            body,
            4.,
            ui.visuals().widgets.active.bg_stroke,
            egui::StrokeKind::Inside,
        );
    }
    if let Some(expanded) = open {
        let r = ui.interact(arrow, id.with("branch"), egui::Sense::click());
        let name = if expanded {
            tr("Collapse", "Trekk sammen")
        } else {
            tr("Expand", "Utvid")
        };
        let label = format!("{name} · {}", b.title);
        r.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::Role::DisclosureTriangle,
                ui.is_enabled(),
                expanded,
                &label,
            )
        });
        if r.hovered() || r.has_focus() {
            p.rect_filled(
                arrow.shrink2(vec2(0., 3.)),
                4.,
                ui.visuals().widgets.hovered.weak_bg_fill,
            );
        }
        page_layout::disclosure_arrow(&p, pos2(arrow.center().x, middle), expanded, muted);
        if (r.has_focus() || visit.has_focus())
            && ui.input_mut(|i| {
                i.consume_key(
                    egui::Modifiers::NONE,
                    if expanded {
                        Key::ArrowLeft
                    } else {
                        Key::ArrowRight
                    },
                )
            })
        {
            return Some(Action::Toggle);
        }
        if r.on_hover_text(label).clicked() {
            return Some(Action::Toggle);
        }
    }
    if let Some(n) = number {
        p.galley(
            pos2(area.right() - n.size().x - 6., middle - n.size().y * 0.5),
            n,
            if selected { style.text_color() } else { muted },
        );
    }
    let ink = if b.depth >= 3 && !selected {
        muted
    } else {
        style.text_color()
    };
    p.galley(pos2(arrow.right() + 2., top), title, ink);
    if visit.on_hover_text(hint).clicked() {
        return Some(b.destination.map_or(Action::Toggle, Action::Visit));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdf_reader_follows_the_nearest_section_and_respects_folding() {
        let entries = [
            (0, 0, None),
            (1, 0, Some(0.2)),
            (2, 0, Some(0.65)),
            (1, 3, None),
            (1, 3, None),
            (0, 2, Some(0.45)),
        ]
        .into_iter()
        .map(|(depth, page, top)| Bookmark {
            depth,
            title: "Heading".into(),
            destination: Some(Destination { page, top }),
        })
        .collect::<Vec<_>>();
        let mut o = Outline::default();
        for (page, y, row) in [
            (0, 0., 0),
            (0, 0.2, 1),
            (0, 0.68, 2),
            (1, 0.1, 2),
            (2, 0.55, 5),
            (3, 0.2, 3),
        ] {
            o.follow(&entries, page, y);
            assert_eq!(o.selected(), Some(row));
        }
        o.pinned = Some(4);
        o.follow(&entries, 3, 0.5);
        assert_eq!(o.selected(), Some(4));
        o.collapsed.insert(0);
        o.filter(&entries);
        assert_eq!(o.visible, [0, 5]);
        assert_eq!(o.selected(), Some(0));
    }
}
