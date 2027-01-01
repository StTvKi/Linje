use super::*;

struct Side {
    view: PageView,
    sync: ScrollSync,
    preview: Option<Result<Preview, String>>,
}

impl Side {
    fn new(id: &'static str) -> Self {
        Self {
            view: PageView::new(id),
            sync: ScrollSync::new(true),
            preview: None,
        }
    }

    fn invalidate(&mut self) {
        self.preview = None;
        self.view.clear();
        self.sync.reset_document();
    }

    fn show(&mut self, ui: &mut Ui, entry: &Entry, date: &str) {
        let preview = self
            .preview
            .get_or_insert_with(|| Preview::load_entry(entry, date).map_err(|e| e.to_string()));
        let preview = match preview {
            Ok(p) => p,
            Err(error) => {
                ui.colored_label(chrome::ink(ui, "error"), error.as_str());
                ui.label(tr(
                    "Refresh to read the saved file again.",
                    "Oppdater for å lese den lagrede filen på nytt.",
                ));
                return;
            }
        };
        ui.horizontal(|ui| {
            ui.scope(|ui| toolbar::zoom_controls(ui, &mut self.view.zoom, true));
            ui.separator();
            let n = preview.paper.page_count();
            ui.weak(if n == 1 {
                tr("1 page", "1 side").to_owned()
            } else {
                tr_format!("{n} pages", "{n} sider")
            });
            if let Some(issue) = preview.issues.first() {
                line(ui, RichText::new(issue).color(chrome::ink(ui, "error")))
                    .on_hover_text(preview.problems());
            }
        });
        Frame::new()
            .inner_margin(8)
            .corner_radius(6)
            .fill(chrome::ink(ui, "workspace"))
            .show(ui, |ui| {
                self.view
                    .show(ui, &preview.paper, &mut self.sync, ui.is_enabled(), true);
            });
    }
}

pub(super) struct Comparison {
    // Paths survive rescans and changes to reading order. Never repurpose the
    // checked export set or silently replace a missing side with another file.
    pair: Option<[PathBuf; 2]>,
    source: bool,
    diff: source_compare::SourceCompare,
    sides: [Side; 2],
}

impl Default for Comparison {
    fn default() -> Self {
        Self {
            pair: None,
            source: false,
            diff: Default::default(),
            sides: [Side::new("compare-left"), Side::new("compare-right")],
        }
    }
}

impl Comparison {
    pub(super) fn select(&mut self, pair: [PathBuf; 2]) {
        self.invalidate();
        self.pair = Some(pair);
    }

    pub(super) fn invalidate(&mut self) {
        self.diff = Default::default();
        for side in &mut self.sides {
            side.invalidate();
        }
    }

    fn picker(
        ui: &mut Ui,
        side: usize,
        entries: &[Entry],
        order: &[usize],
        pair: &[PathBuf; 2],
    ) -> Option<usize> {
        let file = &pair[side];
        let other = &pair[1 - side];
        let pos = order
            .iter()
            .position(|&i| entries[i].source.relative == *file);
        let mut chosen = None;
        ui.horizontal(|ui| {
            let label = if side == 0 {
                tr("Left", "Venstre")
            } else {
                tr("Right", "Høyre")
            };
            ui.strong(label);
            let width = (ui.available_width() - 78.).max(104.);
            egui::ComboBox::from_id_salt(("compare", side))
                .width(width)
                .truncate()
                .selected_text(file.display().to_string())
                .show_ui(ui, |ui| {
                    ui.set_max_width(width);
                    egui::ScrollArea::vertical()
                        .id_salt("files")
                        .max_height(250.)
                        .show_rows(ui, 26., order.len(), |ui, range| {
                            for n in range {
                                let i = order[n];
                                let path = &entries[i].source.relative;
                                if ui
                                    .add_enabled(
                                        path != other,
                                        Button::selectable(
                                            path == file,
                                            path.display().to_string(),
                                        )
                                        .truncate()
                                        .min_size(vec2(width, 26.)),
                                    )
                                    .on_hover_text(path.display().to_string())
                                    .clicked()
                                {
                                    chosen = Some(i);
                                    ui.close();
                                }
                            }
                        });
                })
                .response
                .on_hover_text(file.display().to_string());
            for (forward, button, hint) in [
                (false, "‹", tr("Previous document", "Forrige dokument")),
                (true, "›", tr("Next document", "Neste dokument")),
            ] {
                let next = pos.and_then(|start| {
                    (1..order.len())
                        .map(|step| {
                            let n = if forward {
                                start + step
                            } else {
                                start + order.len() - step
                            };
                            order[n % order.len()]
                        })
                        .find(|&i| entries[i].source.relative != *other)
                });
                if ui
                    .add_enabled(next.is_some(), Button::new(button).min_size(vec2(26., 24.)))
                    .on_hover_text(hint)
                    .clicked()
                {
                    chosen = next;
                }
            }
        });
        chosen
    }
}

