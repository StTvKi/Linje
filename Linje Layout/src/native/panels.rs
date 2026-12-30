//! All four auxiliary windows use the same AppKit frame and lifetime.
//! Only the controls in Keyboard Shortcuts and Typography need native callbacks.
use super::*;
use ark_desktop::dialog::Size;
use objc2_app_kit::{
    NSBackingStoreType, NSFloatingWindowLevel, NSPanel, NSWindowStyleMask as Style,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};

type Strings = NSArray<NSString>;
unsafe extern "C" {
    fn FolioSetLanguage(bokmal: bool);
    fn FolioSetupSettings(panel: &NSPanel, bar: &NSMenu);
    fn FolioShortcut(panel: &NSPanel, tag: isize) -> *const NSString;
    fn FolioSetupType(
        panel: &NSPanel,
        title: &NSString,
        fields: &Strings,
        hints: &Strings,
        fonts: &Strings,
        notify: extern "C" fn(),
    );
    fn FolioTypeValue(panel: &NSPanel, index: usize) -> *const NSString;
    fn FolioTypeClosed(panel: &NSPanel) -> bool;
    fn FolioTypeApply(panel: &NSPanel) -> bool;
    fn FolioTypeStatus(
        panel: &NSPanel,
        sizes: &Strings,
        message: &NSString,
        ready: bool,
        field_error: bool,
    );
}

fn strings(values: impl IntoIterator<Item = String>) -> Retained<Strings> {
    NSArray::from_retained_slice(
        &values
            .into_iter()
            .map(|s| NSString::from_str(&s))
            .collect::<Vec<_>>(),
    )
}

extern "C" fn type_changed() {
    request_repaint();
}

fn panel(mtm: MainThreadMarker, title: &str, size: Size, minimum: (f64, f64)) -> Retained<NSPanel> {
    let size = ark_desktop::desktop::initial_window_size(size.points());
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
        mtm.alloc(),
        NSRect::new(
            NSPoint::default(),
            NSSize::new(size.x.into(), size.y.into()),
        ),
        Style::Titled | Style::Closable | Style::Resizable,
        NSBackingStoreType::Buffered,
        false,
    );
    // The menu handler keeps one panel per tool until the app exits.
    unsafe { panel.setReleasedWhenClosed(false) };
    panel.setTitle(&NSString::from_str(label(title)));
    panel.setFloatingPanel(true);
    panel.setLevel(NSFloatingWindowLevel);
    panel.setHidesOnDeactivate(true);
    panel.setMovable(true);
    panel.setContentMinSize(NSSize::new(minimum.0, minimum.1));
    panel.center();
    panel.setFrameAutosaveName(&NSString::from_str(title));
    panel
}

#[derive(Default)]
pub(super) struct Windows {
    settings: OnceCell<Retained<NSPanel>>,
    guide: OnceCell<Retained<NSPanel>>,
    sheet: OnceCell<Retained<NSPanel>>,
    typography: OnceCell<Retained<NSPanel>>,
}

impl Windows {
    pub(super) fn key(&self) -> Option<&NSPanel> {
        [&self.settings, &self.guide, &self.sheet, &self.typography]
            .into_iter()
            .filter_map(|w| w.get().map(|p| &**p))
            .find(|p| p.isKeyWindow())
    }

    pub(super) fn install(&self, bar: &NSMenu) {
        let window = panel(bar.mtm(), "Keyboard Shortcuts", Size::Large, (600., 460.));
        unsafe {
            FolioSetLanguage(ark_desktop::locale::bokmal());
            FolioSetupSettings(&window, bar)
        };
        self.settings.set(window).unwrap();
    }

    pub(super) fn reference(&self, mtm: MainThreadMarker, sheet: bool) {
        let (slot, title, text) = if sheet {
            (
                &self.sheet,
                "Syntax Cheat Sheet",
                crate::native::guide(true),
            )
        } else {
            (
                &self.guide,
                "Linje Layout User Guide",
                crate::native::guide(false),
            )
        };
        slot.get_or_init(|| {
            let window = panel(mtm, title, Size::Large, (320., 240.));
            // Leave both title bars accessible on first opening the two
            // references together. Preserve independently positioned frames.
            let other = if sheet { &self.guide } else { &self.sheet };
            if let Some(open) = other.get()
                && open.isVisible()
                && open.frame() == window.frame()
            {
                let frame = open.frame();
                window.cascadeTopLeftFromPoint(NSPoint::new(
                    frame.origin.x + 28.,
                    frame.origin.y + frame.size.height - 28.,
                ));
            }
            reference::populate(&window, text);
            window
        })
        .makeKeyAndOrderFront(None);
    }
}

impl Menu {
    pub fn relocalize(&mut self, ctx: &egui::Context) {
        let windows = self.handler.ivars();
        let reopen = [&windows.settings, &windows.guide, &windows.sheet].map(|slot| {
            if let Some(panel) = slot.get()
                && panel.isVisible()
            {
                panel.performClose(None);
                true
            } else {
                false
            }
        });
        self.close_type();
        *self = Self::install(ctx);
        if reopen[0] {
            self.show_shortcuts();
        }
        if reopen[1] {
            self.show_guide();
        }
        if reopen[2] {
            self.syntax();
        }
    }

    pub fn shortcut(&self, action: Action) -> String {
        let panel = self.handler.ivars().settings.get().unwrap();
        // Copy the autoreleased label before returning to the event loop.
        unsafe { (&*FolioShortcut(panel, action as isize)).to_string() }
    }

    pub fn show_shortcuts(&self) {
        self.handler
            .ivars()
            .settings
            .get()
            .unwrap()
            .makeKeyAndOrderFront(None);
    }

    pub fn show_guide(&self) {
        self.handler.ivars().reference(self.handler.mtm(), false);
    }

    fn type_panel(&self) -> &NSPanel {
        self.handler
            .ivars()
            .typography
            .get_or_init(|| panel(self.handler.mtm(), "Typography", Size::Small, (440., 540.)))
    }

    pub fn open_type(&self, title: &str, fields: &[String; 9], hints: [String; 9]) {
        let panel = self.type_panel();
        let fields = strings(fields.iter().cloned());
        unsafe {
            FolioSetupType(
                panel,
                &NSString::from_str(title),
                &fields,
                &strings(hints),
                &strings(crate::source::fonts::names().map(str::to_owned)),
                type_changed,
            )
        };
        panel.makeKeyAndOrderFront(None);
    }

    pub fn raise_type(&self) {
        self.type_panel().makeKeyAndOrderFront(None);
    }

    pub fn close_type(&self) {
        if let Some(panel) = self.handler.ivars().typography.get() {
            panel.orderOut(None);
        }
    }

    pub fn type_input(&self) -> Option<([String; 9], bool)> {
        let panel = self.type_panel();
        if unsafe { FolioTypeClosed(panel) } {
            return None;
        }
        // The controller owns the size and font fields. Copy their strings on the
        // main thread before returning control to AppKit.
        let fields =
            std::array::from_fn(|index| unsafe { (&*FolioTypeValue(panel, index)).to_string() });
        Some((fields, unsafe { FolioTypeApply(panel) }))
    }

    pub fn type_status(&self, sizes: [String; 9], error: &str, ready: bool, field_error: bool) {
        unsafe {
            FolioTypeStatus(
                self.type_panel(),
                &strings(sizes),
                &NSString::from_str(error),
                ready,
                field_error,
            )
        };
    }
}
