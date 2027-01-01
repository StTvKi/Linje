use super::*;

#[test]
fn binder_creates_new_projects_and_updates_legacy_projects_in_place() {
    let temp = Folder::new("project-names");
    temp.put("Chapter.md", "# First");
    temp.put(
        "Index.md",
        "<!-- Linje Studio publication index -->\n\n# Index",
    );
    let mut created = project::Project::open(&temp.0).unwrap();
    created.values.name = "Øst".into();
    created.save().unwrap();
    let current = temp.0.join(".linje-binder.md");
    let text = fs::read_to_string(&current).unwrap();
    assert!(text.starts_with("# Linje Binder project"));
    assert_eq!(temp.scan().entries.len(), 1);
    let old = temp.put(
        ".linje-studio.md",
        &text.replacen("Linje Binder", "Linje Studio", 1),
    );
    assert!(project::Project::open(&temp.0).is_err());
    assert!(created.save().is_err());
    fs::remove_file(&current).unwrap();
    let library = temp.scan();
    assert_eq!(library.entries.len(), 1);
    let mut reopened = (*library.project.unwrap()).clone();
    assert_eq!(reopened.values.name, "Øst");
    reopened.values.name = "Vest".into();
    reopened.save().unwrap();
    assert!(!current.exists());
    assert!(
        fs::read_to_string(old)
            .unwrap()
            .starts_with("# Linje Studio project")
    );
    assert_eq!(project::Project::open(&temp.0).unwrap().values.name, "Vest");
}

#[test]
fn project_defaults_follow_the_folder_and_respect_per_file_values() {
    let temp = Folder::new("publisher");
    let output = Folder::new("publisher-output");
    let path = temp.put("Notes/Travel.md", "# Travel journal\n\nA bright morning.");
    let mut project = project::Project::open(&temp.0).unwrap();
    assert!(!temp.0.join(project::FILE).exists());
    project.values.name = "Field Notes".into();
    project.values.company = "Small Press".into();
    project.values.author = "Zoë".into();
    project.values.client = "A | B".into();
    project.save().unwrap();
    let scan = temp.scan();
    assert_eq!(scan.entries.len(), 1);
    assert_eq!(scan.project.unwrap().values.client, "A | B");
    let e = &scan.entries[0];
    assert_eq!(e.header.left, "Field Notes");
    assert_eq!(e.header.right, "Small Press");
    assert_eq!(e.footer.left, "Zoë");
    assert!(e.matches("zoë"));
    assert_eq!(
        template::filename("{project} - {author}", &path, &e.fields, "pdf").unwrap(),
        "Field Notes - Zoë.pdf"
    );
    let pdf = Preview::load(&e.source, &paper::today())
        .unwrap()
        .paper
        .pdf()
        .unwrap();
    assert!(native::pdf_page_text(&pdf, 0).contains("Small Press"));
    let mut export = publish::Export {
        pattern: "{company} - {filename}".into(),
        ..Default::default()
    };
    export.layout.footer_patch = true;
    let saved = export
        .write(&e.source, Some(&output.0), "Today", |_| false)
        .unwrap();
    assert!(native::pdf_page_text(&fs::read(saved).unwrap(), 0).contains("Small Press"));
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "# Travel journal\n\nA bright morning."
    );
    let mut release = Release::start(&output.0, paper::today(), "2027-04-01", true).unwrap();
    release.add(&e.source, |_| false).unwrap();
    release.finish(1, 1).unwrap();
    let index = fs::read_to_string(release.folder.join("Index.md")).unwrap();
    assert!(
        index.contains("# Field Notes")
            && index.contains("Travel journal")
            && index.contains("Zoë")
    );
    assert!(!index.contains("Revision") && !index.contains("Document number"));
    let update = Changes {
        author: Some("Alex".into()),
        status: Some(Stage::Approved),
        approved_by: Some("Avery".into()),
        approval_date: Some("2026-12-01".into()),
        ..Default::default()
    };
    apply(&e.source, &update).unwrap();
    let after = temp.scan().entries.remove(0);
    assert_eq!(after.status(), "Approved");
    assert_eq!(after.footer.left, "Alex");
    let doc = Document::load(path.clone()).unwrap();
    assert_eq!(doc.settings.footer.left, "Alex");
    assert_eq!(doc.settings.header.left, "Field Notes");
    assert!(Changes::default().propose(&after.source).unwrap().is_none());
    project.values.company = "Other Press".into();
    project.values.author = "Lee".into();
    project.save().unwrap();
    assert!(Changes::default().propose(&after.source).is_err());
    let next = temp.scan().entries.remove(0);
    assert!(next.changed);
    assert_eq!(next.header.right, "Other Press");
    assert_eq!(next.footer.left, "Alex");
    apply(&next.source, &Changes::default()).unwrap();
    assert_eq!(
        Document::load(path).unwrap().settings.header.right,
        "Other Press"
    );
    project.values.on_pages = false;
    project.save().unwrap();
    let next = temp.scan().entries.remove(0);
    assert_eq!(next.header.left, "");
    assert_eq!(next.header.right, "");
    assert_eq!(next.footer.left, "");
}

