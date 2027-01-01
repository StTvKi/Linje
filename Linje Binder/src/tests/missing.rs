use super::*;
use crate::inventory::Problem;

#[test]
fn missing_checked_chapter_never_widens_scope_and_order_keeps_slot() {
    let d = Folder::new("missing");
    for name in ["A.md", "B.md", "C.md"] {
        d.put(name, "# File");
    }
    let mut p = project::Project::open(&d.0).unwrap();
    p.rules.reading_order = vec!["A.md".into(), "B.md".into(), "C.md".into()];
    p.save().unwrap();
    let ctx = Context::default();
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.root = Some(d.0.clone());
    app.library = d.scan();
    app.filter();
    app.selection.marked.insert(1);
    app.selection.collective = true;
    fs::remove_file(d.0.join("B.md")).unwrap();
    app.refresh(&ctx);
    let deadline = Instant::now() + Duration::from_secs(10);
    while app.job.is_some() {
        app.poll(&ctx);
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    assert!(app.target_entries().is_empty());
    assert!(app.has_marks());
    assert_eq!(
        app.gaps(batch::Scope::Selection, false)[0].problem,
        Problem::Missing
    );
    app.clear_marks();
    assert_eq!(app.gaps(batch::Scope::Visible, false).len(), 1);
    app.mark_visible();
    assert_eq!(app.gaps(batch::Scope::Selection, false).len(), 1);
    assert_eq!(app.checked_paths().count(), 3);
    app.start_search();
    app.search.query = "File".into();
    app.rebuild_search();
    app.close_search();
    assert_eq!(app.checked_paths().count(), 3);
    app.clear_marks();
    app.move_document(1, 0).unwrap();
    assert_eq!(
        project::Project::open(&d.0).unwrap().rules.reading_order,
        ["C.md", "B.md", "A.md"]
    );
    let out = Folder::new("partial");
    let mut release = Release::start(&out.0, paper::today(), &native::local_date(), false).unwrap();
    release.finish(0, 1).unwrap();
    assert!(
        fs::read_to_string(release.folder.join("Index.md"))
            .unwrap()
            .contains("Incomplete")
    );
}
#[test]
fn failed_scan_is_not_a_deletion() {
    let d = Folder::new("read errors");
    d.put("Hidden/Årsplan ø.md", "# Important");
    let before = d.scan();
    assert!(Library::scan(&d.0, |_| false).is_err());
    d.put("Hidden/Årsplan ø.md", "bad\0file");
    let mut after = d.scan();
    after.compare(&before, &Default::default(), &[0]);
    assert_eq!(after.inventory.gaps[0].problem, Problem::Unreadable);
    after.inventory.failed.clear();
    after.inventory.failed.insert("Hidden".into());
    assert_eq!(
        after.inventory.classify(Path::new("Hidden/Årsplan ø.md")),
        Problem::Unavailable
    );
    let offline = d.0.join("offline");
    assert!(Library::scan(&offline, |_| true).is_err());
    assert_eq!(before.entries.len(), 1);
}

#[test]
#[cfg(unix)]
fn denied_directory_retains_last_known_paths() {
    use std::os::unix::fs::PermissionsExt;
    let d = Folder::new("permission");
    let file = d.put("Privat/Årsplan ø.md", "report");
    let parent = file.parent().unwrap();
    let before = d.scan();
    let original = fs::metadata(parent).unwrap().permissions();
    fs::set_permissions(parent, fs::Permissions::from_mode(0o000)).unwrap();
    let result = Library::scan(&d.0, |_| true);
    fs::set_permissions(parent, original).unwrap();
    let mut failed = result.unwrap();
    failed.compare(&before, &BTreeSet::from([0]), &[0]);
    assert!(failed.inventory.gaps[0].marked);
    assert_eq!(failed.inventory.gaps[0].problem, Problem::Unavailable);
    let mut back = d.scan();
    back.compare(&failed, &Default::default(), &[]);
    assert!(back.inventory.gaps.is_empty());
    assert_eq!(back.entries.len(), 1);
}
