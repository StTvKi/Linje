//! Locate installed editors without looking in a document folder or PATH.
use crate::{
    locale::{pick as tr, tr_format},
    native,
};
use std::{
    io,
    path::{Path, PathBuf},
    process::Command,
};

#[cfg(target_os = "macos")]
pub fn bundle(app: &str, executable: &str, identifier: &str) -> Option<PathBuf> {
    let current = std::env::current_exe().ok()?;
    let sibling = current.ancestors().nth(4)?.join(format!("{app}.app"));
    let valid = |bundle: &std::path::Path| bundle.join("Contents/MacOS").join(executable).is_file();
    if valid(&sibling) {
        return Some(sibling);
    }
    crate::native::installed_bundle(identifier).filter(|path| valid(path))
}

pub fn writer(saved: Option<&Path>) -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let _ = saved;
        bundle("Linje Writer", "linje-writer", "app.linjewriter.Linje")
    }
    #[cfg(windows)]
    {
        saved
            .filter(|p| matches_executable(p, "Linje Writer.exe"))
            .map(Path::to_owned)
            .or_else(|| installed("Linje Writer.exe"))
    }
}

pub fn open_writer(app: &Path, file: &Path) -> bool {
    #[cfg(target_os = "macos")]
    {
        Command::new("/usr/bin/open")
            .arg("-a")
            .arg(app)
            .arg(file)
            .status()
            .is_ok_and(|status| status.success())
    }
    #[cfg(windows)]
    {
        Command::new(app).arg(file).spawn().is_ok()
    }
}

/// A Finder open event may arrive in an occupied single-document window.
pub fn linje_window(path: &std::path::Path) -> io::Result<()> {
    let executable = std::env::current_exe()?;
    let path = path.canonicalize()?;
    let mut child = std::process::Command::new(executable)
        .env("LINJE_SEPARATE_WINDOW", "1")
        .arg(path)
        .spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(any(windows, test))]
fn matches_executable(path: &Path, name: &str) -> bool {
    path.is_absolute()
        && path.is_file()
        && path
            .file_name()
            .is_some_and(|f| f.eq_ignore_ascii_case(name))
}

#[cfg(windows)]
fn installed(exe: &str) -> Option<PathBuf> {
    let current = std::env::current_exe().ok()?;
    let dir = current.parent()?;
    let sibling = dir.parent()?.join(exe.strip_suffix(".exe")?).join(exe);
    [dir.join(exe), sibling]
        .into_iter()
        .find(|p| matches_executable(p, exe))
}

#[cfg(feature = "pdf-covers")]
pub(crate) fn folio() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    return bundle("Linje Layout", "linje-layout", "com.sttvki.folio")
        .map(|p| p.join("Contents/MacOS/linje-layout"));
    #[cfg(windows)]
    return installed("Linje Layout.exe");
}

#[derive(Clone, Copy)]
pub enum Task {
    NewDocument,
    CreatedDocument,
    EditDocument,
    DesignCover,
}

pub enum Choice {
    Alternative,
    #[cfg(windows)]
    Located(PathBuf),
    Cancel,
}

impl Task {
    fn product(self) -> native::Product {
        match self {
            Self::DesignCover => native::Product::Folio,
            Self::NewDocument | Self::CreatedDocument | Self::EditDocument => {
                native::Product::Linje
            }
        }
    }