#[test]
fn project_writes_guard_existing_content_and_one_off_batches_stay_independent() {
    let temp = Folder::new("project-safe");
    temp.put("Page.md", "# Report");
    let mut a = project::Project::open(&temp.0).unwrap();
    let mut b = a.clone();
    a.values.author = "Nadia".into();
    a.save().unwrap();
    assert!(b.save().is_err());
    let Output::Collected(batch, _) =
        jobs::run(Work::Collect(vec![temp.0.clone()], false), |_| true).unwrap()
    else {
        panic!()
    };
    assert_eq!(batch.entries.len(), 1);
    assert!(batch.entries[0].fields.project.is_none());
    let path = temp.put(project::FILE, "# Existing content");
    assert!(a.save().is_err());
    assert!(project::Project::open(&temp.0).is_err());
    assert_eq!(fs::read_to_string(path).unwrap(), "# Existing content");
}

#[test]
fn contents_depth_follows_project_document_and_export_choices_independently() {
    let root = Folder::new("Contents depth");
    let text = "# Opening\n\n## Coast\n\n### Harbour";
    let path = root.put("A Øy.md", text);
    root.put("B.md", "## Inland\n\n### Valley");
    let one = ContentsDepth::try_from(1).unwrap();
    let two = ContentsDepth::try_from(2).unwrap();
    let mut project = project::Project::open(&root.0).unwrap();
    project.rules.contents = Some(true);
    project.rules.contents_depth = Some(two);
    project.save().unwrap();
    let source = root.first();
    let preview = Preview::load(&source, "Today").unwrap();
    let toc = native::pdf_page_text(&preview.paper.pdf().unwrap(), 0);
    assert!(toc.contains("Coast") && !toc.contains("Harbour"), "{toc}");
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
    let local = Changes {
        contents_depth: Some(one),
        ..Default::default()
    };
    apply(&source, &local).unwrap();
    assert_eq!(
        Document::load(path.clone())
            .unwrap()
            .settings
            .contents_depth,
        one
    );
    let entry = root.scan().entries.remove(0);
    assert!(entry.has_overrides() && entry.front.contents);
    assert_eq!(entry.front.contents_depth, one);
    assert!(local.propose(&entry.source).unwrap().is_none());
    let mut export = publish::Export {
        pattern: "Book".into(),
        ..Default::default()
    };
    export.layout.contents_depth = Some(ContentsDepth::default());
    let single = export.preview(&entry.source, "Today").unwrap();
    assert!(native::pdf_page_text(&single.paper.pdf().unwrap(), 0).contains("Harbour"));
    assert_eq!(Document::load(path).unwrap().settings.contents_depth, one);
    apply(
        &entry.source,
        &Changes {
            follow_layout: true,
            ..Default::default()
        },
    )
    .unwrap();
    let entry = root.scan().entries.remove(0);
    assert!(!entry.has_overrides());
    assert_eq!(entry.front.contents_depth, two);

    project.rules.publication = Some(publication::Publication {
        contents_depth: one,
        ..entry.front
    });
    project.save().unwrap();
    let sources: Vec<_> = root.scan().entries.into_iter().map(|e| e.source).collect();
    export.combined = true;
    let book = export.book(&sources, "Today", |_| true).unwrap();
    assert!(book.issues.iter().any(|issue| issue.contains("B.md")));
    let toc = native::pdf_page_text(&book.paper.pdf().unwrap(), 0);
    assert!(
        toc.contains("Opening") && !toc.contains("Coast") && !toc.contains("Inland"),
        "{toc}"
    );
    export.front = project.rules.publication.clone();
    export.front.as_mut().unwrap().contents_depth = two;
    let book = export.book(&sources, "Today", |_| true).unwrap();
    assert!(book.issues.is_empty(), "{:?}", book.issues);
    let toc = native::pdf_page_text(&book.paper.pdf().unwrap(), 0);
    assert!(
        toc.contains("Coast") && toc.contains("Inland") && !toc.contains("Valley"),
        "{toc}"
    );
    assert_eq!(
        project::Project::open(&root.0)
            .unwrap()
            .rules
            .publication
            .unwrap()
            .contents_depth,
        one
    );
}

