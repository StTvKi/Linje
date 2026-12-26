// The batch runner owns no editor, recovery state or open document. A job
// receives one saved file at a time and returns a small receipt for the UI.
use crate::locale::{pick as tr, tr_format};
use crate::{
    document::{
        AutomaticValue, ContentsDepth, Document, DocumentStyle, MarginFields, PaperSize, Settings,
    },
    file_io::{self, Revision},
    markdown,
    paper::Paper,
};
use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use crate::native::MARKDOWN_EXTENSIONS as EXTENSIONS;

#[derive(Clone, Default, PartialEq)]
pub enum Edit<T> {
    #[default]
    Keep,
    Set(T),
    Clear,
}

#[derive(Clone, Default)]
pub struct Overrides {
    pub style: Option<DocumentStyle>,
    pub paper: Option<PaperSize>,
    pub landscape: Option<bool>,
    pub headings: Option<bool>,
    pub contents: Option<bool>,
    pub contents_depth: Option<ContentsDepth>,
    pub separate: Option<bool>,
    pub title: Option<bool>,
    pub header: Edit<MarginFields>,
    pub footer: Edit<MarginFields>,
    pub pages: Option<bool>,
    pub measures: [Edit<f64>; 7],
}

pub fn measures() -> [(&'static str, f64, f64, &'static str); 7] {
    [
        (tr("Top margin", "Toppmarg"), 24., 134., " pt"),
        (tr("Bottom margin", "Bunnmarg"), 24., 134., " pt"),
        (tr("Left margin", "Venstre marg"), 24., 134., " pt"),
        (tr("Right margin", "Høyre marg"), 24., 134., " pt"),
        (tr("Body text", "Brødtekst"), 8., 28., " pt"),
        (tr("Line spacing", "Linjeavstand"), 105., 220., " %"),
        (tr("Paragraph spacing", "Avsnittsavstand"), 0., 32., " pt"),
    ]
}

impl Overrides {
    pub fn apply(&self, s: &mut Settings) {
        if let Some(style) = self.style {
            s.document_style = Some(style)
        }
        if let Some(depth) = self.contents_depth {
            s.contents_depth = depth;
        }
        let layout = &mut s.layout;
        if let Some(paper) = self.paper {
            layout.paper = paper
        }
        for (v, to) in [
            (self.landscape, &mut layout.landscape),
            (self.headings, &mut s.numbered_headings),
            (self.contents, &mut s.contents),
            (self.separate, &mut s.contents_own_page),
            (self.title, &mut s.title_page.enabled),
        ] {
            if let Some(value) = v {
                *to = value
            }
        }
        for (edit, to) in [(&self.header, &mut s.header), (&self.footer, &mut s.footer)] {
            match edit {
                Edit::Set(fields) => to.clone_from(fields),
                Edit::Clear => *to = MarginFields::default(),
                Edit::Keep => {}
            }
        }
        if let Some(show) = self.pages {
            set_page_numbers(s, show)
        }
        let layout = &mut s.layout;
        for (edit, to) in self.measures.iter().zip([
            &mut layout.top,
            &mut layout.bottom,
            &mut layout.left,
            &mut layout.right,
            &mut layout.body_size,
            &mut layout.leading_percent,
            &mut layout.paragraph_gap,
        ]) {
            match edit {
                Edit::Set(value) => *to = Some(*value),
                Edit::Clear => *to = None,
                Edit::Keep => {}
            }
        }
    }

