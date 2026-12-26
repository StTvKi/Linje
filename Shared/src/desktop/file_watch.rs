//! Only the periodic status check runs off the UI thread. Saving still verifies
//! the destination synchronously and never trusts a background result.
use crate::file_io::{self, Revision};
use eframe::egui::Context;
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};

const INTERVAL: Duration = Duration::from_secs(2);

#[derive(Default)]
pub struct FileWatch {
    next: Option<Instant>,
    full_due: Option<Instant>,
    focused: bool,
    pending: Option<Receiver<(bool, Option<bool>)>>,
    target: Option<(PathBuf, Option<Revision>)>,
    pub changed: bool,
    pub read_only: bool,
    pub unavailable: bool,
}

impl FileWatch {
    /// Discard the result even if the same path is reopened. Keep the receiver
    /// until completion so repeated document switches cannot queue more work.
    pub fn reset(&mut self) {
        self.target = None;
        self.next = None;
        self.full_due = None;
        self.changed = false;
        self.unavailable = false;
        self.read_only = false;
    }

    pub fn conflict_label(&self) -> &'static str {
        use crate::locale::pick as tr;
        if self.unavailable {
            tr("File unavailable…", "Fil utilgjengelig…")
        } else {
            tr("File changed on disk…", "Filen er endret på disken…")
        }
    }

    pub fn update(&mut self, ctx: &Context, path: Option<&Path>, saved: Option<&Revision>) {
        self.poll(ctx, path, saved, false);
    }

    // Binder needs the exact revision used by the publishing checks, including
    // harmless touches. Editors can tolerate timestamp-only changes.
    pub fn indexed(&mut self, ctx: &Context, path: &Path, saved: &Revision) {
        self.poll(ctx, Some(path), Some(saved), true);
    }

    fn poll(&mut self, ctx: &Context, path: Option<&Path>, saved: Option<&Revision>, exact: bool) {
        let focused = ctx.input(|i| i.focused);
        if focused && !self.focused {
            self.next = None;
            self.full_due = None;
            if self.pending.is_some() {
                self.target = None;
            }
        }
        self.focused = focused;
        let interval = if focused {
            INTERVAL
        } else {
            Duration::from_secs(10)
        };
        // Auto Save can replace the revision while we are waiting for a
        // worker or for the next scheduled check.
        if self.target.as_ref().is_some_and(|(checked, revision)| {
            path != Some(checked.as_path()) || saved != revision.as_ref()
        }) {
            self.reset();
        }
        if let Some(rx) = &self.pending {
            let (changed, readonly) = match rx.try_recv() {
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => (true, None),
                Ok(changed) => changed,
            };
            self.pending = None;
            if self.target.is_some() {
                self.changed = changed;
                self.read_only = readonly == Some(true);
                self.unavailable = readonly.is_none();
                self.next = Some(Instant::now() + interval);
            }
        }
        let Some(path) = path else {
            self.reset();
            return;
        };
        if let Some(next) = self.next
            && next > Instant::now()
        {
            ctx.request_repaint_after(next.saturating_duration_since(Instant::now()));
            return;
        }
        let (send, receive) = mpsc::sync_channel(1);
        let path = path.to_owned();
        let mut revision = saved.cloned();
        let now = Instant::now();
        let full = self.changed || self.full_due.is_none_or(|at| now >= at);
        if full {
            self.full_due = Some(now + Duration::from_secs(if focused { 30 } else { 120 }));
        }
        let repaint = ctx.clone();
        self.target = Some((path.clone(), revision.clone()));
        let worker = thread::Builder::new()
            .name("file-check".into())
            .spawn(move || {
                let changed = match revision.as_ref() {
                    Some(saved) if !full && saved.unchanged_metadata(&path).unwrap_or(false) => {
                        false
                    }
                    Some(saved) if exact => file_io::revision(&path).as_ref().ok() != Some(saved),
                    _ => file_io::external_change(Some(&path), &mut revision).unwrap_or(true),
                };
                let readonly = path
                    .symlink_metadata()
                    .ok()
                    .filter(|m| m.is_file())
                    .map(|m| m.permissions().readonly());
                if send.send((changed, readonly)).is_ok() {
                    repaint.request_repaint();
                }
            });
        if worker.is_ok() {
            self.pending = Some(receive);
        } else {
            self.changed = true;
            self.next = Some(Instant::now() + INTERVAL);
            ctx.request_repaint_after(INTERVAL);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn finish(watch: &mut FileWatch, ctx: &Context, path: &Path, saved: &Revision) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while watch.pending.is_some() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(1));
            watch.update(ctx, Some(path), Some(saved));
        }
    }

    #[test]
    fn background_check_detects_edits_missing_files_and_stale_results() {
        let ctx = Context::default();
        let path = std::env::temp_dir().join(format!("Linje blå {}.md", std::process::id()));
        let saved = file_io::write_checked(&path, b"before", None).unwrap();
        let mut watch = FileWatch::default();
        watch.update(&ctx, None, None);
        assert!(watch.pending.is_none() && watch.next.is_none());
        watch.update(&ctx, Some(&path), Some(&saved));
        assert!(watch.pending.is_some());
        finish(&mut watch, &ctx, &path, &saved);
        assert!(!watch.changed && watch.next.is_some());

        let original = fs::metadata(&path).unwrap().permissions();
        let mut read_only = original.clone();
        read_only.set_readonly(true);
        fs::set_permissions(&path, read_only).unwrap();
        watch.next = None;
        watch.update(&ctx, Some(&path), Some(&saved));
        finish(&mut watch, &ctx, &path, &saved);
        assert!(watch.read_only && !watch.changed);
        assert!(file_io::write_checked(&path, b"danger", Some(&saved)).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"before");
        fs::set_permissions(&path, original).unwrap();
        fs::write(&path, "edited").unwrap();
        watch.next = None;
        watch.update(&ctx, Some(&path), Some(&saved));
        finish(&mut watch, &ctx, &path, &saved);
        assert!(watch.changed);
        assert!(file_io::write_checked(&path, b"danger", Some(&saved)).is_err());

        // Simulate a delayed warning arriving immediately after Auto Save.
        let current = file_io::revision(&path).unwrap();
        watch.update(&ctx, Some(&path), Some(&current));
        assert!(!watch.changed && watch.pending.is_some());
        finish(&mut watch, &ctx, &path, &current);

        let (send, receive) = mpsc::channel();
        watch.pending = Some(receive);
        watch.target = Some((path.clone(), Some(saved)));
        watch.next = None;
        watch.changed = false;
        watch.update(&ctx, Some(&path), Some(&current));
        send.send((true, None)).unwrap();
        watch.update(&ctx, Some(&path), Some(&current));
        assert!(!watch.changed && watch.pending.is_some());
        finish(&mut watch, &ctx, &path, &current);
        assert!(!watch.changed);

        fs::remove_file(&path).unwrap();
        watch.next = None;
        watch.update(&ctx, Some(&path), Some(&current));
        finish(&mut watch, &ctx, &path, &current);
        assert!(watch.changed && watch.unavailable);
    }

    #[test]
    fn periodic_full_check_still_catches_preserved_timestamp() {
        let ctx = Context::default();
        let path = std::env::temp_dir().join(format!("Linje same ø {}.md", std::process::id()));
        let saved = file_io::write_checked(&path, b"before", None).unwrap();
        let time = fs::metadata(&path).unwrap().modified().unwrap();
        let mut watch = FileWatch::default();
        watch.update(&ctx, Some(&path), Some(&saved));
        finish(&mut watch, &ctx, &path, &saved);
        fs::write(&path, "edited").unwrap();
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(time)
            .unwrap();
        watch.full_due = None;
        watch.next = None;
        watch.update(&ctx, Some(&path), Some(&saved));
        finish(&mut watch, &ctx, &path, &saved);
        assert!(watch.changed);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn reopening_the_same_file_invalidates_an_unfinished_check() {
        let ctx = Context::default();
        let path = Path::new("reopened.md");
        let (send, receive) = mpsc::channel();
        let mut watch = FileWatch {
            target: Some((path.to_owned(), None)),
            pending: Some(receive),
            ..Default::default()
        };
        watch.reset();
        watch.update(&ctx, Some(path), None);
        send.send((true, None)).unwrap();
        watch.update(&ctx, Some(path), None);
        assert!(!watch.changed && watch.pending.is_some());
    }

    #[test]
    #[ignore = "compare synchronous file checks and UI scheduling in release mode"]
    fn file_watch_performance() {
        let ctx = Context::default();
        let path =
            std::env::temp_dir().join(format!("Linje performance {}.md", std::process::id()));
        println!(
            "KiB,read_median_ms,read_p95_ms,dispatch_median_ms,dispatch_p95_ms,metadata_median_ms"
        );
        for kib in [64, 1024, 8192, 16384] {
            let saved = file_io::write_checked(&path, &vec![b'x'; kib * 1024], None).unwrap();
            let mut watch = FileWatch::default();
            let mut read = [0.0; 61];
            let mut dispatch = [0.0; 61];
            let mut metadata = [0.0; 61];
            for ((sync, start_worker), probe) in
                read.iter_mut().zip(&mut dispatch).zip(&mut metadata)
            {
                let start = Instant::now();
                assert!(saved.unchanged_metadata(&path).unwrap());
                assert!(path.symlink_metadata().unwrap().is_file());
                *probe = start.elapsed().as_secs_f64() * 1000.;
                let mut revision = Some(saved.clone());
                let start = Instant::now();
                assert!(!file_io::external_change(Some(&path), &mut revision).unwrap());
                *sync = start.elapsed().as_secs_f64() * 1000.0;
                watch.next = None;
                let start = Instant::now();
                watch.update(&ctx, Some(&path), Some(&saved));
                *start_worker = start.elapsed().as_secs_f64() * 1000.0;
                assert!(watch.pending.is_some());
                finish(&mut watch, &ctx, &path, &saved);
                assert!(!watch.changed);
            }
            read.sort_by(f64::total_cmp);
            dispatch.sort_by(f64::total_cmp);
            metadata.sort_by(f64::total_cmp);
            println!(
                "{kib},{:.3},{:.3},{:.3},{:.3},{:.3}",
                read[30], read[57], dispatch[30], dispatch[57], metadata[30]
            );
            fs::remove_file(&path).unwrap();
        }
    }
}
