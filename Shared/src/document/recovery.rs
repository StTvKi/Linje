//! Locked recovery slots and draft storage shared by the desktop applications.
use super::{Document, write_atomic};
use crate::locale::tr_format;
use serde::Serialize;
use std::fs::{self, File, OpenOptions};
use std::io;
#[cfg(target_os = "macos")]
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

pub struct Recovery {
    path: PathBuf,
    lock: File,
}

fn create_private_directory(directory: &Path) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(directory)?;
    #[cfg(windows)]
    fs::create_dir_all(directory)?;
    Ok(())
}
impl Recovery {
    // Prefer a previously diverted draft on restart. Never repurpose an
    // unlocked slot with a draft when retrying during an editing session.
    pub fn session(directory: &Path) -> io::Result<Self> {
        let reserve = directory.with_file_name("Recovery-Reserve");
        if reserve.is_dir()
            && let Ok(slot) = Self::for_window(&reserve)
            && !slot.can_start_fresh()
        {
            return Ok(slot);
        }
        Self::for_window(directory).or_else(|_| Self::for_window(&reserve))
    }

    fn check_lock(&self) -> io::Result<()> {
        if !crate::file_io::holds_name(&self.lock, &self.path.with_file_name("session.lock"))? {
            return Err(crate::file_io::changed());
        }
        Ok(())
    }

    pub fn protect(
        slot: &mut Option<Self>,
        directory: &Path,
        draft: &impl Serialize,
    ) -> io::Result<()> {
        let bytes = serde_json::to_vec(draft)?;
        if let Some(current) = slot.as_ref()
            && current.write(&bytes).is_ok()
        {
            return Ok(());
        }
        let reserve = directory.with_file_name("Recovery-Reserve");
        let fresh = |dir: &Path| -> io::Result<Self> {
            let next = Self::for_window(dir)?;
            let next = if next.can_start_fresh() {
                next
            } else {
                Self::fresh(dir)?
            };
            next.write(&bytes)?;
            Ok(next)
        };
        let next = fresh(directory).or_else(|_| fresh(&reserve))?;
        if let Some(old) = slot.replace(next) {
            // Retire a stale checkpoint only after its successor is durable.
            // If the old location is offline, leave it intact for manual review.
            let _ = old.clear();
        }
        Ok(())
    }

    fn write(&self, bytes: &[u8]) -> io::Result<()> {
        self.check_lock()?;
        write_atomic(&self.path, bytes)
    }

    // Separate launches (for example via Explorer) must never share a recovery draft.
    // Reclaim unlocked slots containing a draft before allocating an empty one.
    pub fn for_window(directory: &Path) -> io::Result<Self> {
        create_private_directory(directory)?;
        let mut slots = vec![directory.to_path_buf()];
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            if entry.file_type()?.is_dir()
                && entry.file_name().to_string_lossy().starts_with("Window-")
            {
                slots.push(entry.path());
            }
        }
        slots.sort_by_key(|slot| !slot.join("draft.json").is_file());
        for slot in slots {
            match Self::open(&slot) {
                Ok(store) => return Ok(store),
                Err(error)
                    if error.kind() == io::ErrorKind::WouldBlock
                        || cfg!(windows) && error.raw_os_error() == Some(33) =>
                {
                    continue;
                }
                Err(error) => return Err(error),
            }
        }
        Self::fresh(directory)
    }

    // Never reuse a damaged or busy slot. A recycled process ID may already
    // have a draft, and several windows can exist in the same process.
    pub fn fresh(directory: &Path) -> io::Result<Self> {
        create_private_directory(directory)?;
        for n in 0u64.. {
            let slot = directory.join(format!("Window-{}-{n}", std::process::id()));
            match fs::create_dir(&slot) {
                Ok(()) => return Self::open(&slot),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        unreachable!()
    }

    // Claim an unlocked earlier draft only when the destination is empty.
    // Both locks cover the move, which stays on the application data volume.
    pub fn adopt(&self, old: &Path) -> io::Result<()> {
        if self.can_start_fresh() && old.try_exists()? {
            let previous = Self::for_window(old)?;
            if previous.path.try_exists()? {
                fs::rename(&previous.path, &self.path)?;
            }
        }
        Ok(())
    }

    pub fn open(directory: &Path) -> io::Result<Self> {
        create_private_directory(directory)?;
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(directory.join("session.lock"))?;
        lock.try_lock()?;
        Ok(Self {
            path: directory.join("draft.json"),
            lock,
        })
    }

    pub fn read_draft<T: serde::de::DeserializeOwned>(&self) -> io::Result<Option<T>> {
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        match serde_json::from_slice(&bytes) {
            Ok(draft) => Ok(Some(draft)),
            Err(error) => self.quarantine(error),
        }
    }

    // Preserve the bytes and free the active slot only after the backup exists.
    pub fn quarantine<T>(&self, error: impl std::fmt::Display) -> io::Result<T> {
        let mut name = self.path.to_path_buf();
        for index in 0u64.. {
            name.set_extension(format!("damaged-{index}.json"));
            match fs::hard_link(&self.path, &name) {
                Ok(()) => break,
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        self.clear()?;
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            tr_format!(
                "{error}. Saved a copy at {}.",
                "{error}. Lagret en kopi i {}.",
                name.display()
            ),
        ))
    }

    pub fn store_draft(&self, draft: &impl Serialize) -> io::Result<()> {
        self.write(&serde_json::to_vec(draft)?)
    }
    pub fn restore(&self) -> io::Result<Option<Document>> {
        let Some(mut draft) = self.read_draft::<Document>()? else {
            return Ok(None);
        };
        // The file may have been saved just before an interrupted draft cleanup.
        if let Some(saved) = draft
            .path
            .clone()
            .and_then(|path| Document::load(path).ok())
            && saved.text == draft.text
            && saved.settings == draft.settings
            && saved.proofing_language == draft.proofing_language
            && saved.metadata == draft.updated_metadata(&draft.settings)?
            && saved.crlf == draft.crlf
            && saved.bom == draft.bom
        {
            self.clear()?;
            return Ok(None);
        }
        if draft.revision.is_none()
            && let Some(path) = &mut draft.path
            && let (Some(parent), Some(name)) = (path.parent(), path.file_name())
            && let Ok(parent) = parent.canonicalize()
        {
            *path = parent.join(name);
        }
        Ok(Some(draft))
    }

    pub fn can_start_fresh(&self) -> bool {
        self.path
            .symlink_metadata()
            .is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
    }

    pub fn checkpoint(&self, document: &Document) -> io::Result<()> {
        if document.dirty() {
            self.store_draft(document)
        } else {
            self.clear()
        }
    }

    pub fn clear(&self) -> io::Result<()> {
        self.check_lock()?;
        match fs::remove_file(&self.path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }
}
