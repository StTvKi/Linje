#[path = "panels.rs"]
mod panels;
#[path = "reference.rs"]
mod reference;
use std::cell::{OnceCell, RefCell};
use std::collections::VecDeque;

use std::path::PathBuf;

use eframe::egui;
#[cfg(test)]
use objc2::extern_class;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSApplication, NSEventModifierFlags as Flags, NSMenu, NSMenuItem};
use objc2_foundation::{MainThreadMarker, NSArray, NSObject, NSString, NSUserDefaults};

use super::{ACTIONS, Action, SOURCE_TYPES, SaveKind, label};
pub fn mouse_buttons_down() -> usize {
    objc2_app_kit::NSEvent::pressedMouseButtons()
}

// Preferences are local to the app. New document options are also written
// into the new source so opening it elsewhere never consults these defaults.
pub fn preference(key: &str) -> isize {
    NSUserDefaults::standardUserDefaults().integerForKey(&NSString::from_str(key))
}

pub fn preferred_paper() -> &'static str {
    NSUserDefaults::standardUserDefaults()
        .stringForKey(&NSString::from_str("FolioNewPaper"))
        .map(|name| name.to_string())
        .and_then(|name| crate::source::PAPERS.iter().find(|p| p.name == name))
        .map_or(crate::source::Page::default().name, |p| p.name)
}

thread_local! {
    static QUEUE: RefCell<VecDeque<Action>> = const { RefCell::new(VecDeque::new()) };
}

pub fn actions(_root: &mut egui::Ui, _modal: bool) -> Vec<Action> {
    let mut actions: Vec<_> = QUEUE.with_borrow_mut(|queue| queue.drain(..).collect());
    if ark_desktop::native::actions().contains(&ark_desktop::native::Action::Close) {
        actions.push(Action::Close);
    }
    actions
}

fn queue_action(action: Action) {
    QUEUE.with_borrow_mut(|queue| queue.push_back(action));
    request_repaint();
}

pub use ark_desktop::native::{
    LaunchObserver, choose_file, confirmation, next_open_file, request_repaint,
};
pub fn terminate_after_event(_ctx: &egui::Context) {
    ark_desktop::native::terminate_after_event();
}

define_class!(
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = panels::Windows]
    struct MenuHandler;

    impl MenuHandler {
        #[unsafe(method(showSyntaxSheet:))]
        fn show_sheet(&self, _sender: &NSMenuItem) {
            self.ivars().reference(self.mtm(), true);
        }

        #[unsafe(method(runFolioItem:))]
        fn run_item(&self, sender: &NSMenuItem) {
            let Some(action) = ACTIONS.iter().copied().find(|action| *action as isize == sender.tag()) else {
                return;
            };
            let application = NSApplication::sharedApplication(self.mtm());
            let window = self.ivars().key();
            if let Some(panel) = window
                && action == Action::Close
                && sender.title().to_string() == label("Close Window")
            {
                panel.performClose(None);
                return;
            }
            let modal = application.modalWindow().is_some();
            if modal || window.is_some() {
                let selector = match action {
                    Action::Find | Action::FindNext | Action::FindPrevious => Some(sel!(performTextFinderAction:)),
                    Action::Cut => Some(sel!(cut:)),
                    Action::Copy => Some(sel!(copy:)),
                    Action::Paste => Some(sel!(paste:)),
                    Action::SelectAll => Some(sel!(selectAll:)),
                    Action::Undo => Some(sel!(undo:)),
                    Action::Redo => Some(sel!(redo:)),
                    _ => None,
                };
                if let Some(selector) = selector {
                    // Keep editing in the native text view or its Find field.
                    let _: bool = unsafe {
                        msg_send![&*application, sendAction: selector, to: None::<&AnyObject>, from: sender]
                    };
                    return;
                }
            }
            if !modal {
                queue_action(action);
            }
        }
    }
);

pub struct Menu {
    handler: Retained<MenuHandler>,
    view: Retained<NSMenu>,
    edit: Retained<NSMenu>,
}