impl Studio {
    fn initial_pair(&self) -> [PathBuf; 2] {
        let order = &self.browser.order;
        let checked: Vec<_> = order
            .iter()
            .copied()
            .filter(|i| self.selection.marked.contains(i))
            .take(3)
            .collect();
        let indices = if let [a, b] = checked.as_slice() {
            [*a, *b]
        } else {
            let pos = order
                .iter()
                .position(|i| Some(*i) == self.selection.current)
                .unwrap_or(0);
            [order[pos], order[(pos + 1) % order.len()]]
        };
        indices.map(|i| self.library.entries[i].source.relative.clone())
    }

    pub(super) fn compare(&mut self, ui: &mut Ui) {
        if self.browser.order.len() < 2 {
            ui.heading(tr("Compare documents", "Sammenlign dokumenter"));
            ui.label(tr(
                "You need two available Markdown files. Check the document list in Project.",
                "Du trenger to tilgjengelige Markdown-filer. Sjekk dokumentlisten under Prosjekt.",
            ));
            if ui.button(tr("Show project", "Vis prosjekt")).clicked() {
                self.switch_view(View::Dashboard);
            }
            return;
        }
        let checked = (self.selection.marked.len() == 2).then(|| self.initial_pair());
        if self.browser.comparison.pair.is_none() {
            let pair = self.initial_pair();
            self.browser.comparison.select(pair);
        }
        let comparison = &mut self.browser.comparison;
        let entries = &self.library.entries;
        let mut pick = false;
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(
                &mut comparison.source,
                false,
                tr("Preview", "Forhåndsvisning"),
            );
            ui.selectable_value(&mut comparison.source, true, tr("Source", "Kilde"));
            ui.separator();
            if ui
                .button(tr("Select in gallery", "Velg i galleri"))
                .clicked()
            {
                pick = true;
            }
            if let Some(pair) = checked
                && !comparison
                    .pair
                    .as_ref()
                    .is_some_and(|shown| shown.contains(&pair[0]) && shown.contains(&pair[1]))
                && ui
                    .button(tr("Use checked files", "Bruk avkryssede filer"))
                    .clicked()
            {
                comparison.select(pair);
            }
            if ui.button(tr("Swap sides", "Bytt side")).clicked() {
                comparison.pair.as_mut().unwrap().swap(0, 1);
                comparison.invalidate();
            }
            ui.weak(tr(
                "Saved files · Read only",
                "Lagrede filer · Skrivebeskyttet",
            ));
        });
        if pick {
            self.switch_view(View::Gallery);
            self.browser.gallery.pick();
            return;
        }
        ui.separator();
        let pair = comparison.pair.as_mut().unwrap();
        let mut open = None;
        let mut files = [None, None];
        ui.columns(2, |columns| {
            for (side, ui) in columns.iter_mut().enumerate() {
                if let Some(i) = Comparison::picker(ui, side, entries, &self.browser.order, pair) {
                    pair[side] = entries[i].source.relative.clone();
                    comparison.sides[side].invalidate();
                    comparison.diff = Default::default();
                }
                if let Some(i) = entries.iter().position(|e| e.source.relative == pair[side]) {
                    files[side] = Some(&entries[i]);
                    ui.horizontal(|ui| {
                        if ui
                            .small_button(tr("Open", "Åpne"))
                            .on_hover_text(tr("Open in Document", "Åpne i Dokument"))
                            .clicked()
                        {
                            open = Some(i);
                        }
                        line(ui, RichText::new(&entries[i].title).strong())
                            .on_hover_text(&entries[i].title);
                    });
                } else {
                    line(
                        ui,
                        RichText::new(tr(
                            "File unavailable. Choose another file.",
                            "Filen er utilgjengelig. Velg en annen fil.",
                        ))
                        .color(chrome::ink(ui, "error")),
                    );
                }
            }
        });
        if let Some(i) = open {
            self.open_document(i);
            return;
        }
        ui.add_space(5.);
        if comparison.source {
            if let [Some(a), Some(b)] = files {
                comparison.diff.show(ui, [&a.source, &b.source]);
            }
        } else {
            ui.columns(2, |columns| {
                for (side, ui) in columns.iter_mut().enumerate() {
                    if let Some(entry) = files[side] {
                        comparison.sides[side].show(ui, entry, &self.date);
                    }
                }
            });
        }
    }
}
