use super::{Action, UnsavedChoice};
use crate::locale::pick as tr;
use crate::paper::Paper;
use eframe::egui::{self, Key, Modifiers};
use std::path::PathBuf;
mod open_files;
pub(crate) use open_files::forward;
pub use open_files::{OpenFiles, next_open_file};

pub(crate) fn work_area() -> Option<egui::Vec2> {
    use ::windows::Win32::{
        Foundation::RECT,
        UI::{
            HiDpi::GetDpiForSystem,
            WindowsAndMessaging::{SPI_GETWORKAREA, SystemParametersInfoW},
        },
    };
    let mut rect = RECT::default();
    // SPI_GETWORKAREA fills the supplied RECT with the primary desktop minus the taskbar.
    let dpi = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(std::ptr::from_mut(&mut rect).cast()),
            Default::default(),
        )
        .ok()?;
        GetDpiForSystem()
    };
    let pixels = egui::vec2(
        (rect.right - rect.left) as f32,
        (rect.bottom - rect.top) as f32,
    );
    (dpi > 0).then(|| pixels * (96. / dpi as f32))
}

pub(super) fn app_support_directory() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("AppData/Local")))
        .unwrap_or_else(std::env::temp_dir)
        .join("Ark")
}
pub fn rust_notices_url() -> Option<String> {
    let file = std::env::current_exe()
        .ok()?
        .parent()?
        .join("Rust-Copyright.html");
    file.exists()
        .then(|| url::Url::from_file_path(file).ok().map(Into::into))?
}
pub fn open_url(url: &str) {
    if url::Url::parse(url).is_ok_and(|u| matches!(u.scheme(), "http" | "https" | "mailto"))
        || rust_notices_url().as_deref() == Some(url)
    {
        let _ = webbrowser::open(url);
    }
}

pub(crate) fn open_releases() -> bool {
    webbrowser::open(super::RELEASES).is_ok()
}

// rfd supports three custom buttons. Use native command links so Locate app
// and the task-specific alternative are both available without a second alert.
pub(crate) fn companion_dialog(title: &str, message: &str, labels: [&str; 4]) -> isize {
    use ::windows::{
        Win32::UI::{
            Controls::{
                TASKDIALOG_BUTTON, TASKDIALOGCONFIG, TDF_ALLOW_DIALOG_CANCELLATION,
                TDF_USE_COMMAND_LINKS, TaskDialogIndirect,
            },
            WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
        },
        core::{HSTRING, PCWSTR},
    };
    let title = HSTRING::from(title);
    let message = HSTRING::from(message);
    let labels = labels.map(HSTRING::from);
    let buttons = [0, 1, 2, 3].map(|i| TASKDIALOG_BUTTON {
        nButtonID: 100 + i as i32,
        pszButtonText: PCWSTR(labels[i].as_ptr()),
    });
    let mut selected = 0;
    // SAFETY: The strings, buttons and result live through the synchronous call.
    // Only use a parent belonging to this process, even if focus has changed.
    let result = unsafe {
        let parent = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(parent, Some(&mut pid));
        let config = TASKDIALOGCONFIG {
            cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
            hwndParent: if pid == std::process::id() {
                parent
            } else {
                Default::default()
            },
            dwFlags: TDF_ALLOW_DIALOG_CANCELLATION | TDF_USE_COMMAND_LINKS,
            pszWindowTitle: PCWSTR(title.as_ptr()),
            pszMainInstruction: PCWSTR(title.as_ptr()),
            pszContent: PCWSTR(message.as_ptr()),
            cButtons: buttons.len() as u32,
            pButtons: buttons.as_ptr(),
            ..Default::default()
        };
        TaskDialogIndirect(&config, Some(&mut selected), None, None)
    };
    if result.is_err() {
        document_message(&title.to_string_lossy(), &message.to_string_lossy());
        return -1;
    }
    selected as isize - 100
}

pub fn clipboard() -> Option<String> {
    arboard::Clipboard::new().ok()?.get_text().ok()
}

