use super::{Action, UnsavedChoice};
#[cfg(feature = "pdf-reader")]
mod reader;
use crate::locale::{pick as tr, tr_format};
#[cfg(feature = "pdf-reader")]
pub use reader::*;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ffi::{CStr, c_void};
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;

use dispatch2::DispatchQueue;
use eframe::egui;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, MessageReceiver, Sel};
use objc2::{
    AnyThread, DefinedClass, MainThreadOnly, define_class, extern_class, extern_methods, msg_send,
    sel,
};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSApplication, NSApplicationTerminateReply,
    NSApplicationWillFinishLaunchingNotification, NSDocument, NSDocumentChangeType,
    NSEventModifierFlags as Flags, NSMenu, NSMenuItem, NSModalResponseOK, NSOpenPanel,
    NSPasteboard, NSPasteboardTypeString, NSPrintInfo, NSPrintOperation, NSSaveOperationType,
    NSSavePanel, NSWorkspace,
};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSBundle, NSData, NSFileManager, NSHomeDirectory, NSNotification,
    NSNotificationCenter, NSObject, NSSearchPathDirectory, NSSearchPathDomainMask, NSString, NSURL,
};

pub(crate) fn work_area() -> Option<egui::Vec2> {
    let screen = objc2_app_kit::NSScreen::mainScreen(MainThreadMarker::new()?)?;
    let size = screen.visibleFrame().size;
    Some(egui::vec2(size.width as f32, size.height as f32))
}

thread_local! {
    static WRITER_WINDOWS: Cell<bool> = const { Cell::new(false) };
    static QUIT_REQUESTED: Cell<bool> = const { Cell::new(false) };
    static TERMINATION_APPROVED: Cell<bool> = const { Cell::new(false) };
    static QUEUE: RefCell<VecDeque<Action>> = const { RefCell::new(VecDeque::new()) };
    static OPEN_FILES: RefCell<VecDeque<PathBuf>> = const { RefCell::new(VecDeque::new()) };
    static REPAINT: RefCell<Option<egui::Context>> = const { RefCell::new(None) };
}

pub fn take_quit_request() -> bool {
    QUIT_REQUESTED.replace(false)
}

pub fn actions() -> Vec<Action> {
    QUEUE.with_borrow_mut(|queue| queue.drain(..).collect())
}

fn queue_action(action: Action) {
    QUEUE.with_borrow_mut(|queue| queue.push_back(action));
    request_repaint();
}

pub fn route_events(context: &egui::Context, application: &NSApplication) {
    REPAINT.with_borrow_mut(|slot| *slot = Some(context.clone()));
    route_system_quit(application);
}

pub fn request_repaint() {
    REPAINT.with_borrow(|context| {
        if let Some(context) = context {
            context.request_repaint();
        }
    });
}

pub fn next_open_file() -> Option<PathBuf> {
    OPEN_FILES.with_borrow_mut(VecDeque::pop_front)
}

fn queue_file_urls(urls: &NSArray<NSURL>) {
    OPEN_FILES.with_borrow_mut(|queue| {
        queue.extend(
            urls.iter()
                .filter(|url| url.isFileURL())
                .map(|url| file_path(&url)),
        );
    });
    request_repaint();
}

#[cfg(test)]
#[test]
fn external_open_queues_file_paths_in_order_before_the_editor_starts() {
    objc2::rc::autoreleasepool(|_| {
        let urls = [
            "file:///tmp/One%20%231.md",
            "https://example.com/ignored.md",
            "file:///tmp/Two.solve",
        ]
        .map(|url| NSURL::URLWithString(&NSString::from_str(url)).unwrap());
        queue_file_urls(&NSArray::from_retained_slice(&urls));
        assert_eq!(next_open_file(), Some("/tmp/One #1.md".into()));
        assert_eq!(next_open_file(), Some("/tmp/Two.solve".into()));
        assert_eq!(next_open_file(), None);
    });
}

define_class!(
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    pub struct LaunchObserver;

    impl LaunchObserver {
        #[unsafe(method(arkWillFinishLaunching:))]
        fn will_finish_launching(&self, _: &NSNotification) {
            let application = NSApplication::sharedApplication(self.mtm());
            route_open_files(&application);
        }
    }
);

impl LaunchObserver {
    pub fn install() -> Retained<Self> {
        let mtm = MainThreadMarker::new().expect("AppKit launches on the main thread");
        let observer = Self::alloc(mtm).set_ivars(());
        let observer: Retained<Self> = unsafe { msg_send![super(observer), init] };
        // winit has set its delegate by this notification. AppKit can deliver the
        // initial open request before did-finish-launching creates the editor.
        unsafe {
            NSNotificationCenter::defaultCenter().addObserver_selector_name_object(
                &observer,
                sel!(arkWillFinishLaunching:),
                Some(NSApplicationWillFinishLaunchingNotification),
                None,
            );
        }
        observer
    }
}

fn route_open_files(application: &NSApplication) {
    let delegate = application
        .delegate()
        .expect("winit sets the AppKit delegate");
    let class = AsRef::<AnyObject>::as_ref(&*delegate).class();
    let selector = sel!(application:openURLs:);

    extern "C-unwind" fn open_urls(
        _: &AnyObject,
        _: Sel,
        _: &NSApplication,
        urls: &NSArray<NSURL>,
    ) {
        queue_file_urls(urls);
    }

    // Keep winit's delegate in place. AppKit calls the IMP with the two object arguments below.
    type OpenCallback = extern "C-unwind" fn(&AnyObject, Sel, &NSApplication, &NSArray<NSURL>);
    let added = unsafe {
        objc2::ffi::class_addMethod(
            (class as *const AnyClass).cast_mut(),
            selector,
            std::mem::transmute::<OpenCallback, Imp>(open_urls),
            c"v@:@@".as_ptr(),
        )
    };
    if added.as_bool() {
        // Refresh AppKit's cache of the delegate's optional methods.
        application.setDelegate(None);
        application.setDelegate(Some(&delegate));
    }
}

pub(super) fn app_support_directory() -> PathBuf {
    NSFileManager::defaultManager()
        .URLsForDirectory_inDomains(
            NSSearchPathDirectory::ApplicationSupportDirectory,
            NSSearchPathDomainMask::UserDomainMask,
        )
        .firstObject()
        .as_deref()
        .map(file_path)
        .unwrap_or_else(|| {
            PathBuf::from(NSHomeDirectory().to_string()).join("Library/Application Support")
        })
        .join("Ark")
}

pub fn rust_notices_url() -> Option<Retained<NSURL>> {
    NSBundle::mainBundle().URLForResource_withExtension(
        Some(&NSString::from_str("Rust-Copyright")),
        Some(&NSString::from_str("html")),
    )
}

pub fn installed_bundle(bundle_id: &str) -> Option<PathBuf> {
    NSWorkspace::sharedWorkspace()
        .URLForApplicationWithBundleIdentifier(&NSString::from_str(bundle_id))
        .as_deref()
        .map(file_path)
}

pub fn open_url(url: &NSURL) {
    NSWorkspace::sharedWorkspace().openURL(url);
}

pub(crate) fn open_releases() -> bool {
    NSURL::URLWithString(&NSString::from_str(super::RELEASES))
        .is_some_and(|url| NSWorkspace::sharedWorkspace().openURL(&url))
}

pub fn terminate_after_event() {
    // AppKit's termination notification re-enters winit. Wait until the
    // current event has returned before letting AppKit end the session.
    DispatchQueue::main().exec_async(|| {
        let mtm = MainThreadMarker::new().expect("the main queue runs on the main thread");
        TERMINATION_APPROVED.set(true);
        NSApplication::sharedApplication(mtm).terminate(None);
    });
}

