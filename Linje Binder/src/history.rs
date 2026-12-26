//! Private, write-ahead file history, independent of form drafts and document undo.
use super::*;
use ark_desktop::file_io::{self, Revision};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

const DAY: u64 = 86400;
pub const DEFAULT_LIMIT: u64 = 1_000_000_000;
pub const RETENTION: u64 = 30 * DAY;
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn error() -> io::Error {
    io::Error::other(tr(
        "Cannot verify file history. Check storage and permissions.",
        "Kan ikke kontrollere filhistorikken. Sjekk plass og tilgang.",
    ))
}
fn private(dir: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.recursive(true).create(dir)?;
    if !dir.symlink_metadata()?.is_dir() {
        return Err(error());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if dir.metadata()?.permissions().mode() & 0o077 != 0 {
            return Err(error());
        }
    }
    Ok(())
}
fn lock(path: &Path, shared: bool) -> io::Result<Arc<File>> {
    let f = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    if shared {
        f.try_lock_shared()?
    } else {
        f.try_lock()?
    }
    Ok(Arc::new(f))
}
fn read<T: serde::de::DeserializeOwned>(p: &Path) -> io::Result<T> {
    Ok(serde_json::from_str(&file_io::read(p)?.0)?)
}
fn put(path: &Path, value: &impl Serialize) -> io::Result<()> {
    file_io::write_checked(path, &serde_json::to_vec(value)?, None).map(|_| ())
}
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
pub enum Kind {
    Update,
    Approval,
    Project,
    Restore,
    Import,
    #[serde(skip)]
    Unreadable,
}
impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Update => tr("Update files", "Oppdater filer"),
            Self::Approval => tr("Approval", "Godkjenning"),
            Self::Project => tr("Project settings", "Prosjektinnstillinger"),
            Self::Restore => tr("Restore", "Gjenoppretting"),
            Self::Unreadable => tr("Unreadable action", "Uleselig handling"),
            Self::Import => tr("Older copies", "Eldre kopier"),
        }
    }
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Header {
    pub time: u64,
    pub root: PathBuf,
    pub kind: Kind,
    pub paths: Vec<PathBuf>,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub enum State {
    Pending,
    Prepared,
    Complete(Box<Revision>),
    Skipped(String),
    Failed(String),
    Imported,
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Record {
    pub before: Revision,
    pub copy: Revision,
    pub digest: [u8; 32],
}
#[derive(Clone)]
pub struct Folder {
    pub path: PathBuf,
    pub header: Header,
    pub size: u64,
    pub size_unknown: bool,
    pub closed: bool,
    pub completed: usize,
}
impl Folder {
    pub fn expired(&self) -> bool {
        now().saturating_sub(self.header.time) >= RETENTION
    }
    pub fn hold(&self) -> io::Result<Arc<File>> {
        if !self.path.symlink_metadata()?.is_dir() {
            return Err(error());
        }
        lock(&self.path.join("active"), true)
    }
    pub fn record(&self, i: usize) -> io::Result<Record> {
        read(&self.path.join(format!("{i}.json")))
    }
    pub fn backup(&self, i: usize) -> PathBuf {
        self.path.join(format!("{i}.copy"))
    }
    pub fn original(&self, i: usize) -> io::Result<String> {
        let record = self.record(i)?;
        let stamp = record.copy;
        let (s, actual) = file_io::read(&self.backup(i))?;
        if stamp != actual || !stamp.same_content(&record.before) {
            return Err(file_io::changed());
        }
        Ok(s)
    }
    pub fn state(&self, i: usize) -> io::Result<State> {
        let p = self.path.join(format!("{i}.result"));
        if p.try_exists()? {
            return read(&p);
        }
        if self.path.join(format!("{i}.json")).try_exists()? {
            return Ok(State::Prepared);
        }
        Ok(State::Pending)
    }
    pub fn verify(&self, i: usize) -> io::Result<Revision> {
        let State::Complete(stamp) = self.state(i)? else {
            return Err(error());
        };
        let path = self.header.paths.get(i).ok_or_else(error)?;
        if !path.is_absolute()
            || path.canonicalize()? != *path
            || file_io::revision(path)? != *stamp
            || file_io::revision(&self.backup(i))? != self.record(i)?.copy
        {
            return Err(file_io::changed());
        }
        Ok(*stamp)
    }
}
#[derive(Clone)]
pub struct Store {
    pub dir: PathBuf,
}
impl Store {
    #[cfg(not(test))]
    pub fn for_file(_: &Path) -> io::Result<Self> {
        #[cfg(windows)]
        if !["LOCALAPPDATA", "USERPROFILE"]
            .iter()
            .any(|v| std::env::var_os(v).is_some_and(|p| Path::new(&p).is_absolute()))
        {
            return Err(error());
        }
        let dir = PRODUCT.directory().join("History");
        if !dir.is_absolute() {
            return Err(error());
        }
        Ok(Self { dir })
    }
    #[cfg(test)]
    pub fn for_file(path: &Path) -> io::Result<Self> {
        // Never let a test open a real user's history.
        let parent = path
            .parent()
            .filter(|p| p.is_absolute())
            .ok_or_else(error)?;
        let dir = parent.join(".test-history");
        Ok(Self { dir })
    }
    pub fn limit(&self) -> io::Result<u64> {
        let path = self.dir.join("limit.json");
        if path.try_exists()? {
            read(&path)
        } else {
            Ok(DEFAULT_LIMIT)
        }
    }
    pub fn set_limit(&self, n: u64) -> io::Result<()> {
        let _guard = self.writer()?;
        if n < DEFAULT_LIMIT {
            return Err(error());
        }
        file_io::write_atomic(&self.dir.join("limit.json"), &serde_json::to_vec(&n)?)
    }
    pub fn list(&self) -> io::Result<Vec<Folder>> {
        private(&self.dir)?;
        let mut result = Vec::new();
        for item in fs::read_dir(&self.dir)? {
            let item = item?;
            if !item.file_type()?.is_dir()
                || !item.file_name().to_string_lossy().starts_with("job-")
            {
                continue;
            }
            let path = item.path();
            // History jobs are flat. Keep unreadable entries visible and never
            // estimate available space when their actual size cannot be measured.
            let size = fs::read_dir(&path).and_then(|mut entries| {
                entries.try_fold(0u64, |n, entry| {
                    let entry = entry?;
                    if !entry.file_type()?.is_file() {
                        return Err(error());
                    }
                    n.checked_add(entry.metadata()?.len()).ok_or_else(error)
                })
            });
            let size_unknown = size.is_err();
            let size = size.unwrap_or_default();
            let action = path.join("action.json");
            if !size_unknown && size == 0 && matches!(action.try_exists(), Ok(false)) {
                continue;
            }
            let header: Header = read(&action).unwrap_or_else(|_| Header {
                time: 0,
                root: PathBuf::new(),
                kind: Kind::Unreadable,
                paths: vec![],
            });
            let mut closed = !size_unknown
                && header.kind != Kind::Unreadable
                && matches!(read::<bool>(&path.join("closed")), Ok(true));
            let mut completed = 0;
            for i in 0..header.paths.len() {
                match read::<State>(&path.join(format!("{i}.result"))) {
                    Ok(State::Complete(_) | State::Imported) => completed += 1,
                    Ok(State::Skipped(_) | State::Failed(_)) => {}
                    _ => closed = false,
                }
            }
            result.push(Folder {
                completed,
                header,
                size,
                size_unknown,
                closed,
                path,
            });
        }
        result.sort_by(|a, b| b.path.cmp(&a.path));
        Ok(result)
    }
    fn writer(&self) -> io::Result<Arc<File>> {
        private(&self.dir)
            .and_then(|_| lock(&self.dir.join("writer"), false))
            .map_err(|e| {
                let reason = tr(
                    "Cannot open Binder file history. Check write access to the history folder.",
                    "Kan ikke åpne filhistorikken i Binder. Sjekk skrivetilgang til historikkmappen.",
                );
                io::Error::new(e.kind(), format!("{reason}\n{e}"))
            })
    }
    fn removable(&self, job: &Folder) -> io::Result<Arc<File>> {
        if !job.closed
            || job.path.parent() != Some(&self.dir)
            || !job.path.symlink_metadata()?.is_dir()
        {
            return Err(error());
        }
        let lease = lock(&job.path.join("active"), false)?;
        for file in fs::read_dir(&job.path)? {
            let file = file?;
            let name = file.file_name();
            let name = name.to_str().ok_or_else(error)?;
            if !file.file_type()?.is_file()
                || !(matches!(name, "closed" | "action.json" | "active")
                    || name.split_once('.').is_some_and(|(i, ext)| {
                        matches!(ext, "json" | "copy" | "result")
                            && i.parse::<usize>().is_ok_and(|n| n < job.header.paths.len())
                    }))
            {
                return Err(error());
            }
        }
        for i in 0..job.header.paths.len() {
            match job.state(i)? {
                State::Complete(_) | State::Imported => {
                    job.original(i)?;
                }
                State::Failed(_) => {
                    job.original(i)?;
                }
                State::Skipped(_) if !job.backup(i).try_exists()? => (),
                _ => return Err(error()),
            }
        }
        Ok(lease)
    }
    fn remove(&self, job: &Folder) -> io::Result<()> {
        let _lease = self.removable(job)?;
        fs::remove_dir_all(&job.path)
    }
    pub fn clear(&self, root: Option<&Path>) -> io::Result<usize> {
        let _guard = self.writer()?;
        let mut skipped = 0;
        for j in self.list()? {
            if root.is_none_or(|r| r == j.header.root) && self.remove(&j).is_err() {
                skipped += 1
            }
        }
        Ok(skipped)
    }
    pub fn expire(&self) -> io::Result<()> {
        let _guard = self.writer()?;
        self.make_room(0, false)
    }
    fn make_room(&self, needed: u64, allow: bool) -> io::Result<()> {
        let limit = self.limit()?;
        if needed > limit {
            return Err(io::Error::other(tr(
                "Job exceeds history limit. Increase it in Settings or select fewer files.",
                "Jobben overstiger historikkgrensen. Øk den i innstillingene eller velg færre filer.",
            )));
        }
        let mut jobs = self.list()?;
        if jobs.iter().any(|j| j.size_unknown) {
            return Err(io::Error::other(tr(
                "Cannot measure file history. Check access in File History.",
                "Kan ikke måle filhistorikken. Sjekk tilgang i Filhistorikk.",
            )));
        }
        let mut total = jobs
            .iter()
            .try_fold(0u64, |n, j| n.checked_add(j.size).ok_or_else(error))?;
        total.checked_add(needed).ok_or_else(error)?;
        jobs.reverse();
        for j in &jobs {
            if j.expired() && self.remove(j).is_ok() {
                total -= j.size;
            }
        }
        if total + needed > limit && needed > 0 {
            if !allow {
                return Err(io::Error::new(
                    io::ErrorKind::QuotaExceeded,
                    tr(
                        "This job would remove recent file history. Review history or raise the limit in Settings.",
                        "Jobben vil fortrenge nyere filhistorikk. Se gjennom historikken eller øk grensen i innstillingene.",
                    ),
                ));
            }
            let reclaimable: u64 = jobs
                .iter()
                .filter(|j| j.closed && !j.expired() && self.removable(j).is_ok())
                .map(|j| j.size)
                .sum();
            if total.saturating_sub(reclaimable) + needed > limit
                || native::history_free_space(&self.dir)?.saturating_add(reclaimable) < needed
            {
                return Err(io::Error::new(
                    io::ErrorKind::StorageFull,
                    tr(
                        "Insufficient space even after cleanup. Close open history or reduce selection.",
                        "For lite plass også etter rydding. Lukk åpen historikk eller reduser utvalget.",
                    ),
                ));
            }
            for j in &jobs {
                if !j.expired() && self.remove(j).is_ok() {
                    total -= j.size;
                }
                if total + needed <= limit {
                    break;
                }
            }
        }
        if needed == 0 {
            return Ok(());
        }
        if total + needed > limit || native::history_free_space(&self.dir)? < needed {
            return Err(io::Error::new(
                io::ErrorKind::StorageFull,
                tr(
                    "Not enough space for history. Free space or select fewer files.",
                    "Ikke nok plass til historikk. Frigjør plass eller velg færre filer.",
                ),
            ));
        }
        Ok(())
    }
}
pub struct Transaction {
    pub folder: Folder,
    pub lease: Arc<File>,
    _writer: Arc<File>,
    pub stopped: bool,
    #[cfg(test)]
    pub interrupt: bool,
    #[cfg(test)]
    pub fail_copy: bool,
}
impl Transaction {
    pub fn prepare(root: PathBuf, kind: Kind, paths: Vec<PathBuf>) -> io::Result<Self> {
        match Self::begin(root.clone(), kind, paths.clone(), false) {
            Err(e)
                if e.kind() == io::ErrorKind::QuotaExceeded
                    && !cfg!(test)
                    && !ark_desktop::mcp::is_serving()
                    && native::studio_continue(
                        &e.to_string(),
                        tr("Remove oldest history", "Fjern eldste historikk"),
                    ) =>
            {
                Self::begin(root, kind, paths, true)
            }
            res => res,
        }
    }
    pub fn update(
        files: &[Source],
        changes: &update::Changes,
        project: Option<&project::Project>,
    ) -> io::Result<Self> {
        let mut paths: Vec<_> = files.iter().map(|s| s.path.clone()).collect();
        let first = files.first().ok_or_else(error)?;
        let root = first
            .path
            .ancestors()
            .nth(first.relative.components().count())
            .filter(|_| first.relative.is_relative())
            .or_else(|| first.path.parent())
            .ok_or_else(error)?
            .to_owned();
        if let Some(p) = project.filter(|p| p.saved()) {
            paths.insert(0, p.path.clone())
        }
        let kind = if changes.status == Some(Stage::Approved) || changes.renew.is_some() {
            Kind::Approval
        } else {
            Kind::Update
        };
        Self::prepare(root, kind, paths)
    }
    pub fn restore(items: &[update::Receipt]) -> io::Result<Self> {
        let root = items.first().ok_or_else(error)?.root.clone();
        Self::prepare(
            root,
            Kind::Restore,
            items.iter().map(|r| r.source.path.clone()).collect(),
        )
    }
    pub fn begin(root: PathBuf, kind: Kind, paths: Vec<PathBuf>, allow: bool) -> io::Result<Self> {
        let store = Store::for_file(paths.first().ok_or_else(error)?)?;
        let writer = store.writer()?;
        let needed = paths.iter().try_fold(8192u64, |n, p| {
            let size = match p.symlink_metadata() {
                Ok(m) => m.len(),
                Err(e) if e.kind() == io::ErrorKind::NotFound => 0,
                Err(e) => return Err(e),
            };
            n.checked_add(size)
                .and_then(|n| n.checked_add(8192 + p.as_os_str().len() as u64 * 6))
                .ok_or_else(error)
        })?;
        store.make_room(needed, allow)?;
        let header = Header {
            time: now(),
            root,
            kind,
            paths,
        };
        let id = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = store
            .dir
            .join(format!("job-{id:030}-{}", std::process::id()));
        fs::create_dir(&path)?;
        if let Err(e) = put(&path.join("action.json"), &header) {
            let _ = fs::remove_dir(&path);
            return Err(e);
        }
        let folder = Folder {
            path,
            header,
            size: 0,
            size_unknown: false,
            closed: false,
            completed: 0,
        };
        let lease = folder.hold()?;
        Ok(Self {
            folder,
            lease,
            _writer: writer,
            stopped: false,
            #[cfg(test)]
            interrupt: false,
            #[cfg(test)]
            fail_copy: false,
        })
    }
    fn outcome(&self, i: usize, state: &State) -> io::Result<()> {
        put(&self.folder.path.join(format!("{i}.result")), state)
    }
    pub fn skip(&mut self, i: usize, e: &io::Error) -> io::Result<()> {
        if let Err(e) = self.outcome(i, &State::Skipped(e.to_string())) {
            self.stopped = true;
            return Err(e);
        }
        Ok(())
    }
    pub fn save(
        &mut self,
        i: usize,
        expected: &Revision,
        text: &str,
        check: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<Revision> {
        if self.stopped {
            return Err(error());
        }
        let path = self.folder.header.paths.get(i).ok_or_else(error)?;
        let (before, stamp) = match file_io::read(path) {
            Ok((s, r)) if &r == expected => (s, r),
            res => {
                let e = res.err().unwrap_or_else(file_io::changed);
                self.skip(i, &e)?;
                return Err(e);
            }
        };
        // Any history I/O failure leaves this transaction stopped and unsealed.
        self.stopped = true;
        let backup = self.folder.backup(i);
        #[cfg(test)]
        if self.fail_copy {
            return Err(io::ErrorKind::StorageFull.into());
        }
        let copy = file_io::write_checked(&backup, before.as_bytes(), None)?;
        let record = Record {
            before: stamp,
            copy,
            digest: Sha256::digest(text.as_bytes()).into(),
        };
        put(&self.folder.path.join(format!("{i}.json")), &record)?;
        if self.folder.original(i)? != before {
            return Err(error());
        }
        if self.folder.header.kind == Kind::Import {
            self.outcome(i, &State::Imported)?;
            self.stopped = false;
            return Ok(record.copy);
        }
        let checked = check();
        if file_io::revision(&backup)? != record.copy || self.folder.record(i)?.copy != record.copy
        {
            return Err(error());
        }
        let result = checked.and_then(|_| {
            if !path.is_absolute() || path.canonicalize()? != *path {
                return Err(file_io::changed());
            }
            file_io::write_checked(path, text.as_bytes(), Some(expected))
        });
        match result {
            Ok(installed) => {
                #[cfg(test)]
                if self.interrupt {
                    return Err(error());
                }
                self.outcome(i, &State::Complete(Box::new(installed.clone())))?;
                self.stopped = false;
                Ok(installed)
            }
            Err(e) => {
                if file_io::revision(path).is_ok_and(|r| r == *expected) {
                    self.outcome(i, &State::Failed(e.to_string()))?;
                    self.stopped = e.kind() == io::ErrorKind::StorageFull;
                }
                Err(e)
            }
        }
    }
    pub fn finish(self) -> io::Result<()> {
        if self.stopped {
            return Err(error());
        }
        for i in 0..self.folder.header.paths.len() {
            if matches!(self.folder.state(i)?, State::Pending) {
                self.outcome(i, &State::Skipped(tr("Cancelled", "Avbrutt").into()))?;
            }
        }
        put(&self.folder.path.join("closed"), &true)
    }
}