    fn message(self, failed: bool) -> (String, String, &'static str) {
        let name = self.product().name();
        let title = if failed {
            tr_format!("Could not open {name}", "Kunne ikke åpne {name}")
        } else {
            tr_format!("Could not find {name}", "Fant ikke {name}")
        };
        let detail = match self {
            Self::DesignCover => tr(
                "Choose a one-page PDF as your cover, or cancel to keep the current title page.",
                "Velg en PDF med én side som forside, eller avbryt for å beholde tittelsiden du har.",
            ),
            Self::NewDocument => tr(
                "No file was created. You can create a Markdown file in the project folder with another editor.",
                "Ingen fil ble opprettet. Du kan lage en Markdown-fil i prosjektmappen med en annen teksteditor.",
            ),
            Self::CreatedDocument => tr(
                "The new Markdown file was saved. You can open it in another editor.",
                "Den nye Markdown-filen er lagret. Du kan åpne den i en annen teksteditor.",
            ),
            Self::EditDocument => tr(
                "You can open the saved Markdown file in another editor.",
                "Du kan åpne den lagrede Markdown-filen i en annen teksteditor.",
            ),
        };
        let alternative = match self {
            Self::DesignCover => tr("Choose PDF…", "Velg PDF…"),
            _ if cfg!(windows) => tr("Reveal in File Explorer", "Vis i Filutforsker"),
            _ => tr("Reveal in Finder", "Vis i Finder"),
        };
        #[cfg(target_os = "macos")]
        let hint = tr_format!(
            "Install {name} in Applications or beside this app.",
            "Installer {name} i Programmer eller i samme mappe som denne appen."
        );
        #[cfg(windows)]
        let hint = tr_format!(
            "If {name} is already installed, choose Locate app.",
            "Hvis {name} allerede er installert, velger du Finn programmet."
        );
        (title, format!("{detail}\n\n{hint}"), alternative)
    }

    /// Interactive requests only. Rendering and MCP must never open a dialog.
    pub fn prompt(self, failed: bool) -> Choice {
        let (title, message, alternative) = self.message(failed);
        let releases = tr("GitHub Releases", "Utgivelser på GitHub");
        let cancel = tr("Cancel", "Avbryt");
        #[cfg(target_os = "macos")]
        let choice = native::confirmation(&title, &message, &[alternative, releases, cancel]);
        #[cfg(windows)]
        let choice = native::companion_dialog(
            &title,
            &message,
            [
                alternative,
                releases,
                tr("Locate app…", "Finn programmet…"),
                cancel,
            ],
        );
        match choice {
            0 => Choice::Alternative,
            1 => {
                if !native::open_releases() {
                    native::document_message(
                        tr("Could not open the browser", "Kunne ikke åpne nettleseren"),
                        native::RELEASES,
                    );
                }
                Choice::Cancel
            }
            #[cfg(windows)]
            2 => {
                let exe = format!("{}.exe", self.product().name());
                let title = tr_format!("Choose {exe}", "Velg {exe}");
                let Some(path) = rfd::FileDialog::new()
                    .set_title(&title)
                    .add_filter(self.product().name(), &["exe"])
                    .pick_file()
                else {
                    return Choice::Cancel;
                };
                if matches_executable(&path, &exe) {
                    Choice::Located(path)
                } else {
                    native::document_message(
                        &title,
                        tr(
                            "The selected file is not the requested app. Nothing was opened.",
                            "Du valgte en annen fil. Ingen programmer ble åpnet.",
                        ),
                    );
                    Choice::Cancel
                }
            }
            _ => Choice::Cancel,
        }
    }
}

/// Keep the original four positional arguments. An empty folder lets an
/// untitled document request a style without supplying a working directory.
pub fn cover_arguments(
    product: crate::native::Product,
    layout: &crate::document::PageLayout,
    owner: Option<&std::path::Path>,
    style: crate::document::DocumentStyle,
) -> [std::ffi::OsString; 5] {
    use crate::document::{DocumentStyle as Style, PaperSize};
    let paper = match layout.paper {
        PaperSize::A4 => "A4",
        PaperSize::A5 => "A5",
        PaperSize::Letter => "Letter",
    };
    let direction = if layout.landscape {
        "landscape"
    } else {
        "portrait"
    };
    // Legacy documents retain their own typography. Only the example in
    // Linje Layout uses the closest current heading family.
    let template = match style {
        Style::Classic | Style::Hybrid => Style::Signature,
        Style::Modern => Style::Corporate,
        Style::LegacyEditorial => Style::Editorial,
        current => current,
    };
    [
        product.name().into(),
        paper.into(),
        direction.into(),
        owner
            .and_then(std::path::Path::parent)
            .map(Into::into)
            .unwrap_or_default(),
        template.label().into(),
    ]
}

