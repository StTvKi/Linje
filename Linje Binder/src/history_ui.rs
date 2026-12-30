use super::*;
use ark_desktop::{
    dialog,
    file_io::{self, Revision},
};
use history::{Folder, Kind, State, Store, Transaction};
use sha2::{Digest, Sha256};
use std::{fs, sync::Arc, time::UNIX_EPOCH};

#[derive(Default)]
pub struct Browser {
    jobs: Vec<Folder>,
    page: Option<Details>,
    error: String,
    refresh: bool,
    old: Option<Vec<Old>>,
    selected: BTreeSet<usize>,
    comparison: Option<(String, String)>,
}
struct Details {
    job: Folder,
    _lease: Arc<fs::File>,
    rows: Vec<(String, bool, bool)>,
}
struct Old {
    path: PathBuf,
    stamp: Revision,
    info: String,
    target: PathBuf,
}
fn project(path: &Path) -> bool {
    path.file_name().is_some_and(project::is_project_file)
}
fn summaries(store: &Store) -> io::Result<(String, u64)> {
    let jobs = store.list()?;
    if jobs.iter().any(|j| j.size_unknown) {
        return Err(io::Error::other(tr(
            "Size unavailable. Open File History to check access.",
            "Ukjent størrelse. Åpne Filhistorikk for å sjekke tilgang.",
        )));
    }
    let total = jobs.iter().map(|j| j.size).sum::<u64>();
    let next = jobs
        .iter()
        .rev()
        .find(|j| j.closed)
        .map(|j| native::history_time(j.header.time.saturating_add(history::RETENTION)))
        .unwrap_or_else(|| "–".into());
    let mb = total as f64 / 1e6;
    Ok((
        tr_format!(
            "{mb:.2} MB used · Next expiry {next}",
            "{mb:.2} MB brukt · Neste utløp {next}"
        ),
        store.limit()? / history::DEFAULT_LIMIT,
    ))
}
impl Studio {
    fn storage(&self) -> io::Result<Store> {
        Store::for_file(&project::config_path(
            self.directory
                .as_deref()
                .or(self.root.as_deref())
                .unwrap_or(Path::new("")),
        )?)
    }
    pub fn open_history(&mut self, refresh: bool) {
        let mut browser = Browser {
            refresh,
            ..Default::default()
        };
        match self.storage().and_then(|s| s.list()) {
            Ok(jobs) => browser.jobs = jobs,
            Err(e) => browser.error = e.to_string(),
        }
        self.panel = Some(Panel::History(Box::new(browser)))
    }
    pub fn history_settings(&mut self, ui: &mut egui::Ui) {
        ark_desktop::preferences::section(ui, tr("File History", "Filhistorikk"));
        let store = match self.storage() {
            Ok(store) => store,
            Err(e) => {
                ui.label(e.to_string());
                return;
            }
        };
        let id = egui::Id::unique("history-usage");
        let mut data = ui
            .data(|d| d.get_temp::<(String, u64)>(id))
            .unwrap_or_else(|| summaries(&store).unwrap_or_else(|e| (e.to_string(), 1)));
        ui.label(&data.0)
            .on_hover_text(store.dir.display().to_string());
        let confirm = tr(
            "Remove completed actions for all projects on this computer? Open and unresolved actions are protected.",
            "Fjerne fullførte handlinger for alle prosjekter på denne maskinen? Åpne og uavklarte handlinger er beskyttet.",
        );
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("30 days · Limit", "30 dager · Grense"));
            let mut gb = data.1;
            let limit = egui::DragValue::new(&mut gb).range(1..=10000).suffix(" GB");
            if ui.add(limit).changed() {
                match store.set_limit(gb * history::DEFAULT_LIMIT) {
                    Ok(()) => data.1 = gb,
                    Err(e) => data.0 = e.to_string(),
                }
            }
            if ui.button(tr("Clear History…", "Rydd historikk…")).clicked()
                && native::confirm_output(tr("Clear file history?", "Rydde filhistorikk?"), confirm)
            {
                let result = store
                    .clear(None)
                    .and_then(|n| Ok((n, summaries(&store)?.0)));
                data.0 = match result {
                    Ok((n, usage)) => {
                        tr_format!("{usage} · {n} protected", "{usage} · {n} beskyttet")
                    }
                    Err(e) => e.to_string(),
                };
            }
            if !self.settings_over_form && ui.button(tr("View history", "Vis historikk")).clicked()
            {
                self.open_history(false);
            }
        });
        ui.data_mut(|d| d.insert_temp(id, data));
    }
}
fn describe(job: &Folder, i: usize) -> io::Result<(String, bool, bool)> {
    let path = &job.header.paths[i];
    let copy = job.backup(i).is_file() && job.original(i).is_ok();
    let Ok(state) = job.state(i) else {
        return Ok((
            tr(
                "Unreadable receipt · check the copy manually",
                "Uleselig kvittering · kontroller kopien manuelt",
            )
            .into(),
            false,
            copy,
        ));
    };
    let ready = copy && matches!(state, State::Complete(_)) && job.verify(i).is_ok();
    let status = match state {
        State::Complete(_) if ready => tr("Ready to restore", "Klar til gjenoppretting").into(),
        State::Complete(_) if !copy => {
            tr("Copy missing or changed", "Kopi mangler eller er endret").into()
        }
        State::Complete(_) => tr(
            "Changed or missing · compare",
            "Endret eller mangler · sammenlign",
        )
        .into(),
        State::Pending => tr(
            "No receipt · check manually",
            "Ingen kvittering · kontroller manuelt",
        )
        .into(),
        State::Prepared => {
            let r = job.record(i)?;
            let status = match file_io::read(path) {
                Ok((_, v)) if v == r.before => tr("Original unchanged", "Original uendret"),
                Ok((s, _)) if Sha256::digest(s.as_bytes())[..] == r.digest => {
                    tr("Matches proposed content", "Samsvarer med forslag")
                }
                _ => tr("Changed or missing", "Endret eller mangler"),
            };
            tr_format!(
                "Unresolved · {status} · review manually",
                "Uavklart · {status} · kontroller manuelt"
            )
        }
        State::Skipped(e) => tr_format!("Skipped · {e}", "Hoppet over · {e}"),
        State::Failed(e) => tr_format!("Failed · {e}", "Mislyktes · {e}"),
        State::Imported => tr("Imported · copy only", "Importert · kun kopi").into(),
    };
    Ok((status, ready, copy))
}
#[cfg(test)]
#[test]
fn older_copies_are_imported_only_as_copies() {
    let d = crate::tests::Folder::new("old copies");
    let path = d.put("Plan.md 2.bak", "old");
    d.put("Plan.md", "new");
    d.put("other.bak", "unknown");
    let files = old_files(&d.0).unwrap();
    assert_eq!(files.len(), 1);
    let job = import(&[&files[0]]).unwrap();
    assert!(matches!(job.state(0).unwrap(), State::Imported));
    assert!(job.verify(0).is_err());
    assert_eq!(job.original(0).unwrap(), "old");
    assert_eq!(fs::read_to_string(path).unwrap(), "old");
}
fn old_files(root: &Path) -> io::Result<Vec<Old>> {
    let mut todo = vec![root.to_owned()];
    let mut files = vec![];
    while let Some(dir) = todo.pop() {
        for item in fs::read_dir(dir)? {
            let entry = item?;
            let path = entry.path();
            if entry.file_name().to_string_lossy().starts_with('.') || fs::read_link(&path).is_ok()
            {
                continue;
            }
            let kind = entry.file_type()?;
            if kind.is_dir()
                && !path
                    .extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case("app"))
            {
                todo.push(path);
                continue;
            }
            if !kind.is_file()
                || !path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("bak"))
            {
                continue;
            }
            let mut target = path.with_extension("");
            if !library::markdown(&target)
                && let Some((name, n)) = target
                    .file_name()
                    .and_then(|s| s.to_str())
                    .and_then(|s| s.rsplit_once(' '))
                && n.parse::<usize>().is_ok()
            {
                target = path.with_file_name(name)
            }
            if !library::markdown(&target) {
                continue;
            }
            let meta = entry.metadata()?;
            let time = native::history_time(
                meta.modified()?
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs(),
            );
            let info = format!("{} · {time} · {} B", path.display(), meta.len());
            files.push(Old {
                stamp: file_io::revision(&path)?,
                path,
                info,
                target,
            })
        }
    }
    Ok(files)
}
fn import(files: &[&Old]) -> io::Result<Folder> {
    let mut tx = Transaction::prepare(
        files
            .first()
            .and_then(|o| o.path.parent())
            .ok_or_else(file_io::changed)?
            .to_owned(),
        Kind::Import,
        files.iter().map(|o| o.path.clone()).collect(),
    )?;
    for (i, old) in files.iter().enumerate() {
        tx.save(i, &old.stamp, "", || Ok(()))?;
        tx.folder.original(i)?;
    }
    let copy = tx.folder.clone();
    tx.finish()?;
    Ok(copy)
}
fn compare(a: String, path: &Path) -> (String, String) {
    let b = file_io::read(path)
        .map(|r| r.0)
        .unwrap_or_else(|e| e.to_string());
    (a, b)
}
impl Browser {
    fn back(&mut self) {
        if self.comparison.take().is_some() {
            return;
        }
        self.page = None;
        self.old = None;
        self.selected.clear();
        self.error.clear();
    }
    fn details(&mut self, ui: &mut egui::Ui) -> io::Result<()> {
        let page = self.page.as_ref().unwrap();
        let job = &page.job;
        let checked = &mut self.selected;
        ui.strong(format!(
            "{} · {}",
            native::history_time(job.header.time),
            job.header.root.display()
        ));
        ui.label(tr(
            "A copy can predate the last saved edit. Compare before restoring.",
            "En kopi kan være eldre enn siste lagring. Sammenlign før gjenoppretting.",
        ));
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(tr(
                    "Select restorable documents",
                    "Velg gjenopprettbare dokumenter",
                ))
                .clicked()
            {
                checked.extend(
                    page.rows
                        .iter()
                        .enumerate()
                        .filter(|(i, r)| r.1 && !project(&job.header.paths[*i]))
                        .map(|(i, _)| i),
                );
            }
            if ui.button(tr("Clear selection", "Tøm utvalg")).clicked() {
                checked.clear()
            }
        });
        for (i, (status, ready, copy)) in page.rows.iter().enumerate() {
            let path = &job.header.paths[i];
            let relative = path.strip_prefix(&job.header.root).unwrap_or(path);
            ui.separator();
            let mut on = checked.contains(&i);
            if ui
                .add_enabled(
                    *ready,
                    egui::Checkbox::new(&mut on, relative.display().to_string()),
                )
                .on_hover_text(path.display().to_string())
                .changed()
            {
                if on {
                    checked.insert(i);
                } else {
                    checked.remove(&i);
                }
            }
            if project(path) {
                ui.label(tr("Restores project settings, categories, reading order and document links. Compare both project files first.","Tilbakestiller prosjektinnstillinger, kategorier, leserekkefølge og dokumentkoblinger. Sammenlign prosjektfilene først."));
            }
            let (view, save) = ui
                .horizontal_wrapped(|ui| {
                    ui.weak(status);
                    let view = *copy && ui.button(tr("Compare", "Sammenlign")).clicked();
                    let save = *copy
                        && ui
                            .button(if !path.exists() && job.header.kind != Kind::Import {
                                tr("Create from copy…", "Opprett fra kopi…")
                            } else {
                                tr("Save as copy…", "Lagre som kopi…")
                            })
                            .clicked();
                    (view, save)
                })
                .inner;
            if view {
                self.comparison = Some(compare(job.original(i)?, path))
            }
            if save {
                let name = if job.header.kind == Kind::Import {
                    path.with_extension("md")
                } else {
                    path.clone()
                };
                if let Some(out) = native::save_document_in(
                    path.parent().unwrap_or(Path::new("")),
                    &name.file_name().unwrap_or_default().to_string_lossy(),
                ) {
                    file_io::write_checked(&out, job.original(i)?.as_bytes(), None)?;
                    self.error = tr_format!("Saved {}", "Lagret {}", out.display());
                    self.refresh = true;
                }
            }
        }
        Ok(())
    }
    fn body(&mut self, ui: &mut egui::Ui, app: &Studio) -> io::Result<()> {
        if let Some((old, new)) = &self.comparison {
            ui.columns(2, |c| {
                c[0].strong(tr("Earlier version", "Tidligere versjon"));
                c[1].strong(tr("Current file", "Gjeldende fil"));
                c[0].add(egui::Label::new(old).wrap().selectable(true));
                c[1].add(egui::Label::new(new).wrap().selectable(true));
            });
            return Ok(());
        }
        if self.page.is_some() {
            return self.details(ui);
        }
        if let Some(files) = &self.old {
            ui.label(tr(
                "Choose the copies to import. Their origin cannot be verified.",
                "Velg kopier for import. Opphavet kan ikke bekreftes.",
            ));
            if files.is_empty() {
                ui.label(tr("No older copies found.", "Fant ingen eldre kopier."));
            }
            for (i, old) in files.iter().enumerate() {
                let mut on = self.selected.contains(&i);
                if ui.checkbox(&mut on, &old.info).changed() {
                    if on {
                        self.selected.insert(i);
                    } else {
                        self.selected.remove(&i);
                    }
                }
                if ui.button(tr("Compare", "Sammenlign")).clicked() {
                    self.comparison = Some(compare(file_io::read(&old.path)?.0, &old.target));
                }
            }
            return Ok(());
        }
        let store = app.storage()?;
        ui.label(tr("Private copies on this computer. Keep separate backups when moving or sharing a project.","Private kopier på denne maskinen. Ta egen sikkerhetskopi når du flytter eller deler prosjektet."));
        ui.weak(store.dir.display().to_string());
        if ui
            .button(tr("Review older copies…", "Gjennomgå eldre kopier…"))
            .clicked()
            && let Some(root) = native::existing_folder()
        {
            self.old = Some(old_files(&root)?);
        }
        if self.jobs.is_empty() {
            ui.label(tr("No previous versions.", "Ingen tidligere versjoner."));
        }
        let mut remove = None;
        for job in &self.jobs {
            ui.separator();
            if job.header.kind == Kind::Unreadable || job.size_unknown {
                ui.strong(tr(
                    "Cannot verify this action. Its files are protected.",
                    "Kan ikke kontrollere denne handlingen. Filene er beskyttet.",
                ));
                ui.label(tr("Copy any .copy files to another folder before opening them. Check their contents before saving.", "Kopier eventuelle .copy-filer til en annen mappe før du åpner dem. Sjekk innholdet før du lagrer."));
                if ui
                    .button(tr("Show history folder", "Vis historikkmappe"))
                    .on_hover_text(job.path.display().to_string())
                    .clicked()
                {
                    crate::ui::show_file(&job.path);
                }
                if job.header.kind == Kind::Unreadable {
                    continue;
                }
            }
            let title = format!(
                "{} · {} · {}/{} {}",
                native::history_time(job.header.time),
                job.header.kind.label(),
                job.completed,
                job.header.paths.len(),
                tr("completed", "fullført")
            );
            if ui.button(title).clicked() {
                let lease = job.hold()?;
                let rows = (0..job.header.paths.len())
                    .map(|i| describe(job, i).unwrap_or_else(|e| (e.to_string(), false, false)))
                    .collect();
                self.page = Some(Details {
                    job: job.clone(),
                    _lease: lease,
                    rows,
                });
            }
            ui.label(job.header.root.display().to_string());
            ui.horizontal_wrapped(|ui| {
                if !job.closed {
                    ui.strong(tr(
                        "Active or interrupted · check files",
                        "Aktiv eller avbrutt · sjekk filene",
                    ));
                } else {
                    ui.weak(tr_format!(
                        "Expires {}",
                        "Utløper {}",
                        native::history_time(job.header.time.saturating_add(history::RETENTION))
                    ));
                }
                if ui
                    .small_button(tr("Clear for this folder…", "Rydd for denne mappen…"))
                    .clicked()
                {
                    remove = Some(job.header.root.clone())
                }
            });
        }
        if let Some(root) = remove
            && native::confirm_output(
                tr(
                    "Clear completed history for this folder?",
                    "Fjerne fullført historikk for mappen?",
                ),
                &root.display().to_string(),
            )
        {
            let n = store.clear(Some(&root))?;
            self.jobs = store.list()?;
            self.error = tr_format!("Protected actions · {n}", "Beskyttede handlinger · {n}");
        }
        Ok(())
    }
    fn execute(&mut self, app: &mut Studio, ctx: &Context) -> io::Result<bool> {
        if self.selected.is_empty() {
            return Ok(false);
        }
        if let Some(p) = &self.page {
            let files = self
                .selected
                .iter()
                .map(|&i| update::Receipt::reopen(&p.job, i))
                .collect::<io::Result<Vec<_>>>()?;
            if native::confirm_output(
                tr("Restore selected files?", "Gjenopprette valgte filer?"),
                tr(
                    "Current versions will be saved to history. Later edits are protected.",
                    "Gjeldende versjoner lagres i historikken. Senere endringer er beskyttet.",
                ),
            ) {
                app.begin(ctx, Work::Restore(files));
                if app.job.is_none() {
                    self.error = app.notice.clone();
                }
                return Ok(app.job.is_some());
            }
        } else if let Some(old) = &self.old {
            let files = self.selected.iter().map(|&i| &old[i]).collect::<Vec<_>>();
            let folder = import(&files)?;
            let _lease = folder.hold()?;
            if native::confirm_output(
                tr(
                    "Move imported copies to Trash?",
                    "Flytte importerte kopier til papirkurven?",
                ),
                tr(
                    "Only verified, unchanged .bak files will be moved. Cancel to keep them.",
                    "Bare kontrollerte, uendrede .bak-filer flyttes. Avbryt for å beholde dem.",
                ),
            ) {
                for (i, o) in files.iter().enumerate() {
                    folder.original(i)?;
                    if file_io::revision(&o.path)? != o.stamp {
                        return Err(file_io::changed());
                    }
                    native::move_to_trash(&o.path)?;
                }
            }
            self.back();
            self.jobs = app.storage()?.list()?;
        }
        Ok(false)
    }
    pub fn show(&mut self, ctx: &Context, app: &mut Studio) -> bool {
        let sub = self.page.is_some() || self.old.is_some();
        let comparing = self.comparison.is_some();
        let id = (sub, comparing);
        let importing = self.old.is_some();
        let checked = self.selected.len();
        let r = dialog::show(
            ctx,
            ("history", tr("File History", "Filhistorikk")),
            dialog::Size::Large,
            |_| {},
            id,
            |ui| {
                dialog::body_frame()
                    .show(ui, |ui| {
                        if !self.error.is_empty() {
                            ui.label(&self.error);
                        }
                        if let Err(e) = self.body(ui, app) {
                            self.error = e.to_string()
                        }
                    })
                    .inner
            },
            |ui, ()| {
                let close = ui.button(tr("Done", "Ferdig")).clicked();
                let back = (sub || comparing) && ui.button(tr("Back", "Tilbake")).clicked();
                let action = if importing {
                    tr("Import", "Importer")
                } else {
                    tr("Restore", "Gjenopprett")
                };
                let run = sub
                    && !comparing
                    && checked > 0
                    && ui
                        .add(chrome::primary(&format!("{action} · {}", checked)))
                        .clicked();
                (close, back, run)
            },
        );
        if r.inner.2 {
            match self.execute(app, ctx) {
                Ok(done) => return done,
                Err(e) => self.error = e.to_string(),
            }
        }
        if r.inner.1 || r.should_close() && sub {
            self.back();
            return false;
        }
        if r.inner.0 || r.should_close() {
            if self.refresh {
                app.refresh(ctx)
            }
            return true;
        }
        false
    }
}