    pub fn validate(&self) -> io::Result<()> {
        for edit in [&self.header, &self.footer] {
            if let Edit::Set(fields) = edit
                && [&fields.left, &fields.center, &fields.right]
                    .iter()
                    .all(|s| s.trim().is_empty())
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    tr(
                        "Enter text or select Remove for the empty header or footer.",
                        "Skriv tekst eller velg Fjern for tom topp- eller bunntekst.",
                    ),
                ));
            }
        }
        for (edit, (_, min, max, _)) in self.measures.iter().zip(measures()) {
            if let Edit::Set(v) = edit
                && !(min..=max).contains(v)
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    tr(
                        "Check the layout measurements.",
                        "Kontroller målene for sideoppsettet.",
                    ),
                ));
            }
        }
        Ok(())
    }

    pub fn summary(&self) -> Vec<String> {
        let mut entries = Vec::new();
        if let Some(style) = self.style {
            entries.push(tr_format!("Style · {}", "Stil · {}", style.label()))
        }
        if let Some(paper) = self.paper {
            entries.push(tr_format!("Paper · {}", "Papir · {}", paper.label()))
        }
        if let Some(horizontal) = self.landscape {
            entries.push(
                if horizontal {
                    tr("Landscape", "Liggende")
                } else {
                    tr("Portrait", "Stående")
                }
                .into(),
            )
        }
        for (value, name) in [
            (
                self.headings,
                tr("Number headings", "Nummerer overskrifter"),
            ),
            (
                self.contents,
                tr("Table of contents", "Innholdsfortegnelse"),
            ),
            (
                self.separate,
                tr(
                    "Contents on separate page",
                    "Innholdsfortegnelse på egen side",
                ),
            ),
            (self.title, tr("Title page", "Tittelside")),
        ] {
            if let Some(on) = value {
                entries.push(format!(
                    "{name} · {}",
                    if on { tr("On", "På") } else { tr("Off", "Av") }
                ))
            }
        }
        if let Some(depth) = self.contents_depth {
            entries.push(tr_format!(
                "Contents through {}",
                "Innhold til og med {}",
                depth.label()
            ));
        }
        for (edit, name) in [
            (&self.header, tr("header", "topptekst")),
            (&self.footer, tr("footer", "bunntekst")),
        ] {
            match edit {
                Edit::Keep => {}
                Edit::Clear => entries.push(tr_format!("Remove {name}", "Fjern {name}")),
                Edit::Set(fields) => {
                    let positions = [
                        (tr("Left", "Venstre"), &fields.left),
                        (tr("Center", "Midtstilt"), &fields.center),
                        (tr("Right", "Høyre"), &fields.right),
                    ]
                    .into_iter()
                    .filter(|(_, s)| !s.is_empty())
                    .map(|(pos, v)| format!("{pos} “{v}”"))
                    .collect::<Vec<_>>();
                    entries.push(tr_format!(
                        "Replace {name} · {}",
                        "Erstatt {name} · {}",
                        positions.join(", ")
                    ));
                    let pages = match (fields.show_on_title_page, fields.show_on_contents) {
                        (true, true) => tr(
                            "including the title page and contents",
                            "med tittelside og innholdsfortegnelse",
                        ),
                        (true, false) => tr(
                            "including the title page, excluding contents",
                            "med tittelside, uten innholdsfortegnelse",
                        ),
                        (false, true) => tr(
                            "including contents, excluding the title page",
                            "med innholdsfortegnelse, uten tittelside",
                        ),
                        (false, false) => tr(
                            "excluding the title page and contents",
                            "uten tittelside og innholdsfortegnelse",
                        ),
                    };
                    entries.push(tr_format!(
                        "Apply {name} to document pages, {pages}.",
                        "Bruk {name} på dokumentsidene, {pages}."
                    ));
                }
            }
        }
        if let Some(show) = self.pages {
            entries.push(
                if show {
                    tr("Add missing page numbers", "Legg til manglende sidetall")
                } else {
                    tr("Remove page numbers", "Fjern sidetall")
                }
                .into(),
            )
        }
        for (edit, (label, _, _, unit)) in self.measures.iter().zip(measures()) {
            match edit {
                Edit::Keep => {}
                Edit::Set(v) => entries.push(format!("{label} · {v}{unit}")),
                Edit::Clear => entries.push(tr_format!(
                    "{label} · Style default",
                    "{label} · Stilstandard"
                )),
            }
        }
        entries
    }
}

// Page numbers are embedded fields, not an independent stored setting.
// Match evaluate_field's escaped braces without expanding dates or filenames.
fn set_page_numbers(settings: &mut Settings, show: bool) {
    let token = AutomaticValue::Page.token();
    let mut present = false;
    for field in settings
        .header
        .values_mut()
        .into_iter()
        .chain(settings.footer.values_mut())
    {
        let mut rest = field.as_str();
        let mut without = String::new();
        while let Some((before, tail)) = rest.split_once('{') {
            without.push_str(before);
            if let Some(next) = tail.strip_prefix('{') {
                without.push_str("{{");
                rest = next;
            } else if let Some(next) = tail.strip_prefix(&token[1..]) {
                present = true;
                rest = next;
            } else {
                without.push('{');
                rest = tail;
            }
        }
        if !show {
            without.push_str(rest);
            *field = without;
        }
    }
    if show && !present {
        let field = &mut settings.footer.right;
        if !field.is_empty() && !field.ends_with(char::is_whitespace) {
            field.push(' ')
        }
        field.push_str(token);
    }
}

