use crate::locale::pick as tr;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Revision {
    device: u64,
    inode: u64,

    #[cfg(windows)]
    modified: std::time::SystemTime,
    // Preserve the timestamp encoding of pre-workspace Mac recovery drafts.
    #[cfg(unix)]
    modified: (i64, i64),
    length: u64,
    #[serde(default)]
    digest: [u8; 32],
}

#[cfg(windows)]
fn identity(file: &File) -> io::Result<(u64, u64)> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::{Foundation::HANDLE, Storage::FileSystem::*};
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // The File keeps the handle alive throughout this synchronous call.
    unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info) }?;
    Ok((
        info.dwVolumeSerialNumber.into(),
        (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
    ))
}

#[cfg(unix)]
fn identity(file: &File) -> io::Result<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let m = file.metadata()?;
    Ok((m.dev(), m.ino()))
}

pub(crate) fn holds_name(file: &File, path: &Path) -> io::Result<bool> {
    Ok(identity(file)? == identity(&open_regular(path)?)?)
}

fn snapshot(file: &File) -> io::Result<Revision> {
    let (device, inode) = identity(file)?;
    let metadata = file.metadata()?;
    Ok(Revision {
        device,
        inode,
        #[cfg(windows)]
        modified: metadata.modified()?,
        #[cfg(unix)]
        modified: {
            use std::os::unix::fs::MetadataExt;
            (metadata.mtime(), metadata.mtime_nsec())
        },
        length: metadata.len(),
        digest: [0; 32],
    })
}

pub fn image_revision(path: &Path) -> io::Result<Revision> {
    // Size and modification time alone do not identify edited image pixels.
    if path.metadata()?.len() > 128 * 1024 * 1024 {
        return Err(io::Error::other(tr(
            "Image file exceeds 128 MiB.",
            "Bildefilen er større enn 128 MiB.",
        )));
    }
    revision(path)
}

impl Revision {
    pub(crate) fn unchanged_metadata(&self, path: &Path) -> io::Result<bool> {
        let mut probe = snapshot(&open_regular(path)?)?;
        probe.digest = self.digest;
        Ok(probe == *self)
    }
    /// Content only. Unlike a revision token this survives a move or copy.
    pub fn content_digest(&self) -> Option<[u8; 32]> {
        (self.digest != [0; 32]).then_some(self.digest)
    }

    pub fn same_content(&self, other: &Self) -> bool {
        self.digest != [0; 32] && self.digest == other.digest && self.length == other.length
    }
    /// Opaque comparison token for clients that cannot hold an open file handle.
    pub fn token(&self) -> String {
        #[cfg(unix)]
        let modified = self.modified;
        #[cfg(windows)]
        let modified = {
            let elapsed = self
                .modified
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default();
            (elapsed.as_secs(), elapsed.subsec_nanos())
        };
        let digest = Sha256::new()
            .chain_update(self.device.to_le_bytes())
            .chain_update(self.inode.to_le_bytes())
            .chain_update(modified.0.to_le_bytes())
            .chain_update(modified.1.to_le_bytes())
            .chain_update(self.length.to_le_bytes())
            .chain_update(self.digest)
            .finalize();
        format!("{digest:x}")
    }

    pub fn same_file(&self, other: &Self) -> bool {
        self.device == other.device && self.inode == other.inode
    }
    pub fn same_file_and_size(&self, other: &Self) -> bool {
        self.same_file(other) && self.length == other.length
    }

    // A delayed timestamp update can arrive during verification itself. Retry
    // once against that revision, without accepting a different file or waiting.
    pub fn confirm_contents(self, path: &Path, parts: &[&[u8]]) -> io::Result<Option<Self>> {
        if self.matches_bytes(path, parts)? {
            return Ok(Some(self));
        }
        let latest = revision(path)?;
        if latest != self
            && latest.same_file_and_size(&self)
            && latest.matches_bytes(path, parts)?
        {
            return Ok(Some(latest));
        }
        Ok(None)
    }