pub fn actions(
    root: &mut egui::Ui,
    enabled: bool,
    split: bool,
    layout: bool,
    tall: bool,
    spelling_state: [bool; 3],
    (checked_view_item, tabs): (Option<Action>, super::TabMenu),
) -> Vec<Action> {
    let ctx = &root.ctx().clone();
    use Action::*;
    let [spelling, previous, next] = spelling_state;
    let available = |a| {
        tabs.allows(a)
            && match a {
                CopyResult | Example | Suggestions => tall,
                TabBar | NewTab | CloseTab | NextTab | PreviousTab => !tall && tabs.allows(a),
                NewTemplate | BatchExport | BatchUpdate | Spelling | SpellingPrevious
                | SpellingNext => !tall,
                _ => true,
            }
    };
    let mut events = Vec::new();
    if enabled {
        ctx.input_mut(|input| {
            for (mods, key, action) in [
                (Modifiers::CTRL | Modifiers::SHIFT, Key::T, TabBar),
                (Modifiers::CTRL, Key::T, NewTab),
                (Modifiers::CTRL | Modifiers::SHIFT, Key::Tab, PreviousTab),
                (Modifiers::CTRL, Key::Tab, NextTab),
                (Modifiers::CTRL, Key::W, CloseTab),
                (Modifiers::CTRL | Modifiers::SHIFT, Key::C, CopyResult),
                (Modifiers::CTRL | Modifiers::SHIFT, Key::N, NewTemplate),
                (Modifiers::CTRL | Modifiers::SHIFT, Key::K, Spelling),
                (Modifiers::CTRL, Key::P, Print),
                (Modifiers::CTRL, Key::H, Replace),
            ]
            .into_iter()
            .chain(crate::windows_shortcuts())
            {
                if available(action) && crate::desktop::consume_windows_key(input, mods, key) {
                    events.push(action);
                }
            }
        });
    }
    egui::Panel::top("windows-menu").show(root, |ui| {
        ui.add_enabled_ui(enabled, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                let mut menu = |name: &str, items: &[(Action, &str, &str)]| {
                    ui.menu_button(name, |ui| {
                        for &(action, label, key) in items {
                            if !available(action) {
                                continue;
                            }
                            if matches!(
                                action,
                                Save | Export | Close | Find | Spelling | Preferences | About
                            ) {
                                ui.separator();
                            }
                            let active = match action {
                                Markdown => !split,
                                Split => split,
                                PageLayout => layout,
                                Spelling => spelling,
                                Suggestions => checked_view_item == Some(action),
                                TabBar => tabs.visible,
                                _ => false,
                            };
                            let available = match action {
                                SpellingPrevious => previous,
                                SpellingNext => next,
                                _ => true,
                            };
                            if ui
                                .add_enabled(
                                    available,
                                    egui::Button::new(label).selected(active).shortcut_text(key),
                                )
                                .clicked()
                            {
                                events.push(action);
                                ui.close();
                            }
                        }
                    });
                };
                menu(
                    tr("File", "Arkiv"),
                    &[
                        (
                            New,
                            if tall {
                                tr("New Notebook", "Ny notatbok")
                            } else {
                                tr("New Document", "Nytt dokument")
                            },
                            "Ctrl+N",
                        ),
                        (NewTab, tr("New Tab", "Ny fane"), "Ctrl+T"),
                        (
                            NewTemplate,
                            tr("New from Template…", "Ny fra mal…"),
                            "Ctrl+Shift+N",
                        ),
                        (Open, tr("Open…", "Åpne…"), "Ctrl+O"),
                        (Save, tr("Save", "Lagre"), "Ctrl+S"),
                        (SaveAs, tr("Save As…", "Lagre som…"), "Ctrl+Shift+S"),
                        (Export, tr("Export PDF…", "Eksporter PDF…"), "Ctrl+E"),
                        (
                            ExportArchive,
                            tr("Export PDF/A-2b…", "Eksporter PDF/A-2b…"),
                            "",
                        ),
                        (ExportPress, tr("Export PDF/X-4…", "Eksporter PDF/X-4…"), ""),
                        (
                            ExportDocx,
                            tr("Export Word Document…", "Eksporter Word-dokument…"),
                            "",
                        ),
                        (
                            ExportMarkdown,
                            tr("Export Markdown…", "Eksporter Markdown…"),
                            "",
                        ),
                        (BatchExport, tr("Batch Export…", "Eksporter flere…"), ""),
                        (BatchUpdate, tr("Batch Update…", "Oppdater flere…"), ""),
                        (Print, tr("Print…", "Skriv ut…"), "Ctrl+P"),
                        (CloseTab, tabs.close_label(), "Ctrl+W"),
                        (
                            Close,
                            tr("Close Window", "Lukk vindu"),
                            if tall { "Ctrl+W" } else { "Alt+F4" },
                        ),
                    ],
                );
                menu(
                    tr("Edit", "Rediger"),
                    &[
                        (Undo, tr("Undo", "Angre"), "Ctrl+Z"),
                        (Redo, tr("Redo", "Gjør om"), "Ctrl+Y"),
                        (Cut, tr("Cut", "Klipp ut"), "Ctrl+X"),
                        (Copy, tr("Copy", "Kopier"), "Ctrl+C"),
                        (
                            CopyResult,
                            tr("Copy Result", "Kopier resultat"),
                            "Ctrl+Shift+C",
                        ),
                        (
                            CopyMarkdown,
                            tr("Copy Document as Markdown", "Kopier dokument som Markdown"),
                            "",
                        ),
                        (Paste, tr("Paste", "Lim inn"), "Ctrl+V"),
                        (SelectAll, tr("Select All", "Marker alt"), "Ctrl+A"),
                        (Find, tr("Find…", "Finn…"), "Ctrl+F"),
                        (
                            Replace,
                            tr("Find and Replace…", "Finn og erstatt…"),
                            "Ctrl+H",
                        ),
                        (FindNext, tr("Find Next", "Finn neste"), "Ctrl+G"),
                        (
                            FindPrevious,
                            tr("Find Previous", "Finn forrige"),
                            "Ctrl+Shift+G",
                        ),
                        (
                            Spelling,
                            tr("Spelling Review", "Kontroller stavemåte"),
                            "Ctrl+Shift+K",
                        ),
                        (
                            SpellingPrevious,
                            tr("Previous Spelling Issue", "Forrige stavefeil"),
                            "Ctrl+↑",
                        ),
                        (
                            SpellingNext,
                            tr("Next Spelling Issue", "Neste stavefeil"),
                            "Ctrl+↓",
                        ),
                        (Preferences, tr("Settings…", "Innstillinger…"), "Ctrl+,"),
                    ],
                );
                menu(
                    tr("View", "Vis"),
                    &[
                        (
                            Markdown,
                            if tall {
                                tr("Notebook", "Notatbok")
                            } else {
                                "Markdown"
                            },
                            "Ctrl+1",
                        ),
                        (Split, tr("Split View", "Delt visning"), "Ctrl+2"),
                        (
                            Diagnostics,
                            if tall {
                                crate::diagnostics::Kind::Errors.title()
                            } else {
                                crate::diagnostics::Kind::Warnings.title()
                            },
                            "Ctrl+4",
                        ),
                        (Suggestions, tr("Suggestions", "Forslag"), "F2"),
                        (TabBar, tr("Tab Bar", "Fanelinje"), "Ctrl+Shift+T"),
                        (NextTab, tr("Next Tab", "Neste fane"), "Ctrl+Tab"),
                        (
                            PreviousTab,
                            tr("Previous Tab", "Forrige fane"),
                            "Ctrl+Shift+Tab",
                        ),
                        (
                            PageLayout,
                            tr("Layout & Export", "Oppsett og eksport"),
                            "Ctrl+Shift+,",
                        ),
                        (FullScreen, tr("Full Screen", "Fullskjerm"), "F11"),
                        (Minimize, tr("Minimize", "Minimer"), ""),
                        (
                            ZoomWindow,
                            tr("Maximize / Restore", "Maksimer / gjenopprett"),
                            "",
                        ),
                    ],
                );
                menu(
                    tr("Help", "Hjelp"),
                    &[
                        (Help, tr("User Guide", "Brukerveiledning"), "F1"),
                        (
                            MarkdownGuide,
                            if tall {
                                tr("Writing Calculations", "Skrive beregninger")
                            } else {
                                tr("Markdown Cheat Sheet", "Hurtigguide for Markdown")
                            },
                            "",
                        ),
                        (
                            Example,
                            tr("Open Example Notebook", "Åpne eksempelnotatbok"),
                            "",
                        ),
                        (
                            About,
                            if tall {
                                tr("About Linje Solve", "Om Linje Solve")
                            } else {
                                tr("About Linje Writer", "Om Linje Writer")
                            },
                            "",
                        ),
                    ],
                );
            })
        });
    });
    events
}

