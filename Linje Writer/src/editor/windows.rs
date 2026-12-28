//! A single AppKit application owns all Writer windows. Only the focused
//! document borrows the application menu and receives Finder events.
use super::*;
use eframe::App;
use egui::{ViewportBuilder, ViewportCommand, ViewportId};

struct DocumentWindow {
    id: ViewportId,
    editor: Editor,
    position: Option<egui::Pos2>,
    // egui shares widget storage across viewports. Isolate text selections,
    // scroll positions, tool editors and outstanding cover requests.
    widgets: egui::util::IdTypeMap,
    inbox: VecDeque<WriterWindow>,
}

impl DocumentWindow {
    fn owns(&self, path: &std::path::Path) -> bool {
        self.editor.tab.document.is_original(path)
            || self
                .editor
                .tabs
                .others
                .iter()
                .any(|t| t.document.is_original(path))
    }

    fn show(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame, quit: bool) {
        let ctx = ui.ctx().clone();
        if self.id != ViewportId::ROOT {
            ctx.data_mut(|data| std::mem::swap(data, &mut self.widgets));
        }
        if quit {
            self.editor.action(&ctx, Action::Close);
        } else if !self.editor.modal()
            && let Some(request) = self.inbox.pop_front()
        {
            let result = match request {
                WriterWindow::File(path) if self.owns(&path) => self.editor.open(&ctx, path),
                request => self.editor.open_here(&ctx, request),
            };
            if let Err(error) = result {
                self.editor.error = Some(error);
            }
            ctx.request_repaint();
        }
        self.editor.ui(ui, frame);
        if self.id != ViewportId::ROOT {
            ctx.data_mut(|data| std::mem::swap(data, &mut self.widgets));
        }
    }
}

pub(crate) struct Application {
    windows: Vec<DocumentWindow>,
    active: ViewportId,
    serial: u64,
    menu: Option<native::Menu>,
    quitting: Option<ViewportId>,
}

impl Application {
    pub(crate) fn new(
        ctx: &egui::Context,
        screenshot: Option<PathBuf>,
        files: VecDeque<PathBuf>,
    ) -> Self {
        let mut editor = Editor::new(ctx, screenshot, files);
        editor.window.managed = true;
        Self {
            active: ViewportId::ROOT,
            serial: 0,
            menu: editor.window.menu.take(),
            quitting: None,
            windows: vec![DocumentWindow {
                id: ViewportId::ROOT,
                editor,
                position: None,
                widgets: Default::default(),
                inbox: Default::default(),
            }],
        }
    }

    fn focus(&mut self, ctx: &egui::Context, id: ViewportId) {
        self.active = id;
        ctx.send_viewport_cmd_to(id, ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd_to(id, ViewportCommand::Focus);
    }

    fn route(&mut self, ctx: &egui::Context, source: usize, request: WriterWindow) {
        if let WriterWindow::File(path) = &request
            && let Some(target) = self.windows.iter_mut().find(|w| w.owns(path))
        {
            let id = target.id;
            target.inbox.push_back(request);
            self.focus(ctx, id);
            return;
        }
        let window = &mut self.windows[source];
        if !window.editor.needs_window(&request) {
            window.inbox.push_back(request);
            return;
        }
        let parent = &mut window.editor;
        let tab = match parent.new_tab(request, 0) {
            Ok(tab) => tab,
            Err(error) => {
                parent.error = Some(error);
                return;
            }
        };
        let editor = Editor::with_tab(
            tab,
            parent.preferences.clone(),
            parent.preferences_path.clone(),
            window::Window::secondary(PRODUCT),
        );
        self.serial += 1;
        let id = ViewportId::from_hash_of(("writer-window", self.serial));
        // Cascade from the front document. A fixed initial builder position
        // lets AppKit keep subsequent moves and resizes.
        let position = ctx.input(|i| {
            let front = i.raw.viewports.get(&self.active)?;
            let rect = front.outer_rect?;
            let offset = egui::Vec2::splat(24.);
            let size = front.monitor_size?;
            (rect.right() + offset.x <= size.x && rect.bottom() + offset.y <= size.y)
                .then_some(rect.min + offset)
        });
        self.windows.push(DocumentWindow {
            id,
            editor,
            position,
            widgets: desktop::document_widget_data(ctx),
            inbox: Default::default(),
        });
        self.active = id;
    }

    fn retire(&mut self, ctx: &egui::Context) {
        // eframe owns the root surface until exit. Retire its document just
        // like any other and hide the surface while siblings remain.
        let before = self.windows.len();
        self.windows.retain(|w| {
            if w.editor.window.closing && w.id == ViewportId::ROOT {
                let fresh = desktop::document_widget_data(ctx);
                ctx.data_mut(|data| *data = fresh);
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            }
            !w.editor.window.closing
        });
        if before == self.windows.len() {
            return;
        }
        ctx.request_repaint();
        if let Some(next) = self.windows.last()
            && !self.windows.iter().any(|w| w.id == self.active)
        {
            self.focus(ctx, next.id);
        }
    }
}

impl App for Application {
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        visuals.panel_fill.to_normalized_gamma_f32()
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        if let Some(w) = self.windows.iter_mut().find(|w| w.id == input.viewport_id) {
            w.editor.raw_input_hook(ctx, input);
        }
    }