    // The handle and the name must still refer to the revision we inspected.
    fn matches_bytes(&self, path: &Path, parts: &[&[u8]]) -> io::Result<bool> {
        if parts.iter().map(|part| part.len() as u64).sum::<u64>() != self.length {
            return Ok(false);
        }
        let mut file = File::open(path)?;
        if !self.same_file_and_size(&snapshot(&file)?) {
            return Ok(false);
        }
        let mut buffer = [0; 16 * 1024];
        for part in parts {
            for chunk in part.chunks(buffer.len()) {
                let bytes = &mut buffer[..chunk.len()];
                file.read_exact(bytes)?;
                if bytes != chunk {
                    return Ok(false);
                }
            }
        }
        Ok(self.same_file_and_size(&snapshot(&file)?) && revision(path)? == *self)
    }
}

/// Snapshot a destination as soon as a save dialog returns. Permission and
/// sharing errors must never be interpreted as a missing file.
pub fn destination(path: &Path) -> io::Result<Option<Revision>> {
    match revision(path) {
        Ok(current) => Ok(Some(current)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

pub(crate) fn open_regular(path: &Path) -> io::Result<File> {
    if !path.symlink_metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            tr("Expected a regular file.", "Forventet en vanlig fil."),
        ));
    }
    File::open(path)
}

pub fn revision(path: &Path) -> io::Result<Revision> {
    revision_of(path, &open_regular(path)?)
}

fn revision_of(path: &Path, mut file: &File) -> io::Result<Revision> {
    let mut current = snapshot(file)?;
    let mut hash = Sha256::new();
    io::copy(&mut file, &mut hash)?;
    if snapshot(file)? != current || snapshot(&open_regular(path)?)? != current {
        return Err(changed());
    }
    current.digest = hash.finalize().into();
    Ok(current)
}

pub fn read(path: &Path) -> io::Result<(String, Revision)> {
    let mut file = open_regular(path)?;
    let mut expected = snapshot(&file)?;
    let mut text = String::new();
    file.read_to_string(&mut text)?;
    if snapshot(&file)? != expected {
        return Err(changed());
    }
    // Verify the bytes we actually read against a fresh read through the name.
    expected.digest = Sha256::digest(text.as_bytes()).into();
    if revision(path)? != expected {
        return Err(changed());
    }
    Ok((text, expected))
}

impl Revision {
    // The digest covers the exact on-disk header, BOM and line endings. A
    // timestamp update is harmless only on the same file with the same bytes.
    pub fn matches_saved(&self, current: &Self) -> bool {
        self == current
            || (self.digest != [0; 32]
                && self.same_file_and_size(current)
                && self.digest == current.digest)
    }
}

pub fn external_change(path: Option<&Path>, saved: &mut Option<Revision>) -> io::Result<bool> {
    let Some(path) = path else { return Ok(false) };
    let current = revision(path)?;
    if saved
        .as_ref()
        .is_some_and(|previous| previous.matches_saved(&current))
    {
        *saved = Some(current);
        Ok(false)
    } else {
        Ok(true)
    }
}

pub fn output_path(path: &Path) -> io::Result<std::path::PathBuf> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let filename = path.file_name().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            tr("Choose a filename.", "Velg et filnavn."),
        )
    })?;
    Ok(parent.canonicalize()?.join(filename))
}

// Canonical paths cover relative names and symlinks. File IDs also catch hard links.
pub fn same_name(a: &Path, b: &Path) -> bool {
    a == b
        || a.canonicalize()
            .is_ok_and(|x| b.canonicalize().is_ok_and(|y| x == y))
}

pub fn same_path(a: &Path, b: &Path) -> bool {
    same_name(a, b)
        || open_regular(a)
            .and_then(|file| snapshot(&file))
            .is_ok_and(|x| {
                open_regular(b)
                    .and_then(|file| snapshot(&file))
                    .is_ok_and(|y| x.same_file(&y))
            })
}

pub fn save_error(path: &Path, error: io::Error) -> io::Error {
    let action = match error.kind() {
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => tr(
            "Check write access or use Save As in a writable folder.",
            "Sjekk skrivetilgangen eller bruk Lagre som i en mappe du kan skrive til.",
        ),
        io::ErrorKind::StorageFull => tr(
            "Free up space or save a copy on another drive.",
            "Frigjør plass eller lagre en kopi på en annen disk.",
        ),
        io::ErrorKind::NotFound | io::ErrorKind::NotConnected | io::ErrorKind::TimedOut => tr(
            "Reconnect the drive or save a local copy.",
            "Koble til disken igjen eller lagre en lokal kopi.",
        ),
        _ => tr(
            "Check the file and try again or save a copy.",
            "Sjekk filen og prøv igjen eller lagre en kopi.",
        ),
    };
    io::Error::new(
        error.kind(),
        format!("{}\n{action}\n{error}", path.display()),
    )
}