#[test]
fn project_page_rules_and_document_exceptions_follow_review_and_reopen() {
    use ark_desktop::document::MarginFields;
    let root = Folder::new("page defaults");
    let a = root.put("A.md", "# Coast");
    root.put("Folder/B.md", "# Mountains");
    let mut p = project::Project::open(&root.0).unwrap();
    p.values.name = "Routes".into();
    p.values.company = "North".into();
    p.values.author = "Zoë".into();
    p.rules.style = Some(DocumentStyle::Corporate);
    p.rules.paper = Some(PaperSize::A5);
    p.rules.landscape = Some(true);
    p.rules.numbered = Some(true);
    p.rules.contents = Some(false);
    p.rules.header = Some(MarginFields {
        center: "{title} · {company}".into(),
        right: "{author}".into(),
        ..Default::default()
    });
    p.rules.footer = Some(MarginFields {
        center: "{project} / {page}".into(),
        right: "{revision}".into(),
        ..Default::default()
    });
    p.save().unwrap();
    let scan = root.scan();
    let entry = &scan.entries[0];
    assert_eq!(entry.header.center, "Coast · North");
    assert_eq!(entry.footer.left, "");
    assert_eq!(entry.footer.center, "Routes / {page}");
    assert_eq!(entry.size, PaperSize::A5);
    assert_eq!(entry.style, DocumentStyle::Corporate);
    let pdf = Preview::load(&entry.source, "Today")
        .unwrap()
        .paper
        .pdf()
        .unwrap();
    assert!(native::pdf_page_text(&pdf, 0).contains("North"));
    assert_eq!(fs::read_to_string(&a).unwrap(), "# Coast");
    apply(
        &entry.source,
        &Changes {
            author: Some("Nina".into()),
            status: Some(Stage::Approved),
            approved_by: Some("Avery".into()),
            approval_date: Some("2026-12-01".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let saved = Document::load(a.clone()).unwrap();
    assert!(saved.settings.layout.landscape && saved.settings.numbered_headings);
    assert_eq!(saved.settings.header.right, "Nina");
    assert_eq!(saved.settings.footer.left, "");
    let source = root.first();
    assert!(Changes::default().propose(&source).unwrap().is_none());
    let custom = Changes {
        paper: Some(PaperSize::Letter),
        header: Some(MarginFields {
            left: "{company}".into(),
            ..Default::default()
        }),
        footer: Some(MarginFields {
            right: "{project} · {author}".into(),
            ..Default::default()
        }),
        ..Default::default()
    };
    apply(&source, &custom).unwrap();
    let next = root.scan();
    assert!(next.entries[0].changed);
    assert!(custom.propose(&next.entries[0].source).unwrap().is_none());
    p.values.company = "South".into();
    p.rules.paper = Some(PaperSize::A4);
    p.rules.landscape = Some(false);
    p.rules.footer.as_mut().unwrap().center = "{company}".into();
    p.save().unwrap();
    let scan = root.scan();
    let e = &scan.entries[0];
    assert_eq!(e.size, PaperSize::Letter);
    assert_eq!(e.header.left, "South");
    assert_eq!(e.footer.right, "Routes · Nina");
    assert_eq!(scan.entries[1].size, PaperSize::A4);
    assert_eq!(scan.entries[1].header.center, "Mountains · South");
    assert_eq!(scan.entries[1].footer.center, "South");
    let follow = Changes {
        follow_layout: true,
        follow_header: true,
        follow_footer: true,
        ..Default::default()
    };
    apply(&e.source, &follow).unwrap();
    let doc = Document::load(a).unwrap();
    assert!(!doc.settings.layout.landscape);
    assert_eq!(doc.settings.layout.paper, PaperSize::A4);
    assert_eq!(doc.settings.header.center, "Coast · South");
    assert_eq!(doc.settings.footer.center, "South");
    assert!(follow.propose(&root.first()).unwrap().is_none());
}

#[test]
fn nested_categories_filter_by_branch_without_moving_or_changing_sources() {
    let root = Folder::new("category tree");
    let first = root.put("A/Øst 1.md", "# Chapter one");
    root.put("B/Øst 2.md", "# Chapter two");
    root.put("Other.md", "# Third");
    root.put("Unfiled.md", "# Loose");
    let mut p = project::Project::open(&root.0).unwrap();
    p.values = Default::default();
    let c = &mut p.rules.categories;
    let branch = c.create("", "Book").unwrap();
    let sub = c.create(&branch, "Part ø").unwrap();
    let deep = c.create(&sub, "Chapter 1").unwrap();
    let other = c.create("", "Book 2").unwrap();
    assert!(c.create(&sub, "Chapter 1").is_err());
    assert!(c.create("unknown", "New").is_err());
    assert!(c.create("", "a/b").is_err());
    let scan = root.scan();
    c.assign(&[&scan.entries[0], &scan.entries[1]], &deep)
        .unwrap();
    c.assign(&[&scan.entries[1]], &branch).unwrap();
    c.assign(&[&scan.entries[2]], &other).unwrap();
    assert!(c.remove(&branch).is_err());
    p.save().unwrap();
    let mut app = Studio::new(
        &Context::default(),
        Some("unused.png".into()),
        VecDeque::new(),
    );
    app.library = root.scan();
    app.tree = categories::Tree::build(&app.library);
    assert_eq!(app.tree.rows[0], (branch.clone(), 2));
    assert_eq!(app.tree.rows[2], (deep.clone(), 1));
    assert_eq!(app.tree.unassigned, 1);
    app.category = Some(branch);
    app.filter();
    assert_eq!(app.visible, [0, 1]);
    app.category = Some(sub);
    app.filter();
    assert_eq!(app.visible, [0]);
    app.category = Some(String::new());
    app.filter();
    assert_eq!(app.visible, [3]);
    assert!(Changes::default().propose(&root.first()).unwrap().is_none());
    let c = &mut p.rules.categories;
    assert!(c.relocate("Book", &deep, "Invalid").is_err());
    assert!(c.relocate("Book", "", "Book 2").is_err());
    c.relocate("Book/Part ø", "Book 2", "Revised").unwrap();
    let moved = "Book 2/Revised/Chapter 1";
    assert_eq!(c.get(Path::new("A/Øst 1.md")), Some(moved));
    assert!(!c.paths.contains(&deep));
    c.remove(moved).unwrap();
    p.save().unwrap();
    assert_eq!(categories::Tree::build(&root.scan()).unassigned, 2);
    assert_eq!(fs::read_to_string(first).unwrap(), "# Chapter one");
}

#[test]
fn organizing_a_transferred_document_keeps_its_saved_fields_and_approval() {
    let first = Folder::new("original project");
    let second = Folder::new("new collection");
    let path = first.put("Story.md", "# Story");
    let mut p = project::Project::open(&first.0).unwrap();
    p.values.name = "Book".into();
    p.values.author = "Beth".into();
    p.save().unwrap();
    apply(
        &first.first(),
        &Changes {
            status: Some(Stage::Approved),
            approved_by: Some("Avery".into()),
            approval_date: Some("2026-12-01".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let saved = fs::read_to_string(path).unwrap();
    let moved = second.put("New title.md", &saved);
    let mut data = project::Project::open(&second.0).unwrap();
    data.values = Default::default();
    data.rules.categories_only = true;
    let editor = categories::Editor {
        action: categories::Action::New,
        data,
        assign: true,
        name: "Stories".into(),
        selected: String::new(),
        error: String::new(),
    };
    editor.save(&[&second.scan().entries[0]]).unwrap();
    assert!(editor.save(&[&second.scan().entries[0]]).is_err());
    let e = second.scan().entries.remove(0);
    assert_eq!(e.header.left, "Book");
    assert_eq!(e.footer.left, "Beth");
    assert_eq!(e.status(), "Approved");
    assert!(Changes::default().propose(&e.source).unwrap().is_none());
    assert_eq!(fs::read_to_string(moved).unwrap(), saved);
}

#[test]
fn project_table_targets_preserve_selection_and_reject_external_changes() {
    use panels::ProjectEditor;
    let root = Folder::new("table scopes");
    root.put("A.md", "# A");
    let existing = root.put(
        "B.md",
        "# B\n\n| Document control |  |\n| --- | --- |\n| Revision: | 2 |",
    );
    root.put("C.md", "# C");
    let mut app = Studio::new(
        &Context::default(),
        Some("unused.png".into()),
        VecDeque::new(),
    );
    app.library = root.scan();
    app.filter();
    app.selection.marked.extend([0, 2]);
    let mut editor = ProjectEditor::new(
        project::Project::open(&root.0).unwrap(),
        options::ProjectTab::Labels,
    );
    editor.data.rules.labels = Some(control::Labels {
        visible: Some([true, false, false, false, false, false, false, false, false]),
        ..Default::default()
    });
    let review = |editor: &ProjectEditor| {
        let Output::Review(ready, _, _, _) =
            jobs::run(editor.review(&app).unwrap(), |_| true).unwrap()
        else {
            panic!()
        };
        ready
    };
    editor.prepare(&app.library).unwrap();
    assert!(editor.review(&app).is_err());
    editor.plan.as_mut().unwrap().insert = true;
    let ready = review(&editor);
    assert_eq!(ready.len(), 2);
    assert!(ready.iter().all(|s| s.path != existing));
    editor.plan.as_mut().unwrap().relabel = true;
    assert_eq!(review(&editor).len(), 3);
    editor.plan.as_mut().unwrap().insert = false;
    let mut ready = review(&editor);
    assert_eq!(ready.len(), 1);
    assert_eq!(ready[0].path, existing);
    assert!(!root.0.join(project::FILE).exists());
    root.put(project::FILE, "External project");
    assert!(editor.save_for_update(&mut ready).is_err());
    assert!(
        fs::read_to_string(existing)
            .unwrap()
            .contains("Revision: | 2")
    );
}

#[test]
fn project_save_preserves_overrides_and_review_resets_only_changed_fields() {
    use ark_desktop::document::MarginFields;
    let root = Folder::new("Håndbok med avvik");
    let local = root.put("A lokal.md", "# Lokal");
    let follower = root.put("B felles.md", "# Felles");
    let mut project = project::Project::open(&root.0).unwrap();
    project.values.on_pages = false;
    project.rules.paper = Some(PaperSize::Letter);
    project.rules.header = Some(MarginFields {
        left: "Old".into(),
        ..Default::default()
    });
    project.save().unwrap();
    apply(
        &root.first(),
        &Changes {
            paper: Some(PaperSize::A5),
            header: Some(MarginFields {
                left: "Local".into(),
                ..Default::default()
            }),
            contents_depth: Some(ContentsDepth::ALL[1]),
            numbered: Some(true),
            author: Some("Åse".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let original = fs::read(&local).unwrap();
    let mut app = Studio::new(
        &Context::default(),
        Some("unused.png".into()),
        Default::default(),
    );
    app.library = root.scan();
    app.search.query = "felles".into();
    app.filter();
    app.selection.marked.insert(1);
    let mut editor = panels::ProjectEditor::new(project, options::ProjectTab::Details);
    editor.data.rules.paper = Some(PaperSize::A4);
    editor.data.values.author = "Team".into();
    editor.prepare(&app.library).unwrap();
    assert!(editor.review(&app).is_err());
    editor.data.save().unwrap();
    app.library = root.scan();
    assert_eq!(app.library.entries[0].size, PaperSize::A5);
    assert_eq!(app.library.entries[1].size, PaperSize::A4);
    assert_eq!(fs::read(&local).unwrap(), original);
    editor.data.rules.paper = Some(PaperSize::Letter);
    editor.prepare(&app.library).unwrap();
    editor.plan.as_mut().unwrap().replace = true;
    let Output::Review(mut ready, changes, messages, _) =
        jobs::run(editor.review(&app).unwrap(), |_| true).unwrap()
    else {
        panic!()
    };
    assert_eq!(ready.len(), 1, "{messages:?}");
    assert_eq!(ready[0].path, local);
    assert_eq!(fs::read(&local).unwrap(), original);
    assert_eq!(
        project::Project::open(&root.0).unwrap().rules.paper,
        Some(PaperSize::A4)
    );
    editor.save_for_update(&mut ready).unwrap();
    let receipt = apply(&ready[0], &changes).unwrap();
    let saved = root.scan().entries.remove(0);
    assert_eq!(saved.size, PaperSize::Letter);
    assert!(!saved.fields.layout_overrides[1]);
    assert!(saved.fields.layout_overrides[3] && saved.numbered);
    assert!(saved.fields.custom_contents_depth && saved.fields.custom_header);
    assert_eq!(saved.fields.author_name(), "Åse");
    assert_eq!(saved.header.left, "Local");
    assert_eq!(fs::read_to_string(follower).unwrap(), "# Felles");
    receipt.restore().unwrap();
    assert_eq!(fs::read(local).unwrap(), original);
}

#[test]
fn project_preserves_unknown_header_when_only_the_name_changes() {
    let root = Folder::new("Fremtidig topptekst");
    let mut project = project::Project::open(&root.0).unwrap();
    project.rules.header = Some(ark_desktop::document::MarginFields {
        left: "Known".into(),
        ..Default::default()
    });
    project.save().unwrap();
    let path = root.0.join(project::FILE);
    let original = fs::read_to_string(&path).unwrap().replace(
        r#""left": "Known""#,
        r#""left": "Known", "future_flag": true"#,
    );
    assert!(original.contains("future_flag"));
    fs::write(&path, &original).unwrap();
    let mut project = project::Project::open(&root.0).unwrap();
    project.values.name = "Renamed".into();
    let mut reviewed = project.for_review().unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    reviewed.save().unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("future_flag") && text.contains("Renamed"));
    let mut reopened = project::Project::open(&root.0).unwrap();
    reopened.rules.header.as_mut().unwrap().left = "Changed".into();
    reopened.save().unwrap();
    let saved = fs::read_to_string(&path).unwrap();
    assert!(saved.contains("future_flag") && saved.contains("Changed"));
    reopened.rules.header = None;
    assert!(reopened.save().is_err());
    assert_eq!(fs::read_to_string(path).unwrap(), saved);
}

#[test]
fn project_extensions_survive_review_reordering_and_defaults() {
    let root = Folder::new("Extensions Ø");
    let mut project = project::Project::open(&root.0).unwrap();
    project.save().unwrap();
    let path = root.0.join(project::FILE);
    let row = r#"| Future owner | Ægir \| Øya |"#;
    let mut text = fs::read_to_string(&path)
        .unwrap()
        .replace("| Client |", &format!("{row}\n| Client |"));
    text.push_str(
        r#"
## Publishing settings

```json
{
 "future": {"large": 12345678901234567890123456789, "items": [null, true, "Å"]},
 "categories": {"paths":["X"], "documents":{"A.md":"X"}, "colour":"blue"},
 "labels":{"future_label":"L"},
 "measures":{"new_unit":42},
 "footer":{"extra":{"one":false}},
 "publication":{
    "cover":{"future_cover":"C"},
    "contents":true,"contents_title":"List","own_page":true,"add_missing_titles":false,
    "project_title":true,"next":17,"margins":{"bleed":4}
 }
}
```
"#,
    );
    fs::write(&path, text.replace('\n', "\r\n")).unwrap();
    let mut project = project::Project::open(&root.0).unwrap();
    project.rules.categories.documents.clear();
    project.rules.publication.as_mut().unwrap().project_title = false;
    project.rules.reading_order = vec!["B.md".into(), "A.md".into()];
    let mut reviewed = project.for_review().unwrap();
    reviewed.save().unwrap();
    let mut reopened = project::Project::open(&root.0).unwrap();
    reopened.values.author = "Ada".into();
    reopened.save().unwrap();
    let saved = fs::read_to_string(path).unwrap();
    assert!(saved.contains(&format!("{row}\n| Client |")));
    assert!(saved.contains("12345678901234567890123456789"));
    let json = saved
        .split_once("```json\n")
        .unwrap()
        .1
        .trim_end_matches("```\n");
    let out: serde_json::Value = serde_json::from_str(json).unwrap();
    assert_eq!(out["future"]["items"], serde_json::json!([null, true, "Å"]));
    assert_eq!(out["categories"]["colour"], "blue");
    assert_eq!(out["categories"]["documents"], serde_json::json!({}));
    assert_eq!(out["labels"]["future_label"], "L");
    assert_eq!(out["measures"]["new_unit"], 42);
    assert_eq!(out["footer"]["extra"]["one"], false);
    assert_eq!(out["publication"]["cover"]["future_cover"], "C");
    assert_eq!(out["publication"]["margins"]["bleed"], 4);
    assert_eq!(out["publication"]["next"], 17);
    assert!(!reopened.rules.publication.unwrap().project_title);
    assert_eq!(reopened.rules.reading_order, ["B.md", "A.md"]);
}

#[test]
fn unknown_only_project_keeps_its_settings_and_checks_external_edits() {
    let root = Folder::new("Future only");
    project::Project::open(&root.0).unwrap().save().unwrap();
    let path = root.0.join(project::FILE);
    let original = fs::read_to_string(&path).unwrap();
    let file = |json: &str| format!("{original}\n## Publishing settings\n\n```json\n{json}\n```\n");
    fs::write(&path, file(r#"{"extra":[1,2,3]}"#)).unwrap();
    let mut project = project::Project::open(&root.0).unwrap();
    project.values.company = "Company".into();
    project.save().unwrap();
    assert!(fs::read_to_string(&path).unwrap().contains("[1,2,3]"));
    let invalid = file(r#"{"extra":true,"contents_depth":99}"#);
    fs::write(&path, &invalid).unwrap();
    assert!(project.save().is_err());
    assert!(project::Project::open(&root.0).is_err());
    assert_eq!(fs::read_to_string(path).unwrap(), invalid);
}

#[test]
fn ambiguous_project_fields_are_never_overwritten() {
    let root = Folder::new("Ambiguous settings");
    project::Project::open(&root.0).unwrap().save().unwrap();
    let path = root.0.join(project::FILE);
    let original = fs::read_to_string(&path).unwrap();
    for json in [
        r#"{"future":1,"future":2}"#,
        r#"{"header":{"left":"A","left":"B"}}"#,
    ] {
        let text = format!("{original}\n## Publishing settings\n\n```json\n{json}\n```\n");
        fs::write(&path, &text).unwrap();
        assert!(project::Project::open(&root.0).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
    }
}

#[test]
fn missing_fields_point_to_their_own_editors() {
    let mut fields = library::Properties::default();
    fields.document_control = Some(false);
    for (token, location) in [
        ("{project}", "Project Settings → General"),
        ("{company}", "Project Settings → General"),
        ("{client}", "Project Settings → General"),
        ("{website}", "Project Settings → General"),
        ("{project.revision}", "General → Publication fields"),
        ("{author}", "Document control → Author"),
        ("{title}", "Document control → Document name"),
        ("{revision}", "Document control → Revision"),
        ("{document_number}", "Edit by file → Numbers"),
        ("{status}", "Document control → Formal approval"),
        ("{valid_from}", "Document control → Valid from"),
        ("{next_review}", "Document control → Next review"),
    ] {
        let error = template::filename(token, Path::new("Test.md"), &fields, "pdf")
            .unwrap_err()
            .to_string();
        assert!(error.contains(location), "{token} · {error}");
        if token == "{author}" {
            assert!(error.contains("Project Settings → General → Author"));
        } else {
            assert!(!(error.contains("Properties") && error.contains("Project Settings")));
        }
    }
}

#[test]
fn project_field_hints_respect_quoted_braces_optional_values_and_file_authors() {
    let root = Folder::new("Optional fields");
    let path = root.put("One.md", "# One");
    root.put("Two.md", "# Two");
    let mut project = project::Project::open(&root.0).unwrap();
    project.values.on_pages = false;
    project.save().unwrap();
    let library = root.scan();
    let entries = library.entries.iter().collect::<Vec<_>>();
    let mut changes = Changes::default();
    let hint = |text: &str, changes: &Changes, temporary| {
        let margin = ark_desktop::document::MarginFields {
            center: text.into(),
            ..Default::default()
        };
        assert!(template::render(&margin, &entries[0].fields).is_ok());
        template::empty_project_field(&margin, changes, &entries, temporary)
    };
    assert!(hint("{{company} {page} {pdf.author}", &changes, false).is_none());
    assert!(
        hint("{company}", &changes, false)
            .unwrap()
            .contains("General")
    );
    assert!(
        hint("{client}", &changes, true)
            .unwrap()
            .contains("temporary")
    );
    changes.author = Some("Åse".into());
    assert!(hint("{author}", &changes, false).is_none());
    changes
        .batch
        .set(&path, batch::Field::Author, Some(String::new()));
    assert!(
        hint("{author}", &changes, false)
            .unwrap()
            .contains("Author")
    );
}