#[derive(Clone)]
pub struct Active {
    path: PathBuf,
    revision: Option<Revision>,
    dirty: bool,
}
impl Active {
    pub fn from_document(document: &Document) -> Option<Self> {
        Some(Self {
            path: document.path.clone()?,
            revision: document.original_revision().cloned(),
            dirty: document.dirty(),
        })
    }
    fn matches(&self, path: &Path, rev: &Revision) -> bool {
        self.path == path
            || self.revision.as_ref().is_some_and(|v| v.same_file(rev))
            || file_io::revision(&self.path).is_ok_and(|v| v.same_file(rev))
    }
}

// File identity and timestamps are checked again by write_checked. Also
// detect same-length edits on volumes with coarse timestamp resolution,
// without retaining the text of every reviewed document in memory.
#[derive(Clone, PartialEq)]
pub struct Snapshot {
    revision: Revision,
    fingerprint: u64,
}

impl Snapshot {
    fn new(revision: Revision, text: &str) -> Self {
        let mut hash = DefaultHasher::new();
        text.hash(&mut hash);
        Self {
            revision,
            fingerprint: hash.finish(),
        }
    }
}

#[derive(Clone)]
pub struct Receipt {
    pub backup: PathBuf,
    saved: Snapshot,
    original: Snapshot,
}

#[derive(Clone)]
pub enum Status {
    Pending,
    Ready(Snapshot),
    Skipped(String),
    Failed(String),
    Exported(PathBuf, String),
    Updated(Receipt),
    Restored,
    Cancelled,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Task {
    Review,
    Update,
    Export,
    Restore,
}

pub struct Run {
    pub task: Task,
    pub profile: ark_desktop::pdf::Profile,
    pub changes: Overrides,
    pub active: Option<Active>,
    pub folder: Option<PathBuf>,
    pub date: String,
    pub language: Option<&'static str>,
}

fn cancelled(stop: &AtomicBool) -> bool {
    stop.load(Ordering::Acquire)
}

impl Run {
    #[cfg(test)]
    fn process(&self, path: &Path, status: &Status, stop: &AtomicBool) -> io::Result<Status> {
        self.process_with_review(path, status, stop, |_| panic!("unexpected print review"))
    }