pub fn changed() -> io::Error {
    io::Error::new(
        io::ErrorKind::AlreadyExists,
        tr(
            "The file has changed. Review the current version before saving.",
            "Filen er endret. Kontroller gjeldende versjon før du lagrer.",
        ),
    )
}

// Keep the original locked across the final check and the rename. Two Linje
// processes must never both replace the same revision. On Windows the digest
// must be read through the locked handle, not through a second open.
fn lock_revision(path: &Path, expected: &Revision) -> io::Result<File> {
    let check = || {
        if !path.symlink_metadata()?.is_file() {
            return Err(changed());
        }
        let file = OpenOptions::new().read(true).write(true).open(path)?;
        if !expected.same_file_and_size(&snapshot(&file)?) {
            return Err(changed());
        }
        file.try_lock().map_err(|error| match error {
            std::fs::TryLockError::WouldBlock => io::Error::new(
                io::ErrorKind::WouldBlock,
                tr(
                    "The file is in use. Try saving again.",
                    "Filen er i bruk. Prøv å lagre igjen.",
                ),
            ),
            std::fs::TryLockError::Error(error) => error,
        })?;
        let current = revision_of(path, &file)?;
        Ok((file, current))
    };
    match check() {
        Ok((file, current)) if &current == expected => Ok(file),
        Ok(_) => Err(changed()),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::InvalidInput
            ) =>
        {
            Err(changed())
        }
        Err(error) => Err(error),
    }
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write(path, bytes, None).map(|_| ())
}

// An expected absent destination is installed without replacing an existing name.
pub fn write_checked(
    path: &Path,
    bytes: &[u8],
    expected: Option<&Revision>,
) -> io::Result<Revision> {
    let staged = write(path, bytes, Some(expected)).map_err(|e| {
        if e.kind() == io::ErrorKind::AlreadyExists {
            e
        } else {
            save_error(path, e)
        }
    })?;
    // Closing the writer, publishing the name and unlinking the staging name
    // can all affect timestamps. Never adopt an intervening external edit.
    let installed = revision(path)?;

    if !installed.same_file_and_size(&staged) {
        return Err(changed());
    }
    installed
        .confirm_contents(path, &[bytes])?
        .ok_or_else(changed)
}

fn write(path: &Path, bytes: &[u8], expected: Option<Option<&Revision>>) -> io::Result<Revision> {
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let (temporary, mut file) = loop {
        let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let temporary = parent.join(format!(".ark-{}-{sequence}.tmp", std::process::id()));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&temporary) {
            Ok(file) => break (temporary, file),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    };
    let result = (|| {
        file.write_all(bytes)?;
        if matches!(expected, Some(Some(_)))
            && path
                .symlink_metadata()
                .is_ok_and(|m| m.permissions().readonly())
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        #[cfg(target_os = "macos")]
        if let Some(Some(previous)) = expected {
            let original = open_regular(path).map_err(|e| match e.kind() {
                io::ErrorKind::NotFound | io::ErrorKind::InvalidInput => changed(),
                _ => e,
            })?;
            if !previous.same_file_and_size(&snapshot(&original)?) {
                return Err(changed());
            }
            macos::copy_metadata(&original, &file)?;
        }
        file.sync_all()?;
        let staged = snapshot(&file)?;
        drop(file);
        let (replace, _original) = match expected {
            Some(Some(previous)) => (true, Some(lock_revision(path, previous)?)),
            Some(None) => (false, None),
            None => (path.try_exists()?, None),
        };
        publish(&temporary, path, replace)?;
        Ok::<_, io::Error>(staged)
    })();
    let _ = fs::remove_file(temporary);
    #[cfg(unix)]
    if result.is_ok() {
        let _ = File::open(parent).and_then(|directory| directory.sync_all());
    }
    result
}

