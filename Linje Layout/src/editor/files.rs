//! Linje Layout document I/O and file conflicts. Manual saves, Auto Save and
//! confirmed replacements all validate layout and use the reviewed revision.
use super::*;
use ark_desktop::native::{ExternalChoice, Product, SaveTarget};

impl Document {
    pub(super) fn read(path: PathBuf) -> io::Result<Self> {
        let (saved, rev) = file_io::read(&path)?;
        let crlf = saved.contains("\r\n");
        let saved = saved.replace("\r\n", "\n").replace('\r', "\n");
        Ok(Self {
            path: Some(path),
            revision: Some(rev),
            crlf,
            text: saved.clone(),
            saved,
            ..Default::default()
        })
    }
    fn choose(&self, pdf: bool) -> Option<PathBuf> {
        let name = format!("{}.{}", self.name(), if pdf { "pdf" } else { "layout" });
        let kind = if pdf {
            native::SaveKind::Pdf
        } else {
            native::SaveKind::Document
        };
        native::save_panel_in(&name, kind, self.path.as_deref().and_then(Path::parent))
    }
    pub(super) fn save(&mut self, as_copy: bool) -> io::Result<bool> {
        let target = if as_copy || self.path.is_none() {
            self.choose(false)
        } else {
            self.path.clone()
        };
        let Some(path) = target else { return Ok(false) };
        self.write_source(path)?;
        Ok(true)
    }
    fn write_source(&mut self, path: PathBuf) -> io::Result<()> {
        let current = if self
            .path
            .as_deref()
            .is_some_and(|p| file_io::same_path(p, &path))
        {
            let found = file_io::revision(&path)?;
            if !self
                .revision
                .as_ref()
                .is_some_and(|saved| saved.matches_saved(&found))
            {
                return Err(file_io::changed());
            }
            Some(found)
        } else {
            file_io::destination(&path)?
        };
        self.commit_source(SaveTarget {
            path,
            expected: current,
        })
    }
    fn commit_source(&mut self, target: SaveTarget) -> io::Result<()> {
        let SaveTarget { path, expected } = target;
        if expected.is_some()
            && let Some(issue) = Paper::layout_at(&self.text, Some(&path), None)
                .issues
                .first()
        {
            return Err(io::Error::other(ark_desktop::tr_format!(
                "Cannot replace an existing document while there are layout errors. Use Save As with a new filename to keep this draft.\n{issue}",
                "Kan ikke erstatte et dokument med feil i oppsettet. Bruk Lagre som med et nytt filnavn for å beholde utkastet.\n{issue}"
            )));
        }
        let crlf = self.crlf.then(|| self.text.replace('\n', "\r\n"));
        let source = crlf.as_deref().unwrap_or(&self.text);
        let rev = file_io::write_checked(&path, source.as_bytes(), expected.as_ref())?;
        self.recovered = false;
        self.original = None;
        self.revision = Some(rev);
        self.saved.clone_from(&self.text);
        self.path = Some(path);
        Ok(())
    }
    pub(super) fn write_pdf(
        &self,
        target: &SaveTarget,
        render: impl FnOnce() -> io::Result<Vec<u8>>,
    ) -> io::Result<file_io::Revision> {
        let protected = self
            .path
            .as_deref()
            .into_iter()
            .chain(self.original.as_deref());
        target.write_export("pdf", protected, render)
    }

    pub(super) fn export(
        &self,
        paper: &Paper,
        profile: ark_desktop::pdf::Profile,
    ) -> io::Result<()> {
        let Some(path) = self.choose(true) else {
            return Ok(());
        };
        let target = SaveTarget::inspect(path)?;
        let pdf = paper.prepare_pdf(&self.name(), profile)?;
        if pdf.confirm() {
            self.write_pdf(&target, || Ok(pdf.bytes))?;
        }
        Ok(())
    }
}

impl ark_desktop::autosave::Source for Document {
    fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
    fn dirty(&self) -> bool {
        self.dirty()
    }
    fn save_original(&mut self) -> io::Result<()> {
        if self.pending_property {
            return Err(io::Error::other(tr(
                "Finish the property before saving automatically.",
                "Fullfør egenskapen før automatisk lagring.",
            )));
        }
        let path = self.path.clone().ok_or_else(file_io::changed)?;
        self.write_source(path)
    }
}

impl Editor {
    pub(super) fn resolve_file_change(&mut self, ctx: &Context) -> io::Result<()> {
        self.begin_panel(ctx);
        self.saves.checkpoint(ctx, true, &self.doc);
        let Some(path) = self.doc.path.as_deref() else {
            return Ok(());
        };
        let choice = ark_desktop::native::confirm_file_change_with(
            Product::Folio,
            path,
            self.doc.revision.as_ref(),
            self.doc.dirty(),
            &self.doc.text,
            || {
                native::save_panel_in(
                    &format!("{} copy.layout", self.doc.name()),
                    native::SaveKind::Document,
                    path.parent(),
                )
                .map(SaveTarget::inspect)
                .transpose()
            },
        )?;
        self.apply_file_choice(ctx, choice)
    }

    pub(super) fn apply_file_choice(
        &mut self,
        ctx: &Context,
        choice: ExternalChoice,
    ) -> io::Result<()> {
        let Some(path) = self.doc.path.clone() else {
            return Ok(());
        };
        let target = match choice {
            ExternalChoice::Cancel => return Ok(()),
            ExternalChoice::Reload(expected) => {
                let doc = Document::read(path)?;
                if doc.revision.as_ref() != Some(&expected) {
                    return Err(file_io::changed());
                }
                self.replace(ctx, doc);
                return Ok(());
            }
            ExternalChoice::Relink(new) => {
                let current = file_io::revision(&new)?;
                if !self
                    .doc
                    .revision
                    .as_ref()
                    .is_some_and(|old| old.matches_saved(&current))
                {
                    return Err(file_io::changed());
                }
                self.doc.path = Some(new);
                self.doc.revision = Some(current);
                self.watch.reset();
                self.refresh(ctx);
                self.saves.checkpoint(ctx, true, &self.doc);
                return Ok(());
            }
            ExternalChoice::Copy(target) => target,
            ExternalChoice::Overwrite(expected) => SaveTarget {
                path,
                expected: Some(expected),
            },
        };
        if let Err(error) = self.doc.commit_source(target) {
            self.saves.failed(&error);
            return Err(error);
        }
        self.saves.saved();
        self.watch.reset();
        self.refresh(ctx);
        Ok(())
    }

    pub(super) fn save_document(&mut self, as_copy: bool) -> io::Result<bool> {
        match self.doc.save(as_copy) {
            Ok(true) => {
                self.recent.remember(self.doc.path.as_deref());
                self.saves.saved();
                self.watch.reset();
                Ok(true)
            }
            Ok(false) => Ok(false),
            Err(error) => {
                self.saves.failed(&error);
                Err(error)
            }
        }
    }
}

#[test]
fn saving_after_touch_still_rejects_external_edits() {
    use std::fs;
    let path = std::env::temp_dir().join(format!("Linje Layout blå {}.layout", std::process::id()));
    file_io::write_checked(&path, b"Original", None).unwrap();
    let mut doc = Document::read(path.clone()).unwrap();
    fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(500))
        .unwrap();
    doc.text = "New".into();
    doc.save(false).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "New");
    fs::write(&path, "Old").unwrap();
    doc.text = "Next".into();
    assert!(doc.save(false).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "Old");
    fs::remove_file(path).unwrap();
}
