mod comparison;
#[cfg(any(windows, test))]
mod windows_time;
use crate::file_io;
use crate::locale::{pick as tr, tr_format};
use std::{
    io,
    path::{Path, PathBuf},
};
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

pub(crate) const RELEASES: &str = "https://github.com/StTvKi/Linje/releases";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(isize)]
pub enum Action {
    New = 1,
    NewTemplate,
    Open,
    Save,
    SaveAs,
    Export,
    BatchExport,
    BatchUpdate,
    Print,
    Close,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    Find,
    FindNext,
    FindPrevious,
    Replace,
    Spelling,
    SpellingPrevious,
    SpellingNext,
    Markdown,
    Split,
    Preferences,
    PageLayout,
    FullScreen,
    Minimize,
    ZoomWindow,
    About,
    Help,
    MarkdownGuide,
    CopyMarkdown,
    ExportMarkdown,
    CopyResult,
    Example,
    Suggestions,
    TabBar,
    NewTab,
    CloseTab,
    NextTab,
    PreviousTab,
    ExportArchive,
    ExportPress,
    ExportDocx,
    Diagnostics,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct TabMenu {
    pub enabled: bool,
    pub visible: bool,
    pub multiple: bool,
    pub reader: bool,
}

impl TabMenu {
    pub fn allows(self, action: Action) -> bool {
        if self.reader
            && matches!(
                action,
                Action::Save
                    | Action::SaveAs
                    | Action::Export
                    | Action::ExportArchive
                    | Action::ExportPress
                    | Action::ExportDocx
                    | Action::ExportMarkdown
                    | Action::CopyMarkdown
                    | Action::Spelling
                    | Action::SpellingPrevious
                    | Action::SpellingNext
                    | Action::Replace
                    | Action::Markdown
                    | Action::Split
                    | Action::PageLayout
                    | Action::Diagnostics
            )
        {
            return false;
        }
        match action {
            Action::NewTab | Action::TabBar => self.enabled,
            Action::NextTab | Action::PreviousTab => self.multiple,
            _ => true,
        }
    }

    fn close_label(self) -> &'static str {
        if self.enabled || self.multiple {
            tr("Close Tab", "Lukk fane")
        } else {
            tr("Close Document", "Lukk dokument")
        }
    }
}

// Binder reuses native commands for editor actions it does not offer.
pub const STUDIO_PROJECT_FROM_FOLDER: Action = Action::CopyMarkdown;
pub const STUDIO_LIBRARY: Action = Action::CopyResult;
pub const STUDIO_NEW_FOLDER: Action = Action::MarkdownGuide;
pub const STUDIO_HISTORY: Action = Action::NewTemplate;
pub const STUDIO_UPDATE: Action = Action::Save;
pub const STUDIO_PUBLISH: Action = Action::SaveAs;
pub const STUDIO_EXPORT_SELECTION: Action = Action::ExportMarkdown;

#[derive(Debug, PartialEq, Eq)]
pub enum UnsavedChoice {
    Save,
    Discard,
    Cancel,
}

// Always ask for an explicit choice. AppKit's NSDocument close policy
// may request a save without showing a panel, independently of Linje's
// Auto Save preference. The application owns both the file and its draft.
pub(crate) fn unsaved_changes(title: &str) -> UnsavedChoice {
    let button = confirmation(
        tr("Unsaved Changes", "Ulagrede endringer"),
        &tr_format!("Save changes to “{title}”?", "Lagre endringer i «{title}»?"),
        &[
            tr("Save", "Lagre"),
            tr("Don’t Save", "Ikke lagre"),
            tr("Cancel", "Avbryt"),
        ],
    );
    close_choice(button)
}

fn close_choice(button: isize) -> UnsavedChoice {
    match button {
        0 => UnsavedChoice::Save,
        1 => UnsavedChoice::Discard,
        _ => UnsavedChoice::Cancel,
    }
}