pub fn open_panel(product: super::Product) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter(product.name(), product.extensions())
        .add_filter(tr("All files", "Alle filer"), &["*"])
        .pick_file()
}
#[cfg(feature = "pdf-covers")]
pub fn cover_panel() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("PDF", &["pdf"])
        .pick_file()
}
pub fn image_panel() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter(tr("Images", "Bilder"), &["png", "jpg", "jpeg", "webp"])
        .pick_file()
}
fn in_directory(
    mut panel: rfd::FileDialog,
    directory: Option<&std::path::Path>,
) -> rfd::FileDialog {
    if let Some(directory) = directory {
        // rfd strips the verbatim prefix for drive letters. Network shares
        // also need their leading double backslash restored for the shell.
        panel = match directory.to_str().and_then(|s| s.strip_prefix(r"\\?\UNC\")) {
            Some(share) => panel.set_directory(format!(r"\\{share}")),
            None => panel.set_directory(directory),
        };
    }
    panel
}

pub(crate) fn report_panel(title: &str, directory: Option<&std::path::Path>) -> Option<PathBuf> {
    in_directory(rfd::FileDialog::new().set_file_name(title), directory)
        .add_filter(tr("Text", "Tekst"), &["txt"])
        .save_file()
}

pub fn docx_panel(title: &str, directory: Option<&std::path::Path>) -> Option<PathBuf> {
    in_directory(rfd::FileDialog::new().set_file_name(title), directory)
        .add_filter(tr("Word document", "Word-dokument"), &["docx"])
        .save_file()
}

pub fn markdown_panel(title: &str, directory: Option<&std::path::Path>) -> Option<PathBuf> {
    in_directory(rfd::FileDialog::new().set_file_name(title), directory)
        .add_filter("Markdown", &["md"])
        .save_file()
}

pub fn save_panel_in(
    title: &str,
    pdf: bool,
    directory: Option<&std::path::Path>,
) -> Option<PathBuf> {
    let mut panel = rfd::FileDialog::new().set_file_name(title);
    panel = in_directory(panel, directory);
    if pdf {
        panel.add_filter("PDF", &["pdf"])
    } else if super::is_tall(std::path::Path::new(title)) {
        panel.add_filter(
            tr("Linje Solve notebook", "Linje Solve-notatbok"),
            &["solve"],
        )
    } else {
        panel.add_filter("Markdown", super::DOCUMENT_EXTENSIONS)
    }
    .save_file()
}
pub(super) fn confirmation(title: &str, message: &str, buttons: &[&str]) -> isize {
    use rfd::{MessageButtons as Buttons, MessageDialog, MessageDialogResult as Answer};
    let dialog = MessageDialog::new()
        .set_title(title)
        .set_description(message);
    let options = match buttons {
        // Keep the cancel action in the Windows cancel slot, including on Escape.
        [a, b] if *a == tr("Cancel", "Avbryt") => {
            Buttons::OkCancelCustom((*b).into(), tr("Cancel", "Avbryt").into())
        }
        [a, b] => Buttons::OkCancelCustom((*a).into(), (*b).into()),
        [a, b, c] => Buttons::YesNoCancelCustom((*a).into(), (*b).into(), (*c).into()),
        [a, _, c, _] => Buttons::YesNoCancelCustom(
            (*a).into(),
            crate::tr_format!("{c} or Overwrite…", "{c} eller overskriv…"),
            tr("Cancel", "Avbryt").into(),
        ),
        _ => return -1,
    };
    match dialog.set_buttons(options).show() {
        Answer::Custom(value)
            if buttons.len() == 4
                && value == tr("Reload or Overwrite…", "Last inn på nytt eller overskriv…") =>
        {
            match confirmation(
                tr("Resolve file change", "Håndter filendring"),
                message,
                &[
                    tr("Reload", "Last inn på nytt"),
                    tr("Overwrite", "Overskriv"),
                    tr("Cancel", "Avbryt"),
                ],
            ) {
                0 => 2,
                1 => 3,
                _ => 1,
            }
        }
        Answer::Custom(value) => buttons
            .iter()
            .position(|&s| s == value)
            .map_or(-1, |i| i as isize),
        _ => -1,
    }
}

pub struct UnsavedPrompt(std::cell::Cell<Option<UnsavedChoice>>);

impl UnsavedPrompt {
    pub fn show(title: &str, untitled: bool, directory: Option<&std::path::Path>) -> Self {
        let choice = match confirmation(
            tr("Unsaved Changes", "Ulagrede endringer"),
            &crate::tr_format!("Save changes to “{title}”?", "Lagre endringer i «{title}»?"),
            &[
                tr("Save", "Lagre"),
                tr("Don’t Save", "Ikke lagre"),
                tr("Cancel", "Avbryt"),
            ],
        ) {
            0 if untitled => save_panel_in(title, false, directory)
                .map_or(UnsavedChoice::Cancel, UnsavedChoice::SaveAs),
            0 => UnsavedChoice::Save,
            1 => UnsavedChoice::Discard,
            _ => UnsavedChoice::Cancel,
        };
        Self(std::cell::Cell::new(Some(choice)))
    }
    pub fn take_result(&self) -> Option<UnsavedChoice> {
        self.0.take()
    }
}
pub fn document_message(title: &str, message: &str) {
    rfd::MessageDialog::new()
        .set_title(title)
        .set_description(message)
        .set_level(rfd::MessageLevel::Error)
        .show();
}
pub fn batch_files() -> Vec<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("Markdown", super::MARKDOWN_EXTENSIONS)
        .pick_files()
        .unwrap_or_default()
}
pub fn existing_folder() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title(tr("Open Existing Folder", "Åpne eksisterende mappe"))
        .pick_folder()
}
pub fn batch_folder() -> Option<PathBuf> {
    rfd::FileDialog::new().pick_folder()
}
mod printing;
pub use printing::print;
#[cfg(feature = "pdf-reader")]
mod reader;
#[cfg(feature = "pdf-reader")]
pub use printing::print_pdf;
#[cfg(feature = "pdf-reader")]
pub use reader::PdfSource;

