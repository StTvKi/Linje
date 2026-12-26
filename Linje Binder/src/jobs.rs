use crate::history::Transaction;
use crate::locale::{pick as tr, tr_format};
use crate::{
    library::{Library, Source},
    publish::{Export, Preview, Release},
    update::{self, Changes, Receipt},
};
use ark_desktop::{native, paper, platform};
use eframe::egui;
use std::{
    io,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

pub enum Work {
    OpenRecent(PathBuf),
    Import(PathBuf),
    Scan {
        root: PathBuf,
        focus: Option<PathBuf>,
        refresh: bool,
    },
    Collect(Vec<PathBuf>, bool),
    Export(Vec<Source>, Option<PathBuf>, Box<Export>),
    Review(Vec<Source>, Changes),
    Update(Vec<Source>, Changes),
    Restore(Vec<Receipt>),
    Publish(
        Vec<Source>,
        PathBuf,
        bool,
        String,
        ark_desktop::pdf::Profile,
    ),
}

pub enum Output {
    BackToExport,
    Unavailable(PathBuf, crate::recent::Problem),
    Library {
        root: PathBuf,
        focus: Option<PathBuf>,
        refresh: bool,
        library: Library,
        import: bool,
    },
    Collected(Library, bool),
    Review(Vec<Source>, Box<Changes>, Vec<String>, usize),
    Report(Report),
}

#[derive(Default)]
pub struct Report {
    pub history: bool,
    pub page: usize,
    pub title: String,
    pub messages: Vec<String>,
    pub backups: Vec<Receipt>,
    pub folder: Option<PathBuf>,
    // Keep the full path in the text report and a direct destination in the UI.
    pub exports: std::collections::BTreeMap<usize, PathBuf>,
    pub refresh: bool,
    pub nothing_written: bool,
}

impl Report {
    fn seal(&mut self, tx: Transaction) {
        self.history = true;
        if let Err(e) = tx.finish() {
            self.messages.insert(
                0,
                tr_format!(
                    "History interrupted. Check the files before retrying. {e}",
                    "Historikk avbrutt. Sjekk filene før nytt forsøk. {e}"
                ),
            );
        }
    }
}
#[derive(Clone, Copy, PartialEq)]
pub enum PdfKind {
    Combined,
    Single,
    Batch,
    Package,
}

pub struct Warning {
    pub preflight: bool,
    pub kind: PdfKind,
    pub name: String,
    pub messages: Vec<String>,
    pub page: usize,
    answer: mpsc::Sender<bool>,
}

enum Event {
    Check(Warning),
    Finished(Box<io::Result<Output>>),
}

pub struct Job {
    pub title: &'static str,
    pub total: usize,
    processed: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    events: mpsc::Receiver<Event>,
    pub warning: Option<Warning>,
}

impl Job {
    #[cfg(test)]
    pub fn start(ctx: &egui::Context, work: Work) -> io::Result<Self> {
        Self::start_checked(ctx, work, 0, None)
    }
    pub fn start_checked(
        ctx: &egui::Context,
        work: Work,
        omitted: usize,
        prepared: Option<Transaction>,
    ) -> io::Result<Self> {
        let transaction = match (&work, prepared) {
            (Work::Restore(items), None) => Some(Transaction::restore(items)?),
            (Work::Update(items, c), None) => Some(Transaction::update(items, c, None)?),
            (_, other) => other,
        };
        let (title, total) = match &work {
            Work::Import(_) | Work::OpenRecent(_) | Work::Collect(..) | Work::Scan { .. } => {
                (tr("Reading Markdown files", "Leser Markdown-filer"), 0)
            }
            Work::Export(items, ..) => (
                tr("Exporting documents", "Eksporterer dokumenter"),
                items.len(),
            ),
            Work::Review(items, ..) => (tr("Checking changes", "Sjekker endringer"), items.len()),
            Work::Update(items, ..) => (
                tr("Updating documents", "Oppdaterer dokumenter"),
                items.len(),
            ),
            Work::Restore(items) => (
                tr("Restoring originals", "Gjenoppretter originaler"),
                items.len(),
            ),
            Work::Publish(items, ..) => {
                (tr("Publishing PDFs", "Publiserer PDF-filer"), items.len())
            }
        };
        let (tx, events) = mpsc::channel();
        let stop = Arc::<AtomicBool>::default();
        let processed = Arc::<AtomicUsize>::default();
        let cancel = stop.clone();
        let count = processed.clone();
        let repaint = ctx.clone();
        thread::Builder::new()
            .name("Binder library".into())
            .spawn(move || {
                let mut last = Instant::now();
                let result = run_with_check(
                    work,
                    omitted,
                    transaction,
                    |n| {
                        count.store(n, Ordering::Relaxed);
                        if last.elapsed() > Duration::from_millis(90) {
                            repaint.request_repaint();
                            last = Instant::now();
                        }
                        !cancel.load(Ordering::Relaxed)
                    },
                    |kind, name, preview| {
                        // Keep the composed pages on this worker. Only the warning
                        // text crosses to the UI, and closing the job drops the reply.
                        if cancel.load(Ordering::Relaxed) {
                            return false;
                        }
                        let (answer, reply) = mpsc::channel();
                        let warning = Warning {
                            kind,
                            name: name.into(),
                            preflight: preview.preflight.is_some(),
                            messages: preview
                                .preflight
                                .iter()
                                .chain(&preview.issues)
                                .cloned()
                                .collect(),
                            page: 0,
                            answer,
                        };
                        if tx.send(Event::Check(warning)).is_err() {
                            return false;
                        }
                        repaint.request_repaint();
                        reply.recv().unwrap_or(false) && !cancel.load(Ordering::Relaxed)
                    },
                );
                let mut result = result;
                if omitted > 0
                    && let Ok(Output::Report(r)) = &mut result
                {
                    r.title.push_str(&tr_format!(
                        " · Incomplete · {omitted} omitted",
                        " · Ufullstendig · {omitted} utelatt"
                    ));
                    r.messages.push(tr_format!(
                        "Incomplete selection · {omitted} unavailable",
                        "Ufullstendig utvalg · {omitted} utilgjengelige"
                    ));
                }
                let _ = tx.send(Event::Finished(Box::new(result)));
                repaint.request_repaint();
            })?;
        Ok(Self {
            title,
            total,
            processed,
            stop,
            events,
            warning: None,
        })
    }
    pub fn progress(&self) -> usize {
        self.processed.load(Ordering::Relaxed)
    }
    pub fn answer(&mut self, proceed: bool) {
        if let Some(warning) = self.warning.take() {
            let _ = warning.answer.send(proceed);
        }
    }
    pub fn cancel(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.answer(false);
    }
    pub fn poll(&mut self) -> Option<io::Result<Output>> {
        match self.events.try_recv() {
            Ok(Event::Check(warning)) => {
                if !self.stop.load(Ordering::Relaxed) {
                    self.warning = Some(warning);
                }
                None
            }
            Ok(Event::Finished(output)) => Some(*output),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(_) => Some(Err(io::Error::other(tr(
                "The operation stopped unexpectedly. Check the files and their backups.",
                "Operasjonen stoppet uventet. Sjekk filene og sikkerhetskopiene.",
            )))),
        }
    }
}

#[cfg(test)]
pub(super) fn run(work: Work, progress: impl FnMut(usize) -> bool) -> io::Result<Output> {
    run_with_check(work, 0, None, progress, |_, _, _| false)
}

fn run_with_check(
    work: Work,
    omitted: usize,
    prepared: Option<Transaction>,
    mut progress: impl FnMut(usize) -> bool,
    mut check: impl FnMut(PdfKind, &str, &Preview) -> bool,
) -> io::Result<Output> {
    let mut report = Report::default();
    let mut success = 0;
    let mut completed = 0;
    let (verb, total) = match work {
        Work::Import(root) => {
            let library = Library::scan(&root, progress)?;
            if library.project.is_some() || library.inventory.unsafe_project {
                return Err(io::Error::other(tr(
                    "This folder already has a project file. Use Open Project to inspect it.",
                    "Mappen har allerede en prosjektfil. Bruk Åpne prosjekt for å se den.",
                )));
            }
            return Ok(Output::Library {
                root,
                library,
                refresh: false,
                focus: None,
                import: true,
            });
        }
        Work::OpenRecent(root) => {
            let project = match crate::recent::read(&root) {
                Ok(p) => p,
                Err(problem) => return Ok(Output::Unavailable(root, problem)),
            };
            let library = Library {
                project: Some(Arc::new(project)),
                ..Default::default()
            };
            let library = match library.scan_entries(&root, progress) {
                Ok(library) => library,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => return Err(e),
                Err(_) => return Ok(Output::Unavailable(root, crate::recent::Problem::Folder)),
            };
            return Ok(Output::Library {
                root,
                focus: None,
                refresh: false,
                library,
                import: false,
            });
        }
        Work::Scan {
            root,
            focus,
            refresh,
        } => {
            let library = Library::scan(&root, progress)?;
            return Ok(Output::Library {
                root,
                focus,
                refresh,
                library,
                import: false,
            });
        }
        Work::Collect(paths, export) => {
            let mut batch = Library::default();
            for path in paths {
                let offset = batch.entries.len();
                if !progress(offset) {
                    break;
                }
                match path.canonicalize().and_then(|root| {
                    Library::scan_with_project(&root, false, |n| progress(offset + n))
                }) {
                    Ok(library) => {
                        batch.errors.extend(library.errors);
                        for mut entry in library.entries {
                            entry.source.relative = entry.source.path.clone();
                            batch.entries.push(entry);
                        }
                    }
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => break,
                    Err(e) => batch.errors.push(format!("{} · {e}", path.display())),
                }
            }
            return Ok(Output::Collected(batch, export));
        }
        Work::Export(items, folder, options) => {
            let date = paper::today();
            if options.combined {
                let parent = folder.as_deref().ok_or_else(|| {
                    io::Error::other(tr(
                        "Choose a folder for the combined PDF.",
                        "Velg en mappe for samlet PDF.",
                    ))
                })?;
                let mut back = false;
                let result = options.write_book(&items, parent, &date, progress, |preview| {
                    let name = preview
                        .combined_name
                        .as_deref()
                        .unwrap_or(tr("Combined PDF", "Samlet PDF"));
                    back = !check(PdfKind::Combined, name, preview);
                    if !back {
                        report.messages.extend(preview.issues.iter().cloned());
                    }
                    !back
                });
                if back {
                    return Ok(Output::BackToExport);
                }
                match result {
                    Ok(path) => {
                        report.title = tr_format!(
                            "Combined {} documents into one PDF",
                            "Samlet {} dokumenter i én PDF",
                            items.len()
                        );
                        report.folder = folder;
                        report.messages.insert(0, path.display().to_string());
                        report.exports.insert(0, path);
                    }
                    Err(e) => {
                        report.nothing_written = true;
                        report.title =
                            tr("Combined PDF was not saved", "Samlet PDF ble ikke lagret").into();
                        report.messages.push(e.to_string());
                    }
                }
                return Ok(Output::Report(report));
            }
            report.folder = folder;
            report.refresh = options.markdown;
            for (i, source) in items.iter().enumerate() {
                if !progress(i) {
                    break;
                }
                let kind = if items.len() == 1 {
                    PdfKind::Single
                } else {
                    PdfKind::Batch
                };
                let name = source.relative.display().to_string();
                let mut warnings = String::new();
                let mut back = false;
                let output = platform::pool(|| {
                    options.write(source, report.folder.as_deref(), &date, |p| {
                        if !check(kind, &name, p) {
                            back = kind == PdfKind::Single;
                            return false;
                        }
                        if !p.issues.is_empty() {
                            warnings = format!("\n{}", p.problems());
                        }
                        true
                    })
                });
                if back {
                    return Ok(Output::BackToExport);
                }
                let result = match output {
                    Ok(path) => {
                        success += 1;
                        report.exports.insert(report.messages.len(), path.clone());
                        tr_format!(
                            "Exported · {}{warnings}",
                            "Eksportert · {}{warnings}",
                            path.display()
                        )
                    }
                    Err(e) => tr_format!("Skipped · {e}", "Hoppet over · {e}"),
                };
                report.messages.push(format!("{name}\n{result}"));
                completed += 1;
            }
            (tr("exported", "eksportert"), items.len())
        }
        Work::Review(items, changes) => {
            let mut ready = vec![];
            let mut pending = 0;
            for (i, source) in items.into_iter().enumerate() {
                if !progress(i) {
                    return Err(io::ErrorKind::Interrupted.into());
                }
                let path = source.relative.display().to_string();
                let line = match changes.propose(&source) {
                    Ok(Some(proposal)) => {
                        pending += usize::from(proposal.approval == update::Approval::Needed);
                        ready.push(Source {
                            reviewed_approval: proposal.reviewed_approval,
                            ..source
                        });
                        proposal.details.join("\n")
                    }
                    Ok(None) => changes.unchanged_message().into(),
                    Err(e) => tr_format!("Skipped · {e}", "Hoppet over · {e}"),
                };
                report.messages.push(format!("{path}\n{line}"));
            }
            return Ok(Output::Review(
                ready,
                Box::new(changes),
                report.messages,
                pending,
            ));
        }
        Work::Update(items, changes) => {
            let mut tx = match prepared {
                Some(t) => t,
                None => Transaction::update(&items, &changes, None)?,
            };
            let offset = tx.folder.header.paths.len() - items.len();
            report.refresh = true;
            for (i, source) in items.iter().enumerate() {
                if tx.stopped || !progress(i) {
                    break;
                }
                let result = match update::apply_in(source, &changes, &mut tx, i + offset) {
                    Ok(receipt) => {
                        success += 1;
                        let result = match receipt.approval {
                            update::Approval::Unchanged => tr("Updated", "Oppdatert"),
                            update::Approval::Granted => tr("Approved", "Godkjent"),
                            update::Approval::Needed => tr(
                                "Saved · Needs approval before publishing",
                                "Lagret · Krever godkjenning før publisering",
                            ),
                        };
                        report.backups.push(receipt);
                        result.to_owned()
                    }
                    Err(e) => tr_format!("Failed · {e}", "Mislyktes · {e}"),
                };
                report
                    .messages
                    .push(format!("{}\n{result}", source.relative.display()));
                completed += 1;
            }
            report.seal(tx);
            (tr("updated", "oppdatert"), items.len())
        }
        Work::Restore(items) => {
            let mut tx = match prepared {
                Some(t) => t,
                None => Transaction::restore(&items)?,
            };
            report.refresh = true;
            for (i, item) in items.iter().enumerate() {
                if tx.stopped || !progress(i) {
                    report.backups.extend_from_slice(&items[i..]);
                    break;
                }
                let result = match item.restore_in(&mut tx, i) {
                    Ok(()) => {
                        success += 1;
                        tr("Restored", "Gjenopprettet").into()
                    }
                    Err(e) => {
                        report.backups.push(item.clone());
                        tr_format!("Failed · {e}", "Mislyktes · {e}")
                    }
                };
                report
                    .messages
                    .push(format!("{}\n{result}", item.source.relative.display()));
                completed += 1;
            }
            report.seal(tx);
            (tr("restored", "gjenopprettet"), items.len())
        }
        Work::Publish(items, parent, drafts, pattern, profile) => {
            let mut release =
                Release::start(&parent, paper::today(), &native::local_date(), drafts)?;
            release.pattern = pattern;
            release.profile = profile;
            for (i, source) in items.iter().enumerate() {
                if !progress(i) {
                    break;
                }
                let mut warnings = String::new();
                let result = match platform::pool(|| {
                    release.add(source, |p| {
                        if !check(PdfKind::Package, &source.relative.display().to_string(), p) {
                            return false;
                        }
                        if !p.issues.is_empty() {
                            warnings = format!("\n{}", p.problems());
                        }
                        true
                    })
                }) {
                    Ok(path) => {
                        success += 1;
                        tr_format!(
                            "Published · {}{warnings}",
                            "Publisert · {}{warnings}",
                            path.display()
                        )
                    }
                    Err(e) => tr_format!("Skipped · {e}", "Hoppet over · {e}"),
                };
                report
                    .messages
                    .push(format!("{}\n{result}", source.relative.display()));
                completed += 1;
            }
            if let Err(e) = release.finish(success, items.len() + omitted) {
                report.messages.insert(
                    0,
                    tr_format!(
                        "Could not write Index.md\n{e}",
                        "Kunne ikke skrive Index.md\n{e}"
                    ),
                )
            }
            report.folder = Some(release.folder);
            (tr("published", "publisert"), items.len())
        }
    };
    report.nothing_written = success == 0;
    report.title = crate::locale::tr_format!(
        "{success} of {total} documents {verb}",
        "{success} av {total} dokumenter {verb}"
    );
    if !report.backups.is_empty() {
        let approved = report
            .backups
            .iter()
            .filter(|r| r.approval == update::Approval::Granted)
            .count();
        let pending = report
            .backups
            .iter()
            .filter(|r| r.approval == update::Approval::Needed)
            .count();
        if approved > 0 {
            report.title.push_str(&crate::locale::tr_format!(
                " · {approved} approved",
                " · {approved} godkjent"
            ));
        }
        if pending > 0 {
            report.title.push_str(&tr_format!(
                " · Awaiting approval · {pending}",
                " · Venter på godkjenning · {pending}"
            ));
        }
    }
    if completed < total {
        report.title.push_str(&crate::locale::tr_format!(
            " · {} cancelled",
            " · {} avbrutt",
            total - completed
        ));
    }
    Ok(Output::Report(report))
}
