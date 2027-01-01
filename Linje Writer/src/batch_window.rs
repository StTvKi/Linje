use crate::locale::{pick as tr, tr_format};
use crate::{
    batch::{Active, Edit, Overrides, Run, Status, Task, measure_label},
    chrome, dialog,
    document::{
        ContentsDepth, Document, DocumentStyle, LayoutMeasure, MarginFields, PaperSize, Style,
    },
    native, page_layout, paper,
};
use eframe::egui::{self, Align, Layout, RichText, Ui, vec2};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

#[derive(PartialEq, Eq, Clone, Copy)]
pub enum Mode {
    Export,
    Update,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Setup,
    Review,
    Results,
    ConfirmRestore,
}

struct Row {
    path: PathBuf,
    status: Status,
}
enum Event {
    Start(usize),
    Preflight(String, mpsc::Sender<bool>),
    Finish(usize, Status),
}
struct Worker {
    task: Task,
    cancel: Arc<AtomicBool>,
    events: mpsc::Receiver<Event>,
    current: Option<usize>,
    review: Option<(String, mpsc::Sender<bool>)>,
    total: usize,
    finished: usize,
}

pub struct Window {
    mode: Mode,
    rows: Vec<Row>,
    folder: Option<PathBuf>,
    changes: Overrides,
    format: ark_desktop::pdf::Format,
    phase: Phase,
    worker: Option<Worker>,
    notice: String,
    notice_error: bool,
    pending: dialog::PendingEdit,
    focus: Option<egui::Id>,
}