#[test]
fn close_needs_an_explicit_choice() {
    use UnsavedChoice::*;
    for response in [-1, 2, 3] {
        assert_eq!(close_choice(response), Cancel);
    }
    assert_eq!(close_choice(1), Discard);
    assert_eq!(close_choice(0), Save);
}

/// Keep AppKit's nested modal loop outside winit's borrowed event handler.
/// The callback owns its arguments, never a borrow of the live editor.
pub struct Dialog<T>(std::rc::Rc<std::cell::Cell<Option<T>>>);

impl<T: 'static> Dialog<T> {
    pub fn show(ctx: &eframe::egui::Context, run: impl FnOnce() -> T + 'static) -> Self {
        let result = std::rc::Rc::new(std::cell::Cell::new(None));
        let reply = result.clone();
        let ctx = ctx.clone();
        let complete = move || {
            reply.set(Some(run()));
            ctx.request_repaint();
        };
        #[cfg(target_os = "macos")]
        macos::after_event(complete);
        #[cfg(windows)]
        complete();
        Self(result)
    }

    pub fn take_result(&self) -> Option<T> {
        self.0.take()
    }
}

/// Snapshot the file at selection time. Never refresh permission to overwrite
/// by inspecting a newer revision when the editor receives the reply.
pub struct SaveTarget {
    pub path: PathBuf,
    pub expected: Option<file_io::Revision>,
}

impl SaveTarget {
    pub fn inspect(path: PathBuf) -> io::Result<Self> {
        let path = file_io::output_path(&path).map_err(|e| file_io::save_error(&path, e))?;
        let expected = file_io::destination(&path).map_err(|e| file_io::save_error(&path, e))?;
        Ok(Self { path, expected })
    }
}

pub fn document_target(title: &str, directory: Option<&Path>) -> io::Result<Option<SaveTarget>> {
    save_panel_in(title, false, directory)
        .map(SaveTarget::inspect)
        .transpose()
}

pub enum ExternalChoice {
    Reload(file_io::Revision),
    Copy(SaveTarget),
    Relink(PathBuf),
    Overwrite(file_io::Revision),
    Cancel,
}

pub fn confirm_file_change(
    path: &Path,
    saved: Option<&file_io::Revision>,
    dirty: bool,
    open: &str,
) -> io::Result<ExternalChoice> {
    let product = if is_tall(path) {
        Product::Tall
    } else {
        Product::Linje
    };
    confirm_file_change_with(product, path, saved, dirty, open, || {
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let suffix = if is_tall(path) { "solve" } else { "md" };
        let name = format!("{stem} {}.{suffix}", tr("copy", "kopi"));
        if is_tall(path) {
            save_panel(&name, false)
                .map(SaveTarget::inspect)
                .transpose()
        } else {
            document_target(&name, None)
        }
    })
}

