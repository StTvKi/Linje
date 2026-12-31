use super::*;
use egui::{Sense, Stroke, StrokeKind};

#[derive(Default)]
pub(super) struct Gallery {
    thumbnails: thumbnails::Thumbnails,
    picking: bool,
    from_comparison: bool,
    first: Option<PathBuf>,
    large: bool,
    query: String,
    matches: Option<Vec<usize>>,
}

impl Gallery {
    pub(super) fn invalidate(&mut self) {
        self.thumbnails.clear();
        self.matches = None;
    }

    pub(super) fn cancel_pick(&mut self) {
        self.picking = false;
        self.from_comparison = false;
        self.first = None;
    }

    pub(super) fn pick(&mut self) {
        self.from_comparison = true;
        self.picking = true;
        self.first = None;
        self.query.clear();
        self.matches = None;
    }

    fn controls(&mut self, ui: &mut Ui, count: usize) {
        ui.horizontal_wrapped(|ui| {
            ui.heading(tr("First pages", "Førstesider"));
            ui.separator();
            if ui
                .add(
                    egui::TextEdit::singleline(&mut self.query)
                        .hint_text(tr("Find by title or path", "Søk etter tittel eller sti"))
                        .desired_width(207.),
                )
                .changed()
            {
                self.matches = None;
            }
            if !self.query.is_empty()
                && ui
                    .button("×")
                    .on_hover_text(tr("Clear search", "Tøm søk"))
                    .clicked()
            {
                self.query.clear();
                self.matches = None;
            }
            ui.separator();
            ui.selectable_value(&mut self.large, false, tr("Small", "Små"));
            if ui
                .selectable_value(&mut self.large, true, tr("Large", "Store"))
                .changed()
            {
                self.thumbnails.clear();
            }
            ui.separator();
            if self.picking {
                if ui.button(tr("Cancel", "Avbryt")).clicked() {
                    self.cancel_pick();
                }
            } else if ui
                .add_enabled(
                    count >= 2,
                    Button::new(tr("Select two to compare", "Velg to for å sammenligne")),
                )
                .clicked()
            {
                self.picking = true;
            }
        });
        if self.picking {
            let hint = if let Some(first) = self.first.as_ref() {
                tr_format!(
                    "Choose a second file to compare with {}",
                    "Velg en fil til for å sammenligne med {}",
                    first.display()
                )
            } else {
                tr(
                    "Choose the first file. Checked documents will stay selected.",
                    "Velg den første filen. Avkryssingene beholdes.",
                )
                .to_owned()
            };
            line(ui, RichText::new(&hint).color(chrome::ink(ui, "directive"))).on_hover_text(hint);
        }
    }
}

impl Studio {
    fn gallery_click(&mut self, index: usize) {
        let gallery = &mut self.browser.gallery;
        if !gallery.picking {
            self.open_document(index);
            return;
        }
        let file = &self.library.entries[index].source.relative;
        if let Some(first) = gallery.first.take() {
            if first != *file {
                self.browser.comparison.select([first, file.clone()]);
                self.switch_view(View::Compare);
            }
        } else {
            gallery.first = Some(file.clone());
        }
    }

