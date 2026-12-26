use super::*;
use crate::inventory::Problem;
use crate::membership::DocumentList;
#[test]
fn fixed_book_missing_renamed_other_reconnect_reorder_and_collisions() {
    let d = Folder::new("Book");
    let names: Vec<String> = (1..=12).map(|n| format!("Part/{n:02} Å.md")).collect();
    for name in &names {
        d.put(name, &format!("# {name}"));
    }
    let mut p = project::Project::open(&d.0).unwrap();
    p.rules.document_list = Some(DocumentList::new(names.clone()));
    p.rules.reading_order = names.clone();
    let cat = p.rules.categories.create("", "Manual").unwrap();
    p.rules
        .categories
        .documents
        .insert(names[8].clone(), cat.clone());
    p.save().unwrap();
    let before = fs::read(&p.path).unwrap();
    fs::remove_file(d.0.join(&names[6])).unwrap();
    let new = "New.md".to_string();
    fs::rename(d.0.join(&names[8]), d.0.join(&new)).unwrap();
    d.put("Draft.md", "# Not for release");
    let lib = d.scan();
    assert_eq!(lib.entries.len(), 10);
    assert_eq!(lib.inventory.others.len(), 2);
    assert_eq!(lib.inventory.gaps.len(), 2);
    assert_eq!(lib.inventory.gaps[1].category.as_ref(), Some(&cat));
    assert_eq!(fs::read(&p.path).unwrap(), before);
    let mut current = project::Project::open(&d.0).unwrap();
    let rules = &mut current.rules;
    assert!(
        rules
            .reconnect(
                &[(names[8].clone(), names[1].clone())],
                &BTreeSet::new(),
                &BTreeSet::new()
            )
            .is_err()
    );
    rules
        .reconnect(
            &[(names[8].clone(), new.clone())],
            &BTreeSet::new(),
            &BTreeSet::new(),
        )
        .unwrap();
    current.save().unwrap();
    let again = d.scan();
    let rules = &again.project.as_ref().unwrap().rules;
    assert_eq!(rules.reading_order[8], new);
    assert_eq!(rules.categories.documents.get(&new), Some(&cat));
    assert_eq!(again.inventory.gaps.len(), 1);
    assert_eq!(again.inventory.others[0].relative, Path::new("Draft.md"));
    assert!(p.save().is_err());
    let mut app = Studio::new(
        &Context::default(),
        Some("test.png".into()),
        VecDeque::new(),
    );
    app.root = Some(d.0.clone());
    app.library = again;
    app.desk.flat = true;
    app.filter();
    app.move_document(10, 0).unwrap();
    assert_eq!(d.scan().project.unwrap().rules.reading_order[6], names[6]);
    assert_eq!(app.library.entries.len(), 11);
}
#[test]
fn empty_fixed_project_and_temporary_batches_and_other_platform_paths() {
    let root = Folder::new("portable");
    let copy = Folder::new("other machine");
    let mut p = project::Project::open(&root.0).unwrap();
    root.put("A/Årsplan ø.md", "A");
    root.put("B/Årsplan ø.md", "B");
    assert!(root.scan().fixed().is_none());
    assert!(!p.path.exists());
    p.rules.document_list = Some(DocumentList::new(vec![]));
    p.save().unwrap();
    assert!(root.scan().entries.is_empty());
    let plain = Library::scan_with_project(&root.0, false, |_| true).unwrap();
    assert_eq!(plain.entries.len(), 2);
    p.rules.document_list = Some(DocumentList::new(vec!["A/Årsplan ø.md".into()]));
    p.save().unwrap();
    fs::copy(p.path.clone(), copy.0.join(project::FILE)).unwrap();
    copy.put("A/Årsplan ø.md", "A");
    copy.put("B/Årsplan ø.md", "B");
    assert_eq!(copy.scan().entries.len(), 1);
    assert_eq!(copy.first().read().unwrap(), "A");
    p.rules.document_list = None;
    p.save().unwrap();
    assert_eq!(root.scan().entries.len(), 2);
    for path in [
        "../a.md",
        "/a.md",
        "C:/a.md",
        "sub\\a.md",
        "A//B.md",
        "NUL.md",
        "./x.md",
        "Bad./X.md",
        "a.exe",
    ] {
        assert!(
            DocumentList::new(vec![path.into()]).validate().is_err(),
            "{path}"
        );
    }
    assert!(
        DocumentList::new(vec!["A.md".into(), "a.MD".into()])
            .validate()
            .is_err()
    );
    assert!(
        DocumentList::new(vec!["Å.md".into(), "A\u{30a}.md".into()])
            .validate()
            .is_err()
    );
}
#[test]
fn unsupported_list_preserves_data_and_returned_path_requires_review() {
    let d = Folder::new("procedures");
    let path = d.put("Plan.md", "# Plan");
    let mut p = project::Project::open(&d.0).unwrap();
    p.rules.document_list = Some(DocumentList::new(vec!["Plan.md".into()]));
    p.save().unwrap();
    let before = d.scan();
    fs::remove_file(&path).unwrap();
    let mut after = d.scan();
    after.compare(&before, &BTreeSet::from([0]), &[0]);
    d.put("Plan.md", "# Unrelated");
    let mut back = d.scan();
    back.compare(&after, &Default::default(), &[]);
    assert!(back.entries.is_empty());
    assert_eq!(back.inventory.gaps[0].problem, Problem::Returned);
    assert!(back.inventory.gaps[0].marked);
    let unsupported = fs::read_to_string(&p.path)
        .unwrap()
        .replace("\"version\": 1", "\"version\": 8");
    fs::write(&p.path, &unsupported).unwrap();
    let lib = d.scan();
    assert!(lib.inventory.unsafe_project);
    assert_eq!(lib.entries.len(), 1);
    assert!(p.save().is_err());
    assert_eq!(fs::read_to_string(p.path).unwrap(), unsupported);
}
#[test]
fn fixed_list_excludes_symlinks_and_does_not_publish_them() {
    #[cfg(unix)]
    {
        let d = Folder::new("Links");
        let other = Folder::new("External");
        other.put("Other.md", "External");
        std::os::unix::fs::symlink(&other.0, d.0.join("link")).unwrap();
        let mut p = project::Project::open(&d.0).unwrap();
        p.rules.document_list = Some(DocumentList::new(vec!["link/Other.md".into()]));
        p.save().unwrap();
        let lib = d.scan();
        assert!(lib.entries.is_empty());
        assert_eq!(lib.inventory.gaps[0].problem, Problem::Unavailable);
    }
}