    pub fn process_with_review(
        &self,
        path: &Path,
        status: &Status,
        stop: &AtomicBool,
        review: impl FnOnce(String) -> bool,
    ) -> io::Result<Status> {
        if cancelled(stop) {
            return Ok(Status::Cancelled);
        }
        if !path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| EXTENSIONS.iter().any(|v| v.eq_ignore_ascii_case(ext)))
        {
            return Ok(Status::Skipped(
                tr("Choose a Markdown file.", "Velg en Markdown-fil.").into(),
            ));
        }
        let revision = file_io::revision(path)?;
        if let Some(active) = &self.active
            && active.matches(path, &revision)
        {
            if self.task != Task::Export {
                return Ok(Status::Skipped(
                    tr(
                        "Open in Linje Writer. Close it before updating.",
                        "Åpen i Linje Writer. Lukk filen før oppdatering.",
                    )
                    .into(),
                ));
            }
            if active.dirty || active.revision.as_ref() != Some(&revision) {
                return Ok(Status::Skipped(
                    tr("Open document has pending changes. Save or reload it first.", "Åpent dokument har ulagrede endringer. Lagre eller last det inn på nytt først.").into(),
                ));
            }
        }
        if self.task == Task::Restore {
            let Status::Updated(receipt) = status else {
                return Err(file_io::changed());
            };
            if receipt.saved.revision != revision {
                return Err(file_io::changed());
            }
            let (current, source_revision) = file_io::read(path)?;
            if receipt.saved != Snapshot::new(source_revision, &current) {
                return Err(file_io::changed());
            }
            let (original, backup_revision) = file_io::read(&receipt.backup)?;
            if receipt.original != Snapshot::new(backup_revision, &original) {
                return Err(io::Error::other(tr(
                    "Backup has changed. Restore manually after review.",
                    "Sikkerhetskopien er endret. Kontroller den før manuell gjenoppretting.",
                )));
            }
            if cancelled(stop) {
                return Ok(Status::Cancelled);
            }
            file_io::write_checked(path, original.as_bytes(), Some(&revision))?;
            return Ok(Status::Restored);
        }
        self.changes.validate()?;
        if self.task == Task::Export {
            return self.export(path, &revision, stop, review);
        }
        let (original, current) = file_io::read(path)?;
        if current != revision {
            return Err(file_io::changed());
        }
        let snapshot = Snapshot::new(current, &original);
        if self.task == Task::Update
            && !matches!(status, Status::Ready(reviewed) if reviewed == &snapshot)
        {
            return Err(file_io::changed());
        }
        let Some(updated) = Document::settings_update(&original, |s| self.changes.apply(s))? else {
            return Ok(Status::Skipped(
                tr("Already matches", "Stemmer allerede").into(),
            ));
        };
        if self.changes.paper.is_some()
            || self.changes.landscape.is_some()
            || self.changes.title == Some(true)
        {
            let doc = Document::from_markdown(&updated);
            for pdf in doc.settings.active_covers(&doc.text) {
                pdf.validate(Some(path), &doc.settings.layout)?;
            }
        }
        if self.task == Task::Review {
            fs::OpenOptions::new().write(true).open(path)?;
            return Ok(Status::Ready(snapshot));
        }
        if cancelled(stop) {
            return Ok(Status::Cancelled);
        }
        // No source is published unless its complete original already exists
        // as a separate, synced, non-overwriting file.
        let mut backup = path.as_os_str().to_owned();
        backup.push(".bak");
        let (backup, backup_revision) = write_new(Path::new(&backup), original.as_bytes(), stop)?;
        if cancelled(stop) {
            return Ok(Status::Cancelled);
        }
        if file_io::revision(&backup)? != backup_revision {
            return Err(io::Error::other(tr(
                "Backup changed before update. Source left untouched.",
                "Sikkerhetskopien ble endret før oppdatering. Originalen er urørt.",
            )));
        }
        let saved =
            file_io::write_checked(path, updated.as_bytes(), Some(&revision)).map_err(|e| {
                io::Error::other(tr_format!(
                    "{e} Original saved at {}",
                    "{e} Originalen er lagret i {}",
                    backup.display()
                ))
            })?;
        Ok(Status::Updated(Receipt {
            backup,
            saved: Snapshot::new(saved, &updated),
            original: Snapshot::new(backup_revision, &original),
        }))
    }

    fn export(
        &self,
        path: &Path,
        revision: &Revision,
        stop: &AtomicBool,
        review: impl FnOnce(String) -> bool,
    ) -> io::Result<Status> {
        let mut doc = Document::load(path.to_owned())?;
        if doc.original_revision() != Some(revision) {
            return Err(file_io::changed());
        }
        self.changes.apply(&mut doc.settings);
        let blocks = markdown::parse(&doc.text, doc.path.as_deref());
        if let Some(error) = blocks.iter().find_map(|b| b.calculation_error.as_ref()) {
            return Ok(Status::Skipped(tr_format!(
                "Calculation error · {error}",
                "Beregningsfeil · {error}"
            )));
        }
        let mut issues = ark_desktop::export::issues(&doc, &blocks, None);
        if cancelled(stop) {
            return Ok(Status::Cancelled);
        }
        let paper = Paper::compose(&doc, &blocks, &self.date, None, self.language);
        if cancelled(stop) {
            return Ok(Status::Cancelled);
        }
        let ark_desktop::pdf::Output { bytes, preflight } =
            paper.prepare_pdf(self.profile.clone())?;
        if !cancelled(stop)
            && let Some(report) = preflight
            && !review(report)
            && !cancelled(stop)
        {
            return Ok(Status::Skipped(
                tr("Skipped at preflight", "Hoppet over i trykkontrollen").into(),
            ));
        }
        if cancelled(stop) {
            return Ok(Status::Cancelled);
        }
        if file_io::revision(path)? != *revision {
            return Err(file_io::changed());
        }
        let target = self
            .folder
            .as_ref()
            .map_or_else(
                || path.to_owned(),
                |folder| folder.join(path.file_name().unwrap()),
            )
            .with_extension("pdf");
        let (pdf, _) = write_new(&target, &bytes, stop)?;
        ark_desktop::export::margins(&paper, &mut issues);
        Ok(Status::Exported(
            pdf,
            issues.into_iter().collect::<Vec<_>>().join(" · "),
        ))
    }
}