fn termination_reply(has_modal_window: bool) -> NSApplicationTerminateReply {
    if TERMINATION_APPROVED.replace(false) {
        return NSApplicationTerminateReply::TerminateNow;
    }
    if !has_modal_window && WRITER_WINDOWS.get() {
        QUIT_REQUESTED.set(true);
        request_repaint();
    } else if !has_modal_window {
        queue_action(Action::Close);
    }
    NSApplicationTerminateReply::TerminateCancel
}

#[cfg(test)]
#[test]
fn appkit_quit_requires_document_approval() {
    assert_eq!(
        termination_reply(true),
        NSApplicationTerminateReply::TerminateCancel
    );
    assert!(actions().is_empty());
    assert_eq!(
        termination_reply(false),
        NSApplicationTerminateReply::TerminateCancel
    );
    assert_eq!(actions(), vec![Action::Close]);
    TERMINATION_APPROVED.set(true);
    assert_eq!(
        termination_reply(false),
        NSApplicationTerminateReply::TerminateNow
    );
    assert!(actions().is_empty());
    assert_eq!(
        termination_reply(false),
        NSApplicationTerminateReply::TerminateCancel
    );
    assert_eq!(actions(), vec![Action::Close]);
}

#[cfg(test)]
#[test]
fn writer_quit_is_distinct_from_close_window() {
    WRITER_WINDOWS.set(true);
    assert_eq!(
        termination_reply(true),
        NSApplicationTerminateReply::TerminateCancel
    );
    assert!(!take_quit_request());
    assert_eq!(
        termination_reply(false),
        NSApplicationTerminateReply::TerminateCancel
    );
    assert!(take_quit_request());
    assert!(!take_quit_request());
    assert!(actions().is_empty());
    WRITER_WINDOWS.set(false);
}

fn route_system_quit(application: &NSApplication) {
    let Some(delegate) = application.delegate() else {
        return;
    };
    let class = AsRef::<AnyObject>::as_ref(&*delegate).class();
    let selector = sel!(applicationShouldTerminate:);
    if class.instance_method(selector).is_some() {
        return;
    }

    extern "C-unwind" fn should_terminate(
        _: &AnyObject,
        _: Sel,
        application: &NSApplication,
    ) -> NSApplicationTerminateReply {
        termination_reply(application.modalWindow().is_some())
    }

    // AppKit's Dock Quit uses this selector. Add it without replacing winit's delegate.
    type QuitCallback =
        extern "C-unwind" fn(&AnyObject, Sel, &NSApplication) -> NSApplicationTerminateReply;
    let callback: QuitCallback = should_terminate;
    // IMP erases the signature, which is restored by AppKit using its 64-bit delegate ABI.
    unsafe {
        objc2::ffi::class_addMethod(
            (class as *const AnyClass).cast_mut(),
            selector,
            std::mem::transmute::<QuitCallback, Imp>(callback),
            c"Q@:@".as_ptr(),
        );
    }
    // Reassign the delegate so AppKit refreshes its optional-method cache.
    application.setDelegate(None);
    application.setDelegate(Some(&delegate));
}

define_class!(
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    struct MenuHandler;

    impl MenuHandler {
        #[unsafe(method(runArkItem:))]
        fn run_item(&self, sender: &NSMenuItem) {
            let Some(action) = ACTIONS.iter().copied().find(|action| *action as isize == sender.tag()) else {
                return;
            };
            let application = NSApplication::sharedApplication(self.mtm());
            if application.modalWindow().is_some() {
                let selector = match action {
                    Action::Cut => sel!(cut:),
                    Action::Copy => sel!(copy:),
                    Action::Paste => sel!(paste:),
                    Action::SelectAll => sel!(selectAll:),
                    Action::Undo => sel!(undo:),
                    Action::Redo => sel!(redo:),
                    _ => return,
                };
                // In a native file panel, route editing to its focused control.
                let _: bool = unsafe { msg_send![&*application, sendAction: selector, to: None::<&AnyObject>, from: sender] };
                return;
            }
            queue_action(action);
        }
    }
);

const ACTIONS: &[Action] = &[
    Action::New,
    Action::NewTemplate,
    Action::Open,
    Action::Save,
    Action::SaveAs,
    Action::Export,
    Action::BatchExport,
    Action::BatchUpdate,
    Action::Print,
    Action::Close,
    Action::Undo,
    Action::Redo,
    Action::Cut,
    Action::Copy,
    Action::Paste,
    Action::SelectAll,
    Action::Find,
    Action::FindNext,
    Action::FindPrevious,
    Action::Replace,
    Action::Spelling,
    Action::SpellingPrevious,
    Action::SpellingNext,
    Action::Markdown,
    Action::Split,
    Action::Preferences,
    Action::PageLayout,
    Action::FullScreen,
    Action::ZoomWindow,
    Action::About,
    Action::Help,
    Action::MarkdownGuide,
    Action::CopyMarkdown,
    Action::ExportMarkdown,
    Action::CopyResult,
    Action::Example,
    Action::Suggestions,
    Action::TabBar,
    Action::NewTab,
    Action::CloseTab,
    Action::NextTab,
    Action::PreviousTab,
    Action::ExportArchive,
    Action::ExportPress,
    Action::ExportDocx,
    Action::Diagnostics,
];

pub struct Menu {
    pub(crate) bokmal: bool,
    _handler: Retained<MenuHandler>,
    file: Retained<NSMenu>,
    find: Retained<NSMenu>,
    edit: Retained<NSMenu>,
    tabs: std::cell::Cell<Option<super::TabMenu>>,
    view: Retained<NSMenu>,
    spelling: Option<Retained<NSMenu>>,
}

