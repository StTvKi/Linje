//! Each running editor owns one private, atomically replaced snapshot.
//! A separate lock stays valid across replacement and dies with the process.
use super::*;
use std::{
    fs::{self, File},
    time::SystemTime,
};

pub(super) struct Recovery {
    path: PathBuf,
    _lock: File,
    revision: Option<file_io::Revision>,
    last: String,
    original: Option<PathBuf>,
}
impl Recovery {
    fn create(dir: &Path) -> io::Result<Self> {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.recursive(true).create(dir)?;
        let nonce = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_nanos();
        let path = dir.join(format!("{}-{nonce}.json", std::process::id()));
        let lock = File::create_new(path.with_extension("lock"))?;
        lock.try_lock()?;
        Ok(Self {
            path,
            _lock: lock,
            revision: None,
            last: String::new(),
            original: None,
        })
    }
    pub(super) fn clear(&mut self) -> io::Result<()> {
        if let Some(expected) = &self.revision {
            if &file_io::revision(&self.path)? != expected {
                return Err(file_io::changed());
            }
            fs::remove_file(&self.path)?;
            self.revision = None;
        }
        self.last.clear();
        Ok(())
    }
    fn snapshot(&mut self, doc: &Document) -> io::Result<()> {
        if !doc.dirty() {
            return self.clear();
        }
        let original = doc.path.as_ref().or(doc.original.as_ref());
        if self.revision.is_some() && self.last == doc.text && self.original.as_ref() == original {
            return Ok(());
        }
        let data = serde_json::to_vec(&serde_json::json!({"source":doc.text,"original":original}))?;
        self.revision = Some(file_io::write_checked(
            &self.path,
            &data,
            self.revision.as_ref(),
        )?);
        self.last.clone_from(&doc.text);
        self.original = original.cloned();
        Ok(())
    }
    fn read(path: &Path) -> io::Result<Document> {
        let (data, _) = file_io::read(path)?;
        let json: serde_json::Value = serde_json::from_str(&data)?;
        let text = json["source"].as_str().ok_or_else(|| {
            io::Error::other(tr(
                "Unreadable Linje Layout recovery file.",
                "Kan ikke lese gjenopprettingsfilen for Linje Layout.",
            ))
        })?;
        Ok(Document {
            text: text.into(),
            original: json["original"].as_str().map(PathBuf::from),
            recovered: true,
            ..Default::default()
        })
    }
}

impl ark_desktop::autosave::DraftStore for Recovery {
    fn clear(&mut self) -> io::Result<()> {
        Recovery::clear(self)
    }
}

impl ark_desktop::autosave::DraftFor<Document> for Recovery {
    fn protect(slot: &mut Option<Self>, dir: &Path, doc: &Document) -> io::Result<()> {
        if slot.is_none() {
            *slot = Some(Self::create(dir)?);
        }
        slot.as_mut().unwrap().snapshot(doc)
    }
}

impl Drop for Recovery {
    fn drop(&mut self) {
        if self.revision.is_none() {
            let _ = fs::remove_file(self.path.with_extension("lock"));
        }
    }
}