/// Use the same revision and alias checks with each editor's native copy dialog.
pub fn confirm_file_change_with(
    product: Product,
    path: &Path,
    saved: Option<&file_io::Revision>,
    dirty: bool,
    open: &str,
    select_copy: impl FnOnce() -> io::Result<Option<SaveTarget>>,
) -> io::Result<ExternalChoice> {
    // Capture the version before the prompt. A later edit requires a new decision.
    let current = file_io::read(path);
    let available = current.is_ok();
    let title = if available {
        tr("File Changed on Disk", "Filen er endret på disken")
    } else {
        tr(
            "Original File Unavailable",
            "Originalfilen er utilgjengelig",
        )
    };
    let message = match (available, dirty) {
        (true, true) => tr(
            "Your edits are still open in this window. Save a copy to keep both versions. Reload discards your edits. Overwrite replaces the file on disk.",
            "Endringene dine er fortsatt åpne i dette vinduet. Lagre en kopi for å beholde begge versjonene. «Last inn på nytt» forkaster endringene dine. «Overskriv» erstatter filen på disken.",
        ),
        (true, false) => tr(
            "The file changed on disk. Choose which version to keep.",
            "Filen er endret på disken. Velg hvilken versjon du vil beholde.",
        ),
        (false, _) => tr(
            "Reconnect the drive, locate the original after a move or rename, or save a local copy.",
            "Koble til disken igjen, finn originalen etter flytting eller navneendring, eller lagre en lokal kopi.",
        ),
    };
    let buttons: &[&str] = if available {
        &[
            tr("Save a Copy…", "Lagre en kopi…"),
            tr("Cancel", "Avbryt"),
            tr("Reload", "Last inn på nytt"),
            tr("Overwrite", "Overskriv"),
        ]
    } else {
        &[
            tr("Save a Copy…", "Lagre en kopi…"),
            tr("Find Original…", "Finn original…"),
            tr("Cancel", "Avbryt"),
        ]
    };
    let mut message = format!("{}\n\n{message}", path.display());
    if let Ok((disk, _)) = &current {
        let Some(page) = comparison::review(title, open, disk) else {
            return Ok(ExternalChoice::Cancel);
        };
        message.push_str("\n\n");
        message.push_str(&page);
    }
    let current = current.map(|(_, revision)| revision);
    Ok(match confirmation(title, &message, buttons) {
        0 => {
            let Some(copy) = select_copy()? else {
                return Ok(ExternalChoice::Cancel);
            };
            ExternalChoice::Copy(copy_target(path, saved, copy)?)
        }
        1 if !available => {
            let Some(chosen) = open_panel(product) else {
                return Ok(ExternalChoice::Cancel);
            };
            let new = chosen.canonicalize()?;
            if is_tall(&new) != is_tall(path)
                || !saved.is_some_and(|old| {
                    file_io::revision(&new).is_ok_and(|found| old.matches_saved(&found))
                })
            {
                return Err(io::Error::other(tr(
                    "This is not the unchanged original. Save a copy and compare both versions.",
                    "Filen er ikke den uendrede originalen. Lagre en kopi og sammenlign versjonene.",
                )));
            }
            ExternalChoice::Relink(new)
        }
        2 if available => ExternalChoice::Reload(current?),
        3 => ExternalChoice::Overwrite(current?),
        _ => ExternalChoice::Cancel,
    })
}

fn copy_target(
    original: &Path,
    saved: Option<&file_io::Revision>,
    target: SaveTarget,
) -> io::Result<SaveTarget> {
    if is_tall(original) && target.expected.is_some() {
        return Err(io::Error::other(tr(
            "Choose an unused filename for the copy.",
            "Velg et ledig filnavn for kopien.",
        )));
    }
    if is_tall(&target.path) != is_tall(original)
        || file_io::same_path(original, &target.path)
        || saved
            .zip(target.expected.as_ref())
            .is_some_and(|(a, b)| a.same_file(b))
    {
        return Err(io::Error::other(tr(
            "Choose a different file to keep both versions.",
            "Velg en annen fil for å beholde begge versjonene.",
        )));
    }
    Ok(target)
}

pub fn confirm_stop_job(title: &str) -> bool {
    confirmation(
        title,
        tr(
            "An operation is still running. Stop after the current file and review the results before quitting?",
            "En jobb pågår. Vil du stoppe etter gjeldende fil og se gjennom resultatet før du avslutter?",
        ),
        &[
            tr("Cancel", "Avbryt"),
            tr("Stop after this file", "Stopp etter denne filen"),
        ],
    ) == 1
}

pub fn studio_continue(message: &str, action: &str) -> bool {
    confirmation(
        tr("Check selection", "Sjekk utvalg"),
        message,
        &[tr("Go back", "Gå tilbake"), action],
    ) == 1
}

pub fn confirm_preflight(message: &str) -> bool {
    confirmation(
        tr("PDF/X-4 preflight", "Trykkontroll for PDF/X-4"),
        message,
        &[tr("Cancel", "Avbryt"), tr("Export", "Eksporter")],
    ) == 1
}

pub fn confirm_output(title: &str, message: &str) -> bool {
    confirmation(
        title,
        message,
        &[tr("Cancel", "Avbryt"), tr("Continue", "Fortsett")],
    ) == 1
}