#[cfg(windows)]
fn publish(stage: &Path, path: &Path, replace: bool) -> io::Result<()> {
    use windows::{
        Win32::Storage::FileSystem::*,
        core::{HSTRING, PCWSTR},
    };
    let stage = HSTRING::from(stage.as_os_str());
    let path = HSTRING::from(path.as_os_str());
    // Both names are in one directory. Keep destination ACLs and streams on replacement.
    unsafe {
        if replace {
            ReplaceFileW(
                &path,
                &stage,
                PCWSTR::null(),
                REPLACE_FILE_FLAGS(0),
                None,
                None,
            )?;
        } else {
            MoveFileExW(&stage, &path, MOVEFILE_WRITE_THROUGH).map_err(|error| {
                // Preserve AlreadyExists for callers retrying with a new name.
                let code = error.code().0 as u32;
                if code >> 16 == 0x8007 {
                    io::Error::from_raw_os_error((code & 0xffff) as i32)
                } else {
                    io::Error::from(error)
                }
            })?;
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
mod macos;

#[cfg(unix)]
fn publish(stage: &Path, path: &Path, replace: bool) -> io::Result<()> {
    if replace {
        fs::rename(stage, path)
    } else {
        // Some external and network volumes do not implement hard links.
        #[cfg(target_os = "macos")]
        {
            macos::install_new(stage, path)
        }
        #[cfg(not(target_os = "macos"))]
        {
            fs::hard_link(stage, path)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_length_same_timestamp_conflict_and_collision() {
        let path = std::env::temp_dir().join(format!("Linje Writer ø å {}.md", std::process::id()));
        let saved = write_checked(&path, b"first", None).unwrap();
        assert!(write_checked(&path, b"other", None).is_err());
        let modified = fs::metadata(&path).unwrap().modified().unwrap();
        fs::write(&path, b"other").unwrap();
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(modified)
            .unwrap();
        assert!(write_checked(&path, b"third", Some(&saved)).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"other");
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn new_file_collision_can_be_retried_without_overwriting() {
        let path = std::env::temp_dir().join(format!("Linje blå {}.png", std::process::id()));
        let original = write_checked(&path, b"before", None).unwrap();
        let error = write_checked(&path, b"after", None).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(revision(&path).unwrap(), original);
        fs::remove_file(path).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn locked_target_survives_failed_write() {
        use std::os::windows::fs::OpenOptionsExt;
        let path = std::env::temp_dir().join(format!("linje-locked-{}.md", std::process::id()));
        let original = write_checked(&path, b"before", None).unwrap();
        let lock = File::options()
            .read(true)
            .share_mode(0)
            .open(&path)
            .unwrap();
        assert!(write_checked(&path, b"after", Some(&original)).is_err());
        drop(lock);
        assert_eq!(fs::read(&path).unwrap(), b"before");
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn image_cache_detects_same_size_with_restored_timestamp() {
        let path = std::env::temp_dir().join(format!("Linje pixel {}.png", std::process::id()));
        write_checked(&path, b"red", None).unwrap();
        let time = path.metadata().unwrap().modified().unwrap();
        let before = image_revision(&path).unwrap();
        fs::write(&path, b"tan").unwrap();
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(time)
            .unwrap();
        assert_ne!(before, image_revision(&path).unwrap());
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn only_a_stable_matching_file_can_refresh_a_stale_timestamp() {
        let path = std::env::temp_dir().join(format!("linje-stale-{}.md", std::process::id()));
        let bytes = vec![b'a'; 32_769];
        let saved = write_checked(&path, &bytes, None).unwrap();
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(300))
            .unwrap();
        let updated = revision(&path).unwrap();
        assert_ne!(saved, updated);
        assert_eq!(
            saved.confirm_contents(&path, &[&bytes]).unwrap(),
            Some(updated.clone())
        );

        let mut edited = bytes.clone();
        *edited.last_mut().unwrap() = b'b';
        fs::write(&path, edited).unwrap();
        assert!(
            updated
                .confirm_contents(&path, &[&bytes])
                .unwrap()
                .is_none()
        );
        let previous = revision(&path).unwrap();
        write_atomic(&path, &bytes).unwrap();
        assert!(
            previous
                .confirm_contents(&path, &[&bytes])
                .unwrap()
                .is_none()
        );
        fs::remove_file(path).unwrap();
    }
}