impl Editor {
    pub(super) fn start_recovery(&mut self, ctx: &Context) -> io::Result<()> {
        #[cfg(windows)]
        let dir = ark_desktop::native::Product::Folio
            .directory()
            .join("Recovery");
        #[cfg(unix)]
        let dir = std::env::home_dir()
            .ok_or_else(|| {
                io::Error::other(tr(
                    "No home folder for draft recovery.",
                    "Fant ingen hjemmemappe for gjenoppretting.",
                ))
            })?
            .join("Library/Application Support/Folio/Recovery");
        self.saves = ark_desktop::autosave::Autosave::with_directory(dir.clone());
        if !dir.try_exists()? {
            return Ok(());
        }
        // A cover request has its own draft. Offer unrelated drafts at normal launch.
        if self.design.is_some() {
            return Ok(());
        }
        for entry in fs::read_dir(&dir)? {
            let path = entry?.path();
            if path.extension().is_none_or(|e| e != "json") {
                continue;
            }
            let lock_path = path.with_extension("lock");
            let lock = File::options()
                .write(true)
                .create(true)
                .truncate(false)
                .open(&lock_path)?;
            if lock.try_lock().is_err() {
                continue;
            }
            let doc = match Recovery::read(&path) {
                Ok(d) => d,
                Err(e) => {
                    Self::report(Err(io::Error::other(ark_desktop::tr_format!(
                        "Kept unreadable draft at {}. {e}",
                        "Beholdt uleselig utkast i {}. {e}",
                        path.display()
                    ))));
                    continue;
                }
            };
            let name = doc
                .original
                .as_deref()
                .map(crate::title)
                .unwrap_or_else(|| tr("Untitled", "Uten navn").into());
            let choice = native::confirmation(
                &ark_desktop::tr_format!("Recover “{name}”?", "Gjenopprette «{name}»?"),
                tr(
                    "A local draft survived a previous session. Recover opens an unsaved copy and leaves the original file alone.",
                    "Det finnes et lokalt utkast fra en tidligere økt. Gjenoppretting åpner en ulagret kopi og lar originalfilen være uendret.",
                ),
                &[
                    tr("Recover", "Gjenopprett"),
                    tr("Later", "Senere"),
                    tr("Discard", "Forkast"),
                ],
            );
            match choice {
                0 => {
                    self.replace(ctx, doc);
                    self.saves.checkpoint(ctx, true, &self.doc);
                    if !self.saves.draft_current() {
                        return Err(io::Error::other(tr(
                            "Kept the original draft because recovery storage is unavailable.",
                            "Beholdt det opprinnelige utkastet fordi gjenopprettingsmappen er utilgjengelig.",
                        )));
                    }
                }
                2 => {}
                _ => continue,
            }
            fs::remove_file(path)?;
            fs::remove_file(lock_path)?;
            if choice == 0 {
                break;
            }
        }
        Ok(())
    }
}

