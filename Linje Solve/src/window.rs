use crate::locale::pick as tr;
use crate::{
    PRODUCT, about, desktop, dispatch_edit,
    editor::{Workspace, editor_id},
    file_io, fonts,
    native::{self, Action, UnsavedChoice},
    paper,
};
use ark_desktop::window::Window;
use eframe::egui::Context;
use std::{
    collections::VecDeque,
    path::PathBuf,
    time::{Duration, Instant},
};

enum Replacement {
    New(bool),
    Open(PathBuf),
    Close,
}

pub(crate) struct NotebookWindow {
    window: Window<Replacement>,
    notebook: Workspace,
    about: Option<about::About>,
    date: String,
    next_date_check: Instant,
}
impl NotebookWindow {
    pub fn new(ctx: &Context, screenshot: Option<PathBuf>, files: VecDeque<PathBuf>) -> Self {
        let notebook = Workspace::new(screenshot.is_none().then(|| PRODUCT.directory()));
        notebook.theme(ctx);
        fonts::install_fonts(ctx);
        Self {
            window: Window::new(ctx, PRODUCT, screenshot, files),
            notebook,
            about: None,
            date: paper::today(),
            next_date_check: Instant::now() + Duration::from_secs(60),
        }
    }
    fn modal(&self) -> bool {
        self.about.is_some() || self.notebook.modal() || self.window.pending()
    }
    fn open(&mut self, ctx: &Context, path: PathBuf) -> Result<(), String> {
        let path = path.canonicalize().map_err(|e| e.to_string())?;
        if !native::is_tall(&path) {
            return Err(tr("Choose a .solve notebook.", "Velg en .solve-notatbok.").into());
        }
        if self
            .notebook
            .path()
            .is_some_and(|open| file_io::same_path(open, &path))
        {
            return self.notebook.reopen(ctx).map_err(|e| e.to_string());
        }
        self.request(ctx, Replacement::Open(path))
    }
    fn request(&mut self, ctx: &Context, next: Replacement) -> Result<(), String> {
        let Some(next) = self.prepare_replacement(ctx, next)? else {
            return Ok(());
        };
        let (name, directory) = self.notebook.save_suggestion();
        self.window.ask_in(
            ctx,
            &name,
            self.notebook.path().is_none(),
            directory.as_deref(),
            next,
        );
        Ok(())
    }
    // Preserve the latest input even if the draft timer has not fired. Only a
    // completed file save may bypass the prompt for a changed notebook.
    fn prepare_replacement(
        &mut self,
        ctx: &Context,
        next: Replacement,
    ) -> Result<Option<Replacement>, String> {
        self.notebook.checkpoint(ctx);
        if self.notebook.dirty() {
            return Ok(Some(next));
        }
        self.replace(ctx, next)?;
        Ok(None)
    }
    fn apply_choice(
        &mut self,
        ctx: &Context,
        next: Replacement,
        choice: UnsavedChoice,
    ) -> Result<(), String> {
        if desktop::may_replace(choice, |path| {
            self.notebook
                .save_interactive(ctx, false, path)
                .map_err(|e| e.to_string())
        })? {
            self.replace(ctx, next)?;
        }
        Ok(())
    }
    fn replace(&mut self, ctx: &Context, next: Replacement) -> Result<(), String> {
        match next {
            Replacement::Close => {
                self.notebook.clear_draft().map_err(|e| e.to_string())?;
                self.window.terminate(ctx);
                return Ok(());
            }
            Replacement::Open(path) => self.notebook.replace(ctx, Some(&path), false),
            Replacement::New(example) => self.notebook.replace(ctx, None, example),
        }
        .map_err(|e| e.to_string())?;
        self.window.focus_editor = true;
        ctx.request_repaint();
        Ok(())
    }
    fn perform(&mut self, ctx: &Context, action: Action) -> Result<(), String> {
        use Action::*;
        match action {
            New | Example => self.request(ctx, Replacement::New(action == Example))?,
            Open => {
                if let Some(path) = native::open_panel(PRODUCT) {
                    self.open(ctx, path)?;
                }
            }
            Save | SaveAs => {
                self.notebook
                    .save_interactive(ctx, action == SaveAs, None)
                    .map_err(|e| e.to_string())?;
            }
            ExportDocx | ExportArchive | ExportPress | Print | CopyMarkdown | ExportMarkdown => {
                self.notebook
                    .export(ctx, action, native::confirm_output)
                    .map_err(|e| e.to_string())?
            }
            Close => self.request(ctx, Replacement::Close)?,
            About => {
                ctx.memory_mut(|m| m.stop_text_input());
                self.notebook.panel = false;
                self.about = Some(about::About::new(
                    PRODUCT,
                    env!("CARGO_PKG_VERSION"),
                    env!("CARGO_PKG_DESCRIPTION"),
                ))
            }
            Undo | Redo | Copy | Cut | Paste | SelectAll => dispatch_edit(ctx, action),
            _ => self.notebook.act(ctx, action),
        }
        Ok(())
    }
    fn frame(&mut self, root: &mut eframe::egui::Ui) -> Result<(), String> {
        let ctx = &root.ctx().clone();
        if self.window.pending() {
            if let Some((next, choice)) = self.window.decision(ctx) {
                self.apply_choice(ctx, next, choice)?;
            }
            return Ok(());
        }
        if Instant::now() >= self.next_date_check {
            let today = paper::today();
            if today != self.date {
                self.date = today;
                self.notebook.invalidate_preview();
            }
            self.next_date_check = Instant::now() + Duration::from_secs(60);
        }
        ctx.request_repaint_after(
            self.next_date_check
                .saturating_duration_since(Instant::now()),
        );
        #[cfg(windows)]
        {
            self.window.checked_view_item =
                self.notebook.suggestions.then_some(Action::Suggestions);
        }
        let (actions, close) = self.window.actions(
            root,
            self.modal(),
            self.notebook.split,
            self.notebook.panel,
            [false; 3],
        );
        for action in actions {
            self.perform(ctx, action)?;
            if self.window.pending() {
                return Ok(());
            }
        }
        if !self.modal() {
            self.window.focus(ctx, editor_id());
        }
        self.notebook.update(root);
        if self.about.as_mut().is_some_and(|about| about.show(ctx)) {
            self.about = None;
        }
        if let Some(action) = self.notebook.request.take() {
            if action == Action::Export {
                self.notebook
                    .export(ctx, action, native::confirm_output)
                    .map_err(|e| e.to_string())?;
            } else {
                self.perform(ctx, action)?;
            }
        }
        if close && !self.modal() {
            self.perform(ctx, Action::Close)?;
        }
        if self.window.closing || self.window.pending() {
            return Ok(());
        }
        #[cfg(target_os = "macos")]
        if let Some(menu) = &self.window.menu {
            menu.sync(self.notebook.split, self.notebook.panel);
            menu.check_view(Action::Suggestions, self.notebook.suggestions);
        }
        self.notebook.autosave(ctx)?;
        if let Some(path) = self.window.next_file(ctx, self.modal()) {
            self.open(ctx, path)?;
        }
        self.window
            .finish(ctx, &self.notebook.title(), self.notebook.dirty());
        Ok(())
    }
}
impl eframe::App for NotebookWindow {
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.notebook.checkpoint(&Context::default());
    }

    fn clear_color(&self, visuals: &eframe::egui::Visuals) -> [f32; 4] {
        visuals.panel_fill.to_normalized_gamma_f32()
    }

    fn ui(&mut self, root: &mut eframe::egui::Ui, _: &mut eframe::Frame) {
        let ctx = &root.ctx().clone();
        if self.window.closing {
            return;
        }
        let result = self.frame(root);
        self.window.cancel_close(ctx);
        if let Err(error) = result {
            native::document_message(&self.notebook.title(), &error);
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Event, RawInput};
    #[test]
    fn replacement_waits_for_save_and_keeps_canceled_drafts() {
        let ctx = Context::default();
        let root = std::env::temp_dir().join(format!("Linje Solve ø valg {}", std::process::id()));
        let path = root.join("Nytt regnestykke ø.solve");
        let draft = root.join("Recovery/draft.json");
        let mut app = NotebookWindow::new(&ctx, Some("unused.png".into()), VecDeque::new());
        app.notebook = Workspace::new(Some(root.clone()));
        let frame = |app: &mut NotebookWindow, events| {
            let _ = ark_desktop::desktop::test_frame(
                &ctx,
                RawInput {
                    events,
                    ..Default::default()
                },
                |root| app.frame(root).unwrap(),
            );
        };
        frame(&mut app, vec![]);
        frame(&mut app, vec![Event::Paste("12 + 4".into())]);
        assert!(draft.exists() && app.notebook.dirty());
        app.apply_choice(&ctx, Replacement::Close, UnsavedChoice::Cancel)
            .unwrap();
        assert!(!app.window.closing && draft.exists());
        assert!(
            app.apply_choice(
                &ctx,
                Replacement::Close,
                UnsavedChoice::SaveAs(root.join("absent/x.solve"))
            )
            .is_err()
        );
        assert!(
            app.notebook.path().is_none()
                && app.notebook.dirty()
                && !app.window.closing
                && draft.exists()
        );
        app.apply_choice(
            &ctx,
            Replacement::New(false),
            UnsavedChoice::SaveAs(path.clone()),
        )
        .unwrap();
        assert!(!draft.exists() && !app.notebook.dirty());
        assert!(std::fs::read_to_string(&path).unwrap().contains("12 + 4"));
        app.open(&ctx, path.clone()).unwrap();
        frame(&mut app, vec![]);
        frame(
            &mut app,
            vec![Event::Paste(
                "45 + 8
"
                .into(),
            )],
        );
        assert!(draft.exists());
        let original = std::fs::read_to_string(&path).unwrap();
        for next in [
            Replacement::Close,
            Replacement::New(false),
            Replacement::Open(root.join("Other.solve")),
        ] {
            let pending = app
                .prepare_replacement(&ctx, next)
                .unwrap()
                .expect("unsaved changes require a choice");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
            app.apply_choice(&ctx, pending, UnsavedChoice::Cancel)
                .unwrap();
            assert!(app.notebook.dirty() && draft.exists() && !app.window.closing);
        }
        app.apply_choice(&ctx, Replacement::New(false), UnsavedChoice::Save)
            .unwrap();
        assert!(!draft.exists() && !app.notebook.dirty());
        assert!(std::fs::read_to_string(path).unwrap().contains("45 + 8"));
        frame(&mut app, vec![Event::Paste("discard".into())]);
        assert!(draft.exists());
        app.apply_choice(&ctx, Replacement::New(false), UnsavedChoice::Discard)
            .unwrap();
        assert!(!draft.exists() && !app.notebook.dirty());
        drop(app);
        std::fs::remove_dir_all(root).unwrap();
    }
}