// Reserve by publishing with create-only semantics, even after a concurrent
// writer creates the name between the directory check and publication.
fn write_new(path: &Path, bytes: &[u8], stop: &AtomicBool) -> io::Result<(PathBuf, Revision)> {
    for number in 1..=10000 {
        if cancelled(stop) {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                tr("Cancelled", "Avbrutt"),
            ));
        }
        let mut candidate = path.to_owned();
        if number > 1 {
            let mut name = path.file_stem().unwrap().to_owned();
            name.push(format!(" {number}."));
            name.push(path.extension().unwrap());
            candidate.set_file_name(name);
        }
        match candidate.symlink_metadata() {
            Ok(_) => continue,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        match file_io::write_checked(&candidate, bytes, None) {
            Ok(rev) => return Ok((candidate, rev)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && e.raw_os_error().is_some() => {
                continue;
            }
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other(tr(
        "No available filename in this folder.",
        "Ingen ledige filnavn i denne mappen.",
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);
    impl Folder {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("linje-batch-{}-{name}", std::process::id()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn job(task: Task) -> Run {
        Run {
            task,
            changes: Overrides::default(),
            folder: None,
            active: None,
            date: "14 December".into(),
            profile: Default::default(),
            language: None,
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn print_review_checks_the_source_again_and_can_skip_without_writing() {
        let folder = Folder::new("preflight");
        let path = folder.0.join("År.md");
        fs::write(&path, "# Test\n\n![Logo](figure.png)").unwrap();
        fs::write(folder.0.join("figure.png"), crate::APP_ICON).unwrap();
        let mut run = job(Task::Export);
        run.profile = ark_desktop::pdf::Profile::PdfX4(
            ark_desktop::pdf::Press::load(Path::new(
                "/System/Library/ColorSync/Profiles/Generic CMYK Profile.icc",
            ))
            .unwrap(),
        );
        let stop = AtomicBool::new(false);
        let result = run.process_with_review(&path, &Status::Pending, &stop, |message| {
            assert!(
                message.contains("Generic CMYK Profile") && message.contains("ppi"),
                "{message}"
            );
            false
        });
        assert!(matches!(result.unwrap(), Status::Skipped(_)));
        assert!(!path.with_extension("pdf").exists());
        assert!(
            run.process_with_review(&path, &Status::Pending, &stop, |_| {
                fs::write(&path, "# Revised").unwrap();
                true
            })
            .is_err()
        );
        assert!(!path.with_extension("pdf").exists());
        assert!(matches!(
            run.process_with_review(&path, &Status::Pending, &stop, |_| true)
                .unwrap(),
            Status::Exported(..)
        ));
    }

    #[test]
    fn every_style_exports_in_its_own_context_with_collision_safe_names() {
        let folder = Folder::new("pdf");
        let mut run = job(Task::Export);
        let stop = AtomicBool::new(false);
        let existing = folder.0.join("Estimate.pdf");
        fs::write(&existing, "original").unwrap();
        for (index, style) in DocumentStyle::ALL.into_iter().enumerate() {
            let sub = folder.0.join(style.label());
            fs::create_dir(&sub).unwrap();
            fs::write(sub.join("figure.png"), crate::APP_ICON).unwrap();
            let path = sub.join("Estimate.md");
            let mut settings = Settings {
                document_style: Some(style),
                ..Settings::default()
            };
            settings.header.left = format!("Report {} {{filename}}", index + 1);
            let mut doc=Document::from_template(settings,"# Budget\n\nCost[^a]\n\n| Units | Total |\n| --- | --- |\n| 32 | =A1*30 |\n\n![Logo](figure.png)\n\n[^a]: Source note\n".into());
            doc.save(path.clone()).unwrap();
            let original = fs::read(&path).unwrap();
            run.folder = Some(folder.0.clone());
            run.profile = ark_desktop::pdf::Profile::for_archive(index % 2 == 1);
            run.changes = Overrides::default();
            let Status::Exported(target, warnings) =
                run.process(&path, &Status::Pending, &stop).unwrap()
            else {
                panic!("Expected a PDF")
            };
            assert!(warnings.is_empty(), "{warnings}");
            assert_eq!(target, folder.0.join(format!("Estimate {}.pdf", index + 2)));
            let bytes = fs::read(target).unwrap();
            assert_eq!(
                bytes
                    .windows(b"/GTS_PDFA1".len())
                    .any(|s| s == b"/GTS_PDFA1"),
                index % 2 == 1
            );
            let text = crate::native::pdf_page_text(&bytes, 0);
            assert!(
                text.contains(&format!("Report {}", index + 1))
                    && text.contains("Estimate.md")
                    && text.contains("960")
                    && text.contains("Source note"),
                "{style:?} {text}"
            );
            assert!(
                bytes.windows(6).any(|v| v == b"/Image"),
                "Missing local image for {style:?}"
            );
            run.folder = None;
            run.changes.header = Edit::Set(MarginFields {
                left: "Temporary".into(),
                ..Default::default()
            });
            run.changes.style = Some(DocumentStyle::Corporate);
            let Status::Exported(target, warnings) =
                run.process(&path, &Status::Pending, &stop).unwrap()
            else {
                panic!("Expected a PDF")
            };
            assert!(warnings.is_empty(), "{warnings}");
            assert_eq!(target, path.with_extension("pdf"));
            assert!(
                crate::native::pdf_page_text(&fs::read(target).unwrap(), 0).contains("Temporary")
            );
            assert_eq!(fs::read(path).unwrap(), original);
        }
        assert_eq!(fs::read(existing).unwrap(), b"original");
    }

    #[test]
    fn selective_updates_and_restore_preserve_source_and_unknown_settings() {
        let folder = Folder::new("update");
        let path = folder.0.join("År.markdown");
        let stop = AtomicBool::new(false);
        let body = "# Økonomi\r\n\r\n| Pris | Verdi |\r\n|---|---|\r\n| 5 | =A1*2 |\r\n\r\n[link](./other.md)  \r\n![ø](../photo.png)";
        let original = format!(
            "\u{feff}<!-- linje:document\r\n{}\r\n-->\r\n\r\n{body}",
            r#"{"header":{"left":"Before"},"footer":{"center":"Old"},"document_style":"literary","layout":{"top":72.0,"right":80,"custom":42},"future":true,"proofing_language":"nb"}"#
        );
        fs::write(&path, &original).unwrap();
        let previous = folder.0.join("År.markdown.bak");
        fs::write(&previous, "older").unwrap();
        let mut run = job(Task::Review);
        assert!(matches!(
            run.process(&path, &Status::Pending, &stop).unwrap(),
            Status::Skipped(_)
        ));
        run.changes.header = Edit::Set(MarginFields {
            left: "New".into(),
            ..Default::default()
        });
        run.changes.footer = Edit::Clear;
        run.changes.measures[0] = Edit::Clear;
        run.changes.measures[4] = Edit::Set(12.5);
        run.changes.headings = Some(true);
        let ready = run.process(&path, &Status::Pending, &stop).unwrap();
        assert!(matches!(ready, Status::Ready(_)));
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        run.task = Task::Update;
        let updated = run.process(&path, &ready, &stop).unwrap();
        let Status::Updated(receipt) = &updated else {
            panic!("Expected update")
        };
        assert_eq!(fs::read_to_string(&previous).unwrap(), "older");
        assert_eq!(fs::read_to_string(&receipt.backup).unwrap(), original);
        let bytes = fs::read_to_string(&path).unwrap();
        assert!(bytes.starts_with("\u{feff}<!-- linje:document\r\n") && bytes.ends_with(body));
        for retained in [
            r#""custom":42"#,
            r#""future":true"#,
            r#""proofing_language":"nb""#,
        ] {
            assert!(bytes.contains(retained));
        }
        let settings = Document::load(path.clone()).unwrap().settings;
        assert_eq!(settings.style_id(), DocumentStyle::Literary);
        assert_eq!(settings.layout.body_size, Some(12.5));
        assert_eq!(settings.layout.right, Some(80.));
        assert_eq!(settings.layout.top, None);
        assert_eq!(settings.header.left, "New");
        assert_eq!(settings.footer, MarginFields::default());
        assert!(settings.numbered_headings);
        run.task = Task::Restore;
        assert!(matches!(
            run.process(&path, &updated, &stop).unwrap(),
            Status::Restored
        ));
        assert_eq!(fs::read_to_string(path).unwrap(), original);
    }

    #[test]
    fn active_files_late_edits_and_cancel_are_protected() {
        let folder = Folder::new("conflict");
        let path = folder.0.join("report.md");
        let alias = folder.0.join("alias.md");
        fs::write(&path, "First").unwrap();
        fs::hard_link(&path, &alias).unwrap();
        let mut doc = Document::load(path.clone()).unwrap();
        doc.text.push_str(" unsaved");
        let stop = AtomicBool::new(false);
        let mut run = job(Task::Review);
        run.changes.contents = Some(true);
        run.active = Active::from_document(&doc);
        for target in [&path, &alias] {
            for task in [Task::Review, Task::Update, Task::Export] {
                run.task = task;
                assert!(matches!(
                    run.process(target, &Status::Pending, &stop).unwrap(),
                    Status::Skipped(_)
                ));
            }
        }
        assert_eq!(doc.text, "First unsaved");
        assert!(!doc.external_change().unwrap());
        run.task = Task::Review;
        run.active = None;
        let ready = run.process(&path, &Status::Pending, &stop).unwrap();
        run.task = Task::Update;
        assert!(matches!(
            run.process(&path, &ready, &AtomicBool::new(true)).unwrap(),
            Status::Cancelled
        ));
        assert!(!folder.0.join("report.md.bak").exists());
        fs::write(&path, "Other author").unwrap();
        assert!(run.process(&path, &ready, &stop).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "Other author");
        run.task = Task::Review;
        let ready = run.process(&path, &Status::Pending, &stop).unwrap();
        run.task = Task::Update;
        let updated = run.process(&path, &ready, &stop).unwrap();
        let Status::Updated(receipt) = &updated else {
            panic!("Expected update")
        };
        run.task = Task::Restore;
        fs::write(&receipt.backup, "Tampered").unwrap();
        assert!(run.process(&path, &updated, &stop).is_err());
        assert!(Document::load(path.clone()).unwrap().settings.contents);
        fs::write(&path, "Later").unwrap();
        assert!(run.process(&path, &updated, &stop).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "Later");
    }

    #[test]
    fn page_fields_are_independent_of_literal_braces_and_other_text() {
        let mut settings = Settings::default();
        settings.header.center = "{{page} and {date} {page}".into();
        settings.footer.right = "Report {page}".into();
        set_page_numbers(&mut settings, false);
        assert_eq!(settings.header.center, "{{page} and {date} ");
        assert_eq!(settings.footer.right, "Report ");
        for _ in 0..2 {
            set_page_numbers(&mut settings, true);
        }
        assert_eq!(settings.footer.right, "Report {page}");
        let changes = Overrides {
            header: Edit::Clear,
            footer: Edit::Set(MarginFields {
                left: "Private".into(),
                ..Default::default()
            }),
            pages: Some(true),
            ..Default::default()
        };
        changes.apply(&mut settings);
        assert_eq!(settings.header, MarginFields::default());
        assert_eq!(settings.footer.left, "Private");
        assert_eq!(settings.footer.right, "{page}");
    }

    #[test]
    fn invalid_input_and_unavailable_destinations_never_replace_the_source() {
        let folder = Folder::new("errors");
        let path = folder.0.join("test.md");
        let stop = AtomicBool::new(false);
        let mut run = job(Task::Review);
        run.changes.paper = Some(PaperSize::Letter);
        for text in [
            "<!-- linje:document\n{broken}\n-->\n\nText",
            "bad\0data",
            "<!-- linje:document\n{\"layout\":false}\n-->\n\nText",
        ] {
            fs::write(&path, text).unwrap();
            assert!(run.process(&path, &Status::Pending, &stop).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), text);
        }
        run.task = Task::Export;
        fs::write(&path, "| Totals |\n| --- |\n| =1/0 |").unwrap();
        assert!(
            matches!(run.process(&path,&Status::Pending,&stop).unwrap(),Status::Skipped(reason) if reason.contains("Calculation"))
        );
        fs::write(&path, "Original").unwrap();
        run.folder = Some(path.clone());
        assert!(run.process(&path, &Status::Pending, &stop).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "Original");
    }
}
