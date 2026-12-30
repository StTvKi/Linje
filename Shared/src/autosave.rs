//! The UI thread serializes writes. Timers carry deadlines only, never an old buffer.
//! Recovery is bounded even during uninterrupted typing. File saves wait for a pause.
use crate::document::Recovery;
use crate::locale::pick as tr;
use eframe::egui;
use std::{
    io,
    path::Path,
    time::{Duration, Instant},
};

pub trait Source {
    fn path(&self) -> Option<&Path>;
    fn dirty(&self) -> bool;
    fn save_original(&mut self) -> io::Result<()>;
}

const SAVE_DELAY: Duration = Duration::from_millis(1500);
const INTERVAL: Duration = Duration::from_millis(400);
const RETRY: Duration = Duration::from_secs(5);

// Products can retain their existing locked draft format while sharing deadlines,
// retry handling, file writes and status reporting.
pub trait DraftStore {
    fn clear(&mut self) -> io::Result<()>;
}

pub trait DraftFor<D>: DraftStore + Sized {
    fn protect(slot: &mut Option<Self>, directory: &Path, doc: &D) -> io::Result<()>;
}

impl DraftStore for Recovery {
    fn clear(&mut self) -> io::Result<()> {
        Recovery::clear(self)
    }
}

impl<D: serde::Serialize> DraftFor<D> for Recovery {
    fn protect(slot: &mut Option<Self>, directory: &Path, doc: &D) -> io::Result<()> {
        Recovery::protect(slot, directory, doc)
    }
}

pub struct Autosave<S = Recovery> {
    directory: Option<std::path::PathBuf>,
    store: Option<S>,
    due: Option<Instant>,
    error: Option<String>,
    file_due: Option<Instant>,
    failure: Option<String>,
    checkpointed: bool,
    recovered: bool,
    was_focused: bool,
}

impl<S> Default for Autosave<S> {
    fn default() -> Self {
        Self {
            directory: None,
            store: None,
            due: None,
            error: None,
            file_due: None,
            failure: None,
            checkpointed: false,
            recovered: false,
            was_focused: false,
        }
    }
}

impl Autosave {
    pub fn open<T>(
        base: Option<&Path>,
        restore: impl FnOnce(&Recovery) -> io::Result<Option<T>>,
    ) -> (Self, io::Result<Option<T>>) {
        let Some(base) = base else {
            return (Self::default(), Ok(None));
        };
        let directory = base.join("Recovery");
        let store = match Recovery::session(&directory) {
            Ok(store) => store,
            Err(error) => {
                return (
                    Self {
                        directory: Some(directory),
                        error: Some(error.to_string()),
                        ..Self::default()
                    },
                    Err(error),
                );
            }
        };
        let result = restore(&store);
        // Keep an unreadable draft intact. A quarantined draft leaves an empty slot.
        let store = if result.is_ok() || store.can_start_fresh() {
            Some(store)
        } else {
            Recovery::fresh(&base.join("Recovery")).ok()
        };
        (
            Self {
                directory: Some(directory),
                error: store
                    .is_none()
                    .then(|| tr("Recovery unavailable", "Gjenoppretting utilgjengelig").into()),
                store,
                recovered: matches!(result, Ok(Some(_))),
                checkpointed: matches!(result, Ok(Some(_))),
                ..Self::default()
            },
            result,
        )
    }
}

impl<S: DraftStore> Autosave<S> {
    pub fn with_directory(directory: std::path::PathBuf) -> Self {
        Self {
            directory: Some(directory),
            ..Self::default()
        }
    }

    pub fn eligible(&self, doc: &impl Source) -> bool {
        doc.path().is_some() && !self.recovered
    }
    fn active(&self, preferred: bool, doc: &impl Source) -> bool {
        preferred && self.eligible(doc)
    }