    fn ui(&mut self, root: &mut egui::Ui, frame: &mut eframe::Frame) {
        if self.windows.is_empty() {
            return;
        }
        let ctx = root.ctx().clone();
        if self.quitting.is_none()
            && let Some(id) = ctx.input(|i| {
                self.windows
                    .iter()
                    .find(|w| {
                        i.raw
                            .viewports
                            .get(&w.id)
                            .is_some_and(|info| info.focused == Some(true))
                    })
                    .map(|w| w.id)
            })
        {
            self.active = id;
        }
        if native::take_quit_request()
            && self.quitting.is_none()
            && !self
                .windows
                .iter()
                .any(|w| w.editor.window.pending() || w.editor.pending.is_some())
        {
            self.quitting = Some(self.active);
        }
        let multiple = self.windows.len() > 1;
        let mut changed_preferences = None;
        for window in &mut self.windows {
            let active = window.id == self.active;
            if active {
                window.editor.window.menu = self.menu.take();
            }
            let previous = multiple.then(|| window.editor.preferences.clone());
            let quit = self.quitting == Some(window.id);
            if window.id == ViewportId::ROOT {
                window.show(root, frame, quit);
            } else {
                let mut builder = ViewportBuilder::default()
                    .with_title(format!(
                        "{} — {}",
                        window.editor.tab.document.title(),
                        PRODUCT.name()
                    ))
                    .with_inner_size([1100., 750.])
                    .with_min_inner_size([690., 460.]);
                if let Some(position) = window.position {
                    builder = builder.with_position(position);
                }
                ctx.show_viewport_immediate(window.id, builder, |ui, _| {
                    window.show(ui, frame, quit);
                });
            }
            if previous.is_some_and(|old| window.editor.preferences != old)
                && window.editor.preferences_error.is_none()
            {
                changed_preferences = Some(window.editor.preferences.clone());
            }
            if active {
                self.menu = window.editor.window.menu.take();
            }
            if quit
                && !window.editor.window.closing
                && !window.editor.window.pending()
                && window.editor.pending.is_none()
            {
                // A cancellation, failed save or blocked close ends Quit.
                self.quitting = None;
            }
        }
        if let Some(preferences) = changed_preferences {
            for window in &mut self.windows {
                let editor = &mut window.editor;
                if editor.preferences == preferences || editor.preferences_error.is_some() {
                    continue;
                }
                // The Navigator is a per-window panel, even though its default is saved.
                let mut next = preferences.clone();
                next.outline = editor.preferences.outline;
                if editor.preferences == next {
                    continue;
                }
                let previous = std::mem::replace(&mut editor.preferences, next);
                editor.saved_preferences = preferences::Snapshot::new(&editor.preferences);
                editor.update_preferences(&ctx, previous);
            }
        }
        self.retire(&ctx);
        if self.windows.is_empty() {
            native::terminate_after_event();
        } else if let Some(id) = self.quitting {
            if !self.windows.iter().any(|w| w.id == id) {
                self.quitting = Some(self.active);
            }
        } else if let Some((source, request)) =
            self.windows.iter_mut().enumerate().find_map(|(index, w)| {
                w.editor
                    .requests
                    .pop_front()
                    .map(|request| (index, request))
            })
        {
            self.route(&ctx, source, request);
            ctx.request_repaint();
        }
    }

    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        for window in &mut self.windows {
            window.editor.on_exit(gl);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (egui::Context, Application) {
        let ctx = egui::Context::default();
        ctx.set_embed_viewports(false);
        egui::Context::set_immediate_viewport_renderer(|ctx, mut view| {
            let mut input = egui::RawInput {
                viewport_id: view.ids.this,
                ..Default::default()
            };
            input.viewports.entry(view.ids.this).or_default().parent = Some(view.ids.parent);
            let _ = desktop::test_frame(ctx, input, |ui| (view.viewport_ui_cb)(ui));
        });
        let mut app = Application::new(&ctx, Some("unused.png".into()), VecDeque::new());
        app.windows[0].editor.window = window::Window::secondary(PRODUCT);
        (ctx, app)
    }

    fn draw(ctx: &egui::Context, app: &mut Application) -> egui::FullOutput {
        desktop::test_frame(ctx, Default::default(), |ui| {
            app.ui(ui, &mut eframe::Frame::_new_kittest());
        })
    }

    #[test]
    fn closing_first_window_leaves_sibling_and_its_widgets_alive() {
        let (ctx, mut app) = setup();
        let id = egui::Id::unique("window-local-state");
        ctx.data_mut(|d| d.insert_temp(id, 1_u32));
        app.windows[0].editor.action(&ctx, Action::New);
        draw(&ctx, &mut app);
        assert_eq!(app.windows.len(), 2);
        app.windows[1].widgets.insert_temp(id, 2_u32);
        let child = app.windows[1].id;
        draw(&ctx, &mut app);
        assert_eq!(ctx.data(|d| d.get_temp::<u32>(id)), Some(1));
        app.windows[0].editor.action(&ctx, Action::Close);
        let output = draw(&ctx, &mut app);
        let commands = &output.viewport_output[&ViewportId::ROOT].commands;
        assert!(commands.contains(&ViewportCommand::Visible(false)));
        assert!(commands.contains(&ViewportCommand::CancelClose));
        assert_eq!(app.windows.len(), 1);
        assert_eq!(app.active, child);
        assert_eq!(app.windows[0].widgets.get_temp::<u32>(id), Some(2));
        app.windows[0].editor.action(&ctx, Action::New);
        draw(&ctx, &mut app);
        assert_eq!(app.windows.len(), 2);
        app.windows[1].editor.action(&ctx, Action::CloseTab);
        draw(&ctx, &mut app);
        assert_eq!(app.windows.len(), 1);
        assert_eq!(app.active, child);
    }

    #[test]
    fn reopen_selects_the_existing_tab_in_another_window() {
        let (ctx, mut app) = setup();
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("README.md");
        app.route(&ctx, 0, WriterWindow::File(path.clone()));
        draw(&ctx, &mut app);
        assert!(app.windows[0].owns(&path));
        app.route(&ctx, 0, WriterWindow::New);
        let first = &mut app.windows[0].editor;
        first.preferences.open_in_tabs = true;
        first.open_here(&ctx, WriterWindow::New).unwrap();
        assert!(first.tab.document.path.is_none());
        app.route(&ctx, 1, WriterWindow::File(path.clone()));
        draw(&ctx, &mut app);
        assert_eq!(app.active, ViewportId::ROOT);
        assert_eq!(app.windows.len(), 2);
        assert!(app.windows[0].editor.tab.document.is_original(&path));
        assert_eq!(app.windows[0].editor.tabs.others.len(), 1);
        assert!(!app.windows[1].owns(&path));
    }

    #[test]
    fn quit_waits_for_each_window_and_stops_on_a_blocked_close() {
        let (ctx, mut app) = setup();
        app.route(&ctx, 0, WriterWindow::New);
        app.route(&ctx, 1, WriterWindow::New);
        app.quitting = Some(app.active);
        app.windows[1].editor.insert_markdown(
            &ctx,
            toolbar::InsertAction::Editor(markdown::Element::Image, None),
        );
        draw(&ctx, &mut app);
        assert_eq!(app.windows.len(), 2);
        assert_eq!(app.active, app.windows[1].id);
        draw(&ctx, &mut app);
        assert!(app.windows[1].editor.tool_editor.is_some());
        assert_eq!(app.quitting, None);
        assert_eq!(app.windows.len(), 2);
    }
}