impl Menu {
    pub fn install(context: &egui::Context, product: super::Product) -> Self {
        let mtm = MainThreadMarker::new().expect("the menu runs on the main thread");
        let application = NSApplication::sharedApplication(mtm);
        let handler = MenuHandler::alloc(mtm).set_ivars(());
        let handler: Retained<MenuHandler> = unsafe { msg_send![super(handler), init] };
        route_events(context, &application);
        let tall = product == super::Product::Tall;
        let studio = product == super::Product::Studio;
        let name = product.name();
        let bar = NSMenu::new(mtm);
        let command = Flags::Command;
        let shift = command | Flags::Shift;
        let option = command | Flags::Option;
        let control = command | Flags::Control;

        let app = submenu(mtm, &bar, name);
        item(
            &app,
            &handler,
            &tr_format!("About {name}", "Om {name}"),
            Action::About,
            "",
            command,
        );
        separator(&app);
        item(
            &app,
            &handler,
            if studio {
                tr("Settings", "Innstillinger")
            } else {
                tr("Settings…", "Innstillinger…")
            },
            Action::Preferences,
            ",",
            command,
        );
        separator(&app);
        let services = submenu(mtm, &app, tr("Services", "Tjenester"));
        // AppKit manages this submenu.
        application.setServicesMenu(Some(&services));
        separator(&app);
        native_item(
            &app,
            &tr_format!("Hide {name}", "Skjul {name}"),
            sel!(hide:),
            "h",
            command,
        );
        native_item(
            &app,
            tr("Hide Others", "Skjul andre"),
            sel!(hideOtherApplications:),
            "h",
            option,
        );
        native_item(
            &app,
            tr("Show All", "Vis alle"),
            sel!(unhideAllApplications:),
            "",
            command,
        );
        separator(&app);
        let quit = tr_format!("Quit {name}", "Avslutt {name}");
        WRITER_WINDOWS.set(product == super::Product::Linje);
        if WRITER_WINDOWS.get() {
            // Command-Q and Quit in the Dock both go through applicationShouldTerminate.
            native_item(&app, &quit, sel!(terminate:), "q", command);
        } else {
            item(&app, &handler, &quit, Action::Close, "q", command);
        }

        let file = submenu(mtm, &bar, tr("File", "Arkiv"));
        if studio {
            item(
                &file,
                &handler,
                tr("New Project…", "Nytt prosjekt…"),
                Action::New,
                "n",
                command,
            );
            item(
                &file,
                &handler,
                tr("Open Project…", "Åpne prosjekt…"),
                Action::Open,
                "o",
                command,
            );
            item(
                &file,
                &handler,
                tr("Create Project from Folder…", "Opprett prosjekt fra mappe…"),
                super::STUDIO_PROJECT_FROM_FOLDER,
                "",
                command,
            );
            item(
                &file,
                &handler,
                tr("New Folder…", "Ny mappe…"),
                super::STUDIO_NEW_FOLDER,
                "",
                command,
            );
            item(
                &file,
                &handler,
                tr(
                    "Close Project and Show Library",
                    "Lukk prosjekt og vis bibliotek",
                ),
                super::STUDIO_LIBRARY,
                "",
                command,
            );
            separator(&file);
            item(
                &file,
                &handler,
                tr("Batch Edit Files", "Rediger flere filer"),
                Action::BatchUpdate,
                "",
                command,
            );
            item(
                &file,
                &handler,
                tr("Batch Export Files", "Eksporter flere filer"),
                Action::BatchExport,
                "",
                command,
            );
            item(
                &file,
                &handler,
                tr("File History…", "Filhistorikk…"),
                super::STUDIO_HISTORY,
                "",
                command,
            );
            separator(&file);
            item(
                &file,
                &handler,
                tr("Export Current PDF", "Eksporter gjeldende PDF"),
                Action::Export,
                "e",
                command,
            );
            item(
                &file,
                &handler,
                tr("Export PDF/A-2b…", "Eksporter PDF/A-2b…"),
                Action::ExportArchive,
                "",
                command,
            );
            item(
                &file,
                &handler,
                tr("Export PDF/X-4…", "Eksporter PDF/X-4…"),
                Action::ExportPress,
                "",
                command,
            );
            item(
                &file,
                &handler,
                tr("Export Files", "Eksporter filer"),
                super::STUDIO_EXPORT_SELECTION,
                "",
                command,
            );
            item(
                &file,
                &handler,
                tr("Project Package…", "Prosjektpakke…"),
                super::STUDIO_PUBLISH,
                "e",
                shift,
            );
            item(
                &file,
                &handler,
                tr("Print", "Skriv ut"),
                Action::Print,
                "p",
                command,
            );
        } else {
            item(
                &file,
                &handler,
                if tall {
                    tr("New Notebook", "Ny notatbok")
                } else {
                    tr("New Document", "Nytt dokument")
                },
                Action::New,
                "n",
                command,
            );
            if !tall {
                item(
                    &file,
                    &handler,
                    tr("New Tab", "Ny fane"),
                    Action::NewTab,
                    "t",
                    command,
                );
                item(
                    &file,
                    &handler,
                    tr("New from Template…", "Ny fra mal…"),
                    Action::NewTemplate,
                    "n",
                    shift,
                );
            }
            item(
                &file,
                &handler,
                tr("Open…", "Åpne…"),
                Action::Open,
                "o",
                command,
            );
            separator(&file);
            item(
                &file,
                &handler,
                tr("Save", "Lagre"),
                Action::Save,
                "s",
                command,
            );
            item(
                &file,
                &handler,
                tr("Save As…", "Lagre som…"),
                Action::SaveAs,
                "s",
                shift,
            );
            separator(&file);
            item(
                &file,
                &handler,
                tr("Export PDF…", "Eksporter PDF…"),
                Action::Export,
                "e",
                command,
            );
            item(
                &file,
                &handler,
                tr("Export PDF/A-2b…", "Eksporter PDF/A-2b…"),
                Action::ExportArchive,
                "",
                command,
            );
            item(
                &file,
                &handler,
                tr("Export PDF/X-4…", "Eksporter PDF/X-4…"),
                Action::ExportPress,
                "",
                command,
            );
            item(
                &file,
                &handler,
                tr("Export Word Document…", "Eksporter Word-dokument…"),
                Action::ExportDocx,
                "",
                command,
            );
            item(
                &file,
                &handler,
                tr("Export Markdown…", "Eksporter Markdown…"),
                Action::ExportMarkdown,
                "",
                command,
            );
            item(
                &file,
                &handler,
                tr("Print…", "Skriv ut…"),
                Action::Print,
                "p",
                command,
            );
            if !tall {
                separator(&file);
                item(
                    &file,
                    &handler,
                    tr("Batch Export…", "Eksporter flere…"),
                    Action::BatchExport,
                    "",
                    command,
                );
                item(
                    &file,
                    &handler,
                    tr("Batch Update…", "Oppdater flere…"),
                    Action::BatchUpdate,
                    "",
                    command,
                );
            }
        }
        separator(&file);
        let linje = product == super::Product::Linje;
        if linje {
            item(
                &file,
                &handler,
                tr("Close Tab", "Lukk fane"),
                Action::CloseTab,
                "w",
                command,
            );
        }
        item(
            &file,
            &handler,
            tr("Close Window", "Lukk vindu"),
            Action::Close,
            "w",
            if linje { shift } else { command },
        );

        let edit = submenu(mtm, &bar, tr("Edit", "Rediger"));
        item(
            &edit,
            &handler,
            tr("Undo", "Angre"),
            Action::Undo,
            "z",
            command,
        );
        item(
            &edit,
            &handler,
            tr("Redo", "Gjør om"),
            Action::Redo,
            "z",
            shift,
        );
        separator(&edit);
        item(
            &edit,
            &handler,
            tr("Cut", "Klipp ut"),
            Action::Cut,
            "x",
            command,
        );
        item(
            &edit,
            &handler,
            tr("Copy", "Kopier"),
            Action::Copy,
            "c",
            command,
        );
        if tall {
            item(
                &edit,
                &handler,
                tr("Copy Result", "Kopier resultat"),
                Action::CopyResult,
                "c",
                shift,
            );
        }
        if !studio {
            item(
                &edit,
                &handler,
                tr("Copy Document as Markdown", "Kopier dokument som Markdown"),
                Action::CopyMarkdown,
                "",
                command,
            );
        }
        item(
            &edit,
            &handler,
            tr("Paste", "Lim inn"),
            Action::Paste,
            "v",
            command,
        );
        item(
            &edit,
            &handler,
            tr("Select All", "Marker alt"),
            Action::SelectAll,
            "a",
            command,
        );

        separator(&edit);
        let find = submenu(mtm, &edit, tr("Find", "Finn"));
        item(
            &find,
            &handler,
            if studio {
                tr("Find", "Finn")
            } else {
                tr("Find…", "Finn…")
            },
            Action::Find,
            "f",
            command,
        );
        item(
            &find,
            &handler,
            tr("Find Next", "Finn neste"),
            Action::FindNext,
            "g",
            command,
        );
        item(
            &find,
            &handler,
            tr("Find Previous", "Finn forrige"),
            Action::FindPrevious,
            "g",
            shift,
        );
        if !studio {
            item(
                &find,
                &handler,
                tr("Find and Replace…", "Finn og erstatt…"),
                Action::Replace,
                "f",
                option,
            );
        }
        let spelling = (!tall && !studio).then(|| {
            let spelling = submenu(mtm, &edit, tr("Spelling", "Stavekontroll"));
            spelling.setAutoenablesItems(false);
            for (title, action, shortcut) in [
                (
                    tr("Spelling Review", "Kontroller stavemåte"),
                    Action::Spelling,
                    crate::shortcuts::TOGGLE,
                ),
                (
                    tr("Previous Misspelling", "Forrige stavefeil"),
                    Action::SpellingPrevious,
                    crate::shortcuts::PREVIOUS,
                ),
                (
                    tr("Next Misspelling", "Neste stavefeil"),
                    Action::SpellingNext,
                    crate::shortcuts::NEXT,
                ),
            ] {
                let (key, flags) = native_shortcut(shortcut);
                item(&spelling, &handler, title, action, &key, flags);
            }

            spelling
        });
        let view = submenu(mtm, &bar, tr("View", "Vis"));
        if !studio {
            item(
                &view,
                &handler,
                if tall {
                    tr("Notebook", "Notatbok")
                } else {
                    "Markdown"
                },
                Action::Markdown,
                "1",
                command,
            );
            item(
                &view,
                &handler,
                tr("Split View", "Delt visning"),
                Action::Split,
                "2",
                command,
            );
            if tall {
                item(
                    &view,
                    &handler,
                    tr("Suggestions", "Forslag"),
                    Action::Suggestions,
                    "\u{f705}",
                    Flags::empty(),
                );
            } else {
                item(
                    &view,
                    &handler,
                    tr("Tab Bar", "Fanelinje"),
                    Action::TabBar,
                    "t",
                    shift,
                );
                item(
                    &view,
                    &handler,
                    tr("Next Tab", "Neste fane"),
                    Action::NextTab,
                    "\t",
                    Flags::Control,
                );
                item(
                    &view,
                    &handler,
                    tr("Previous Tab", "Forrige fane"),
                    Action::PreviousTab,
                    "\t",
                    Flags::Control | Flags::Shift,
                );
            }
            separator(&view);
        }
        let diagnostics = if studio {
            crate::diagnostics::Kind::Preview
        } else if tall {
            crate::diagnostics::Kind::Errors
        } else {
            crate::diagnostics::Kind::Warnings
        };
        item(
            &view,
            &handler,
            diagnostics.title(),
            Action::Diagnostics,
            "4",
            command,
        );
        if studio {
            item(
                &view,
                &handler,
                tr("Show Properties", "Vis egenskaper"),
                super::STUDIO_UPDATE,
                "u",
                command,
            );
        } else {
            item(
                &view,
                &handler,
                crate::page_layout::title(),
                Action::PageLayout,
                ",",
                shift,
            );
        }
        separator(&view);
        item(
            &view,
            &handler,
            tr("Full Screen", "Fullskjerm"),
            Action::FullScreen,
            "f",
            control,
        );

        let window = submenu(mtm, &bar, tr("Window", "Vindu"));
        // Let AppKit own both minimization and restoration. On macOS egui-winit
        // caches Minimized(true) even after the Dock restores the window.
        native_item(
            &window,
            tr("Minimize", "Minimer"),
            sel!(performMiniaturize:),
            "m",
            command,
        );
        item(&window, &handler, "Zoom", Action::ZoomWindow, "", command);
        separator(&window);
        native_item(
            &window,
            tr("Bring All to Front", "Vis alle fremst"),
            sel!(arrangeInFront:),
            "",
            command,
        );
        application.setWindowsMenu(Some(&window));

        let help = submenu(mtm, &bar, tr("Help", "Hjelp"));
        item(
            &help,
            &handler,
            if studio {
                tr(
                    "Linje Binder User Guide",
                    "Brukerveiledning for Linje Binder",
                )
            } else if tall {
                tr("Linje Solve User Guide", "Brukerveiledning for Linje Solve")
            } else {
                tr(
                    "Linje Writer User Guide",
                    "Brukerveiledning for Linje Writer",
                )
            },
            Action::Help,
            "",
            command,
        );
        if !studio {
            let label = if tall {
                tr("Writing Calculations", "Skrive beregninger")
            } else {
                tr("Markdown Cheat Sheet", "Hurtigguide for Markdown")
            };
            item(&help, &handler, label, Action::MarkdownGuide, "", command);
        }
        if studio || tall {
            item(
                &help,
                &handler,
                if studio {
                    tr("Create Example Folder…", "Opprett eksempelmappe…")
                } else {
                    tr("Open Example Notebook", "Åpne eksempelnotatbok")
                },
                Action::Example,
                "",
                command,
            );
        }
        application.setMainMenu(Some(&bar));
        application.setHelpMenu(Some(&help));

        let menu = Self {
            bokmal: crate::locale::bokmal(),
            _handler: handler,
            file,
            find,
            edit,
            tabs: Default::default(),
            view,
            spelling,
        };
        menu.sync_spelling(false, false, false);
        menu
    }