    pub(super) fn gallery(&mut self, ui: &mut Ui) {
        let entries = &self.library.entries;
        let gallery = &mut self.browser.gallery;
        if gallery
            .first
            .as_ref()
            .is_some_and(|path| !entries.iter().any(|e| &e.source.relative == path))
        {
            gallery.first = None;
        }
        let previous_query = gallery.query.clone();
        let from_comparison = gallery.from_comparison;
        gallery.controls(ui, entries.len());
        if from_comparison && !gallery.picking {
            self.switch_view(View::Compare);
            return;
        }
        ui.add_space(10.);
        let order = &self.browser.order;
        let indices = if gallery.query.is_empty() {
            order
        } else {
            gallery.matches.get_or_insert_with(|| {
                let q = gallery.query.to_lowercase();
                order
                    .iter()
                    .copied()
                    .filter(|&i| {
                        entries[i].title.to_lowercase().contains(&q)
                            || entries[i]
                                .source
                                .relative
                                .to_string_lossy()
                                .to_lowercase()
                                .contains(&q)
                    })
                    .collect()
            })
        };
        if indices.is_empty() {
            ui.label(if entries.is_empty() {
                tr(
                    "Add documents on the Project tab to see their first pages.",
                    "Legg til dokumenter i Prosjekt for å se førstesidene.",
                )
            } else {
                tr(
                    "No matching documents.",
                    "Ingen dokumenter passer til filteret.",
                )
            });
            return;
        }
        let gap = 14.;
        let available = ui.available_width() - 18.;
        let cols = ((available + gap) / if gallery.large { 310. } else { 202. })
            .floor()
            .max(1.) as usize;
        let cols = cols.min(entries.len().max(if gallery.large { 2 } else { 4 }));
        let width = ((available + gap) / cols as f32 - gap).floor();
        let height = (width * 1.06).min(405.) + 64.;
        ui.spacing_mut().item_spacing = vec2(gap, gap);
        let mut clicked = None;
        let mut scroll = egui::ScrollArea::vertical().id_salt("first-pages");
        if gallery.query != previous_query {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        scroll.show_rows(ui, height, indices.len().div_ceil(cols), |ui, range| {
            for row in range {
                ui.horizontal(|ui| {
                    for &index in indices.iter().skip(row * cols).take(cols) {
                        let entry = &entries[index];
                        let path = &entry.source.relative;
                        let first = gallery.first.as_ref() == Some(path);
                        let (rect, response) =
                            ui.allocate_exact_size(vec2(width, height), Sense::click());
                        response.widget_info(|| {
                            egui::WidgetInfo::selected(
                                egui::Role::Button,
                                ui.is_enabled(),
                                first,
                                entry.title.as_str(),
                            )
                        });
                        if response
                            .clone()
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(path.display().to_string())
                            .clicked()
                        {
                            clicked = Some(index);
                        }
                        let stroke = if first || response.hovered() || response.has_focus() {
                            Stroke::new(2., chrome::ink(ui, "accent"))
                        } else {
                            Stroke::new(1., chrome::ink(ui, "line"))
                        };
                        ui.painter().rect(
                            rect,
                            7.,
                            chrome::ink(ui, if first { "selected" } else { "source" }),
                            stroke,
                            StrokeKind::Inside,
                        );
                        let mut canvas = rect.shrink(5.);
                        canvas.max.y -= 54.;
                        ui.painter()
                            .rect_filled(canvas, 4., chrome::color("workspace", false));
                        let pages = gallery.thumbnails.show(
                            ui,
                            canvas.shrink(9.),
                            index,
                            entry,
                            &self.date,
                        );
                        if let Some(n) = pages {
                            let count = if n == 1 {
                                tr("1 page", "1 side").to_owned()
                            } else {
                                tr_format!("{n} pages", "{n} sider")
                            };
                            let corner = canvas.right_bottom() - vec2(5., 5.);
                            let font = egui::FontId::proportional(12.);
                            let label =
                                ui.painter()
                                    .layout_no_wrap(count, font, chrome::ink(ui, "text"));
                            let start = corner - label.size() - vec2(12., 6.);
                            ui.painter().rect_filled(
                                egui::Rect::from_min_max(start, corner),
                                4.,
                                chrome::ink(ui, "source"),
                            );
                            ui.painter().galley(
                                start + vec2(6., 3.),
                                label,
                                chrome::ink(ui, "text"),
                            );
                        }
                        let mut labels = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(egui::Rect::from_min_max(
                                    canvas.left_bottom() + vec2(6., 7.),
                                    rect.right_bottom() - vec2(10., 5.),
                                ))
                                .layout(Layout::top_down(Align::Min)),
                        );
                        labels.spacing_mut().item_spacing.y = 3.;
                        line(&mut labels, RichText::new(&entry.title).strong());
                        line(
                            &mut labels,
                            RichText::new(path.display().to_string())
                                .color(secondary_ink(ui))
                                .small(),
                        );
                    }
                });
            }
        });
        if let Some(index) = clicked {
            self.gallery_click(index);
        }
    }
}