#[cfg(any(test, feature = "pdf-tests"))]
pub fn pdf_page_text(pdf: &[u8], page: usize) -> String {
    let doc = lopdf::Document::load_mem(pdf).unwrap();
    let bytes = doc
        .get_page_content_with_limit(doc.get_pages()[&(page as u32 + 1)], 64 * 1024 * 1024)
        .unwrap();
    let content = lopdf::content::Content::decode(&bytes).unwrap();
    let mut text = String::new();
    let mut artifact = false;
    for op in content.operations {
        if op.operator == "BMC" {
            artifact = op.operands.first().and_then(|o| o.as_name().ok()) == Some(b"Artifact");
        }
        if op.operator == "BDC"
            && let Some(properties) = op.operands.get(1)
            && let Ok(dict) = properties.as_dict()
            && (dict.has(b"MCID") || artifact || op.operands[0].as_name().ok() == Some(b"Artifact"))
            && let Ok(value) = dict.get(b"ActualText")
        {
            text.push_str(&lopdf::decode_text_string(value).unwrap());
            text.push('\n');
        }
        if op.operator == "EMC" {
            artifact = false;
        }
    }
    text
}

#[cfg(test)]
pub fn inspect_pdf(pdf: &[u8]) -> (usize, usize, usize, usize) {
    let doc = lopdf::Document::load_mem(pdf).unwrap();
    let dict = |obj: &lopdf::Object| doc.get_dictionary(obj.as_reference().unwrap()).unwrap();
    let root = dict(doc.catalog().unwrap().get(b"Outlines").unwrap());
    let count = |parent: &lopdf::Dictionary| {
        let mut child = parent.get(b"First");
        let mut n = 0;
        while let Ok(obj) = child {
            n += 1;
            child = dict(obj).get(b"Next");
        }
        n
    };
    let mut urls = 0;
    let mut destinations = 0;
    for annotation in doc.get_page_annotations(doc.get_pages()[&1]).unwrap() {
        if annotation.has(b"Dest") {
            destinations += 1;
        } else if annotation.has(b"A") {
            urls += 1;
        }
    }
    (
        count(root),
        count(dict(root.get(b"First").unwrap())),
        urls,
        destinations,
    )
}