/// The dedicated Linje Layout process replies exactly once on its private stdout pipe.
/// It never receives permission to edit the calling document.
pub fn send_cover(
    output: impl io::Write,
    path: &std::path::Path,
    revision: &crate::file_io::Revision,
) -> io::Result<()> {
    let mut writer = io::BufWriter::new(output);
    use io::Write;
    serde_json::to_writer(&mut writer, &(path, revision.token()))?;
    writer.write_all(b"\n")?;
    writer.flush()
}

/// Background composition must never prompt for or run an executable from the project.
#[cfg(feature = "pdf-covers")]
pub fn folio_pages(root: &std::path::Path, source: &str) -> io::Result<Vec<u8>> {
    render_pages(root, source, folio())
}

#[cfg(feature = "pdf-covers")]
fn render_pages(root: &Path, source: &str, app: Option<PathBuf>) -> io::Result<Vec<u8>> {
    let app = app.ok_or_else(|| io::Error::other(tr_format!(
        "Linje Layout is required for {source}. Install it beside Linje Binder or replace the insert with a PDF.",
        "Du trenger Linje Layout for «{source}». Installer programmet ved siden av Linje Binder eller erstatt innstikket med en PDF."
    )))?;
    let result = Command::new(app)
        .current_dir(root)
        .args(["--ark-pages", source])
        .output()
        .map_err(|_| {
            io::Error::other(tr_format!(
                "Could not open Linje Layout for {source}. Check the installation or use a PDF.",
                "Kunne ikke åpne Linje Layout for «{source}». Sjekk installasjonen eller bruk en PDF."
            ))
        })?;
    if !result.status.success() || !result.stdout.starts_with(b"%PDF-") {
        return Err(io::Error::other(tr_format!(
            "Check {source} in Linje Layout. {}",
            "Kontroller «{source}» i Linje Layout. {}",
            String::from_utf8_lossy(&result.stderr)
        )));
    }
    Ok(result.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "pdf-covers")]
    #[test]
    fn background_rendering_reports_the_insert_without_opening_a_picker() {
        let error = render_pages(Path::new("."), "Plan ø.layout", None)
            .unwrap_err()
            .to_string();
        for part in ["Plan ø.layout", "Linje Layout", "PDF"] {
            assert!(error.contains(part));
        }
    }

    #[test]
    fn executable_selection_requires_the_expected_existing_file() {
        let dir = std::env::temp_dir().join(format!("Linje exe ø {}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("Linje Writer.EXE");
        std::fs::write(&path, []).unwrap();
        assert!(matches_executable(&path, "Linje Writer.exe"));
        assert!(!matches_executable(&path, "Linje Layout.exe"));
        assert!(!matches_executable(
            Path::new("Linje Writer.exe"),
            "Linje Writer.exe"
        ));
        std::fs::remove_file(&path).unwrap();
        assert!(!matches_executable(&path, "Linje Writer.exe"));
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn missing_editor_offers_the_right_alternative_for_each_task() {
        let (title, body, action) = Task::DesignCover.message(false);
        assert!(title.contains("Linje Layout") && body.contains("PDF") && action.contains("PDF"));
        let (missing, new, reveal) = Task::NewDocument.message(false);
        let (failed, saved, _) = Task::CreatedDocument.message(true);
        let (edit, chapter, show) = Task::EditDocument.message(false);
        assert_eq!(edit, missing);
        assert_eq!(reveal, show);
        assert!(missing.contains("Linje Writer") && chapter.contains("Markdown"));
        assert_ne!(failed, missing);
        assert_ne!(new, saved);
    }
}
