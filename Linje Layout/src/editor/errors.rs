use super::*;
pub(super) use ark_desktop::diagnostics::Panel;
use ark_desktop::diagnostics::{self, Kind, Row};

fn rows(issues: &[source::Issue]) -> Vec<Row<'_>> {
    issues
        .iter()
        .map(|issue| Row {
            line: Some(issue.line),
            message: &issue.message,
        })
        .collect()
}

fn write_report(doc: &Document, path: &Path, text: &str) -> io::Result<()> {
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("txt"))
        || doc
            .path
            .iter()
            .chain(&doc.original)
            .any(|src| file_io::same_path(src, path))
    {
        return Err(io::Error::other(tr(
            "Choose a separate .txt file for the error report.",
            "Velg en egen .txt-fil for feilrapporten.",
        )));
    }
    let expected = file_io::destination(path)?;
    file_io::write_checked(path, text.as_bytes(), expected.as_ref())?;
    Ok(())
}

impl Editor {
    pub(super) fn show_errors(&mut self, root: &mut Ui) {
        let ctx = &root.ctx().clone();
        let report = match self.errors.show(
            root,
            Kind::Errors,
            self.generation,
            &self.doc.filename(),
            Some(&rows(&self.paper.issues)),
        ) {
            Some(diagnostics::Action::Jump(index)) => {
                self.pdf_only = false;
                self.jump = Some(self.paper.issues[index].line);
                return;
            }
            Some(diagnostics::Action::Save(report)) => report,
            None => return,
        };
        self.begin_panel(ctx);
        if let Some(path) = native::save_panel_in(
            &ark_desktop::tr_format!("{} - Errors.txt", "{} - Feil.txt", self.doc.name()),
            native::SaveKind::Report,
            self.doc.path.as_deref().and_then(Path::parent),
        ) {
            match write_report(&self.doc, &path, &report) {
                Ok(()) => self
                    .errors
                    .notify(ctx, tr("Report saved", "Rapport lagret")),
                Err(e) => Self::report(Err(e)),
            }
        }
    }
}

#[test]
fn report_preserves_multiple_messages_per_line_and_protects_source_files() {
    use std::fs;
    let dir = std::env::temp_dir().join(format!("folio-errors-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("Åpen.txt");
    fs::write(&path, "Original").unwrap();
    let mut doc = Document::read(path.clone()).unwrap();
    let issues = ["First", "Second"].map(|message| source::Issue {
        line: 5,
        message: message.into(),
    });
    let text = diagnostics::report(&doc.filename(), Kind::Errors, &rows(&issues));
    assert_eq!(
        text,
        "Åpen.txt — 2 errors\n\nLine 5 · First\nLine 5 · Second\n"
    );
    let target = dir.join("Report.txt");
    write_report(&doc, &target, &text).unwrap();
    assert_eq!(fs::read_to_string(target).unwrap(), text);
    assert!(write_report(&doc, &dir.join("Report.layout"), &text).is_err());
    assert!(write_report(&doc, &path, &text).is_err());
    doc.original = doc.path.take();
    assert!(write_report(&doc, &path, &text).is_err());
    assert_eq!(fs::read_to_string(path).unwrap(), "Original");
    fs::remove_dir_all(dir).unwrap();
}