pub fn confirm_studio_images(count: usize, hosts: &str) -> bool {
    confirmation(
        tr("Load External Images?", "Laste inn eksterne bilder?"),
        &tr_format!(
            "Linje Binder will request {count} images from {hosts}. These hosts will receive the requests. Images are kept in memory for this folder or batch.",
            "Linje Binder vil hente {count} bilder fra {hosts}. Vertene mottar forespørslene. Bildene beholdes i minnet for denne mappen eller dette filutvalget."
        ),
        &[tr("Cancel", "Avbryt"), tr("Load Images", "Last inn bilder")],
    ) == 1
}

pub fn confirm_external_images(count: usize) -> bool {
    confirmation(
        tr("Load External Images?", "Laste inn eksterne bilder?"),
        &tr_format!(
            "Linje Writer will request {count} images from the addresses in this document. The image hosts will receive those requests.",
            "Linje Writer vil hente {count} bilder fra adressene i dokumentet. Bildevertene mottar forespørslene."
        ),
        &[tr("Cancel", "Avbryt"), tr("Load Images", "Last inn bilder")],
    ) == 1
}

const DOCUMENT_EXTENSIONS: &[&str] = &["md", "markdown", "mdown", "mkd", "txt"];

pub const MARKDOWN_EXTENSIONS: &[&str] = &["md", "markdown", "mdown", "mkd"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Product {
    Linje,
    Studio,
    Tall,
    Folio,
}

impl Product {
    pub fn name(self) -> &'static str {
        match self {
            Self::Linje => "Linje Writer",
            Self::Studio => "Linje Binder",
            Self::Tall => "Linje Solve",
            Self::Folio => "Linje Layout",
        }
    }
    pub fn directory(self) -> PathBuf {
        // Storage keys predate the display names. Keep preferences, drafts and history in place.
        app_support_directory().join(match self {
            Self::Linje => "Linje",
            Self::Studio => "Linje Studio",
            Self::Tall => "Tall",
            Self::Folio => "Folio",
        })
    }
    fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Linje => &["md", "markdown", "mdown", "mkd", "txt", "pdf"],
            Self::Studio => MARKDOWN_EXTENSIONS,
            Self::Tall => &["solve", "tall"],
            Self::Folio => &["layout", "folio", "md", "markdown", "txt"],
        }
    }
}
pub fn is_tall(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("solve") || ext.eq_ignore_ascii_case("tall"))
}
pub fn confirm_discard_table() -> bool {
    confirmation(
        tr("Discard table changes?", "Forkaste tabellendringene?"),
        tr(
            "Choose Cancel to continue editing or apply the table.",
            "Velg Avbryt for å fortsette redigeringen eller bruke tabellen.",
        ),
        &[tr("Cancel", "Avbryt"), tr("Discard", "Forkast")],
    ) == 1
}

pub fn save_panel(title: &str, pdf: bool) -> Option<PathBuf> {
    save_panel_in(title, pdf, None)
}

pub fn save_document_in(directory: &Path, title: &str) -> Option<PathBuf> {
    save_panel_in(title, false, Some(directory))
}

pub fn save_path(
    original: Option<&Path>,
    save_as: bool,
    title: impl FnOnce() -> String,
) -> Option<PathBuf> {
    match original {
        Some(path) if !save_as => Some(path.to_owned()),
        _ => {
            let title = title();
            let path = Path::new(&title);
            if is_tall(path) {
                save_panel(&path.with_extension("solve").to_string_lossy(), false)
            } else {
                save_panel(&title, false)
            }
        }
    }
}

pub fn print_paper(paper: &crate::paper::Paper) -> Result<(), String> {
    #[cfg(windows)]
    paper.check_notes().map_err(|e| e.to_string())?;
    #[cfg(all(windows, feature = "pdf-covers"))]
    paper.check_cover().map_err(|e| e.to_string())?;
    #[cfg(target_os = "macos")]
    return print(&paper.pdf().map_err(|e| e.to_string())?);
    #[cfg(windows)]
    return print(paper);
}

