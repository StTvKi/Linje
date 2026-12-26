use super::*;
use crate::locale::pick as tr;

impl Editor {
    pub(super) fn navigate_find(&mut self, ctx: &egui::Context, previous: bool) {
        self.tab
            .find
            .ensure_current(&self.tab.document.text, self.tab.source_revision);
        if let Some(range) = self
            .tab
            .find
            .next(previous)
            .map(|found| found.chars.clone())
        {
            self.select_in_document(ctx, range, !self.tab.find.open);
        }
    }

    pub(super) fn toggle_spelling(&mut self, ctx: &egui::Context) {
        if self.tab.spelling.take().is_some() {
            egui::Popup::close_all(ctx);
        } else {
            self.tab.find.open = false;
            self.tab.spelling = Some(spelling::Review::default());
        }
        ctx.memory_mut(|memory| memory.request_focus(Self::text_id()));
        ctx.request_repaint();
    }

    pub(super) fn review_action(&mut self, ctx: &egui::Context, action: spelling::ReviewAction) {
        use spelling::ReviewAction;
        let Some(review) = self
            .tab
            .spelling
            .as_mut()
            .filter(|review| review.ready(self.tab.source_revision))
        else {
            return;
        };
        match action {
            ReviewAction::Previous | ReviewAction::Next => {
                review.navigate(matches!(action, ReviewAction::Previous))
            }
            ReviewAction::Ignore => review.ignore(),
            ReviewAction::Correct(suggestion) => {
                if review.correct(
                    ctx,
                    Self::text_id(),
                    &mut self.tab.document.text,
                    suggestion,
                ) {
                    self.document_changed(true);
                    ctx.memory_mut(|memory| memory.request_focus(Self::text_id()));
                }
            }
        }
        ctx.request_repaint();
    }

    pub(super) fn refresh_spelling(&mut self, ctx: &egui::Context) {
        if let Some(review) = &mut self.tab.spelling {
            let language = self
                .tab
                .document
                .proofing_language
                .unwrap_or(self.preferences.proofing_language);
            review.refresh(ctx, &self.tab.document, self.tab.source_revision, language);
        }
    }

    pub(super) fn spelling_bar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.refresh_spelling(&ctx);
        let Some(review) = &self.tab.spelling else {
            return;
        };
        let mut language = self.tab.document.proofing_language;
        let (action, done) = review.bar(
            ui,
            self.tab.source_revision,
            &mut language,
            self.preferences.proofing_language,
        );
        if done {
            self.toggle_spelling(&ctx);
        } else if language != self.tab.document.proofing_language {
            self.tab.document.proofing_language = language;
            self.document_changed(false);
            ctx.request_repaint();
        } else if let Some(action) = action {
            self.review_action(&ctx, action);
        }
        self.refresh_spelling(&ctx);
    }

    pub(super) fn close_find(&mut self, ctx: &egui::Context) {
        self.tab.find.open = false;
        ctx.memory_mut(|memory| memory.request_focus(Self::text_id()));
        ctx.request_repaint();
    }

    pub(super) fn find_bar(&mut self, ui: &mut egui::Ui, escape_active: bool) {
        use toolbar::Navigation;
        let ctx = ui.ctx().clone();
        let found = toolbar::editor_tool_bar(ui, |ui| {
            let nav = toolbar::find_controls(
                ui,
                &mut self.tab.find,
                Self::text_id(),
                &self.tab.document.text,
                self.tab.source_revision,
                escape_active,
            );
            let done = nav == Some(Navigation::Done);
            let (replace, replace_all) = if self.tab.find.replace && !done {
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.tab.find.replacement)
                            .hint_text(tr("Replace with", "Erstatt med"))
                            .min_size(Vec2::new(0.0, 24.0))
                            .margin(egui::Margin::symmetric(6, 3))
                            .desired_width((ui.available_width() - 12.0).clamp(32.0, 160.0)),
                    );
                    let enabled = !self.tab.find.matches.is_empty();
                    let replace = ui
                        .add_enabled(enabled, egui::Button::new(tr("Replace", "Erstatt")))
                        .clicked();
                    let replace_all = ui
                        .add_enabled(
                            enabled,
                            egui::Button::new(tr("Replace All", "Erstatt alle")),
                        )
                        .clicked();
                    (replace, replace_all)
                })
                .inner
            } else {
                (false, false)
            };
            (nav, replace, replace_all, done)
        });
        let (nav, replace, replace_all, done) = found;
        if done {
            self.close_find(&ctx);
        } else if let Some(direction) = nav {
            self.navigate_find(&ctx, direction == Navigation::Previous);
        } else if replace || replace_all {
            self.replace_hit(&ctx, replace_all);
        }
    }
    pub(super) fn replace_hit(&mut self, ctx: &egui::Context, replace_all: bool) {
        let selection = self.tab.find.current.unwrap_or(0);
        let start = self.tab.find.matches[if replace_all { 0 } else { selection }]
            .chars
            .start;
        let replacement = &self.tab.find.replacement;
        let end = start + replacement.chars().count();
        writing::edit_with_undo(
            ctx,
            Self::text_id(),
            &mut self.tab.document.text,
            |text, _| {
                if replace_all {
                    for found in self.tab.find.matches.iter().rev() {
                        text.replace_range(found.bytes.clone(), replacement);
                    }
                } else {
                    text.replace_range(self.tab.find.matches[selection].bytes.clone(), replacement);
                }
                writing::cursors(start..end)
            },
        );
        self.document_changed(true);
        self.tab
            .find
            .ensure_current(&self.tab.document.text, self.tab.source_revision);
        let mut range = start..end;
        if !replace_all && !self.tab.find.matches.is_empty() {
            let i = self
                .tab
                .find
                .matches
                .partition_point(|hit| hit.chars.start < end)
                % self.tab.find.matches.len();
            self.tab.find.current = Some(i);
            range = self.tab.find.matches[i].chars.clone();
        }
        self.select_in_document(ctx, range, true);
    }
}
