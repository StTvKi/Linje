pub(crate) mod labels;
use labels::label;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;
pub const SOURCE_TYPES: &[&str] = &["layout", "folio", "md", "markdown", "txt"];
pub enum SaveKind {
    Cover,
    Document,
    Pdf,
    Report,
    Image(&'static str),
}
macro_rules! commands {
    ($($name:ident),*) => {
        #[derive(Clone,Copy,Debug,PartialEq,Eq)]
        pub enum Action { $($name),* }
        #[cfg(target_os="macos")]
        const ACTIONS: &[Action] = &[$(Action::$name),*];
    };
}
commands!(
    New,
    // AppKit's NSTextFinderAction uses tags 1, 2 and 3.
    Find,
    FindNext,
    FindPrevious,
    Open,
    Example,
    Corporate,
    Editorial,
    Minimal,
    Save,
    SaveAs,
    Export,
    Close,
    Cut,
    Copy,
    Paste,
    Undo,
    Redo,
    SelectAll,
    Format,
    Add,
    Row,
    Layers,
    Columns,
    Divider,
    Source,
    Split,
    Guides,
    Larger,
    Smaller,
    Fit,
    Help,
    Settings,
    Defaults,
    Outline,
    Errors,
    FormatSelection,
    Typography,
    Values,
    About,
    FullScreen,
    Syntax,
    Image,
    ExportArchive,
    ExportPress,
    Shape,
    Geometry,
    Appearance,
    ExportPng,
    ExportJpeg,
    ExportWebp,
    ExportSvg
);

pub fn dispatch_edit(ctx: &eframe::egui::Context, action: Action) {
    use ark_desktop::Action as A;
    ark_desktop::dispatch_edit(
        ctx,
        match action {
            Action::Cut => A::Cut,
            Action::Copy => A::Copy,
            Action::Paste => A::Paste,
            Action::Undo => A::Undo,
            Action::Redo => A::Redo,
            Action::SelectAll => A::SelectAll,
            _ => unreachable!("Expected an editing action"),
        },
    )
}

fn guide(sheet: bool) -> &'static str {
    match (sheet, ark_desktop::locale::bokmal()) {
        (true, true) => include_str!("../SYNTAX-nb.md"),
        (true, false) => include_str!("../SYNTAX.md"),
        (false, true) => include_str!("../GUIDE-nb.md"),
        (false, false) => include_str!("../GUIDE.md"),
    }
}

// The native readers display plain text. Keep the examples verbatim, including
// emphasis markers and headings that are part of the editable Linje Layout source.
fn reference_lines(source: &str, windows: bool) -> impl Iterator<Item = (bool, String)> + '_ {
    let mut code = false;
    source.lines().filter_map(move |line| {
        if matches!(line, "```folio" | "```") {
            code = !code;
            return None;
        }
        if code {
            return Some((true, line.to_owned()));
        }
        let mut text = line.replace("**", "");
        if windows {
            text = text
                .trim_start_matches("# ")
                .trim_start_matches("## ")
                .replace("Option-Command-G", "Ctrl+Shift+H")
                .replace("Shift-Command-", "Ctrl+Shift+")
                .replace("Command-", "Ctrl+");
        }
        Some((false, text))
    })
}

#[cfg(test)]
mod help_tests {
    use super::*;

    #[test]
    fn both_readers_preserve_source_examples_and_show_plain_instructions() {
        for windows in [false, true] {
            for source in [
                include_str!("../GUIDE.md"),
                include_str!("../GUIDE-nb.md"),
                include_str!("../SYNTAX.md"),
                include_str!("../SYNTAX-nb.md"),
            ] {
                let mut examples = String::new();
                for (code, line) in reference_lines(source, windows) {
                    if code {
                        examples.push_str(&line);
                        examples.push('\n');
                    } else {
                        assert!(!line.contains("**"));
                        if windows {
                            assert!(!line.contains("Command-") && !line.starts_with('#'));
                        }
                    }
                }
                let original: String = source
                    .split("```folio\n")
                    .skip(1)
                    .map(|block| block.split_once("```").unwrap().0)
                    .collect();
                assert_eq!(examples, original);
            }
        }
        let guide = include_str!("../GUIDE.md");
        assert!(reference_lines(guide, true).any(|(_, line)| line.contains("Ctrl+Shift+H")));
        assert!(reference_lines(guide, false).any(|(_, line)| line.contains("Option-Command-G")));
    }
}
