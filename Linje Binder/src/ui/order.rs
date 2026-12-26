use super::*;
use crate::locale::pick as tr;

pub(super) struct Row(pub usize);

// Track the insertion point independently of the dragged row. A long drag can
// scroll the source entirely out of the virtualized list.
pub(super) fn drop_target(
    ui: &Ui,
    top: f32,
    stride: f32,
    visible: &[usize],
) -> Option<(usize, usize)> {
    let dragged = egui::DragAndDrop::payload::<Row>(ui.ctx())?;
    let pointer = ui.input(|i| i.pointer.interact_pos())?;
    let viewport = ui.clip_rect();
    if viewport.height() < 2. || !viewport.contains(pointer) || !ui.is_enabled() {
        return None;
    }
    let from = visible.iter().position(|&i| i == dragged.0)?;
    let slot = (((pointer.y - top) / stride).round() as usize).min(visible.len());
    let to = slot - usize::from(slot > from);
    drag_scroll(ui, pointer);
    if from == to {
        return None;
    }
    let y = (top + slot as f32 * stride - ui.spacing().item_spacing.y / 2.)
        .clamp(viewport.top() + 1., viewport.bottom() - 1.);
    ui.painter().hline(
        ui.max_rect().x_range(),
        y,
        (2., color("accent", ui.visuals().dark_mode)),
    );
    ui.input(|i| i.pointer.primary_released())
        .then_some((from, to))
}

pub(super) fn drag_scroll(ui: &Ui, pointer: egui::Pos2) {
    let viewport = ui.clip_rect();
    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    let edge = (viewport.height() / 4.).min(30.);
    let speed = (viewport.top() + edge - pointer.y).max(0.)
        - (pointer.y + edge - viewport.bottom()).max(0.);
    if speed != 0. {
        ui.scroll_with_delta(vec2(0., speed * 0.5));
        ui.ctx().request_repaint();
    }
}

impl Studio {
    pub(crate) fn move_document(&mut self, from: usize, to: usize) -> io::Result<()> {
        if from == to {
            return Ok(());
        }
        if self.order != Sort::Reading {
            return Err(io::Error::other(tr(
                "Choose Reading order before moving documents.",
                "Velg Leserekkefølge før du flytter dokumenter.",
            )));
        }
        let mut full = self.reading_indices();
        let moving = self.visible[from];
        let target = self.visible[to];
        // Dragging within a branch must leave interleaved siblings in place.
        let path = self.branch_key(moving);
        let slots: Vec<_> = self
            .visible
            .iter()
            .copied()
            .filter(|&i| self.desk.flat || self.branch_key(i) == path)
            .collect();
        let mut reordered = slots.clone();
        let Some(to) = slots.iter().position(|i| *i == target) else {
            return Err(io::Error::other(tr(
                "Use List to move documents across groups.",
                "Bruk Liste for å flytte dokumenter mellom grupper.",
            )));
        };
        reordered.retain(|i| *i != moving);
        reordered.insert(to, moving);
        let mut next = 0;
        for index in &mut full {
            if slots.get(next) == Some(index) {
                *index = reordered[next];
                next += 1;
            }
        }
        self.save_order(full)
    }

    pub(crate) fn reading_indices(&self) -> Vec<usize> {
        let mut full: Vec<_> = (0..self.library.entries.len()).collect();
        self.sort_by(&mut full, Sort::Reading);
        full
    }

    // A permutation into the displayed selection. Only the book uses it.
    pub(crate) fn chapter_order(&self, entries: &[&Entry]) -> Vec<usize> {
        if self.batch.is_some() {
            return (0..entries.len()).collect();
        }
        let positions: std::collections::HashMap<_, _> = entries
            .iter()
            .enumerate()
            .map(|(i, e)| (&e.source.path, i))
            .collect();
        self.reading_indices()
            .into_iter()
            .filter_map(|i| positions.get(&self.library.entries[i].source.path).copied())
            .collect()
    }

    pub(super) fn move_branch(
        &mut self,
        branch: &str,
        sibling: &str,
        after: bool,
    ) -> io::Result<()> {
        if self.order != Sort::Reading || self.matches.len() != self.library.entries.len() {
            return Err(io::Error::other(tr(
                "Clear filters and choose Reading order before moving groups.",
                "Tøm filtre og velg Leserekkefølge før du flytter grupper.",
            )));
        }
        let mut full = self.reading_indices();
        let mut moving = Vec::new();
        full.retain(|&i| {
            if categories::below(&self.branch_key(i), branch) {
                moving.push(i);
                false
            } else {
                true
            }
        });
        let in_sibling = |&i: &usize| categories::below(&self.branch_key(i), sibling);
        let slot = if after {
            full.iter().rposition(in_sibling).map(|i| i + 1)
        } else {
            full.iter().position(in_sibling)
        };
        let Some(slot) = slot.filter(|_| !moving.is_empty()) else {
            return Err(io::Error::other(tr(
                "Only groups with documents have a reading order.",
                "Bare grupper med dokumenter har en leserekkefølge.",
            )));
        };
        full.splice(slot..slot, moving);
        self.save_order(full)
    }

    fn save_order(&mut self, full: Vec<usize>) -> io::Result<()> {
        let order = full
            .iter()
            .map(|&i| categories::key(&self.library.entries[i].source.relative))
            .collect::<io::Result<_>>()?;
        let first = self.library.fixed().is_none() && self.library.positions().is_empty();
        let order = self.library.pin_missing(order);
        self.save_folder_rules(|rules| rules.reading_order = order)?;
        self.suggest_list |= first;
        self.order = Sort::Reading;
        let visible: BTreeSet<_> = self.visible.iter().copied().collect();
        self.visible = full
            .iter()
            .copied()
            .filter(|i| visible.contains(i))
            .collect();
        let matched: BTreeSet<_> = self.matches.iter().copied().collect();
        self.matches = full.into_iter().filter(|i| matched.contains(i)).collect();
        self.notice = tr(
            "Reading order saved · Files stay in place",
            "Leserekkefølge lagret · Filene blir liggende",
        )
        .into();
        Ok(())
    }
}