pub fn studio_actions(root: &mut egui::Ui, enabled: bool) -> Vec<Action> {
    let ctx = &root.ctx().clone();
    use Action::*;
    let mut events = vec![];
    if enabled {
        ctx.input_mut(|input| {
            for (mods, key, action) in [
                (
                    Modifiers::CTRL | Modifiers::SHIFT,
                    Key::E,
                    super::STUDIO_PUBLISH,
                ),
                (Modifiers::CTRL, Key::U, super::STUDIO_UPDATE),
                (Modifiers::CTRL, Key::P, Print),
            ]
            .into_iter()
            .chain(crate::windows_shortcuts().filter(|(_, _, a)| {
                matches!(
                    a,
                    New | Open
                        | Export
                        | ExportArchive
                        | ExportPress
                        | Close
                        | Find
                        | FindNext
                        | FindPrevious
                        | Diagnostics
                        | Preferences
                        | Help
                        | FullScreen
                )
            })) {
                if crate::desktop::consume_windows_key(input, mods, key) {
                    events.push(action);
                }
            }
        });
    }
    egui::Panel::top("studio-menu").show(root, |ui| {
        ui.add_enabled_ui(enabled, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                let mut menu = |name: &str, commands: &[(Action, &str, &str)]| {
                    ui.menu_button(name, |ui| {
                        for &(action, label, key) in commands {
                            if ui
                                .add(egui::Button::new(label).shortcut_text(key))
                                .clicked()
                            {
                                events.push(action);
                                ui.close();
                            }
                        }
                    });
                };
                menu(
                    tr("File", "Arkiv"),
                    &[
                        (New, tr("New Project…", "Nytt prosjekt…"), "Ctrl+N"),
                        (Open, tr("Open Project…", "Åpne prosjekt…"), "Ctrl+O"),
                        (
                            super::STUDIO_PROJECT_FROM_FOLDER,
                            tr("Create Project from Folder…", "Opprett prosjekt fra mappe…"),
                            "",
                        ),
                        (super::STUDIO_NEW_FOLDER, tr("New Folder…", "Ny mappe…"), ""),
                        (
                            super::STUDIO_LIBRARY,
                            tr(
                                "Close Project and Show Library",
                                "Lukk prosjekt og vis bibliotek",
                            ),
                            "",
                        ),
                        (
                            super::STUDIO_HISTORY,
                            tr("File History…", "Filhistorikk…"),
                            "",
                        ),
                        (
                            BatchUpdate,
                            tr("Batch Edit Files", "Rediger flere filer"),
                            "",
                        ),
                        (
                            BatchExport,
                            tr("Batch Export Files", "Eksporter flere filer"),
                            "",
                        ),
                        (
                            Export,
                            tr("Export Current PDF", "Eksporter gjeldende PDF"),
                            "Ctrl+E",
                        ),
                        (
                            ExportArchive,
                            tr("Export PDF/A-2b…", "Eksporter PDF/A-2b…"),
                            "",
                        ),
                        (ExportPress, tr("Export PDF/X-4…", "Eksporter PDF/X-4…"), ""),
                        (
                            super::STUDIO_EXPORT_SELECTION,
                            tr("Export Files", "Eksporter filer"),
                            "",
                        ),
                        (
                            super::STUDIO_PUBLISH,
                            tr("Project Package…", "Prosjektpakke…"),
                            "Ctrl+Shift+E",
                        ),
                        (Print, tr("Print", "Skriv ut"), "Ctrl+P"),
                        (Close, tr("Close Window", "Lukk vindu"), "Ctrl+W"),
                    ],
                );
                menu(
                    tr("Edit", "Rediger"),
                    &[
                        (Undo, tr("Undo", "Angre"), "Ctrl+Z"),
                        (Redo, tr("Redo", "Gjør om"), "Ctrl+Y"),
                        (Cut, tr("Cut", "Klipp ut"), "Ctrl+X"),
                        (Copy, tr("Copy", "Kopier"), "Ctrl+C"),
                        (Paste, tr("Paste", "Lim inn"), "Ctrl+V"),
                        (SelectAll, tr("Select All", "Marker alt"), "Ctrl+A"),
                        (Find, tr("Find", "Finn"), "Ctrl+F"),
                        (FindNext, tr("Find Next", "Finn neste"), "Ctrl+G"),
                        (
                            FindPrevious,
                            tr("Find Previous", "Finn forrige"),
                            "Ctrl+Shift+G",
                        ),
                        (Preferences, tr("Settings", "Innstillinger"), "Ctrl+,"),
                    ],
                );
                menu(
                    tr("View", "Vis"),
                    &[
                        (
                            Diagnostics,
                            crate::diagnostics::Kind::Preview.title(),
                            "Ctrl+4",
                        ),
                        (
                            super::STUDIO_UPDATE,
                            tr("Show Properties", "Vis egenskaper"),
                            "Ctrl+U",
                        ),
                        (FullScreen, tr("Full Screen", "Fullskjerm"), "F11"),
                        (Minimize, tr("Minimize", "Minimer"), ""),
                        (
                            ZoomWindow,
                            tr("Maximize / Restore", "Maksimer / gjenopprett"),
                            "",
                        ),
                    ],
                );
                menu(
                    tr("Help", "Hjelp"),
                    &[
                        (Help, tr("User Guide", "Brukerveiledning"), "F1"),
                        (
                            Example,
                            tr("Create Example Folder…", "Opprett eksempelmappe…"),
                            "",
                        ),
                        (About, tr("About Linje Binder", "Om Linje Binder"), ""),
                    ],
                );
            })
        });
    });
    events
}

