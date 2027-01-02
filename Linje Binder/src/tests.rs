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

#[test]
fn retry_settings_preserves_the_pending_form_and_the_file_that_blocked_saving() {
    let ctx = Context::default();
    let data = Folder::new("settings retry");
    let blocked = data.put("blocked", "Keep");
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.directory = Some(blocked.clone());
    app.preferences.private_recent = true;
    app.save_preferences();
    assert!(app.preferences_error.is_some());
    app.directory = Some(data.0.clone());
    app.panel = Some(Panel::Properties(Box::new(Changes {
        owner: Some("Pending owner".into()),
        ..Default::default()
    })));
    app.action(&ctx, Action::Preferences);
    let frame = |app: &mut Studio, events| {
        ark_desktop::desktop::test_frame(
            &ctx,
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(840., 600.),
                )),
                events,
                ..Default::default()
            },
            |_| app.dialog(&ctx),
        )
    };
    frame(&mut app, vec![]);
    let output = frame(&mut app, vec![]);
    let pos = output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == "Retry" => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        })
        .expect("Retry in Settings");
    for pressed in [true, false] {
        frame(
            &mut app,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    pressed,
                    button: egui::PointerButton::Primary,
                    modifiers: Default::default(),
                },
            ],
        );
    }
    assert!(app.preferences_error.is_none());
    assert!(
        preferences::load::<Preferences>(&data.0)
            .unwrap()
            .private_recent
    );
    assert_eq!(fs::read_to_string(blocked).unwrap(), "Keep");
    assert!(
        matches!(app.panel, Some(Panel::Properties(c)) if c.owner.as_deref()==Some("Pending owner"))
    );
}