    pub fn sync(&self, split: bool, layout: bool) {
        for (action, selected) in [
            (Action::Markdown, !split),
            (Action::Split, split),
            (Action::PageLayout, layout),
        ] {
            self.check_view(action, selected);
        }
    }

    pub fn check_view(&self, action: Action, selected: bool) {
        if let Some(item) = self.view.itemWithTag(action as isize) {
            item.setState(isize::from(selected));
        }
    }

    pub fn sync_tabs(&self, tabs: super::TabMenu) {
        if self.tabs.replace(Some(tabs)) == Some(tabs) {
            return;
        }
        for (menu, action) in [
            (&self.file, Action::NewTab),
            (&self.file, Action::Save),
            (&self.file, Action::SaveAs),
            (&self.file, Action::Export),
            (&self.file, Action::ExportArchive),
            (&self.file, Action::ExportPress),
            (&self.file, Action::ExportDocx),
            (&self.file, Action::ExportMarkdown),
            (&self.edit, Action::CopyMarkdown),
            (&self.find, Action::Replace),
            (&self.view, Action::Markdown),
            (&self.view, Action::Split),
            (&self.view, Action::Diagnostics),
            (&self.view, Action::PageLayout),
            (&self.view, Action::TabBar),
            (&self.view, Action::PreviousTab),
            (&self.view, Action::NextTab),
        ] {
            if let Some(item) = menu.itemWithTag(action as isize) {
                item.setHidden(!tabs.allows(action));
            }
        }
        if let Some(spelling) = &self.spelling {
            for action in [
                Action::Spelling,
                Action::SpellingNext,
                Action::SpellingPrevious,
            ] {
                if let Some(item) = spelling.itemWithTag(action as isize) {
                    item.setHidden(tabs.reader);
                }
            }
        }
        if let Some(item) = self.file.itemWithTag(Action::CloseTab as isize) {
            item.setTitle(&NSString::from_str(tabs.close_label()));
        }
        self.check_view(Action::TabBar, tabs.visible);
    }

    pub fn sync_spelling(&self, active: bool, previous: bool, next: bool) {
        let Some(spelling) = &self.spelling else {
            return;
        };
        if let Some(item) = spelling.itemWithTag(Action::Spelling as isize) {
            item.setState(isize::from(active));
        }
        for (action, enabled) in [
            (Action::SpellingPrevious, previous),
            (Action::SpellingNext, next),
        ] {
            if let Some(item) = spelling.itemWithTag(action as isize) {
                item.setEnabled(enabled);
            }
        }
    }
}