pub fn portable_name(s: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    s.nfc().collect::<String>().to_uppercase()
}
pub fn history_free_space(path: &std::path::Path) -> std::io::Result<u64> {
    use windows::{Win32::Storage::FileSystem::GetDiskFreeSpaceExW, core::HSTRING};
    let mut bytes = 0;
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(path), Some(&mut bytes), None, None) }
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    Ok(bytes)
}
pub fn move_to_trash(path: &std::path::Path) -> std::io::Result<()> {
    use windows::{
        Win32::{System::Com::*, UI::Shell::*},
        core::HSTRING,
    };
    // Shell recycling only. Never fall back to permanent deletion.
    unsafe fn recycle(path: &std::path::Path) -> windows::core::Result<bool> {
        unsafe {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
            op.SetOperationFlags(FOFX_RECYCLEONDELETE | FOF_ALLOWUNDO | FOF_WANTNUKEWARNING)?;
            let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
            op.DeleteItem(&item, None)?;
            op.PerformOperations()?;
            Ok(!op.GetAnyOperationsAborted()?.as_bool())
        }
    }
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        let result = recycle(path);
        CoUninitialize();
        match result {
            Ok(true) => Ok(()),
            Ok(false) => Err(std::io::ErrorKind::Interrupted.into()),
            Err(e) => Err(std::io::Error::other(e.to_string())),
        }
    }
}
pub fn history_time(seconds: u64) -> String {
    use windows::Win32::{
        Foundation::{FILETIME, SYSTEMTIME},
        System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTimeEx},
    };
    let Some(ticks) = super::windows_time::file_ticks(seconds) else {
        return String::new();
    };
    let file = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut utc = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    // Use the time zone rules for the saved instant, including daylight saving.
    unsafe {
        if FileTimeToSystemTime(&file, &mut utc).is_err()
            || SystemTimeToTzSpecificLocalTimeEx(None, &utc, &mut local).is_err()
        {
            return String::new();
        }
    }
    super::windows_time::timestamp(
        local.wYear,
        local.wMonth,
        local.wDay,
        local.wHour,
        local.wMinute,
        local.wSecond,
    )
}