pub fn export_file(
    title: &str,
    extension: &str,
    protected: Option<&Path>,
    render: impl FnOnce() -> io::Result<Vec<u8>>,
) -> io::Result<()> {
    export_protected(title, extension, protected.into_iter(), render)
}

pub fn export_protected<'a>(
    title: &str,
    extension: &str,
    protected: impl Iterator<Item = &'a Path>,
    render: impl FnOnce() -> io::Result<Vec<u8>>,
) -> io::Result<()> {
    let title = Path::new(title).with_extension(extension);
    let Some(path) = save_panel(&title.to_string_lossy(), extension == "pdf") else {
        return Ok(());
    };
    export_to(SaveTarget::inspect(path)?, extension, protected, render)
}

pub fn export_to<'a>(
    target: SaveTarget,
    extension: &str,
    protected: impl Iterator<Item = &'a Path>,
    render: impl FnOnce() -> io::Result<Vec<u8>>,
) -> io::Result<()> {
    target
        .write_export(extension, protected, render)
        .map(|_| ())
}

impl SaveTarget {
    /// Return the installed revision for callers that pass this exact file on.
    pub fn write_export<'a>(
        &self,
        extension: &str,
        protected: impl Iterator<Item = &'a Path>,
        render: impl FnOnce() -> io::Result<Vec<u8>>,
    ) -> io::Result<file_io::Revision> {
        let Self { path, expected } = self;
        if path
            .extension()
            .is_none_or(|ext| !ext.eq_ignore_ascii_case(extension))
        {
            return Err(io::Error::other(tr_format!(
                "Choose a .{extension} filename.",
                "Velg et filnavn med endelsen .{extension}."
            )));
        }
        if protected
            .into_iter()
            .any(|open| file_io::same_path(open, path))
        {
            return Err(io::Error::other(tr(
                "This file is already open. Choose another filename.",
                "Filen er allerede åpen. Velg et annet filnavn.",
            )));
        }
        file_io::write_checked(path, &render()?, expected.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn copy_can_replace_another_file_but_never_an_alias_of_the_original() {
        let dir = std::env::temp_dir().join(format!("Linje kopi ø {}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let original = dir.join("Første.md");
        let link = dir.join("Annet navn.md");
        let other = dir.join("Ny fil.md");
        fs::write(&original, "first").unwrap();
        fs::hard_link(&original, &link).unwrap();
        let saved = file_io::revision(&original).unwrap();
        let choose = |path: &Path| {
            copy_target(
                &original,
                Some(&saved),
                SaveTarget::inspect(path.to_owned()).unwrap(),
            )
        };
        assert!(choose(&original).is_err());
        assert!(choose(&link).is_err());
        assert!(choose(&other).unwrap().expected.is_none());
        fs::write(&other, "second").unwrap();
        let target = choose(&other).unwrap();
        assert_eq!(target.expected, Some(file_io::revision(&other).unwrap()));
        fs::remove_file(&original).unwrap();
        assert!(choose(&link).is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn dialog_runs_outside_the_event_and_delivers_cancellation_once() {
        use core_foundation::runloop::{CFRunLoop, kCFRunLoopDefaultMode};
        use std::{cell::RefCell, rc::Rc, time::Duration};
        objc2::rc::autoreleasepool(|_| {
            let handler = Rc::new(RefCell::new(0));
            let event = handler.borrow_mut();
            let callback = handler.clone();
            let dialog = Dialog::show(&eframe::egui::Context::default(), move || {
                *callback.borrow_mut() += 1;
                None::<PathBuf>
            });
            assert!(dialog.take_result().is_none());
            drop(event);
            CFRunLoop::run_in_mode(
                unsafe { kCFRunLoopDefaultMode },
                Duration::from_millis(20),
                false,
            );
            assert_eq!(dialog.take_result(), Some(None));
            assert!(dialog.take_result().is_none());
            assert_eq!(*handler.borrow(), 1);
        });
    }
}