fn native_shortcut(shortcut: egui::KeyboardShortcut) -> (String, Flags) {
    let key = match shortcut.logical_key {
        egui::Key::ArrowUp => "\u{f700}".to_owned(),
        egui::Key::ArrowDown => "\u{f701}".to_owned(),
        key => key.name().to_ascii_lowercase(),
    };
    let mut flags = Flags::empty();
    flags.set(Flags::Command, shortcut.modifiers.mac_cmd);
    flags.set(Flags::Shift, shortcut.modifiers.shift);
    flags.set(Flags::Control, shortcut.modifiers.ctrl);
    flags.set(Flags::Option, shortcut.modifiers.alt);
    (key, flags)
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
    let item = menu_item(menu, title, sel!(runArkItem:), key, flags);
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

// These unregistered, windowless documents only ask AppKit for its localized
// close decision. They never own a file URL, editor data or a recovery draft.
#[derive(Default)]
struct PromptState {
    requested: Cell<Option<UnsavedChoice>>,
    result: Cell<Option<UnsavedChoice>>,
}

define_class!(
    #[unsafe(super = NSDocument)]
    #[thread_kind = MainThreadOnly]
    #[ivars = PromptState]
    struct ArkClosePrompt;

    impl ArkClosePrompt {
        #[unsafe(method_id(init))]
        fn init(this: Allocated<Self>) -> Retained<Self> {
            let this = this.set_ivars(PromptState::default());
            unsafe { msg_send![super(this), init] }
        }

        #[unsafe(method(autosavesDrafts))]
        fn autosaves_drafts() -> bool { false }

        #[unsafe(method(scheduleAutosaving))]
        fn schedule_autosaving(&self) {}

        #[unsafe(method_id(writableTypes))]
        fn writable_types() -> Retained<NSArray<NSString>> {
            NSArray::from_retained_slice(&[NSString::from_str(MARKDOWN_TYPE),NSString::from_str(TALL_TYPE)])
        }

        #[unsafe(method(arkDocument:shouldClose:contextInfo:))]
        fn decision(&self, _: &NSDocument, approved: bool, _: *mut c_void) {
            let result = close_choice(self.ivars().requested.take(), approved);
            self.ivars().result.set(Some(result));
            request_repaint();
        }
    }
);

const TALL_TYPE: &str = "app.linjewriter.tall.notebook";
const MARKDOWN_TYPE: &str = "net.daringfireball.markdown";

fn close_choice(requested: Option<UnsavedChoice>, approved: bool) -> UnsavedChoice {
    // Our save overrides return control without writing. Only an explicit
    // discard can approve closing a dirty prompt without a save request.
    requested.unwrap_or(if approved {
        UnsavedChoice::Discard
    } else {
        UnsavedChoice::Cancel
    })
}

impl ArkClosePrompt {
    fn hand_off(
        &self,
        choice: UnsavedChoice,
        delegate: Option<&AnyObject>,
        selector: Option<Sel>,
        context: *mut c_void,
    ) {
        let Some((target, sel)) = delegate.zip(selector) else {
            self.ivars().result.set(Some(UnsavedChoice::Cancel));
            request_repaint();
            return;
        };
        self.ivars().requested.set(Some(choice));
        // NSDocument specifies document:didSave:contextInfo: for both save
        // delegates. Report NO because AppKit has not written anything.
        // Linje must still pass its normal conflict, save and recovery checks.
        unsafe {
            let _: () = target.send_message(sel, (self, Bool::NO, context));
        }
    }
}

define_class!(
    #[unsafe(super = ArkClosePrompt)]
    #[thread_kind = MainThreadOnly]
    struct ArkExistingPrompt;
    impl ArkExistingPrompt {
        #[unsafe(method(autosavesInPlace))]
        fn autosaves_in_place() -> bool { false }

        #[unsafe(method(saveDocumentWithDelegate:didSaveSelector:contextInfo:))]
        fn save(&self, delegate: Option<&AnyObject>, selector: Option<Sel>, context: *mut c_void) {
            self.hand_off(UnsavedChoice::Save, delegate, selector, context);
        }
    }
);

define_class!(
    #[unsafe(super = ArkClosePrompt)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Option<PathBuf>]
    struct ArkDraftPrompt;
    impl ArkDraftPrompt {
        // With no file URL, AppKit offers the integrated draft save panel.
        #[unsafe(method(autosavesInPlace))]
        fn autosaves_in_place() -> bool { true }

        #[unsafe(method(prepareSavePanel:))]
        fn prepare(&self, panel: &NSSavePanel) -> bool {
            panel.setCanCreateDirectories(true);
            set_types(panel, if self.fileType().is_some_and(|ty| ty.to_string() == TALL_TYPE) {&["solve"]} else {super::DOCUMENT_EXTENSIONS});
            if let Some(url) = self.ivars().as_deref().and_then(NSURL::from_directory_path) {
                panel.setDirectoryURL(Some(&url));
            }
            panel.setNameFieldStringValue(&self.displayName());
            true
        }

        #[unsafe(method(saveToURL:ofType:forSaveOperation:delegate:didSaveSelector:contextInfo:))]
        fn save(
            &self, url: &NSURL, _: &NSString, operation: NSSaveOperationType,
            delegate: Option<&AnyObject>, selector: Option<Sel>, context: *mut c_void,
        ) {
            let choice = if url.isFileURL() && matches!(operation,
                NSSaveOperationType::SaveAsOperation | NSSaveOperationType::SaveOperation
            ) {
                UnsavedChoice::SaveAs(file_path(url))
            } else {
                UnsavedChoice::Cancel
            };
            self.hand_off(choice, delegate, selector, context);
        }
    }
);

pub fn after_event(action: impl FnOnce() + 'static) {
    let once = Cell::new(Some(action));
    let block = block2::RcBlock::new(move || {
        if let Some(action) = once.take() {
            action();
        }
    });
    // NSRunLoop copies the block and runs it on this same thread.
    unsafe { foundation_blocks::NSRunLoop::currentRunLoop().performBlock(&block) };
}

#[cfg(test)]
#[test]
fn close_dialog_waits_until_the_current_event_returns() {
    use core_foundation::runloop::{CFRunLoop, kCFRunLoopDefaultMode};
    use std::{rc::Rc, time::Duration};

    objc2::rc::autoreleasepool(|_| {
        let calls = Rc::new(Cell::new(0));
        let observed = calls.clone();
        after_event(move || observed.set(observed.get() + 1));
        assert_eq!(calls.get(), 0);
        for _ in 0..2 {
            CFRunLoop::run_in_mode(
                unsafe { kCFRunLoopDefaultMode },
                Duration::from_millis(10),
                false,
            );
        }
        assert_eq!(calls.get(), 1);
    });
}

pub struct UnsavedPrompt(Retained<ArkClosePrompt>);
impl UnsavedPrompt {
    fn create(title: &str, is_new: bool, directory: Option<&std::path::Path>) -> Self {
        let mtm = MainThreadMarker::new().expect("document prompts run on the main thread");
        let prompt: Retained<ArkClosePrompt> = if is_new {
            let draft = ArkDraftPrompt::alloc(mtm).set_ivars(directory.map(ToOwned::to_owned));
            let draft: Retained<ArkDraftPrompt> = unsafe { msg_send![super(draft), init] };
            draft.into_super()
        } else {
            let existing = ArkExistingPrompt::alloc(mtm).set_ivars(());
            let existing: Retained<ArkExistingPrompt> = unsafe { msg_send![super(existing), init] };
            existing.into_super()
        };
        prompt.setFileType(Some(&NSString::from_str(
            if super::is_tall(std::path::Path::new(title)) {
                TALL_TYPE
            } else {
                MARKDOWN_TYPE
            },
        )));
        // Public NSDocument property. The bindings only expose the getter.
        unsafe {
            let _: () = msg_send![&*prompt, setDisplayName: &*NSString::from_str(title)];
        }
        prompt.updateChangeCount(NSDocumentChangeType::ChangeDone);
        Self(prompt)
    }

    pub fn show(title: &str, is_new: bool, directory: Option<&std::path::Path>) -> Self {
        let dialog = Self::create(title, is_new, directory);
        let prompt = dialog.0.clone();
        // A windowless NSDocument can run a modal save panel synchronously.
        // Let winit release its event handler before AppKit starts that loop.
        after_event(move || {
            if !prompt.isDocumentEdited() {
                prompt.ivars().result.set(Some(UnsavedChoice::Cancel));
                request_repaint();
                return;
            }
            // The editor retains the document and its delegate until AppKit replies.
            unsafe {
                prompt.canCloseDocumentWithDelegate_shouldCloseSelector_contextInfo(
                    &prompt,
                    Some(sel!(arkDocument:shouldClose:contextInfo:)),
                    std::ptr::null_mut(),
                )
            };
        });
        dialog
    }

    pub fn take_result(&self) -> Option<UnsavedChoice> {
        let choice = self.0.ivars().result.take()?;
        self.0.close();
        Some(choice)
    }
}

pub fn document_message(title: &str, message: &str) {
    let mtm = MainThreadMarker::new().expect("messages run on the main thread");
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(title));
    alert.setInformativeText(&NSString::from_str(message));
    alert.runModal();
}

