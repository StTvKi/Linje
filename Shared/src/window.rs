//! Native window lifetime, open events and the deferred document-close prompt.
use crate::{
    desktop::capture_window,
    native::{self, Action, Product, UnsavedChoice},
};
use eframe::egui::{Context, Id, ViewportCommand};
use std::{collections::VecDeque, path::PathBuf};

#[cfg(target_os = "macos")]
pub struct WindowRepaint;

#[cfg(target_os = "macos")]
impl eframe::egui::Plugin for WindowRepaint {
    fn debug_name(&self) -> &'static str {
        "Document window repaint"
    }

    fn output_hook(&mut self, _: &Context, output: &mut eframe::egui::FullOutput) {
        // A missed AppKit visibility change can leave eframe running only App::logic
        // even after the window receives input again. Document commands, autosave
        // and close decisions live in App::ui. Allow the next scheduled frame to
        // run it without scheduling another repaint.
        if let Some(root) = output
            .viewport_output
            .get_mut(&eframe::egui::ViewportId::ROOT)
        {
            root.commands.push(ViewportCommand::RequestPaintWhileHidden);
        }
    }
}

pub fn toggle_full_screen(ctx: &Context) {
    ctx.send_viewport_cmd(ViewportCommand::Fullscreen(
        !ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)),
    ));
}

pub struct Window<R> {
    product: Product,
    files: VecDeque<PathBuf>,
    title: String,
    screenshot: Option<PathBuf>,
    frame: u32,
    pending: Option<(native::UnsavedPrompt, R)>,
    pub closing: bool,
    pub focus_editor: bool,
    #[cfg(windows)]
    pub checked_view_item: Option<Action>,
    #[cfg(windows)]
    pub tab_menu: native::TabMenu,
    #[cfg(windows)]
    receiver: Option<native::OpenFiles>,
    #[cfg(target_os = "macos")]
    pub menu: Option<native::Menu>,
    #[cfg(target_os = "macos")]
    window_fill: Option<eframe::egui::Color32>,
    #[cfg(target_os = "macos")]
    pub managed: bool,
}
impl<R> Window<R> {
    pub fn new(
        _ctx: &Context,
        product: Product,
        screenshot: Option<PathBuf>,
        files: VecDeque<PathBuf>,
    ) -> Self {
        #[cfg(target_os = "macos")]
        {
            _ctx.add_plugin(WindowRepaint);
            let mut window = Self::base(product, screenshot, files);
            window.menu =
                objc2::MainThreadMarker::new().map(|_| native::Menu::install(_ctx, product));
            window
        }
        #[cfg(windows)]
        Self::base(product, screenshot, files)
    }

    #[cfg(target_os = "macos")]
    pub fn secondary(product: Product) -> Self {
        Self {
            managed: true,
            ..Self::base(product, None, VecDeque::new())
        }
    }

