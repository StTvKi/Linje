//! Locate installed editors without looking in a document folder or PATH.
use std::{io, path::PathBuf};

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

#[cfg(target_os = "macos")]
pub fn linje() -> Option<std::process::Command> {
    let app = bundle("Linje Writer", "linje-writer", "app.linjewriter.Linje")?;
    let mut command = std::process::Command::new("/usr/bin/open");
    command.arg("-a").arg(app);
    Some(command)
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

#[cfg(windows)]
pub fn locate(name: &str) -> Option<PathBuf> {
    let current = std::env::current_exe().ok()?;
    let dir = current.parent()?;
    let exe = format!("{name}.exe");
    let sibling = dir.parent()?.join(name).join(&exe);
    [dir.join(&exe), sibling]
        .into_iter()
        .find(|p| p.is_file())
        .or_else(|| {
            rfd::FileDialog::new()
                .set_title(format!("Locate {exe}"))
                .add_filter(name, &["exe"])
                .pick_file()
                .filter(|p| p.file_name().is_some_and(|f| f.eq_ignore_ascii_case(&exe)))
        })
}

#[cfg(feature = "pdf-covers")]
pub(crate) fn folio() -> io::Result<PathBuf> {
    #[cfg(target_os = "macos")]
    let path = bundle("Linje Layout", "linje-layout", "com.sttvki.folio")
        .map(|p| p.join("Contents/MacOS/linje-layout"));
    #[cfg(windows)]
    let path = locate("Linje Layout");
    path.ok_or_else(|| {
        io::Error::other(crate::locale::pick(
            "Install Linje Layout beside this application or use an existing PDF cover.",
            "Installer Linje Layout ved siden av programmet eller bruk en eksisterende PDF-forside.",
        ))
    })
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
    #[cfg(target_os = "macos")]
    let path = bundle("Linje Layout", "linje-layout", "com.sttvki.folio")
        .map(|p| p.join("Contents/MacOS/linje-layout"));
    #[cfg(windows)]
    let path = std::env::current_exe()?.parent().and_then(|dir| {
        [
            dir.join("Linje Layout.exe"),
            dir.parent()?.join("Linje Layout/Linje Layout.exe"),
        ]
        .into_iter()
        .find(|p| p.is_file())
    });
    let app = path.ok_or_else(|| {
        io::Error::other("Install Linje Layout beside Binder or add the exported PDF.")
    })?;
    let result = std::process::Command::new(app)
        .current_dir(root)
        .args(["--ark-pages", source])
        .output()?;
    if !result.status.success() || !result.stdout.starts_with(b"%PDF-") {
        return Err(io::Error::other(format!(
            "Check {source} in Linje Layout. {}",
            String::from_utf8_lossy(&result.stderr)
        )));
    }
    Ok(result.stdout)
}