#[cfg(test)]
#[test]
fn only_an_approved_close_without_a_save_request_discards() {
    use UnsavedChoice::*;
    assert_eq!(close_choice(None, false), Cancel);
    assert_eq!(close_choice(None, true), Discard);
    assert_eq!(close_choice(Some(Save), false), Save);
    let path = PathBuf::from("Årsbudsjett.md");
    assert_eq!(
        close_choice(Some(SaveAs(path.clone())), false),
        SaveAs(path)
    );
    assert_eq!(close_choice(Some(Cancel), true), Cancel);
}

pub fn confirmation(title: &str, message: &str, buttons: &[&str]) -> isize {
    let mtm = MainThreadMarker::new().expect("confirmations run on the main thread");
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(title));
    alert.setInformativeText(&NSString::from_str(message));
    for (index, label) in buttons.iter().enumerate() {
        let button = alert.addButtonWithTitle(&NSString::from_str(label));
        if *label == tr("Cancel", "Avbryt") {
            button.setKeyEquivalent(&NSString::from_str("\u{1b}"));
        } else if index > 0 {
            button.setKeyEquivalent(&NSString::from_str(""));
        }
        button.setHasDestructiveAction(
            [
                tr("Discard", "Forkast"),
                tr("Reload", "Last inn på nytt"),
                tr("Overwrite", "Overskriv"),
            ]
            .contains(label),
        );
    }
    alert.runModal() - NSAlertFirstButtonReturn
}

pub fn open_panel(product: super::Product) -> Option<PathBuf> {
    choose_file(product.extensions(), tr("Open", "Åpne"))
}

// AppKit may return nil if its out-of-process panel service disconnects.
// The generated bindings require a non-null result and would panic inside
// the run-loop callback. Treat a failed panel as a cancelled operation.
fn available_panel<T>(panel: Option<T>, notify: impl FnOnce(&str, &str)) -> Option<T> {
    if panel.is_none() {
        notify(
            tr("File dialog unavailable", "Fildialogen er utilgjengelig"),
            tr(
                "macOS could not open the file dialog. Try again. If the problem persists, save your work and restart the app.",
                "macOS kunne ikke åpne fildialogen. Prøv igjen. Lagre arbeidet og start programmet på nytt hvis problemet vedvarer.",
            ),
        );
    }
    panel
}

fn open_panel_on_main(_: MainThreadMarker) -> Option<Retained<NSOpenPanel>> {
    // SAFETY: +openPanel is a main-thread class method returning an NSOpenPanel.
    available_panel(
        unsafe { msg_send![objc2::class!(NSOpenPanel), openPanel] },
        document_message,
    )
}

#[test]
fn disconnected_panel_reports_failure_and_allows_retry() {
    let mut notified = false;
    let failed = available_panel(None::<()>, |_, _| notified = true);
    assert!(notified && failed.is_none());
    assert!(available_panel(Some(()), |_, _| panic!("unexpected alert")).is_some());
}

pub fn batch_files() -> Vec<PathBuf> {
    let Some(mtm) = MainThreadMarker::new() else {
        return Vec::new();
    };
    let Some(panel) = open_panel_on_main(mtm) else {
        return Vec::new();
    };
    panel.setCanChooseFiles(true);
    panel.setCanChooseDirectories(false);
    panel.setAllowsMultipleSelection(true);
    panel.setPrompt(Some(&NSString::from_str(tr("Add", "Legg til"))));
    set_types(&panel, super::MARKDOWN_EXTENSIONS);
    if panel.runModal() != NSModalResponseOK {
        return Vec::new();
    }
    panel
        .URLs()
        .to_vec()
        .iter()
        .map(|url| file_path(url))
        .collect()
}

pub fn existing_folder() -> Option<PathBuf> {
    let panel = open_panel_on_main(MainThreadMarker::new()?)?;
    panel.setCanChooseDirectories(true);
    panel.setCanChooseFiles(false);
    panel.setCanCreateDirectories(false);
    panel.setAllowsMultipleSelection(false);
    panel.setPrompt(Some(&NSString::from_str(tr("Open Folder", "Åpne mappe"))));
    if panel.runModal() != NSModalResponseOK {
        return None;
    }
    panel.URL().as_deref().map(file_path)
}

pub fn batch_folder() -> Option<PathBuf> {
    let panel = open_panel_on_main(MainThreadMarker::new()?)?;
    panel.setCanChooseFiles(false);
    panel.setCanChooseDirectories(true);
    panel.setCanCreateDirectories(true);
    panel.setAllowsMultipleSelection(false);
    panel.setPrompt(Some(&NSString::from_str(tr("Choose Folder", "Velg mappe"))));
    if panel.runModal() != NSModalResponseOK {
        return None;
    }
    panel.URL().as_deref().map(file_path)
}

#[cfg(feature = "pdf-covers")]
pub fn cover_panel() -> Option<PathBuf> {
    choose_file(&["pdf"], tr("Use as Cover", "Bruk som forside"))
}

pub fn image_panel() -> Option<PathBuf> {
    choose_file(&["png", "jpg", "jpeg", "webp"], tr("Insert", "Sett inn"))
}

pub fn choose_file(extensions: &[&str], prompt: &str) -> Option<PathBuf> {
    let panel = open_panel_on_main(MainThreadMarker::new()?)?;
    panel.setCanChooseDirectories(false);
    panel.setAllowsMultipleSelection(false);
    panel.setPrompt(Some(&NSString::from_str(prompt)));
    set_types(&panel, extensions);
    if panel.runModal() != NSModalResponseOK {
        return None;
    }
    panel.URL().as_deref().map(file_path)
}

pub fn save_panel_in(
    title: &str,
    pdf: bool,
    directory: Option<&std::path::Path>,
) -> Option<PathBuf> {
    let extensions: &[&str] = if pdf {
        &["pdf"]
    } else if super::is_tall(std::path::Path::new(title)) {
        &["solve"]
    } else {
        super::DOCUMENT_EXTENSIONS
    };
    save_typed_file(
        title,
        pdf.then(|| tr("Export", "Eksporter")),
        directory,
        extensions,
    )
}

pub(crate) fn report_panel(title: &str, directory: Option<&std::path::Path>) -> Option<PathBuf> {
    save_typed_file(title, None, directory, &["txt"])
}

pub fn docx_panel(title: &str, directory: Option<&std::path::Path>) -> Option<PathBuf> {
    save_typed_file(title, Some(tr("Export", "Eksporter")), directory, &["docx"])
}