    fn base(product: Product, screenshot: Option<PathBuf>, files: VecDeque<PathBuf>) -> Self {
        Self {
            product,
            files,
            screenshot,
            frame: 0,
            title: String::new(),
            pending: None,
            closing: false,
            focus_editor: true,
            #[cfg(windows)]
            checked_view_item: None,
            #[cfg(windows)]
            tab_menu: Default::default(),
            #[cfg(windows)]
            receiver: None,
            #[cfg(target_os = "macos")]
            window_fill: None,
            #[cfg(target_os = "macos")]
            managed: false,
            #[cfg(target_os = "macos")]
            menu: None,
        }
    }
    #[cfg(windows)]
    pub fn accept_external_files(&mut self, ctx: &Context, enabled: bool) {
        if enabled && self.screenshot.is_none() && self.receiver.is_none() {
            self.receiver = native::OpenFiles::listen(ctx);
        } else if !enabled {
            self.receiver = None;
        }
    }

    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }
    pub fn ask(&mut self, ctx: &Context, title: &str, new: bool, next: R) {
        self.ask_in(ctx, title, new, None, next);
    }
    pub fn ask_in(
        &mut self,
        ctx: &Context,
        title: &str,
        new: bool,
        directory: Option<&std::path::Path>,
        next: R,
    ) {
        ctx.memory_mut(|m| m.stop_text_input());
        self.pending = Some((native::UnsavedPrompt::show(title, new, directory), next));
        ctx.request_repaint();
    }
    pub fn decision(&mut self, ctx: &Context) -> Option<(R, UnsavedChoice)> {
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        }
        let choice = self.pending.as_ref()?.0.take_result()?;
        let (_, next) = self.pending.take()?;
        self.focus_editor = true;
        ctx.request_repaint();
        Some((next, choice))
    }
    pub fn actions(
        &self,
        root: &mut eframe::egui::Ui,
        modal: bool,
        _split: bool,
        _layout: bool,
        _spelling: [bool; 3],
    ) -> (Vec<Action>, bool) {
        let ctx = &root.ctx().clone();
        #[cfg(target_os = "macos")]
        let actions = if self.accepts_app_events() {
            native::actions()
        } else {
            Vec::new()
        };
        #[cfg(windows)]
        let actions = if self.product == Product::Studio {
            native::studio_actions(root, !modal)
        } else {
            native::actions(
                root,
                !modal,
                _split,
                _layout,
                self.product == Product::Tall,
                _spelling,
                (self.checked_view_item, self.tab_menu),
            )
        };
        let mut close = ctx.input(|i| i.viewport().close_requested());
        let mut commands = Vec::new();
        for action in actions {
            match action {
                Action::Close => close = true,
                Action::Copy
                | Action::Cut
                | Action::Paste
                | Action::Undo
                | Action::Redo
                | Action::SelectAll => commands.push(action),
                // Binder distinguishes its inline property editor from blocking dialogs.
                Action::Preferences if self.product == Product::Studio => commands.push(action),
                _ if modal => (),
                Action::Minimize => ctx.send_viewport_cmd(ViewportCommand::Minimized(true)),
                Action::FullScreen => toggle_full_screen(ctx),
                #[cfg(target_os = "macos")]
                Action::ZoomWindow => native::zoom_window(),
                #[cfg(windows)]
                Action::ZoomWindow => ctx.send_viewport_cmd(ViewportCommand::Maximized(
                    !ctx.input(|i| i.viewport().maximized.unwrap_or(false)),
                )),
                _ => commands.push(action),
            }
        }
        (commands, close)
    }
    pub fn focus(&mut self, ctx: &Context, id: Id) {
        if std::mem::take(&mut self.focus_editor) {
            ctx.memory_mut(|m| m.request_focus(id));
        }
    }
    pub fn cancel_close(&self, ctx: &Context) {
        if !self.closing && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        }
    }
    fn accepts_app_events(&self) -> bool {
        #[cfg(target_os = "macos")]
        if self.managed {
            return self.menu.is_some();
        }
        true
    }

    pub fn enqueue_file(&mut self, path: PathBuf) {
        self.files.push_back(path);
    }

    pub fn next_file(&mut self, ctx: &Context, modal: bool) -> Option<PathBuf> {
        ctx.input(|i| {
            self.files
                .extend(i.raw.dropped_files.iter().map(|f| f.path().to_owned()))
        });
        if modal {
            return None;
        }
        let path = self.files.pop_front().or_else(|| {
            if self.accepts_app_events() {
                native::next_open_file()
            } else {
                None
            }
        })?;
        ctx.request_repaint();
        Some(path)
    }
    pub fn finish(&mut self, ctx: &Context, name: &str, dirty: bool) {
        #[cfg(target_os = "macos")]
        if self
            .menu
            .as_ref()
            .is_some_and(|menu| menu.bokmal != crate::locale::bokmal())
        {
            self.menu = Some(native::Menu::install(ctx, self.product));
        }
        #[cfg(target_os = "macos")]
        {
            let fill = ctx.global_style().visuals.panel_fill;
            if self.accepts_app_events()
                && self.window_fill != Some(fill)
                && native::configure_live_resize(fill)
            {
                self.window_fill = Some(fill);
            }
        }
        let title = format!(
            "{}{name} — {}",
            if dirty { "• " } else { "" },
            self.product.name()
        );
        if self.title != title {
            self.title.clone_from(&title);
            ctx.send_viewport_cmd(ViewportCommand::Title(title));
        }
        if let Some(path) = &self.screenshot
            && capture_window(ctx, path, &mut self.frame)
        {
            self.screenshot = None;
            self.terminate(ctx);
        }
    }
    pub fn terminate(&mut self, ctx: &Context) {
        self.closing = true;
        #[cfg(target_os = "macos")]
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            if !self.managed {
                native::terminate_after_event();
            }
        }
        #[cfg(windows)]
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }
}

#[cfg(all(test, target_os = "macos"))]
#[test]
fn covered_window_keeps_handling_input_and_close_without_polling() {
    use eframe::egui::{Event, RawInput, ViewportEvent, ViewportId};
    let ctx = Context::default();
    let window = Window::<()>::new(&ctx, Product::Linje, None, VecDeque::new());
    let frame = |covered, focused, close| {
        let mut input = RawInput {
            focused,
            ..Default::default()
        };
        let info = input.viewports.get_mut(&ViewportId::ROOT).unwrap();
        info.occluded = Some(covered);
        info.focused = Some(focused);
        if close {
            info.events.push(ViewportEvent::Close);
        }
        if focused && covered {
            input.events.push(Event::Text("ø".into()));
        }
        let output = crate::desktop::test_frame(&ctx, input, |ui| {
            let (_, requested) = window.actions(ui, false, false, false, [false; 3]);
            assert_eq!(requested, close);
            if focused && covered {
                assert!(ui.input(|i| i.events.contains(&Event::Text("ø".into()))));
            }
            window.cancel_close(&ctx);
        });
        let root = &output.viewport_output[&ViewportId::ROOT];
        assert!(
            root.commands
                .contains(&ViewportCommand::RequestPaintWhileHidden)
        );
        assert_eq!(root.commands.contains(&ViewportCommand::CancelClose), close);
        root.repaint_delay
    };
    frame(false, true, false);
    frame(true, false, false);
    assert_eq!(frame(true, false, false), std::time::Duration::MAX);
    // AppKit returns focus before eframe learns the window is visible again.
    frame(true, true, false);
    frame(true, true, true);
}