#[test]
fn control_archive_rechecks_approval_and_keeps_unlisted_drafts_out_of_settings() {
    let d = Folder::new("Controlled");
    let name = "Policy.md";
    let path = d.put(name, "# Policy\n\nWork safely.");
    let mut p = project::Project::open(&d.0).unwrap();
    p.rules.document_list = Some(DocumentList::new(vec![name.into()]));
    p.rules.document_control = Some(true);
    p.save().unwrap();
    let approval = Changes {
        status: Some(Stage::Approved),
        approved_by: Some("Editor".into()),
        approval_date: Some("2026-12-01".into()),
        ..Default::default()
    };
    apply(&d.first(), &approval).unwrap();
    assert!(!d.scan().entries[0].changed);
    let new = "Archive/Årsplan ø.md";
    let bytes = fs::read_to_string(&path).unwrap();
    d.put(new, &format!("{bytes}\nEdited after approval."));
    fs::remove_file(&path).unwrap();
    let outside = d.put("Draft.md", "# Private");
    let mut app = Studio::new(
        &Context::default(),
        Some("unused.png".into()),
        VecDeque::new(),
    );
    app.root = Some(d.0.clone());
    app.library = d.scan();
    assert!(app.library.entries.is_empty());
    p.rules
        .reconnect(
            &[(name.into(), new.into())],
            &Default::default(),
            &Default::default(),
        )
        .unwrap();
    p.save().unwrap();
    app.library = d.scan();
    assert_eq!(app.library.entries.len(), 1);
    assert!(app.library.entries[0].changed);
    let mut editor = panels::ProjectEditor::new(p, options::ProjectTab::Details);
    editor.data.rules.paper = Some(PaperSize::A5);
    editor.prepare(&app.library).unwrap();
    editor.plan.as_mut().unwrap().sync = true;
    let Work::Review(targets, _) = editor.review(&app).unwrap() else {
        panic!()
    };
    assert_eq!(targets.len(), 1);
    assert_eq!(targets[0].relative, Path::new(new));
    assert_eq!(fs::read_to_string(outside).unwrap(), "# Private");
}

#[test]
fn document_and_history_dialogs_survive_narrow_and_wide_windows() {
    let d = Folder::new("Windows");
    d.put("A.md", "# Hello");
    d.put("Draft.md", "# Private");
    let mut p = project::Project::open(&d.0).unwrap();
    p.rules.document_list = Some(DocumentList::new(vec!["A.md".into(), "B.md".into()]));
    p.save().unwrap();
    p.values.name = "Current".into();
    p.save().unwrap();
    for (dark, width, height) in [(true, 690., 460.), (false, 1160., 800.)] {
        let ctx = Context::default();
        let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
        chrome::install(&ctx, dark);
        app.root = Some(d.0.clone());
        app.library = d.scan();
        app.filter();
        let draw = |app: &mut Studio| {
            ark_desktop::desktop::test_frame(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, height),
                    )),
                    ..Default::default()
                },
                |root| app.frame(root),
            )
        };
        let check = |app: &mut Studio, word: &str| {
            for _ in 0..3 {
                draw(app);
            }
            let output = draw(app);
            assert!(
                output.shapes.iter().any(
                    |s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().contains(word))
                ),
                "{word}"
            );
        };
        check(&mut app, "B.md");
        app.panel = Some(Panel::Documents(Default::default()));
        check(&mut app, "Find file");
        app.panel = None;
        app.action(&ctx, native::STUDIO_HISTORY);
        check(&mut app, "Review older copies");
        check(&mut app, "1/1");
        app.panel = None;
        app.root = None;
        app.directory = Some(d.0.clone());
        app.action(&ctx, native::STUDIO_HISTORY);
        check(&mut app, "File History");
    }
}
