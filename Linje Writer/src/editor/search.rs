use super::*;

impl MarkdownTab {
    pub(super) fn navigate_find(&mut self, ctx: &egui::Context, previous: bool) {
        self.find
            .ensure_current(&self.document.text, self.source_revision);
        if let Some(range) = self.find.next(previous).map(|found| found.chars.clone()) {
            self.select_in_document(ctx, range, !self.find.open);
        }
    }

    pub(super) fn toggle_spelling(&mut self, ctx: &egui::Context) {
        if self.spelling.take().is_some() {
            egui::Popup::close_all(ctx);
        } else {
            self.find.open = false;
            self.spelling = Some(spelling::Review::default());
        }
        ctx.memory_mut(|memory| memory.request_focus(Editor::text_id()));
        ctx.request_repaint();
    }

    pub(super) fn review_action(
        &mut self,
        ctx: &egui::Context,
        action: spelling::ReviewAction,
        preferences: &Preferences,
    ) {
        use spelling::ReviewAction;
        let Some(review) = self
            .spelling
            .as_mut()
            .filter(|review| review.ready(self.source_revision))
        else {
            return;
        };
        match action {
            ReviewAction::Previous | ReviewAction::Next => {
                review.navigate(matches!(action, ReviewAction::Previous))
            }
            ReviewAction::Ignore => review.ignore(),
            ReviewAction::Correct(suggestion) => {
                if review.correct(ctx, Editor::text_id(), &mut self.document.text, suggestion) {
                    self.document_changed(true, preferences.auto_save);
                    ctx.memory_mut(|memory| memory.request_focus(Editor::text_id()));
                }
            }
        }
        ctx.request_repaint();
    }

    pub(super) fn refresh_spelling(&mut self, ctx: &egui::Context, preferences: &Preferences) {
        if let Some(review) = &mut self.spelling {
            let language = self
                .document
                .proofing_language
                .unwrap_or(preferences.proofing_language);
            review.refresh(ctx, &self.document, self.source_revision, language);
        }
    }

    pub(super) fn spelling_bar(&mut self, ui: &mut egui::Ui, preferences: &Preferences) {
        let ctx = ui.ctx().clone();
        self.refresh_spelling(&ctx, preferences);
        let Some(review) = &self.spelling else {
            return;
        };
        let mut language = self.document.proofing_language;
        let (action, done) = review.bar(
            ui,
            self.source_revision,
            &mut language,
            preferences.proofing_language,
        );
        if done {
            self.toggle_spelling(&ctx);
        } else if language != self.document.proofing_language {
            self.document.proofing_language = language;
            self.document_changed(false, preferences.auto_save);
            ctx.request_repaint();
        } else if let Some(action) = action {
            self.review_action(&ctx, action, preferences);
        }
        self.refresh_spelling(&ctx, preferences);
    }

    pub(super) fn close_find(&mut self, ctx: &egui::Context) {
        self.find.open = false;
        ctx.memory_mut(|memory| memory.request_focus(Editor::text_id()));
        ctx.request_repaint();
    }

    pub(super) fn find_bar(
        &mut self,
        ui: &mut egui::Ui,
        escape_active: bool,
        preferences: &Preferences,
    ) {
        use toolbar::Navigation;
        let ctx = ui.ctx().clone();
        let found = toolbar::find_bar(
            ui,
            &mut self.find,
            Editor::text_id(),
            &self.document.text,
            self.source_revision,
            escape_active,
        );
        match found {
            (Some(Navigation::Done), _) => self.close_find(&ctx),
            (Some(direction), _) => self.navigate_find(&ctx, direction == Navigation::Previous),
            (_, Some(all)) => self.replace_hit(&ctx, all, preferences),
            _ => {}
        }
    }
    pub(super) fn replace_hit(
        &mut self,
        ctx: &egui::Context,
        replace_all: bool,
        preferences: &Preferences,
    ) {
        if let Some(edit) = self.find.replace_matches(
            ctx,
            Editor::text_id(),
            &mut self.document.text,
            self.source_revision,
            replace_all,
        ) {
            self.document_changed(true, preferences.auto_save);
            self.find
                .ensure_current(&self.document.text, self.source_revision);
            let range = self.find.after_replace(edit, replace_all);
            self.select_in_document(ctx, range, true);
        }
    }
}