impl Window {
    pub fn new(mode: Mode, paths: Vec<PathBuf>, ctx: &egui::Context) -> Self {
        let mut window = Self {
            mode,
            rows: vec![],
            folder: None,
            changes: Overrides::default(),
            format: Default::default(),
            phase: Phase::Setup,
            worker: None,
            notice: String::new(),
            notice_error: false,
            pending: Default::default(),
            focus: ctx.memory(|m| m.focused()),
        };
        window.add(paths);
        ctx.memory_mut(|m| m.stop_text_input());
        window
    }
    fn add(&mut self, paths: Vec<PathBuf>) {
        let mut seen: std::collections::HashSet<_> =
            self.rows.iter().map(|r| r.path.clone()).collect();
        self.rows.extend(
            paths
                .into_iter()
                .filter(|path| seen.insert(path.clone()))
                .map(|path| Row {
                    path,
                    status: Status::Pending,
                }),
        );
    }
    fn start(
        &mut self,
        task: Task,
        active: Option<&Document>,
        language: Option<&'static str>,
        ctx: &egui::Context,
    ) {
        let work: Vec<_> = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| match task {
                Task::Update => matches!(row.status, Status::Ready(_)),
                Task::Restore => matches!(row.status, Status::Updated(_)),
                _ => true,
            })
            .map(|(index, row)| (index, row.path.clone(), row.status.clone()))
            .collect();
        let total = work.len();
        if total == 0 {
            return;
        }
        let profile = match self.format.resolve() {
            Ok(Some(profile)) => profile,
            Ok(None) => return,
            Err(e) => {
                self.notice = e.to_string();
                self.notice_error = true;
                return;
            }
        };
        let run = Run {
            profile,
            task,
            changes: self.changes.clone(),
            active: active.and_then(Active::from_document),
            folder: self.folder.clone(),
            date: paper::today(),
            language,
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let (tx, events) = mpsc::channel();
        let repaint = ctx.clone();
        let worker = thread::Builder::new()
            .name("Linje Writer batch".into())
            .spawn(move || {
                for (index, path, previous) in work {
                    if stop.load(Ordering::Acquire) || tx.send(Event::Start(index)).is_err() {
                        break;
                    }
                    repaint.request_repaint();
                    // Keep page objects and temporary native resources on this thread.
                    let result = crate::platform::pool(|| {
                        run.process_with_review(&path, &previous, &stop, |message| {
                            let (answer, reply) = mpsc::channel();
                            if tx.send(Event::Preflight(message, answer)).is_err() {
                                return false;
                            }
                            repaint.request_repaint();
                            reply.recv().unwrap_or(false)
                        })
                    });
                    let status = match result {
                        Ok(value) => value,
                        Err(e)
                            if e.kind() == std::io::ErrorKind::Interrupted
                                && stop.load(Ordering::Acquire) =>
                        {
                            Status::Cancelled
                        }
                        Err(e) => Status::Failed(if let Status::Updated(receipt) = previous {
                            tr_format!(
                                "{e} Backup at {}",
                                "{e} Sikkerhetskopi i {}",
                                receipt.backup.display()
                            )
                        } else {
                            e.to_string()
                        }),
                    };
                    if tx.send(Event::Finish(index, status)).is_err() {
                        break;
                    }
                    repaint.request_repaint();
                }
                drop(tx);
                repaint.request_repaint();
            });
        if let Err(e) = worker {
            self.notice_error = true;
            self.notice = tr_format!(
                "Could not start the operation. {e}",
                "Kunne ikke starte oppgaven. {e}"
            );
            return;
        }
        self.notice.clear();
        self.worker = Some(Worker {
            task,
            cancel,
            events,
            current: None,
            review: None,
            total,
            finished: 0,
        });
        ctx.request_repaint();
    }
    fn poll(&mut self, ctx: &egui::Context) {
        let Some(w) = &mut self.worker else { return };
        if w.cancel.load(Ordering::Acquire) {
            w.review = None;
        }
        loop {
            match w.events.try_recv() {
                Ok(Event::Start(i)) => w.current = Some(i),
                Ok(Event::Preflight(message, answer)) => {
                    if !w.cancel.load(Ordering::Acquire) {
                        w.review = Some((message, answer));
                    }
                }
                Ok(Event::Finish(i, result)) => {
                    if !(w.task == Task::Restore && matches!(result, Status::Cancelled)) {
                        self.rows[i].status = result;
                    }
                    w.current = None;
                    w.finished += 1;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    if w.review.is_none() {
                        ctx.request_repaint_after(Duration::from_millis(80));
                    }
                    return;
                }
                Err(mpsc::TryRecvError::Disconnected) => break,
            }
        }
        let stopped = w.cancel.load(Ordering::Acquire);
        if let Some(i) = w.current {
            self.rows[i].status = Status::Failed(
                tr(
                    "Interrupted. Check the file and any backup before retrying.",
                    "Avbrutt. Kontroller filen og eventuell sikkerhetskopi før du prøver igjen.",
                )
                .into(),
            );
        }
        if stopped || w.finished != w.total {
            for row in &mut self.rows {
                if matches!(row.status, Status::Pending | Status::Ready(_)) {
                    row.status = Status::Cancelled;
                }
            }
            self.notice_error = !stopped;
            self.notice = if stopped {
                tr(
                    "Cancelled. Completed files are listed above.",
                    "Avbrutt. Ferdige filer vises ovenfor.",
                )
            } else {
                tr(
                    "Processing stopped unexpectedly. Check the results.",
                    "Behandlingen stoppet uventet. Kontroller resultatet.",
                )
            }
            .into();
            self.phase = Phase::Results;
        } else if w.task == Task::Review {
            self.phase = Phase::Review;
        } else {
            self.phase = Phase::Results;
        }
        self.worker = None;
    }
    pub fn stop(&self) {
        if let Some(worker) = &self.worker {
            worker.cancel.store(true, Ordering::Release);
            if let Some((_, answer)) = &worker.review {
                let _ = answer.send(false);
            }
        }
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        active: Option<&Document>,
        language: Option<&'static str>,
    ) -> bool {
        self.poll(ctx);
        let mut close = false;
        if !egui::Popup::is_any_open(ctx)
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            if self.worker.is_some() {
                self.stop()
            } else if self.phase == Phase::ConfirmRestore {
                self.phase = Phase::Results
            } else {
                close = true
            }
        }
        let export = self.mode == Mode::Export;
        let title = if export {
            tr("Batch Export", "Eksporter flere filer")
        } else {
            tr("Batch Update", "Oppdater flere filer")
        };
        let count = self.rows.len();
        let description = format!(
            "{count} {}",
            if count == 1 {
                tr("document", "dokument")
            } else {
                tr("documents", "dokumenter")
            }
        );
        dialog::editor(ctx, title, dialog::Size::Large, |ui| {
            dialog::editor_title(ui, title, &description);
            let mut content = dialog::editor_body(ui);
            let body = content.available_height();
            let setting_up = self.worker.is_none() && self.phase == Phase::Setup;
            let mut edited = false;
            if setting_up {
                content.columns(2, |c| {
                    let ui = &mut c[0];
                    ui.horizontal(|ui| {
                        chrome::section(ui, tr("Documents", "Dokumenter"));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button(tr("Add Files…", "Legg til filer…")).clicked() {
                                self.add(native::batch_files());
                            }
                        });
                    });
                    self.list(ui, body - 34., true);
                    let ui = &mut c[1];
                    egui::ScrollArea::vertical()
                        .id_salt("overrides")
                        .max_height(body)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.set_width((ui.available_width() - 9.).max(200.));
                            if export {
                                self.format.show(ui);
                                chrome::section(ui, tr("Destination", "Målmappe"));
                                ui.horizontal_wrapped(|ui| {
                                    if chrome::control(
                                        ui,
                                        self.folder.is_none(),
                                        tr("Original folders", "Opprinnelige mapper"),
                                    )
                                    .clicked()
                                    {
                                        self.folder = None
                                    }
                                    if chrome::control(ui, self.folder.is_some(), tr("Choose Folder…", "Velg mappe…"))
                                        .clicked()
                                        && let Some(path) = native::batch_folder()
                                    {
                                        self.folder = Some(path)
                                    }
                                });
                                if let Some(folder) = &self.folder {
                                    small(ui, &folder.display().to_string())
                                }
                                small(
                                    ui,
                                    tr("Existing files stay intact. Duplicate names get a number.", "Eksisterende filer beholdes. Like navn får et nummer."),
                                );
                                ui.add_space(6.);
                                ui.separator();
                            }
                            chrome::section(
                                ui,
                                if export {
                                    tr("Temporary overrides", "Midlertidige overstyringer")
                                } else {
                                    tr("Document settings", "Dokumentinnstillinger")
                                },
                            );
                            small(
                                ui,
                                if export {
                                    tr("Each PDF uses its file’s settings unless you choose a different value. Originals stay untouched.", "Hver PDF følger filens innstillinger til du velger en annen verdi. Originalene forblir urørt.")
                                } else {
                                    tr("Only the settings you change apply to all files.", "Bare innstillingene du endrer, brukes på alle filene.")
                                },
                            );
                            ui.add_space(5.);
                            edited = options(ui, &mut self.changes);
                        });
                });
            } else if let Some(worker) = &self.worker {
                let action = match worker.task {
                    Task::Review => tr("Checking files", "Kontrollerer filer"),
                    Task::Export => tr("Exporting PDFs", "Eksporterer PDF-er"),
                    Task::Update => tr("Updating files", "Oppdaterer filer"),
                    Task::Restore => tr("Restoring backups", "Gjenoppretter sikkerhetskopier"),
                };
                let label = crate::locale::tr_format!(
                    "{action} · {} of {}",
                    "{action} · {} av {}",
                    worker.finished,
                    worker.total
                );
                content.add(
                    egui::ProgressBar::new(worker.finished as f32 / worker.total as f32)
                        .text(label),
                );
                if let Some((message, _)) = &worker.review
                    && let Some(index) = worker.current
                {
                    egui::ScrollArea::vertical()
                        .id_salt(("preflight", index))
                        .max_height(body - 30.)
                        .auto_shrink([false, false])
                        .show(&mut content, |ui| {
                            chrome::section(
                                ui,
                                tr("PDF/X-4 preflight", "Trykkontroll for PDF/X-4"),
                            );
                            ui.add(
                                egui::Label::new(self.rows[index].path.display().to_string())
                                    .wrap(),
                            );
                            ui.separator();
                            ui.add(egui::Label::new(message).wrap());
                        });
                } else {
                    self.list(&mut content, body - 30., false);
                }
            } else if self.phase == Phase::Review {
                let ready = self
                    .rows
                    .iter()
                    .filter(|r| matches!(r.status, Status::Ready(_)))
                    .count();
                content.columns(2, |columns| {
                    chrome::section(&mut columns[0], &tr_format!("Ready to update · {ready} of {count}", "Klare for oppdatering · {ready} av {count}"));
                    self.list(&mut columns[0], body - 34., false);
                    egui::ScrollArea::vertical()
                        .id_salt("review")
                        .auto_shrink([false, false])
                        .max_height(body)
                        .show(&mut columns[1], |ui| {
                            chrome::section(ui, tr("Review changes", "Se gjennom endringer"));
                            for line in self.changes.summary() {
                                ui.add(egui::Label::new(line).wrap());
                            }
                            ui.separator();
                            ui.label(tr("Only files marked Ready will change. Linje Writer saves a .bak copy beside each original first.", "Bare filer merket Klar endres. Linje Writer lagrer først en .bak-kopi ved siden av hver original."));
                            small(ui, tr("Files changed after review are protected.", "Filer endret etter gjennomgangen er beskyttet."));
                        });
                });
            } else {
                let restore = self.phase == Phase::ConfirmRestore;
                let summary = if restore {
                    tr(
                        "Restore the updated files from their backups?",
                        "Gjenopprette oppdaterte filer fra sikkerhetskopier?",
                    )
                    .into()
                } else {
                    self.summary()
                };
                chrome::section(&mut content, &summary);
                self.list(&mut content, body - 34., false);
            }
            let validation = self.changes.validate().err();
            let editing = self.pending.active(ctx, edited);
            let mut problem = false;
            let mut hint = if !self.notice.is_empty() {
                problem = self.notice_error;
                self.notice.clone()
            } else if let Some(error) = &validation
                && !editing
            {
                problem = true;
                error.to_string()
            } else if self.phase == Phase::ConfirmRestore {
                tr(
                    "Files edited since the update will be left alone.",
                    "Filer redigert etter oppdateringen blir ikke endret.",
                )
                .into()
            } else if !setting_up
                && let Some(row) = self
                    .rows
                    .iter()
                    .find(|r| matches!(r.status, Status::Failed(_)))
            {
                problem = true;
                row.description().1
            } else if self.phase == Phase::Results {
                tr(
                    "Hover over a result for the full path or reason.",
                    "Hold pekeren over resultatet for å se full sti eller årsak.",
                )
                .into()
            } else if export {
                tr(
                    "Uses saved files. External images stay blocked.",
                    "Bruker lagrede filer. Eksterne bilder forblir blokkert.",
                )
                .into()
            } else {
                tr(
                    "The open document is excluded from updates.",
                    "Åpne dokumenter utelates fra oppdateringen.",
                )
                .into()
            };
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(worker) = &mut self.worker {
                    let stopping = worker.cancel.load(Ordering::Acquire);
                    if !stopping && worker.review.is_some() {
                        let export = ui.add(chrome::primary(tr("Export", "Eksporter"))).clicked();
                        if (export || ui.button(tr("Skip File", "Hopp over fil")).clicked())
                            && let Some((_, answer)) = worker.review.take()
                        {
                            let _ = answer.send(export);
                        }
                    }
                    if ui
                        .add_enabled(
                            !stopping,
                            egui::Button::new(if stopping {
                                tr("Stopping…", "Stopper…")
                            } else {
                                tr("Cancel", "Avbryt")
                            }),
                        )
                        .clicked()
                    {
                        self.stop()
                    }
                    if self.worker.as_ref().is_some_and(|w| w.review.is_some()) {
                        hint = tr(
                            "Review the PDF/X-4 warnings before exporting.",
                            "Se gjennom PDF/X-4-varslene før eksport.",
                        )
                        .into();
                        problem = true;
                    } else if !problem {
                        hint = tr(
                            "Stopping keeps completed files.",
                            "Ferdige filer beholdes selv om du stopper.",
                        )
                        .into();
                    }
                } else {
                    let mut run = None;
                    match self.phase {
                        Phase::Setup => {
                            let ok = !self.rows.is_empty()
                                && validation.is_none()
                                && (export || !self.changes.summary().is_empty());
                            if ui
                                .add_enabled(
                                    ok,
                                    chrome::primary(if export {
                                        tr("Export PDFs", "Eksporter PDF-er")
                                    } else {
                                        tr("Review Changes", "Se gjennom endringer")
                                    }),
                                )
                                .clicked()
                            {
                                run = Some(if export { Task::Export } else { Task::Review });
                            }
                            if ui.button(tr("Cancel", "Avbryt")).clicked() {
                                close = true
                            }
                        }
                        Phase::Review => {
                            let ready = self
                                .rows
                                .iter()
                                .any(|r| matches!(r.status, Status::Ready(_)));
                            if ui
                                .add_enabled(
                                    ready,
                                    chrome::primary(tr("Update Files", "Oppdater filer")),
                                )
                                .clicked()
                            {
                                run = Some(Task::Update)
                            }
                            if ui.button(tr("Back", "Tilbake")).clicked() {
                                for row in &mut self.rows {
                                    row.status = Status::Pending
                                }
                                self.phase = Phase::Setup;
                            }
                            if ui.button(tr("Cancel", "Avbryt")).clicked() {
                                close = true
                            }
                        }
                        Phase::Results => {
                            if ui.add(chrome::primary(tr("Done", "Ferdig"))).clicked() {
                                close = true
                            }
                            if self
                                .rows
                                .iter()
                                .any(|r| matches!(r.status, Status::Updated(_)))
                                && ui.button(tr("Restore…", "Gjenopprett…")).clicked()
                            {
                                self.phase = Phase::ConfirmRestore;
                                self.notice.clear();
                            }
                        }
                        Phase::ConfirmRestore => {
                            if ui
                                .add(chrome::primary(tr(
                                    "Restore Originals",
                                    "Gjenopprett originaler",
                                )))
                                .clicked()
                            {
                                run = Some(Task::Restore)
                            }
                            if ui.button(tr("Back", "Tilbake")).clicked() {
                                self.phase = Phase::Results;
                            }
                        }
                    }
                    if let Some(task) = run {
                        self.start(task, active, language, ctx)
                    }
                }
                dialog::footer_status(ui, &hint, problem);
            });
        });
        if close {
            ctx.memory_mut(|m| {
                m.stop_text_input();
                if let Some(id) = self.focus {
                    m.request_focus(id)
                }
            });
            ctx.request_repaint();
        }
        close
    }

    fn summary(&self) -> String {
        let mut complete = 0;
        let mut failed = 0;
        let mut restored = 0;
        for r in &self.rows {
            match r.status {
                Status::Exported(..) | Status::Updated(_) => complete += 1,
                Status::Failed(_) => failed += 1,
                Status::Restored => restored += 1,
                _ => {}
            }
        }
        let verb = if self.mode == Mode::Export {
            tr("exported", "eksportert")
        } else {
            tr("updated", "oppdatert")
        };
        let mut text = crate::locale::tr_format!(
            "{complete} {verb} · {failed} failed · {} skipped",
            "{complete} {verb} · {failed} mislyktes · {} hoppet over",
            self.rows.len() - complete - failed - restored
        );
        if restored > 0 {
            text.push_str(&crate::locale::tr_format!(
                " · {restored} restored",
                " · {restored} gjenopprettet"
            ))
        }
        text
    }

    fn list(&mut self, ui: &mut Ui, h: f32, editable: bool) {
        let mut remove = None;
        let current = self.worker.as_ref().and_then(|w| w.current);
        let frame = egui::Frame::new()
            .fill(ui.visuals().extreme_bg_color)
            .stroke(ui.visuals().window_stroke)
            .corner_radius(4)
            .inner_margin(7);
        frame.show(ui, |ui| {
            let height = (h - 16.).max(100.);
            if self.rows.is_empty() {
                ui.set_min_size(vec2(ui.available_width(), height));
                small(
                    ui,
                    tr(
                        "Add Markdown files to begin.",
                        "Legg til Markdown-filer for å begynne.",
                    ),
                );
                return;
            }
            egui::ScrollArea::vertical()
                .id_salt(("batch-list", editable))
                .auto_shrink([false, false])
                .max_height(height)
                .show_rows(ui, 41., self.rows.len(), |ui, rows| {
                    for index in rows {
                        let row = &self.rows[index];
                        let path = row.path.display().to_string();
                        let (message, detail) = if current == Some(index) {
                            (tr("Processing…", "Behandler…").into(), path.clone())
                        } else {
                            row.description()
                        };
                        ui.allocate_ui_with_layout(
                            vec2(ui.available_width() - 7., 41.),
                            Layout::right_to_left(Align::Center),
                            |ui| {
                                if editable
                                    && ui
                                        .add(egui::Button::new("×").frame(false))
                                        .on_hover_text(tr("Remove from list", "Fjern fra listen"))
                                        .clicked()
                                {
                                    remove = Some(index)
                                }
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 1.;
                                    ui.add(egui::Label::new(filename(&row.path)).truncate())
                                        .on_hover_text(path);
                                    let color = if matches!(row.status, Status::Failed(_)) {
                                        ui.visuals().warn_fg_color
                                    } else {
                                        crate::secondary_ink(ui)
                                    };
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(message).color(color).size(12.),
                                        )
                                        .truncate(),
                                    )
                                    .on_hover_text(detail);
                                });
                            },
                        );
                    }
                });
        });
        if let Some(i) = remove {
            self.rows.remove(i);
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        self.stop()
    }
}