    pub fn schedule(&mut self, preferred: bool, doc: &impl Source) {
        let now = Instant::now();
        // A full or offline volume should not be retried at typing speed.
        if self.directory.is_some() && (self.error.is_none() || self.due.is_none() || !doc.dirty())
        {
            if !self.checkpointed || !doc.dirty() {
                self.due = Some(now);
            } else {
                self.due.get_or_insert(now + INTERVAL);
            }
        }
        self.set_enabled(preferred, doc);
    }

    pub fn set_enabled(&mut self, preferred: bool, doc: &impl Source) {
        self.file_due =
            (self.active(preferred, doc) && doc.dirty()).then(|| Instant::now() + SAVE_DELAY);
        if !doc.dirty() || self.file_due.is_some() {
            self.failure = None;
        }
    }

    pub fn failed(&mut self, message: impl ToString) {
        self.file_due = None;
        self.failure = Some(message.to_string());
        if self.directory.is_some() {
            self.due = Some(Instant::now());
        }
    }

    pub fn label(&self, preferred: bool, doc: &impl Source) -> &'static str {
        if self.failure.is_some() {
            tr("Could not save", "Kunne ikke lagre")
        } else if doc.path().is_none() {
            tr("Not saved yet", "Ikke lagret ennå")
        } else if doc.dirty() {
            // A scheduled save and a recovery checkpoint are not file writes.
            tr("Unsaved changes", "Ulagrede endringer")
        } else if self.active(preferred, doc) {
            tr("All changes saved", "Alle endringer er lagret")
        } else {
            tr("Saved", "Lagret")
        }
    }

    pub fn clear(&mut self) -> io::Result<()> {
        if let Some(store) = &mut self.store {
            store.clear()?;
        }
        self.due = None;
        self.file_due = None;
        self.failure = None;
        self.recovered = false;
        self.checkpointed = false;
        self.error = None;
        Ok(())
    }

    pub(crate) fn failure(&self) -> Option<&str> {
        self.failure.as_deref()
    }

    pub fn recovery_failed(&self) -> bool {
        self.error.is_some()
    }

    pub fn recovery_warning(&mut self, ui: &mut egui::Ui) {
        if let Some(error) = &self.error
            && ui
                .button(
                    egui::RichText::new(tr("Recovery · Retry", "Utkast · Prøv igjen"))
                        .color(ui.visuals().warn_fg_color),
                )
                .on_hover_text(format!(
                    "{}\n{error}",
                    tr(
                        "Draft storage failed. Save a copy now. Retrying automatically.",
                        "Kunne ikke lagre utkast. Lagre en kopi nå. Prøver igjen automatisk."
                    )
                ))
                .clicked()
        {
            self.due = Some(Instant::now());
            ui.ctx().request_repaint();
        }
    }

    // A committed write stays committed even if removing its checkpoint fails.
    pub fn saved(&mut self) {
        self.file_due = None;
        self.failure = None;
        self.recovered = false;
        if let Err(error) = self.clear() {
            self.error = Some(error.to_string());
            self.due = Some(Instant::now() + RETRY);
        }
    }

    /// Check the current preference at the write boundary as well as when
    /// scheduling. Closing a window must only checkpoint the recovery draft.
    pub fn tick<D: Source>(
        &mut self,
        ctx: &egui::Context,
        preferred: bool,
        doc: &mut D,
    ) -> io::Result<()>
    where
        S: DraftFor<D>,
    {
        // Protect edits before a switch, sleep or logout without advancing file saves.
        let focused = ctx.input(|i| i.focused);
        self.checkpoint(ctx, self.was_focused && !focused, doc);
        self.was_focused = focused;
        if !self.active(preferred, doc) {
            self.file_due = None;
        }
        if let Some(deadline) = self.file_due {
            let now = Instant::now();
            if now < deadline {
                ctx.request_repaint_after(deadline - now);
            } else {
                self.file_due = None;
                if doc.path().is_some() && doc.dirty() {
                    if let Err(error) = doc.save_original() {
                        self.failed(&error);
                        self.checkpoint(ctx, true, doc);
                        ctx.request_repaint();
                        return Err(error);
                    }
                    self.saved();
                    ctx.request_repaint();
                }
            }
        }
        Ok(())
    }

    pub fn checkpoint<D: Source>(&mut self, ctx: &egui::Context, force: bool, doc: &D)
    where
        S: DraftFor<D>,
    {
        if self.due.is_none() {
            return;
        }
        let dirty = doc.dirty();
        self.write_draft(ctx, force, |store, dir| {
            if dirty {
                S::protect(store, dir, doc)
            } else {
                store.as_mut().map_or(Ok(()), DraftStore::clear)
            }
        });
        if self.due.is_none() {
            self.checkpointed = dirty;
        }
    }

    fn write_draft(
        &mut self,
        ctx: &egui::Context,
        force: bool,
        checkpoint: impl FnOnce(&mut Option<S>, &Path) -> io::Result<()>,
    ) {
        let (Some(dir), Some(deadline)) = (&self.directory, self.due) else {
            return;
        };
        let now = Instant::now();
        if !force && now < deadline {
            ctx.request_repaint_after(deadline - now);
            return;
        }
        match checkpoint(&mut self.store, dir) {
            Ok(()) => {
                self.due = None;
                self.error = None;
            }
            Err(error) => {
                self.due = Some(Instant::now() + RETRY);
                self.error = Some(error.to_string());
                ctx.request_repaint_after(RETRY);
            }
        }
        ctx.request_repaint();
    }

    pub fn draft_current(&self) -> bool {
        self.checkpointed && self.error.is_none() && self.due.is_none()
    }

    pub fn pending(&self) -> bool {
        self.due.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_restore_protects_the_slot_even_after_clear() {
        let dir = std::env::temp_dir().join(format!("ark-unreadable-{}", std::process::id()));
        let store = Recovery::for_window(&dir.join("Recovery")).unwrap();
        store.store_draft(&"untouched").unwrap();
        drop(store);
        let (mut autosave, result) =
            Autosave::open::<String>(Some(&dir), |_| Err(io::Error::other("invalid layout")));
        assert!(result.is_err());
        autosave.schedule(true, &crate::document::Document::default());
        assert!(autosave.pending());
        autosave.write_draft(&egui::Context::default(), true, |slot, _| {
            slot.as_ref().unwrap().store_draft(&"fresh")
        });
        assert_eq!(
            autosave
                .store
                .as_ref()
                .unwrap()
                .read_draft::<String>()
                .unwrap()
                .as_deref(),
            Some("fresh")
        );
        autosave.clear().unwrap();
        let store = Recovery::for_window(&dir.join("Recovery")).unwrap();
        assert_eq!(
            store.read_draft::<String>().unwrap().as_deref(),
            Some("untouched")
        );
        drop(store);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn retry_only_when_due_or_before_a_prompt() {
        let dir = std::env::temp_dir().join(format!("ark-retry-{}", std::process::id()));
        let ctx = egui::Context::default();
        let (mut autosave, _) = Autosave::open(Some(&dir), Recovery::restore);
        autosave.schedule(true, &crate::document::Document::default());
        autosave.write_draft(&ctx, true, |_, _| Err(io::Error::other("full")));
        assert!(autosave.pending() && autosave.error.is_some());
        autosave.write_draft(&ctx, false, |_, _| panic!("early retry"));
        autosave.write_draft(&ctx, true, |store, _| {
            store.as_ref().unwrap().store_draft(&"saved")
        });
        assert!(!autosave.pending() && autosave.error.is_none());
        drop(autosave);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[cfg(test)]
mod lifecycle {
    use super::*;
    use crate::document::Document;
    use std::{fs, process};

    #[test]
    fn competing_windows_keep_both_edits() {
        const CHILD: &str = "ARK_TEST_COMPETING_WINDOW";
        let ctx = egui::Context::default();
        if let Some(dir) = std::env::var_os(CHILD) {
            let dir = Path::new(&dir);
            let mut doc = Document::load(dir.join("Felles ø.md")).unwrap();
            let (mut saves, restored) = Autosave::open(Some(dir), Recovery::restore);
            assert!(restored.unwrap().is_none());
            doc.text.push_str(" second");
            saves.schedule(true, &doc);
            saves.tick(&ctx, true, &mut doc).unwrap();
            println!("draft ready");
            let mut signal = String::new();
            std::io::stdin().read_line(&mut signal).unwrap();
            assert_eq!(signal.trim(), "save");
            saves.file_due = Some(Instant::now());
            assert!(saves.tick(&ctx, true, &mut doc).is_err());
            assert!(doc.dirty() && saves.draft_current());
            process::exit(0);
        }
        use std::io::{BufRead, Write};
        let dir = std::env::temp_dir().join(format!("Linje windows ø {}", process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("Felles ø.md");
        fs::write(&path, "initial").unwrap();
        let mut first = Document::load(path.clone()).unwrap();
        first.text.push_str(" first");
        let (mut saves, _) = Autosave::open(Some(&dir), Recovery::restore);
        saves.schedule(false, &first);
        saves.checkpoint(&ctx, true, &first);
        let mut child = process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "autosave::lifecycle::competing_windows_keep_both_edits",
                "--nocapture",
            ])
            .env(CHILD, &dir)
            .stdin(process::Stdio::piped())
            .stdout(process::Stdio::piped())
            .spawn()
            .unwrap();
        let output = std::io::BufReader::new(child.stdout.take().unwrap());
        assert!(
            output
                .lines()
                .any(|line| line.unwrap().contains("draft ready"))
        );
        let file = fs::File::options()
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        file.try_lock().unwrap();
        writeln!(child.stdin.take().unwrap(), "save").unwrap();
        assert!(child.wait().unwrap().success());
        drop(file);
        assert_eq!(fs::read_to_string(&path).unwrap(), "initial");
        first.save(path.clone()).unwrap();
        saves.saved();
        let (mut recovered, result) = Autosave::open(Some(&dir), Recovery::restore);
        let mut second = result.unwrap().unwrap();
        assert_eq!(second.text, "initial second");
        assert!(second.external_change().unwrap());
        assert!(second.save(path.clone()).is_err());
        assert_eq!(Document::load(path).unwrap().text, "initial first");
        second.save(dir.join("Kopi.md")).unwrap();
        recovered.saved();
        drop((saves, recovered));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reserve_survives_restart_and_retries_when_both_locations_were_offline() {
        let dir = std::env::temp_dir().join(format!("Linje ø reserve {}", process::id()));
        fs::create_dir_all(&dir).unwrap();
        let ctx = egui::Context::default();
        let primary = dir.join("Recovery");
        let reserve = dir.join("Recovery-Reserve");
        fs::write(&primary, "unavailable").unwrap();
        fs::write(&reserve, "unavailable").unwrap();
        let (mut saves, restored) = Autosave::open(Some(&dir), Recovery::restore);
        assert!(restored.is_err());
        let mut doc = Document::default();
        doc.text = "First".into();
        saves.schedule(false, &doc);
        saves.tick(&ctx, false, &mut doc).unwrap();
        assert!(saves.pending() && saves.error.is_some());
        fs::remove_file(&reserve).unwrap();
        doc.text.push_str(" ø");
        saves.schedule(false, &doc);
        saves.due = Some(Instant::now());
        saves.tick(&ctx, false, &mut doc).unwrap();
        assert!(!saves.pending() && saves.error.is_none());
        assert!(reserve.join("draft.json").is_file());
        drop(saves);
        fs::remove_file(&primary).unwrap();
        let (mut saves, restored) = Autosave::open(Some(&dir), Recovery::restore);
        assert_eq!(restored.unwrap().unwrap().text, doc.text);
        saves.clear().unwrap();
        drop(saves);
        let (mut saves, restored) = Autosave::open(Some(&dir), Recovery::restore);
        assert!(restored.unwrap().is_none());
        saves.schedule(false, &doc);
        saves.tick(&ctx, false, &mut doc).unwrap();
        assert!(primary.join("draft.json").is_file());
        drop(saves);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn debounce_tracks_latest_revision_and_recovery_ignores_preference() {
        let dir = std::env::temp_dir().join(format!("Linje lagring ø {}", process::id()));
        let path = dir.join("Ærlig tekst.md");
        let draft = dir.join("Recovery/draft.json");
        let ctx = egui::Context::default();
        let (mut saves, restored) = Autosave::open(Some(&dir), Recovery::restore);
        assert!(restored.unwrap().is_none());
        let mut doc = Document::default();
        for preferred in [false, true] {
            doc.text.push('x');
            saves.schedule(preferred, &doc);
            saves.tick(&ctx, preferred, &mut doc).unwrap();
            assert_eq!(saves.label(preferred, &doc), "Not saved yet");
            assert!(draft.is_file() && doc.path.is_none() && doc.dirty());
            assert!(saves.file_due.is_none());
        }
        let bad = dir.join("absent/one.md");
        saves.failed(doc.save(bad).unwrap_err());
        assert_eq!(saves.label(true, &doc), "Could not save");
        assert!(!saves.eligible(&doc));
        doc.save(path.clone()).unwrap();
        saves.saved();
        assert!(!draft.exists());
        assert_eq!(saves.label(false, &doc), "Saved");
        assert_eq!(saves.label(true, &doc), "All changes saved");
        let original = fs::read(&path).unwrap();
        doc.text.push('1');
        saves.schedule(true, &doc);
        let first = saves.file_due.unwrap();
        saves.tick(&ctx, true, &mut doc).unwrap();
        assert_eq!(saves.label(true, &doc), "Unsaved changes");
        assert!(draft.exists());
        std::thread::sleep(Duration::from_millis(20));
        for c in "2345".chars() {
            doc.text.push(c);
            saves.schedule(true, &doc);
        }
        assert!(saves.file_due.unwrap() > first);
        saves.tick(&ctx, true, &mut doc).unwrap();
        assert_eq!(fs::read(&path).unwrap(), original);
        saves.set_enabled(false, &doc);
        saves.checkpoint(&ctx, true, &doc);
        assert_eq!(saves.label(false, &doc), "Unsaved changes");
        assert_eq!(fs::read(&path).unwrap(), original);
        assert_eq!(
            saves
                .store
                .as_ref()
                .unwrap()
                .restore()
                .unwrap()
                .unwrap()
                .text,
            "xx12345"
        );
        saves.set_enabled(true, &doc);
        std::thread::sleep(SAVE_DELAY);
        saves.tick(&ctx, true, &mut doc).unwrap();
        assert_eq!(Document::load(path.clone()).unwrap().text, "xx12345");
        assert!(!draft.exists() && !doc.dirty());
        // A later event cannot be acknowledged by the write that just finished.
        doc.text.push('6');
        saves.schedule(true, &doc);
        assert_eq!(saves.label(true, &doc), "Unsaved changes");
        fs::write(&path, "external").unwrap();
        saves.file_due = Some(Instant::now());
        assert!(saves.tick(&ctx, true, &mut doc).is_err());
        assert_eq!(saves.label(true, &doc), "Could not save");
        assert_eq!(fs::read_to_string(&path).unwrap(), "external");
        assert!(draft.is_file() && doc.dirty());
        drop(saves);
        let (mut saves, result) = Autosave::open(Some(&dir), Recovery::restore);
        let mut doc = result.unwrap().unwrap();
        assert_eq!(doc.text, "xx123456");
        assert!(doc.dirty());
        saves.tick(&ctx, true, &mut doc).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "external");
        assert_eq!(saves.label(true, &doc), "Unsaved changes");
        saves.clear().unwrap();
        drop(saves);
        assert!(!draft.exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn disabling_auto_save_blocks_even_an_expired_timer_and_preserves_the_draft() {
        let dir = std::env::temp_dir().join(format!("Linje ø pending {}", process::id()));
        let ctx = egui::Context::default();
        let (mut saves, _) = Autosave::open(Some(&dir), Recovery::restore);
        let path = dir.join("Første fil.md");
        let mut doc = Document::from_markdown("original");
        doc.save(path.clone()).unwrap();
        let original = fs::read(&path).unwrap();
        doc.text.push_str(" endret");
        saves.schedule(true, &doc);
        saves.file_due = Some(Instant::now());
        saves.tick(&ctx, false, &mut doc).unwrap();
        assert!(saves.file_due.is_none());
        assert!(doc.dirty() && saves.draft_current());
        assert_eq!(saves.label(false, &doc), "Unsaved changes");
        assert_eq!(fs::read(&path).unwrap(), original);
        drop(saves);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn losing_focus_flushes_only_the_draft() {
        let dir = std::env::temp_dir().join(format!("Linje ø focus {}", process::id()));
        let ctx = egui::Context::default();
        let (mut saves, _) = Autosave::open(Some(&dir), Recovery::restore);
        let path = dir.join("ø.md");
        let mut doc = Document::from_markdown("saved");
        doc.save(path.clone()).unwrap();
        for (focused, text) in [(true, "first"), (false, "second")] {
            doc.text = text.into();
            saves.schedule(true, &doc);
            let _ = crate::desktop::test_frame(
                &ctx,
                egui::RawInput {
                    focused,
                    ..Default::default()
                },
                |root| {
                    let ctx = &root.ctx().clone();
                    saves.tick(ctx, true, &mut doc).unwrap();
                },
            );
        }
        assert_eq!(
            saves
                .store
                .as_ref()
                .unwrap()
                .restore()
                .unwrap()
                .unwrap()
                .text,
            "second"
        );
        assert_eq!(fs::read_to_string(path).unwrap(), "saved");
        assert!(saves.file_due.is_some());
        drop(saves);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn first_edits_survive_process_exit_without_shutdown_hooks() {
        const CHILD: &str = "ARK_TEST_CRASH_DIR";
        if let Some(base) = std::env::var_os(CHILD) {
            let ctx = egui::Context::default();
            let mut windows = Vec::new();
            for i in 0..3 {
                let (mut saves, _) = Autosave::open(Some(Path::new(&base)), Recovery::restore);
                let mut doc = Document::default();
                doc.text = format!("utkast {i}");
                saves.schedule(i == 0, &doc);
                saves.tick(&ctx, i == 0, &mut doc).unwrap();
                windows.push(saves);
            }
            process::exit(0);
        }
        let dir = std::env::temp_dir().join(format!("Linje crash {}", process::id()));
        let status = process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "autosave::lifecycle::first_edits_survive_process_exit_without_shutdown_hooks",
            ])
            .env(CHILD, &dir)
            .status()
            .unwrap();
        assert!(status.success());
        let mut texts = Vec::new();
        for _ in 0..3 {
            let (mut saves, restored) = Autosave::open(Some(&dir), Recovery::restore);
            let doc = restored.unwrap().unwrap();
            assert!(doc.dirty() && doc.path.is_none());
            texts.push(doc.text);
            saves.clear().unwrap();
        }
        texts.sort();
        assert_eq!(texts, ["utkast 0", "utkast 1", "utkast 2"]);
        assert!(
            Autosave::open(Some(&dir), Recovery::restore)
                .1
                .unwrap()
                .is_none()
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