pub fn markdown_panel(title: &str, directory: Option<&std::path::Path>) -> Option<PathBuf> {
    save_typed_file(title, Some(tr("Export", "Eksporter")), directory, &["md"])
}

pub fn save_typed_file(
    title: &str,
    prompt: Option<&str>,
    directory: Option<&std::path::Path>,
    extensions: &[&str],
) -> Option<PathBuf> {
    let _mtm = MainThreadMarker::new()?;
    // SAFETY: +savePanel returns an NSSavePanel on the main thread.
    let panel: Retained<NSSavePanel> = available_panel(
        unsafe { msg_send![objc2::class!(NSSavePanel), savePanel] },
        document_message,
    )?;
    panel.setCanCreateDirectories(true);
    if let Some(directory) = directory {
        let url = NSURL::from_directory_path(directory)?;
        panel.setDirectoryURL(Some(&url));
    }
    panel.setNameFieldStringValue(&NSString::from_str(title));
    if let Some(prompt) = prompt {
        panel.setPrompt(Some(&NSString::from_str(prompt)));
    }
    set_types(&panel, extensions);
    if panel.runModal() != NSModalResponseOK {
        return None;
    }
    panel.URL().as_deref().map(file_path)
}

#[link(name = "UniformTypeIdentifiers", kind = "framework")]
unsafe extern "C" {}

extern_class!(
    #[unsafe(super(NSObject))]
    struct UTType;
);

impl UTType {
    extern_methods!(
        #[unsafe(method(typeWithFilenameExtension:))]
        #[unsafe(method_family = none)]
        fn for_extension(extension: &NSString) -> Option<Retained<Self>>;
    );
}

fn set_types(panel: &NSSavePanel, extensions: &[&str]) {
    let types: Vec<_> = extensions
        .iter()
        .filter_map(|extension| UTType::for_extension(&NSString::from_str(extension)))
        .collect();
    // The system returns a dynamic type for extensions that lack a registered type.
    let types = NSArray::from_retained_slice(&types);
    unsafe { msg_send![panel, setAllowedContentTypes: &*types] }
}

fn file_path(url: &NSURL) -> PathBuf {
    // NSURL owns the null-terminated filesystem representation for this call.
    let bytes = unsafe { CStr::from_ptr(url.fileSystemRepresentation().as_ptr()) }.to_bytes();
    std::ffi::OsStr::from_bytes(bytes).into()
}

pub fn clipboard() -> Option<String> {
    let text =
        NSPasteboard::generalPasteboard().stringForType(unsafe { NSPasteboardTypeString })?;
    Some(text.to_string().replace("\r\n", "\n").replace('\r', "\n"))
}

pub fn configure_live_resize(fill: egui::Color32) -> bool {
    if let Some(mtm) = MainThreadMarker::new()
        && let Some(window) = NSApplication::sharedApplication(mtm).mainWindow()
    {
        // AppKit can expose the window backing while the GL surface catches up.
        // Match the clear colour even when the OS and app themes differ.
        let [r, g, b, _] = fill.to_normalized_gamma_f32();
        let color = objc2_app_kit::NSColor::colorWithSRGBRed_green_blue_alpha(
            r.into(),
            g.into(),
            b.into(),
            1.,
        );
        window.setBackgroundColor(Some(&color));
        window.setPreservesContentDuringLiveResize(true);
        return true;
    }
    false
}

pub fn zoom_window() {
    if let Some(mtm) = MainThreadMarker::new()
        && let Some(window) = NSApplication::sharedApplication(mtm).keyWindow()
    {
        window.performZoom(None);
    }
}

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

#[cfg(test)]
extern_class!(
    #[unsafe(super(NSObject))]
    struct PDFOutline;
);

#[cfg(test)]
extern_class!(
    #[unsafe(super(NSObject))]
    struct PDFDestination;
);

// Only the short-lived MCP reader calls stored_page. Keep its .app out of
// the Dock while PDFKit parses and renders the page. Printing stays in the GUI.
fn prepare_mcp_pdfkit() -> std::io::Result<()> {
    use objc2_app_kit::NSApplicationActivationPolicy;
    let mtm = MainThreadMarker::new()
        .ok_or_else(|| std::io::Error::other("PDF inspection requires the MCP main thread."))?;
    let app = NSApplication::sharedApplication(mtm);
    let background = NSApplicationActivationPolicy::Prohibited;
    if app.activationPolicy() != background && !app.setActivationPolicy(background) {
        return Err(std::io::Error::other(
            "Could not start background PDF inspection.",
        ));
    }
    Ok(())
}

pub(crate) fn stored_page(
    bytes: &[u8],
    index: usize,
    width: Option<usize>,
) -> std::io::Result<crate::mcp::Proof> {
    objc2::rc::autoreleasepool(|_| prepare_mcp_pdfkit())?;
    read_pdf_page(bytes, index, width)
}

fn read_pdf_page(
    bytes: &[u8],
    index: usize,
    width: Option<usize>,
) -> std::io::Result<crate::mcp::Proof> {
    use core_graphics::{
        color_space::CGColorSpace,
        context::CGContext,
        geometry::{CGAffineTransform, CGPoint, CGRect, CGSize},
    };
    use foreign_types::ForeignType;
    use std::ffi::c_void;
    type Ptr = *const c_void;
    unsafe extern "C" {
        fn CGPDFPageGetBoxRect(page: Ptr, kind: i32) -> CGRect;
        fn CGPDFPageGetRotationAngle(page: Ptr) -> i32;
        fn CGPDFPageGetDrawingTransform(
            page: Ptr,
            kind: i32,
            bounds: CGRect,
            rotation: i32,
            aspect: bool,
        ) -> CGAffineTransform;
        fn CGContextDrawPDFPage(ctx: Ptr, page: Ptr);
    }
    let invalid =
        || std::io::Error::other("Expected a readable, unlocked PDF and a valid page number.");
    objc2::rc::autoreleasepool(|_| {
        let data = NSData::with_bytes(bytes);
        // SAFETY: PDFKit retains the document and page for the duration of
        // the draw. Never dereference a missing or locked page.
        unsafe {
            let doc: Option<Retained<PDFDocument>> =
                msg_send![PDFDocument::alloc(),initWithData:&*data];
            let doc = doc.ok_or_else(invalid)?;
            let locked: bool = msg_send![&*doc, isLocked];
            let count: usize = msg_send![&*doc, pageCount];
            if locked || index >= count {
                return Err(invalid());
            }
            let page: Option<Retained<PDFPage>> = msg_send![&*doc,pageAtIndex:index];
            let page = page.ok_or_else(invalid)?;
            // SAFETY: PDFKit declares pageRef as a pointer to opaque CGPDFPage.
            struct PageRef;
            unsafe impl objc2::encode::RefEncode for PageRef {
                const ENCODING_REF: objc2::encode::Encoding = objc2::encode::Encoding::Pointer(
                    &objc2::encode::Encoding::Struct("CGPDFPage", &[]),
                );
            }
            let raw: *const PageRef = msg_send![&*page, pageRef];
            let raw: Ptr = raw.cast();
            if raw.is_null() {
                return Err(invalid());
            }
            let mut size = CGPDFPageGetBoxRect(raw, 1).size;
            if CGPDFPageGetRotationAngle(raw).rem_euclid(180) == 90 {
                std::mem::swap(&mut size.width, &mut size.height);
            }
            let image = if let Some(w) = width {
                let h = crate::mcp::proof_height(w, size.width, size.height)?;
                let bounds = CGRect::new(&CGPoint::new(0., 0.), &CGSize::new(w as f64, h as f64));
                let mut canvas = CGContext::create_bitmap_context(
                    None,
                    w,
                    h,
                    8,
                    w * 4,
                    &CGColorSpace::create_device_rgb(),
                    1,
                );
                canvas.set_rgb_fill_color(1., 1., 1., 1.);
                canvas.fill_rect(bounds);
                // The PDF transform centres a smaller page without enlarging
                // it. Apply the requested resolution on the context and use
                // the native crop box for the page rotation and origin.
                let scale = w as f64 / size.width;
                canvas.translate(0., (h as f64 - size.height * scale) * 0.5);
                canvas.scale(scale, scale);
                let crop = CGRect::new(&CGPoint::new(0., 0.), &size);
                canvas.concat_ctm(CGPDFPageGetDrawingTransform(raw, 1, crop, 0, true));
                CGContextDrawPDFPage(canvas.as_ptr().cast(), raw);
                Some(eframe::egui::ColorImage::from_rgba_premultiplied(
                    [w, h],
                    canvas.data(),
                ))
            } else {
                None
            };
            let text: Option<Retained<NSString>> = msg_send![&*page, string];
            Ok(crate::mcp::Proof {
                count,
                size: [size.width, size.height],
                text: text.map(|s| s.to_string()).unwrap_or_default(),
                image,
                method: "PDFKit",
            })
        }
    })
}