impl Menu {
    pub fn install(context: &egui::Context) -> Self {
        let mtm = MainThreadMarker::new().expect("the menu runs on the main thread");
        let application = NSApplication::sharedApplication(mtm);
        let handler = MenuHandler::alloc(mtm).set_ivars(panels::Windows::default());
        let handler: Retained<MenuHandler> = unsafe { msg_send![super(handler), init] };
        ark_desktop::native::route_events(context, &application);

        use Action::*;
        let bar = NSMenu::new(mtm);
        let command = Flags::Command;
        let shift = command | Flags::Shift;
        let app = submenu(mtm, &bar, "Linje Layout");
        item(&app, &handler, "About Linje Layout", About, "", command);
        separator(&app);
        item(&app, &handler, "Settings…", Settings, ",", command);
        separator(&app);
        let services = submenu(mtm, &app, "Services");
        application.setServicesMenu(Some(&services));
        separator(&app);
        native_item(&app, "Hide Linje Layout", sel!(hide:), "h", command);
        native_item(
            &app,
            "Hide Others",
            sel!(hideOtherApplications:),
            "h",
            command | Flags::Option,
        );
        native_item(&app, "Show All", sel!(unhideAllApplications:), "", command);
        separator(&app);
        item(&app, &handler, "Quit Linje Layout", Close, "q", command);
        let file = submenu(mtm, &bar, "File");
        item(&file, &handler, "New", New, "n", command);
        item(&file, &handler, "Open…", Open, "o", command);
        item(&file, &handler, "Open Example", Example, "", command);
        let templates = submenu(mtm, &file, "New from Template");
        item(&templates, &handler, "Corporate", Corporate, "", command);
        item(&templates, &handler, "Editorial", Editorial, "", command);
        item(&templates, &handler, "Minimal", Minimal, "", command);
        separator(&file);
        item(&file, &handler, "Save", Save, "s", command);
        item(&file, &handler, "Save As…", SaveAs, "S", shift);
        item(&file, &handler, "Export PDF…", Export, "e", command);
        item(
            &file,
            &handler,
            "Export PDF/A-2b…",
            ExportArchive,
            "",
            command,
        );
        item(&file, &handler, "Export PDF/X-4…", ExportPress, "", command);
        separator(&file);
        item(&file, &handler, "Export PNG…", ExportPng, "", command);
        item(&file, &handler, "Export JPEG…", ExportJpeg, "", command);
        item(&file, &handler, "Export WebP…", ExportWebp, "", command);
        item(&file, &handler, "Export SVG…", ExportSvg, "", command);
        separator(&file);
        item(&file, &handler, "Close Window", Close, "w", command);
        let edit = submenu(mtm, &bar, "Edit");
        item(&edit, &handler, "Undo", Undo, "z", command);
        item(&edit, &handler, "Redo", Redo, "Z", shift);
        separator(&edit);
        item(&edit, &handler, "Cut", Cut, "x", command);
        item(&edit, &handler, "Copy", Copy, "c", command);
        item(&edit, &handler, "Paste", Paste, "v", command);
        item(&edit, &handler, "Select All", SelectAll, "a", command);
        separator(&edit);
        item(&edit, &handler, "Find…", Find, "f", command);
        item(&edit, &handler, "Find Next", FindNext, "g", command);
        item(&edit, &handler, "Find Previous", FindPrevious, "g", shift);
        separator(&edit);
        item(&edit, &handler, "Typography…", Typography, "", command);
        item(&edit, &handler, "Format Document", Format, "F", shift);
        item(
            &edit,
            &handler,
            "Format Selection",
            FormatSelection,
            "",
            command,
        );
        let insert = submenu(mtm, &bar, "Insert");
        item(
            &insert,
            &handler,
            "Document Defaults",
            Defaults,
            "",
            command,
        );
        item(&insert, &handler, "Text Box", Add, "B", shift);
        item(&insert, &handler, "Shape…", Shape, "", command);
        item(&insert, &handler, "Row of Boxes", Row, "R", shift);
        item(&insert, &handler, "Layers", Layers, "L", shift);
        item(&insert, &handler, "Two Columns", Columns, "K", shift);
        item(&insert, &handler, "Image…", Image, "", command);
        item(&insert, &handler, "Line", Divider, "", command);
        let view = submenu(mtm, &bar, "View");
        item(&view, &handler, "Source Only", Source, "1", command);
        item(&view, &handler, "Split View", Split, "2", command);
        item(&view, &handler, "Navigator", Outline, "3", command);
        item(&view, &handler, "Document Errors", Errors, "4", command);
        item(&view, &handler, "Styles & Values", Values, "5", command);
        item(
            &view,
            &handler,
            "Box Guides",
            Guides,
            "g",
            command | Flags::Option,
        );
        separator(&view);
        item(&view, &handler, "Zoom In", Larger, "+", command);
        item(&view, &handler, "Zoom Out", Smaller, "-", command);
        item(&view, &handler, "Fit Page", Fit, "0", command);
        separator(&view);
        item(
            &view,
            &handler,
            "Full Screen",
            FullScreen,
            "f",
            command | Flags::Control,
        );
        let window = submenu(mtm, &bar, "Window");
        native_item(&window, "Minimize", sel!(performMiniaturize:), "m", command);
        native_item(&window, "Zoom", sel!(performZoom:), "", command);
        separator(&window);
        native_item(
            &window,
            "Bring All to Front",
            sel!(arrangeInFront:),
            "",
            command,
        );
        let help = submenu(mtm, &bar, "Help");
        item(
            &help,
            &handler,
            "Linje Layout User Guide",
            Help,
            "",
            command,
        );
        let sheet = menu_item(
            &help,
            "Syntax Cheat Sheet",
            sel!(showSyntaxSheet:),
            "",
            command,
        );
        // Menu retains the handler for the lifetime of its AppKit targets.
        unsafe { sheet.setTarget(Some(&handler)) };
        // Capture the original English shortcut identifiers before localizing titles.
        handler.ivars().install(&bar);
        if ark_desktop::locale::bokmal() {
            translate_menu(&bar);
        }
        application.setWindowsMenu(Some(&window));
        application.setMainMenu(Some(&bar));
        application.setHelpMenu(Some(&help));
        Self {
            handler,
            view,
            edit,
        }
    }
    // egui-winit synthesizes standard editing events when a key gets
    // past AppKit. Ignore the previous shortcut after a reassignment.
    // Explicit menu actions enter the editor later, in dispatch_edit.
    pub fn filter_shortcuts(&self, events: &mut Vec<egui::Event>) {
        events.retain(|event| {
            let Some((action, key, shift)) = editing_shortcut(event) else {
                return true;
            };
            self.edit.itemWithTag(action as isize).is_some_and(|item| {
                let flags = Flags::Command | if shift { Flags::Shift } else { Flags::empty() };
                item.keyEquivalent().to_string().eq_ignore_ascii_case(key)
                    && item.keyEquivalentModifierMask() == flags
            })
        });
    }