#[test]
fn interrupted_drafts_preserve_original_and_refuse_external_replacement() {
    let dir = std::env::temp_dir().join(format!("folio-draft-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let mut r = Recovery::create(&dir).unwrap();
    let path = dir.join("original.layout");
    fs::write(&path, "Stored").unwrap();
    let mut doc = Document::read(path.clone()).unwrap();
    doc.text = "Row\n  Box\n    Å".into();
    r.snapshot(&doc).unwrap();
    assert!(
        File::open(r.path.with_extension("lock"))
            .unwrap()
            .try_lock()
            .is_err()
    );
    let draft = r.path.clone();
    drop(r);
    let mut copy = Recovery::read(&draft).unwrap();
    assert!(copy.dirty() && copy.path.is_none());
    assert_eq!(copy.original.as_ref(), Some(&path));
    assert_eq!(copy.text, doc.text);
    assert_eq!(fs::read_to_string(path).unwrap(), "Stored");
    let mut second = Recovery::create(&dir).unwrap();
    second.snapshot(&copy).unwrap();
    copy.text.clear();
    second.snapshot(&copy).unwrap();
    assert!(Recovery::read(&second.path).unwrap().dirty());
    fs::write(&second.path, "External").unwrap();
    assert!(second.clear().is_err());
    assert_eq!(fs::read_to_string(&second.path).unwrap(), "External");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn invalid_save_keeps_last_good_source() {
    let path = std::env::temp_dir().join(format!("folio-save-good-{}.layout", std::process::id()));
    file_io::write_checked(&path, b"Good", None).unwrap();
    let mut d = Document::read(path.clone()).unwrap();
    d.text = "Row\nBox\nDraft".into();
    assert!(d.save(false).is_err());
    assert!(d.dirty());
    assert_eq!(fs::read_to_string(&path).unwrap(), "Good");
    fs::remove_file(path).unwrap();
}

#[test]
fn autosaved_untitled_text_survives_process_exit_without_cleanup() {
    const KEY: &str = "FOLIO_TEST_CHILD_DRAFT";
    if let Some(dir) = std::env::var_os(KEY) {
        let ctx = Context::default();
        let mut editor = Editor::new(&ctx, None, None);
        editor.saves = ark_desktop::autosave::Autosave::with_directory(dir.into());
        editor.replace(
            &ctx,
            Document {
                text: "Box\n  fill: mint\n\nÅlesund".into(),
                ..Default::default()
            },
        );
        assert!(editor.saves.draft_current());
        std::process::exit(23);
    }
    let dir = std::env::temp_dir().join(format!("folio-quit-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "editor::recovery::autosaved_untitled_text_survives_process_exit_without_cleanup",
        ])
        .env(KEY, &dir)
        .output()
        .unwrap();
    assert_eq!(child.status.code(), Some(23));
    let file = fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|p| p.extension().is_some_and(|e| e == "json"))
        .unwrap();
    let lock = File::open(file.with_extension("lock")).unwrap();
    lock.try_lock().unwrap();
    let copy = Recovery::read(&file).unwrap();
    assert_eq!(copy.text, "Box\n  fill: mint\n\nÅlesund");
    assert!(copy.dirty() && copy.path.is_none() && copy.original.is_none());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn file_saves_and_locked_drafts_are_independent() {
    let ctx = Context::default();
    let dir = std::env::temp_dir().join(format!("Linje Layout æ save {}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("Min øy.layout");
    fs::write(&path, "Box\r\n\r\nØy").unwrap();
    let drafts = dir.join("Recovery");
    let mut e = Editor::new(&ctx, None, None);
    e.saves = ark_desktop::autosave::Autosave::with_directory(drafts.clone());
    e.replace(&ctx, Document::read(path.clone()).unwrap());
    assert!(e.prefs.auto_save);
    e.doc.text.push_str(" 1");
    e.refresh(&ctx);
    assert!(e.saves.draft_current());
    let draft = fs::read_dir(&drafts)
        .unwrap()
        .flatten()
        .map(|f| f.path())
        .find(|p| p.extension().is_some_and(|ext| ext == "json"))
        .unwrap();
    assert_eq!(Recovery::read(&draft).unwrap().text, e.doc.text);
    e.saves.tick(&ctx, e.prefs.auto_save, &mut e.doc).unwrap();
    assert_eq!(e.saves.label(true, &e.doc), "Unsaved changes");
    let before = e.prefs;
    e.prefs.auto_save = false;
    e.apply_preferences(&ctx, before);
    std::thread::sleep(std::time::Duration::from_millis(1550));
    e.saves.tick(&ctx, e.prefs.auto_save, &mut e.doc).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "Box\r\n\r\nØy");
    assert!(draft.exists());
    let before = e.prefs;
    e.prefs.auto_save = true;
    e.apply_preferences(&ctx, before);
    std::thread::sleep(std::time::Duration::from_millis(1550));
    e.saves.tick(&ctx, e.prefs.auto_save, &mut e.doc).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "Box\r\n\r\nØy 1");
    assert!(!draft.exists() && !e.doc.dirty());
    assert_eq!(e.saves.label(true, &e.doc), "All changes saved");

    e.doc.text.push_str(" 2");
    e.refresh(&ctx);
    fs::write(&path, "Changed elsewhere").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1550));
    assert!(e.saves.tick(&ctx, e.prefs.auto_save, &mut e.doc).is_err());
    assert_eq!(e.saves.label(true, &e.doc), "Could not save");
    assert_eq!(fs::read_to_string(&path).unwrap(), "Changed elsewhere");
    let copy = Recovery::read(&draft).unwrap();
    assert_eq!(copy.text, e.doc.text);
    assert!(!e.saves.eligible(&copy));
    drop(e);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn closing_checkpoints_the_latest_edit_and_requires_a_successful_save_or_discard() {
    let ctx = Context::default();
    let dir = std::env::temp_dir().join(format!("Linje Layout ø close {}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("Ny øy.layout");
    fs::write(&path, "Box\n\nØy").unwrap();
    let drafts = dir.join("Recovery");
    let mut e = Editor::new(&ctx, None, None);
    e.saves = ark_desktop::autosave::Autosave::with_directory(drafts.clone());
    e.replace(&ctx, Document::read(path.clone()).unwrap());
    let read_draft = || {
        let draft = fs::read_dir(&drafts)
            .unwrap()
            .flatten()
            .map(|f| f.path())
            .find(|p| p.extension().is_some_and(|ext| ext == "json"))
            .unwrap();
        Recovery::read(&draft).unwrap().text
    };
    assert!(
        e.confirm_with(&ctx, |_, _, _| panic!("clean document"))
            .unwrap()
    );
    for auto_save in [true, false] {
        e.prefs.auto_save = auto_save;
        e.doc.text.push_str(" 1");
        e.refresh(&ctx);
        e.doc.text.push_str(" 2");
        e.refresh(&ctx);
        assert!(
            !e.confirm_with(&ctx, |title, _, buttons| {
                assert!(title.contains("Ny øy"));
                assert_eq!(buttons, ["Save", "Cancel", "Discard"]);
                1
            })
            .unwrap()
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), "Box\n\nØy");
        assert!(e.doc.dirty() && e.saves.draft_current() && !e.closing);
        assert_eq!(read_draft(), e.doc.text);
    }
    assert!(e.confirm_with(&ctx, |_, _, _| 0).unwrap());
    assert_eq!(fs::read_to_string(&path).unwrap(), e.doc.text);
    assert!(!e.doc.dirty() && !e.saves.draft_current());
    assert_eq!(e.saves.label(false, &e.doc), "Saved");
    e.doc.text.push_str(" 3");
    e.refresh(&ctx);
    fs::write(&path, "External edit").unwrap();
    assert!(e.confirm_with(&ctx, |_, _, _| 0).is_err());
    assert!(e.doc.dirty() && !e.closing);
    assert_eq!(read_draft(), e.doc.text);
    assert_eq!(e.saves.label(false, &e.doc), "Could not save");
    assert!(e.confirm_with(&ctx, |_, _, _| 2).unwrap());
    assert_eq!(fs::read_to_string(&path).unwrap(), "External edit");
    drop(e);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn conflict_choices_keep_unreviewed_versions_and_relink_the_draft() {
    use ark_desktop::native::{ExternalChoice, SaveTarget};
    let ctx = Context::default();
    let dir = std::env::temp_dir().join(format!("Linje Layout conflict {}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("Havn.layout");
    fs::write(&path, "First").unwrap();
    let drafts = dir.join("Recovery");
    let mut e = Editor::new(&ctx, None, None);
    e.saves = ark_desktop::autosave::Autosave::with_directory(drafts.clone());
    e.replace(&ctx, Document::read(path.clone()).unwrap());
    e.doc.text = "Mine".into();
    e.refresh(&ctx);
    let moved = dir.join("Ny øy.layout");
    fs::rename(&path, &moved).unwrap();
    e.apply_file_choice(&ctx, ExternalChoice::Relink(moved.clone()))
        .unwrap();
    let draft = fs::read_dir(&drafts)
        .unwrap()
        .flatten()
        .map(|f| f.path())
        .find(|p| p.extension().is_some_and(|ext| ext == "json"))
        .unwrap();
    assert_eq!(
        Recovery::read(&draft).unwrap().original.as_ref(),
        Some(&moved)
    );
    fs::write(&moved, "Second").unwrap();
    let seen = file_io::revision(&moved).unwrap();
    fs::write(&moved, "Third").unwrap();
    e.apply_file_choice(&ctx, ExternalChoice::Cancel).unwrap();
    assert!(
        e.apply_file_choice(&ctx, ExternalChoice::Reload(seen.clone()))
            .is_err()
    );
    assert!(
        e.apply_file_choice(&ctx, ExternalChoice::Overwrite(seen))
            .is_err()
    );
    assert!(e.doc.dirty() && draft.exists());
    assert_eq!(e.doc.text, "Mine");
    let copy = SaveTarget::inspect(path.clone()).unwrap();
    e.apply_file_choice(&ctx, ExternalChoice::Copy(copy))
        .unwrap();
    assert!(!e.doc.dirty() && !draft.exists());
    assert_eq!(fs::read_to_string(&moved).unwrap(), "Third");
    assert_eq!(fs::read_to_string(&path).unwrap(), "Mine");
    drop(e);
    fs::remove_dir_all(dir).unwrap();
}