#[test]
fn pdf_proof_scales_the_cropped_page_and_its_margins_at_high_resolution() {
    use lopdf::{Document, Stream, dictionary};
    let mut doc = Document::new();
    let pages = doc.new_object_id();
    let contents = doc.add_object(Stream::new(
        dictionary! {},
        b"1 0 0 rg 5 10 50 50 re f".to_vec(),
    ));
    let page = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages, "Resources" => dictionary! {},
        "MediaBox" => vec![0.into(),0.into(),110.into(),70.into()],
        "CropBox" => vec![5.into(),10.into(),105.into(),60.into()],
        "Contents" => contents
    });
    doc.objects.insert(
        pages,
        dictionary! {
            "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1
        }
        .into(),
    );
    let root = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    doc.trailer.set("Root", root);
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    for width in [50, 900] {
        let proof = read_pdf_page(&bytes, 0, Some(width)).unwrap();
        assert_eq!(proof.size, [100., 50.]);
        let image = proof.image.unwrap();
        assert_eq!(image.resolution(), [width, width / 2]);
        // The left half touches the crop edge, even above one pixel per point.
        assert_eq!(image[(width / 10, width / 4)], egui::Color32::RED);
        assert_eq!(image[(width * 9 / 10, width / 4)], egui::Color32::WHITE);
    }
}

#[cfg(any(test, feature = "pdf-tests"))]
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

#[cfg(test)]
pub fn inspect_pdf(pdf: &[u8]) -> (usize, usize, usize, usize) {
    objc2::rc::autoreleasepool(|_| {
        let data = NSData::with_bytes(pdf);
        unsafe {
            let document: Retained<PDFDocument> =
                msg_send![PDFDocument::alloc(), initWithData: &*data];
            let outline: Option<Retained<PDFOutline>> = msg_send![&*document, outlineRoot];
            let root_children = outline
                .as_ref()
                .map_or(0, |root| msg_send![&**root, numberOfChildren]);
            let first_child: Option<Retained<PDFOutline>> =
                outline.and_then(|root| msg_send![&*root, childAtIndex: 0_usize]);
            let nested = first_child
                .as_ref()
                .map_or(0, |entry| msg_send![&**entry, numberOfChildren]);
            let page: Retained<PDFPage> = msg_send![&*document, pageAtIndex: 0_usize];
            let annotations: Retained<NSArray<NSObject>> = msg_send![&*page, annotations];
            let mut urls = 0;
            let mut destinations = 0;
            for annotation in annotations.to_vec() {
                let action: Option<Retained<NSObject>> = msg_send![&*annotation, action];
                if let Some(action) = action {
                    let is_url: bool = msg_send![&*action, respondsToSelector: sel!(URL)];
                    let is_destination: bool =
                        msg_send![&*action, respondsToSelector: sel!(destination)];
                    if is_url {
                        let url: Option<Retained<NSURL>> = msg_send![&*action, URL];
                        urls += usize::from(url.is_some());
                    }
                    if is_destination {
                        let destination: Option<Retained<PDFDestination>> =
                            msg_send![&*action, destination];
                        destinations += usize::from(destination.is_some());
                    }
                } else {
                    let has_destination: bool =
                        msg_send![&*annotation, respondsToSelector: sel!(destination)];
                    if has_destination {
                        let destination: Option<Retained<PDFDestination>> =
                            msg_send![&*annotation, destination];
                        destinations += usize::from(destination.is_some());
                    }
                }
            }
            (root_children, nested, urls, destinations)
        }
    })
}

pub fn print(pdf: &[u8]) -> Result<(), String> {
    let data = NSData::with_bytes(pdf);
    // PDFKit is linked by the app. The operation prints using the native system dialog.
    let operation: Option<Retained<NSPrintOperation>> = unsafe {
        let document: Option<Retained<PDFDocument>> = msg_send![
            PDFDocument::alloc(), initWithData: &*data
        ];
        let document = document.ok_or(tr(
            "Could not open the PDF for printing.",
            "Kunne ikke åpne PDF-en for utskrift.",
        ))?;
        let info = NSPrintInfo::sharedPrintInfo();
        msg_send![&*document, printOperationForPrintInfo: &*info, scalingMode: 1_isize, autoRotate: true]
    };
    let operation = operation.ok_or(tr(
        "Could not start printing.",
        "Kunne ikke starte utskriften.",
    ))?;
    operation.runOperation();
    Ok(())
}

pub fn portable_name(s: &str) -> String {
    NSString::from_str(s)
        .precomposedStringWithCanonicalMapping()
        .to_string()
        .to_uppercase()
}
pub fn history_free_space(path: &std::path::Path) -> std::io::Result<u64> {
    use objc2_foundation::NSFileSystemFreeSize;
    let key = NSString::from_str(
        path.to_str()
            .ok_or_else(|| std::io::Error::other("Invalid path"))?,
    );
    let info = NSFileManager::defaultManager()
        .attributesOfFileSystemForPath_error(&key)
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    // Foundation specifies an NSNumber of bytes for this key.
    let bytes = info
        .objectForKey(unsafe { NSFileSystemFreeSize })
        .ok_or_else(|| std::io::Error::other("Disk space unavailable"))?;
    Ok(unsafe { msg_send![&*bytes, unsignedLongLongValue] })
}
pub fn move_to_trash(path: &std::path::Path) -> std::io::Result<()> {
    let url = NSURL::from_file_path(path).ok_or_else(|| std::io::Error::other("Invalid path"))?;
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, None)
        .map_err(|e| std::io::Error::other(e.to_string()))
}
pub fn history_time(seconds: u64) -> String {
    use objc2_foundation::{NSDate, NSDateFormatter};
    let formatter = NSDateFormatter::new();
    formatter.setDateFormat(Some(&NSString::from_str("yyyy-MM-dd HH:mm:ss")));
    formatter
        .stringFromDate(&NSDate::dateWithTimeIntervalSince1970(seconds as f64))
        .to_string()
}
pub fn local_date() -> String {
    use objc2_foundation::{NSDate, NSDateFormatter, NSLocale};
    crate::platform::pool(|| {
        let formatter = NSDateFormatter::new();
        formatter.setLocale(Some(&NSLocale::localeWithLocaleIdentifier(
            &NSString::from_str("en_US_POSIX"),
        )));
        formatter.setDateFormat(Some(&NSString::from_str("yyyy-MM-dd")));
        formatter.stringFromDate(&NSDate::now()).to_string()
    })
}