pub fn local_date() -> String {
    let now = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    super::windows_time::date(now.wYear, now.wMonth, now.wDay)
}

pub(crate) fn stored_page(
    bytes: &[u8],
    index: usize,
    width: Option<usize>,
) -> std::io::Result<crate::mcp::Proof> {
    use hayro::hayro_syntax::{
        Pdf,
        content::ops::TypedInstruction,
        object::{self, Object},
    };
    let invalid =
        || std::io::Error::other("Expected a readable, unlocked PDF and a valid page number.");
    if bytes.windows(8).any(|s| s == b"/Encrypt") {
        return Err(invalid());
    }
    let doc = Pdf::new(bytes.to_vec()).map_err(|_| invalid())?;
    let page = doc.pages().get(index).ok_or_else(invalid)?;
    let (x, y) = page.render_dimensions();
    let image = if let Some(w) = width {
        let h = crate::mcp::proof_height(w, x.into(), y.into())?;
        let pixels = crate::mcp::raster::render(page, (w as u32, h as u32))?;
        Some(egui::ColorImage::from_rgba_premultiplied(
            [w, h],
            pixels.data_as_u8_slice(),
        ))
    } else {
        None
    };
    let mut text = String::new();
    let mut ops = page.typed_operations();
    while let Some(op) = ops.next() {
        if let TypedInstruction::BeginMarkedContentWithProperties(props) = op
            && let Object::Dict(d) = props.1
            && let Some(value) = d.get::<object::String>(b"ActualText".as_slice())
        {
            let data = value.as_bytes();
            if let Some(be) = data.strip_prefix(&[0xfe, 0xff]) {
                text.push_str(&String::from_utf16_lossy(
                    &be.as_chunks::<2>()
                        .0
                        .iter()
                        .map(|c| u16::from_be_bytes([c[0], c[1]]))
                        .collect::<Vec<_>>(),
                ));
            } else {
                text.push_str(&String::from_utf8_lossy(data));
            }
            text.push('\n');
        }
    }
    Ok(crate::mcp::Proof {
        count: doc.pages().len(),
        size: [x.into(), y.into()],
        text,
        image,
        method: "PDF ActualText",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_time_uses_local_dates_and_rejects_invalid_file_times() {
        let epoch = history_time(0);
        assert!(epoch.starts_with("1969-12-31 ") || epoch.starts_with("1970-01-01 "));
        assert_eq!(epoch.len(), 19);
        assert!(epoch.ends_with(":00"));
        assert!(history_time(u64::MAX).is_empty());
        assert_eq!(local_date().len(), 10);
    }

    #[test]
    fn shortcut_dispatch_respects_modals_shift_and_altgr() {
        let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
        let dispatch = |key, modifiers, enabled| {
            let ctx = egui::Context::default();
            let raw = egui::RawInput {
                events: vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                }],
                ..Default::default()
            };
            let mut result = vec![];
            let _ = crate::desktop::test_frame(&ctx, raw, |root| {
                result = actions(
                    root,
                    enabled,
                    true,
                    false,
                    false,
                    [false; 3],
                    Default::default(),
                );
            });
            result
        };
        assert!(dispatch(Key::T, ctrl, true).is_empty());
        assert!(dispatch(Key::T, ctrl | Modifiers::SHIFT, true).is_empty());
        assert_eq!(dispatch(Key::W, ctrl, true), [Action::CloseTab]);
        assert_eq!(dispatch(Key::S, ctrl, true), [Action::Save]);
        assert_eq!(
            dispatch(Key::S, ctrl | Modifiers::SHIFT, true),
            [Action::SaveAs]
        );
        assert_eq!(
            dispatch(Key::G, ctrl | Modifiers::SHIFT, true),
            [Action::FindPrevious]
        );
        assert_eq!(dispatch(Key::F, ctrl, true), [Action::Find]);
        assert!(dispatch(Key::E, ctrl | Modifiers::ALT, true).is_empty());
        assert!(dispatch(Key::S, ctrl, false).is_empty());
    }
}
