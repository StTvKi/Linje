use super::*;
use ark_desktop::toolbar;

impl Editor {
    fn status_counts(&self, ui: &mut Ui) {
        let label = |text| {
            egui::WidgetText::from(chrome::status_text(ui, text)).into_galley(
                ui,
                None,
                f32::INFINITY,
                egui::TextStyle::Body,
            )
        };
        let words = |n| {
            if ark_desktop::locale::bokmal() {
                format!("{n} ord")
            } else {
                format!("{n} {}", if n == 1 { "word" } else { "words" })
            }
        };
        let n = self.paper.boxes;
        let groups = |join: &str| {
            let line = ark_desktop::tr_format!(
                "Line {} of {}",
                "Linje {} av {}",
                self.line,
                self.source_lines()
            );
            let boxes = format!(
                "{n} {}",
                if n == 1 {
                    tr("box", "boks")
                } else {
                    tr("boxes", "bokser")
                }
            );
            if !self.prefs.word_count {
                return (label(line), label(boxes));
            }
            let source = label(ark_desktop::tr_format!(
                "Source {}{join}{line}",
                "Kilde {}{join}{line}",
                words(self.paper.source_words)
            ));
            let preview = label(ark_desktop::tr_format!(
                "Preview {}{join}{boxes}",
                "Visning {}{join}{boxes}",
                words(self.paper.words)
            ));
            (source, preview)
        };

        // Keep space for the first diagnostic and error button even when a
        // long document is open at the minimum window width.
        let message = if self.paper.issues.is_empty() {
            100.
        } else {
            240.
        };
        let separator = 12.;
        let gap = ui.spacing().item_spacing.x + separator / 2.;
        let space = ui.available_rect_before_wrap();
        let (mut source, mut preview) = groups("   ·   ");
        if source.size().x + preview.size().x + 2. * gap + message > space.width() {
            (source, preview) = groups("\n");
        }
        ui.label(preview).on_hover_text(
            tr("Preview counts document text and boxes across all pages.\nA box that spans pages counts once.", "Forhåndsvisningen teller tekst og bokser på alle sider.\nEn boks over flere sider telles én gang."),
        );
        ui.add(egui::Separator::default().spacing(separator));
        ui.label(source).on_hover_text(
            tr("Source counts the entire file, including layout commands and values.\nLine shows the cursor position and total source lines, including blank lines.", "Kilden omfatter hele filen, også oppsett og verdier.\nLinje viser markørens posisjon og antall linjer, også tomme linjer."),
        );
    }
    pub(super) fn status(&mut self, root: &mut eframe::egui::Ui) {
        let ctx = &root.ctx().clone();
        let before = self.prefs;
        toolbar::status_panel(ctx, "status").show(root, |ui| {
            if self.watch.changed || self.saves.recovery_failed() {
                ui.horizontal(|ui| {
                    if self.watch.changed && ui.button(self.watch.conflict_label()).clicked() {
                        Self::report(self.resolve_file_change(ctx));
                    }
                    self.saves.recovery_warning(ui);
                });
            }
            let narrow = ui.available_width() < 980.;
            let rtl = Layout::right_to_left(Align::Center);
            // At small widths keep diagnostics beside the counts, with a second
            // row for the controls. Never squeeze the error button off-screen.
            if narrow {
                ui.horizontal(|ui| {
                    ui.with_layout(rtl, |ui| self.document_status(ui, true));
                });
            }
            ui.horizontal(|ui| {
                ui.with_layout(rtl, |ui| {
                    ui.scope(|ui| chrome::zoom_controls(ui, &mut self.zoom, self.split));
                    ui.separator();
                    if toolbar::save_and_sync(
                        ui,
                        &mut self.prefs.auto_save,
                        &self.saves,
                        &self.doc,
                        &self.watch,
                        self.sync.paused,
                    ) {
                        self.sync.toggle();
                        self.prefs.sync_paused = self.sync.paused;
                    }
                    if !narrow {
                        ui.separator();
                        self.document_status(ui, false);
                    }
                });
            });
        });
        self.apply_preferences(ctx, before);
    }

    fn document_status(&mut self, ui: &mut Ui, compact: bool) {
        if self.paper.pages > 1 {
            ui.label(chrome::status_text(
                ui,
                ark_desktop::tr_format!(
                    "{} pages  ·  {}",
                    "{} sider  ·  {}",
                    self.paper.pages,
                    self.paper.sheet.name
                ),
            ));
        } else if compact {
            ui.label(chrome::status_text(ui, self.paper.sheet.name))
                .on_hover_text(self.paper.sheet.dimensions());
        } else {
            ui.label(chrome::status_text(
                ui,
                format!(
                    "{}   {}",
                    self.paper.sheet.name,
                    self.paper.sheet.dimensions()
                ),
            ));
        }
        ui.separator();
        self.status_counts(ui);

        if !self.paper.issues.is_empty() {
            self.errors
                .toggle(ui, self.paper.issues.len(), self.menu.as_ref());
        }
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            if let Some(issue) = self.paper.issues.first() {
                let ink = chrome::color("error", ui.visuals().dark_mode);

                let label =
                    egui::Label::new(RichText::new(issue.to_string()).size(12.5).color(ink))
                        .truncate()
                        .sense(egui::Sense::click());
                if ui
                    .add(label)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(tr(
                        "Click to go to this line.",
                        "Klikk for å gå til denne linjen.",
                    ))
                    .clicked()
                {
                    self.pdf_only = false;
                    self.jump = Some(issue.line);
                }
            } else if let Some(hint) =
                self.tool_hint
                    .as_deref()
                    .or(self.completion.as_ref().map(|_| {
                        tr(
                            "Tab to apply a suggestion   ·   Esc to dismiss",
                            "Tab for å bruke forslaget   ·   Esc for å lukke",
                        )
                    }))
            {
                ui.add(egui::Label::new(chrome::status_text(ui, hint)).truncate());
            } else if let Some(info) = self.type_status() {
                ui.add(egui::Label::new(chrome::status_text(ui, &info)).truncate())
                    .on_hover_text(info);
            }
        });
    }
}