    pub fn sync(&self, split: bool, guides: bool, outline: bool, errors: bool, values: bool) {
        for (action, on) in [
            (Action::Source, !split),
            (Action::Split, split),
            (Action::Guides, guides),
            (Action::Outline, outline),
            (Action::Errors, errors),
            (Action::Values, values),
        ] {
            if let Some(item) = self.view.itemWithTag(action as isize) {
                item.setState(isize::from(on));
            }
        }
    }
}

fn translate_menu(menu: &NSMenu) {
    for item in menu.itemArray().iter() {
        let title = NSString::from_str(label(&item.title().to_string()));
        item.setTitle(&title);
        if let Some(child) = item.submenu() {
            child.setTitle(&title);
            translate_menu(&child);
        }
    }
}

fn submenu(mtm: MainThreadMarker, menu: &NSMenu, title: &str) -> Retained<NSMenu> {
    let title = NSString::from_str(title);
    let root = NSMenuItem::new(mtm);
    root.setTitle(&title);
    let submenu = NSMenu::initWithTitle(mtm.alloc(), &title);
    root.setSubmenu(Some(&submenu));
    menu.addItem(&root);
    submenu
}

fn menu_item(
    menu: &NSMenu,
    title: &str,
    selector: Sel,
    key: &str,
    flags: Flags,
) -> Retained<NSMenuItem> {
    let title = NSString::from_str(title);
    let key = NSString::from_str(key);
    // The selector is implemented by AppKit's responder chain or MenuHandler.
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            menu.mtm().alloc(),
            &title,
            Some(selector),
            &key,
        )
    };
    item.setKeyEquivalentModifierMask(flags);
    menu.addItem(&item);
    item
}

fn item(
    menu: &NSMenu,
    handler: &MenuHandler,
    title: &str,
    action: Action,
    key: &str,
    flags: Flags,
) {
    let item = menu_item(menu, title, sel!(runFolioItem:), key, flags);
    item.setTag(action as isize);
    // Menu keeps a handler reference alongside its Unretained AppKit targets.
    unsafe { item.setTarget(Some(handler)) };
}

fn native_item(menu: &NSMenu, title: &str, selector: Sel, key: &str, flags: Flags) {
    menu_item(menu, title, selector, key, flags);
}