fn filename(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
impl Row {
    fn description(&self) -> (String, String) {
        let text = match &self.status {
            Status::Pending => self
                .path
                .parent()
                .unwrap_or(&self.path)
                .display()
                .to_string(),
            Status::Ready(_) => tr_format!(
                "Ready · {}",
                "Klar · {}",
                self.path.parent().unwrap_or(&self.path).display()
            ),
            Status::Failed(e) => tr_format!("Failed · {e}", "Mislyktes · {e}"),
            Status::Skipped(reason) => tr_format!("Skipped · {reason}", "Hoppet over · {reason}"),
            Status::Cancelled => tr("Cancelled · Unchanged", "Avbrutt · Uendret").into(),
            Status::Restored => tr("Original restored", "Original gjenopprettet").into(),
            Status::Updated(receipt) => {
                return (
                    tr_format!(
                        "Updated · Backup {}",
                        "Oppdatert · Sikkerhetskopi {}",
                        filename(&receipt.backup)
                    ),
                    receipt.backup.display().to_string(),
                );
            }
            Status::Exported(path, warnings) => {
                let details = if warnings.is_empty() {
                    String::new()
                } else {
                    format!(" · {warnings}")
                };
                return (
                    tr_format!(
                        "Exported · {}{details}",
                        "Eksportert · {}{details}",
                        filename(path)
                    ),
                    format!("{}{details}", path.display()),
                );
            }
        };
        (text.clone(), text)
    }
}

fn small(ui: &mut Ui, text: &str) {
    ui.add(
        egui::Label::new(
            RichText::new(text)
                .size(12.)
                .color(crate::secondary_ink(ui)),
        )
        .wrap(),
    );
}

fn choice<T: Copy + PartialEq>(
    ui: &mut Ui,
    label: &str,
    current: &mut Option<T>,
    choices: &[(T, &str)],
) {
    ui.push_id(label, |ui| {
        chrome::setting_row(ui, label, |ui| {
            let text = choices
                .iter()
                .find(|(v, _)| Some(*v) == *current)
                .map_or(tr("As in file", "Som i filen"), |(_, label)| *label);
            let picker = egui::ComboBox::from_id_salt("choice")
                .width(125.)
                .selected_text(text)
                .show_ui(ui, |ui| {
                    ui.selectable_value(current, None, tr("As in file", "Som i filen"));
                    for &(value, title) in choices {
                        ui.selectable_value(current, Some(value), title);
                    }
                });
            (picker.response, false)
        });
    });
}

fn edit_choice<T>(
    ui: &mut Ui,
    label: &str,
    value: &mut Edit<T>,
    names: [&str; 2],
    default: impl FnOnce() -> T,
) {
    let previous = match value {
        Edit::Keep => None,
        Edit::Set(_) => Some(true),
        Edit::Clear => Some(false),
    };
    let mut selected = previous;
    choice(
        ui,
        label,
        &mut selected,
        &[(true, names[0]), (false, names[1])],
    );
    if selected != previous {
        *value = match selected {
            None => Edit::Keep,
            Some(true) => Edit::Set(default()),
            Some(false) => Edit::Clear,
        };
    }
}

fn options(ui: &mut Ui, v: &mut Overrides) -> bool {
    let mut edited = false;
    choice(
        ui,
        tr("Document style", "Dokumentstil"),
        &mut v.style,
        &DocumentStyle::ALL.map(|v| (v, v.label())),
    );
    choice(
        ui,
        tr("Paper size", "Papirstørrelse"),
        &mut v.paper,
        &PaperSize::ALL.map(|v| (v, v.label())),
    );
    choice(
        ui,
        tr("Orientation", "Retning"),
        &mut v.landscape,
        &[
            (false, tr("Portrait", "Stående")),
            (true, tr("Landscape", "Liggende")),
        ],
    );
    ui.separator();
    for (label, edit) in [
        (tr("Header", "Topptekst"), &mut v.header),
        (tr("Footer", "Bunntekst"), &mut v.footer),
    ] {
        edit_choice(
            ui,
            label,
            edit,
            [tr("Replace", "Erstatt"), tr("Remove", "Fjern")],
            MarginFields::default,
        );
        if let Edit::Set(fields) = edit {
            edited |= ui
                .push_id(("fields", label), |ui| {
                    page_layout::margin_settings(ui, fields, &[])
                })
                .inner;
            ui.separator();
        }
    }
    choice(
        ui,
        tr("Page numbers", "Sidetall"),
        &mut v.pages,
        &[
            (true, tr("Add if missing", "Legg til hvis det mangler")),
            (false, tr("Remove", "Fjern")),
        ],
    );
    if v.header != Edit::Keep || v.footer != Edit::Keep {
        small(
            ui,
            tr(
                "Replacing or removing a header or footer includes its page fields. Page numbers are applied last.",
                "Når du erstatter eller fjerner topp- eller bunntekst, følger feltene med. Sidetall endres til slutt.",
            ),
        );
    }
    ui.separator();
    let toggle = [(true, tr("On", "På")), (false, tr("Off", "Av"))];
    choice(
        ui,
        tr("Number headings", "Nummerer overskrifter"),
        &mut v.headings,
        &toggle,
    );
    choice(
        ui,
        tr("Table of contents", "Innholdsfortegnelse"),
        &mut v.contents,
        &toggle,
    );
    choice(
        ui,
        tr("Contents depth", "Innholdsdybde"),
        &mut v.contents_depth,
        &ContentsDepth::ALL.map(|v| (v, v.label())),
    );
    for (label, edit) in [
        (
            tr("Separate contents page", "Egen side for innhold"),
            &mut v.separate,
        ),
        (tr("Title page", "Tittelside"), &mut v.title),
    ] {
        choice(ui, label, edit, &toggle);
    }
    ui.separator();
    let style = Style::for_document(v.style);
    for (name, fields) in [
        (tr("Margins", "Marger"), LayoutMeasure::MARGINS),
        (tr("Typography", "Typografi"), LayoutMeasure::TYPOGRAPHY),
    ] {
        ui.collapsing(name, |ui| {
            for &field in fields {
                let i = field as usize;
                let label = measure_label(field);
                let default = field.style_value(style);
                let edit = &mut v.measures[i];
                edit_choice(
                    ui,
                    label,
                    edit,
                    [
                        tr("Set value", "Angi verdi"),
                        tr("Style default", "Stilstandard"),
                    ],
                    || default,
                );
                if let Edit::Set(value) = edit {
                    let mut shown = Some(*value);
                    ui.push_id(i, |ui| {
                        edited |= page_layout::layout_measure(
                            ui,
                            field,
                            tr("Value", "Verdi"),
                            &mut shown,
                            default,
                        );
                    });
                    *value = shown.unwrap_or(default);
                }
            }
        });
    }
    edited
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Settings;
    use std::{fs, time::Instant};

    #[test]
    fn batch_setup_fits_small_windows_and_defaults_to_keep() {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(690., 460.));
        for (mode, title) in [
            (Mode::Update, "Batch Update"),
            (Mode::Export, "Batch Export"),
        ] {
            let ctx = egui::Context::default();
            chrome::install(&ctx, mode == Mode::Export);
            crate::fonts::install_fonts(&ctx);
            let mut window = Window::new(
                mode,
                (0..500)
                    .map(|n| PathBuf::from(format!("Reports/Report {n}.md")))
                    .collect(),
                &ctx,
            );
            assert!(window.changes.summary().is_empty());
            window.changes.header = Edit::Set(MarginFields {
                left: "Report".into(),
                ..Default::default()
            });
            window.changes.footer = Edit::Set(MarginFields {
                center: "{page}".into(),
                ..Default::default()
            });
            let document = Document::default();
            for _ in 0..3 {
                let _ = ark_desktop::desktop::test_frame(
                    &ctx,
                    egui::RawInput {
                        screen_rect: Some(screen),
                        ..Default::default()
                    },
                    |root| {
                        let ctx = &root.ctx().clone();
                        assert!(!window.show(ctx, Some(&document), None));
                    },
                );
            }
            let rect = ctx
                .memory(|m| m.area_rect(egui::Id::unique(title)))
                .unwrap();
            assert!(screen.contains_rect(rect), "{title} {rect:?}");
        }
    }

    fn complete(window: &mut Window, task: Task, active: &Document, ctx: &egui::Context) {
        window.start(task, Some(active), None, ctx);
        assert!(window.worker.is_some(), "{}", window.notice);
        let start = Instant::now();
        while window.worker.is_some() {
            assert!(start.elapsed() < Duration::from_secs(15));
            window.poll(ctx);
            thread::sleep(Duration::from_millis(3));
        }
    }

    #[test]
    fn cancelling_a_job_preserves_completed_rows_and_marks_remaining_files() {
        let ctx = egui::Context::default();
        let mut window = Window::new(
            Mode::Export,
            vec!["first.md".into(), "second.md".into(), "last.md".into()],
            &ctx,
        );
        let (tx, events) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        window.worker = Some(Worker {
            task: Task::Export,
            cancel: cancel.clone(),
            events,
            current: None,
            review: None,
            total: 3,
            finished: 0,
        });
        tx.send(Event::Finish(
            0,
            Status::Exported("first.pdf".into(), String::new()),
        ))
        .unwrap();
        tx.send(Event::Start(1)).unwrap();
        let (answer, reply) = mpsc::channel();
        tx.send(Event::Preflight("72 ppi".into(), answer)).unwrap();
        window.poll(&ctx);
        assert!(window.worker.as_ref().unwrap().review.is_some());
        assert!(reply.try_recv().is_err());
        window.stop();
        assert!(!reply.try_recv().unwrap());
        assert!(cancel.load(Ordering::Acquire));
        tx.send(Event::Finish(1, Status::Cancelled)).unwrap();
        drop(tx);
        window.poll(&ctx);
        assert!(window.phase == Phase::Results);
        assert_eq!(window.summary(), "1 exported · 0 failed · 2 skipped");
        assert!(matches!(window.rows[0].status, Status::Exported(..)));
        assert!(
            window.rows[1..]
                .iter()
                .all(|r| matches!(r.status, Status::Cancelled))
        );
    }

    #[test]
    fn background_review_update_restore_and_export_report_per_file_results() {
        let dir = std::env::temp_dir().join(format!("linje-window-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let ctx = egui::Context::default();
        let paths: Vec<_> = (0..4).map(|i| dir.join(format!("{i}.md"))).collect();
        for (path, style) in paths.iter().zip(DocumentStyle::ALL) {
            Document::from_template(
                Settings {
                    document_style: Some(style),
                    ..Default::default()
                },
                "# Data\n\nBody".into(),
            )
            .save(path.clone())
            .unwrap();
        }
        let mut active = Document::load(paths[0].clone()).unwrap();
        active.text.push_str(" draft");
        let mut window = Window::new(Mode::Update, paths.clone(), &ctx);
        window.add(vec![paths[2].clone(), dir.join("missing.md")]);
        assert_eq!(window.rows.len(), 5);
        window.changes.landscape = Some(true);
        window.changes.contents = Some(true);
        window.changes.contents_depth = Some(ContentsDepth::try_from(2).unwrap());
        window.changes.separate = Some(false);
        window.changes.measures[1] = Edit::Set(61.);
        complete(&mut window, Task::Review, &active, &ctx);
        assert!(window.phase == Phase::Review);
        assert!(matches!(window.rows[0].status, Status::Skipped(_)));
        assert!(matches!(window.rows[4].status, Status::Failed(_)));
        fs::write(&paths[2], "Other writer").unwrap();
        complete(&mut window, Task::Update, &active, &ctx);
        assert!(window.phase == Phase::Results);
        assert_eq!(window.summary(), "2 updated · 2 failed · 1 skipped");
        assert_eq!(fs::read_to_string(&paths[2]).unwrap(), "Other writer");
        for i in [1, 3] {
            let settings = Document::load(paths[i].clone()).unwrap().settings;
            assert_eq!(settings.style_id(), DocumentStyle::ALL[i]);
            assert!(settings.layout.landscape && settings.contents && !settings.contents_own_page);
            assert_eq!(settings.contents_depth.label(), "Heading 2");
            assert_eq!(settings.layout.bottom, Some(61.));
        }
        fs::write(&paths[3], "Later changes").unwrap();
        complete(&mut window, Task::Restore, &active, &ctx);
        assert!(matches!(window.rows[1].status, Status::Restored));
        assert!(
            !Document::load(paths[1].clone())
                .unwrap()
                .settings
                .layout
                .landscape
        );
        assert!(matches!(window.rows[3].status, Status::Failed(_)));
        assert_eq!(fs::read_to_string(&paths[3]).unwrap(), "Later changes");
        let mut export = Window::new(Mode::Export, paths.clone(), &ctx);
        complete(&mut export, Task::Export, &active, &ctx);
        assert_eq!(export.summary(), "3 exported · 0 failed · 1 skipped");
        assert!(!paths[0].with_extension("pdf").exists());
        assert_eq!(active.text, "# Data\n\nBody draft");
        assert!(active.dirty() && !active.external_change().unwrap());
        fs::remove_dir_all(dir).unwrap();
    }
}
