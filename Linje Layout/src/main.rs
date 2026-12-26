#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod chrome;
mod editor;
use ark_desktop::file_io;
mod markdown;
mod mcp;
mod native;
mod paper;
mod source;

use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

const EXAMPLE: &str = include_str!("../examples/Tour.layout");

fn export(source: &Path, destination: &Path) -> std::io::Result<()> {
    if !destination
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
        || file_io::same_path(source, destination)
    {
        return Err(std::io::Error::other("Choose a separate .pdf destination."));
    }
    let (text, _) = file_io::read(source)?;
    let pdf = paper::Paper::layout_at(&text, Some(source), None).pdf(&title(source))?;
    file_io::write_checked(destination, &pdf, None)?;
    Ok(())
}

fn title(path: &Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let mut first = args.next();
    let screenshot = if first.as_deref() == Some(OsStr::new("--screenshot")) {
        let output = PathBuf::from(args.next().ok_or("Expected screenshot file.")?);
        first = args.next();
        Some(output)
    } else {
        None
    };
    let design = if first.as_deref() == Some(OsStr::new("--design-cover")) {
        first = None;
        Some(editor::cover::Design::parse(&mut args)?)
    } else {
        None
    };
    if first.as_deref() == Some(OsStr::new("--mcp")) {
        mcp::serve()?;
        return Ok(());
    }
    if first.as_deref() == Some(OsStr::new("--ark-pages")) {
        use ark_desktop::mcp::{read, resolve, workspace};
        use std::io::Write;
        let root = workspace()?;
        let source = resolve(
            &root,
            &args
                .next()
                .ok_or("Expected Linje Layout source.")?
                .to_string_lossy(),
            &["layout", "folio"],
        )?;
        let paper = paper::Paper::layout_at(&read(&source)?.0, Some(&source), None);
        if let Some(issue) = paper.issues.first() {
            return Err(issue.to_string().into());
        }
        std::io::stdout()
            .lock()
            .write_all(&paper.pdf(&title(&source))?)?;
        return Ok(());
    }
    if first.as_deref() == Some(OsStr::new("--pdf")) {
        let source = PathBuf::from(args.next().ok_or("Expected source file.")?);
        let destination = PathBuf::from(args.next().ok_or("Expected output file.")?);
        export(&source, &destination)?;
        return Ok(());
    }
    let file = first.map(PathBuf::from);
    let capturing = screenshot.is_some();
    #[cfg(target_os = "macos")]
    let _observer = native::LaunchObserver::install();
    let options = ark_desktop::desktop::native_options(
        include_bytes!("../assets/Linje Layout.png"),
        capturing,
    )?;
    let icon = options.viewport.icon.clone().expect("application icon");
    eframe::run_native(
        "Linje Layout",
        options,
        Box::new(move |cc| {
            ark_desktop::desktop::install_logo(&cc.egui_ctx, &icon);
            let mut editor = editor::Editor::new(&cc.egui_ctx, file, screenshot);
            if let Some(design) = design {
                editor.design(&cc.egui_ctx, design);
            }
            Ok(Box::new(editor))
        }),
    )?;
    Ok(())
}
