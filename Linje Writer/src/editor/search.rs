use super::*;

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
        let found = toolbar::find_bar(
            ui,
            &mut self.tab.find,
            Self::text_id(),
            &self.tab.document.text,
            self.tab.source_revision,
            escape_active,
        );
        match found {
            (Some(Navigation::Done), _) => self.close_find(&ctx),
            (Some(direction), _) => self.navigate_find(&ctx, direction == Navigation::Previous),
            (_, Some(all)) => self.replace_hit(&ctx, all),
            _ => {}
        }
    }
    pub(super) fn replace_hit(&mut self, ctx: &egui::Context, replace_all: bool) {
        if let Some(edit) = self.tab.find.replace_matches(
            ctx,
            Self::text_id(),
            &mut self.tab.document.text,
            self.tab.source_revision,
            replace_all,
        ) {
            self.document_changed(true);
            self.tab
                .find
                .ensure_current(&self.tab.document.text, self.tab.source_revision);
            let range = self.tab.find.after_replace(edit, replace_all);
            self.select_in_document(ctx, range, true);
        }
    }
}
