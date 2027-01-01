mod approvals;
mod batches;
mod book_performance;
mod books;
mod collection;
mod control_tables;
mod exports;
mod history;
mod membership;
mod missing;
mod projects;
mod updates;

use super::*;
use ark_desktop::{
    document::{ContentsDepth, Document, DocumentStyle, PaperSize},
    file_io,
};
use publish::Release;
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};
use update::{Changes, apply};

pub(super) struct Folder(pub(super) PathBuf);
impl Folder {
    pub(super) fn new(name: &str) -> Self {
        // Parallel tests can use the same label, including case variants.
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("Binder ø {}-{id} {name}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path.canonicalize().unwrap())
    }
    pub(super) fn put(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }
    pub(super) fn scan(&self) -> Library {
        Library::scan(&self.0, |_| true).unwrap()
    }
    fn first(&self) -> Source {
        self.scan().entries.remove(0).source
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn concurrent_test_folders_keep_identical_labels_independent() {
    let first = Folder::new("Øvelse");
    let second = Folder::new("Øvelse");
    first.put("Plan.md", "# First");
    assert!(!second.0.join("Plan.md").exists());
}