fn separator(menu: &NSMenu) {
    menu.addItem(&NSMenuItem::separatorItem(menu.mtm()));
}

pub(crate) fn save_panel_in(
    title: &str,
    kind: SaveKind,
    directory: Option<&std::path::Path>,
) -> Option<PathBuf> {
    let extensions: &[&str] = match kind {
        SaveKind::Pdf | SaveKind::Cover => &["pdf"],
        SaveKind::Document => SOURCE_TYPES,
        SaveKind::Report => &["txt"],
        SaveKind::Image(ref ext) => std::slice::from_ref(ext),
    };
    ark_desktop::native::save_typed_file(
        title,
        match kind {
            SaveKind::Pdf | SaveKind::Image(_) => {
                Some(ark_desktop::locale::pick("Export", "Eksporter"))
            }
            SaveKind::Cover => Some(ark_desktop::locale::pick(
                "Save & Insert",
                "Lagre og sett inn",
            )),
            _ => None,
        },
        directory,
        extensions,
    )
}

pub use ark_desktop::native::configure_live_resize;
use egui::Key;
fn editing_shortcut(event: &egui::Event) -> Option<(Action, &'static str, bool)> {
    use egui::Event;
    Some(match event {
        Event::Copy => (Action::Copy, "c", false),
        Event::Cut => (Action::Cut, "x", false),
        Event::Paste(_) => (Action::Paste, "v", false),
        Event::Key {
            key,
            modifiers,
            pressed: true,
            ..
        } if modifiers.command => match key {
            Key::A => (Action::SelectAll, "a", false),
            Key::Z if !modifiers.shift => (Action::Undo, "z", false),
            Key::Z | Key::Y => (Action::Redo, "z", true),
            _ => return None,
        },
        _ => return None,
    })
}

impl Menu {
    pub fn syntax(&self) {
        self.handler.ivars().reference(self.handler.mtm(), true);
    }
}
pub fn menu(ctx: &egui::Context) -> Option<Menu> {
    MainThreadMarker::new().map(|_| Menu::install(ctx))
}
pub fn store(key: &str, value: isize) {
    NSUserDefaults::standardUserDefaults().setInteger_forKey(value, &NSString::from_str(key));
}
pub fn store_paper(paper: &str) {
    // NSUserDefaults retains this property-list string.
    unsafe {
        NSUserDefaults::standardUserDefaults().setObject_forKey(
            Some(&NSString::from_str(paper)),
            &NSString::from_str("FolioNewPaper"),
        )
    }
}

#[cfg(test)]
pub mod pdfkit {
    use super::*;
    use objc2::AnyThread;
    use objc2_foundation::NSData;
    #[link(name = "PDFKit", kind = "framework")]
    unsafe extern "C" {}

    extern_class!(
        #[unsafe(super(NSObject))]
        struct PDFDocument;
    );

    extern_class!(
        #[unsafe(super(NSObject))]
        struct PDFPage;
    );

    pub fn page_count(pdf: &[u8]) -> usize {
        objc2::rc::autoreleasepool(|_| {
            let data = NSData::with_bytes(pdf);
            unsafe {
                let document: Retained<PDFDocument> =
                    msg_send![PDFDocument::alloc(),initWithData:&*data];
                msg_send![&*document, pageCount]
            }
        })
    }

    pub fn media_size(pdf: &[u8], page: usize) -> (f64, f64) {
        objc2::rc::autoreleasepool(|_| {
            let data = NSData::with_bytes(pdf);
            unsafe {
                let document: Retained<PDFDocument> =
                    msg_send![PDFDocument::alloc(), initWithData: &*data];
                let page: Retained<PDFPage> = msg_send![&*document, pageAtIndex: page];
                let bounds: objc2_foundation::NSRect = msg_send![&*page, boundsForBox: 0isize];
                (bounds.size.width, bounds.size.height)
            }
        })
    }

    pub fn pdf_page_text(pdf: &[u8], page: usize) -> String {
        objc2::rc::autoreleasepool(|_| {
            let data = NSData::with_bytes(pdf);
            unsafe {
                let document: Retained<PDFDocument> =
                    msg_send![PDFDocument::alloc(), initWithData: &*data];
                let page: Retained<PDFPage> = msg_send![&*document, pageAtIndex: page];
                let text: Retained<NSString> = msg_send![&*page, string];
                text.to_string()
            }
        })
    }
}
