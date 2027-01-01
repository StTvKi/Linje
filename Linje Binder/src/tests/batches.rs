use super::*;

#[test]
fn batch_cancellation_only_restores_completed_items() {
    let temp = Folder::new("cancel");
    for i in 0..3 {
        temp.put(&format!("Test {i}.md"), "Original");
    }
    let sources = temp.scan().entries.into_iter().map(|e| e.source).collect();
    let changes = Changes {
        owner: Some("Team".into()),
        ..Default::default()
    };
    let Output::Review(ready, changes, _, _) =
        jobs::run(Work::Review(sources, changes), |_| true).unwrap()
    else {
        panic!()
    };
    assert_eq!(ready.len(), 3);
    let Output::Report(report) = jobs::run(Work::Update(ready, *changes), |i| i < 2).unwrap()
    else {
        panic!()
    };
    assert_eq!(report.backups.len(), 2);
    assert_eq!(
        fs::read_to_string(temp.0.join("Test 2.md")).unwrap(),
        "Original"
    );
    let Output::Report(report) = jobs::run(Work::Restore(report.backups), |_| true).unwrap() else {
        panic!()
    };
    assert!(report.backups.is_empty());
    assert!(
        temp.scan()
            .entries
            .iter()
            .all(|e| e.source.read().unwrap() == "Original")
    );
}

#[test]
fn temporary_batch_exports_without_approval_changes_or_overwrites() {
    let root = Folder::new("collect");
    let output = Folder::new("export");
    let original = "<!-- linje:document\n{\"studio\":{\"number\":\"Q-0001\",\"revision\":\"B.1\"}}\n-->\n\n# Åpning\n\nText.";
    let path = root.put("A/Øvelse.md", original);
    let other = root.put("B/Draft.md", "# Missing fields");
    let Output::Collected(batch, true) =
        jobs::run(Work::Collect(vec![path.clone(), other], true), |_| true).unwrap()
    else {
        panic!()
    };
    assert_eq!(batch.entries.len(), 2);
    let source = &batch.entries[0].source;
    let p = &batch.entries[0].fields;
    for bad in ["../x", "\\test", "..", "CON", "A:B", "x/y", "a."] {
        assert!(template::filename(bad, &path, p, "pdf").is_err());
    }
    let mut options = publish::Export {
        pattern: "{document_number} - {filename} rev {revision}".into(),
        ..Default::default()
    };
    options.layout.header = Some(ark_desktop::document::MarginFields {
        left: "ID {document_number} rev {revision}".into(),
        ..Default::default()
    });
    let pdf = options
        .write(source, Some(&output.0), "Today", |_| false)
        .unwrap();
    assert_eq!(pdf.file_name().unwrap(), "Q-0001 - Øvelse rev B.1.pdf");
    assert!(native::pdf_page_text(&fs::read(&pdf).unwrap(), 0).contains("Q-0001"));
    assert!(
        options
            .write(source, Some(&output.0), "Today", |_| false)
            .is_err()
    );
    assert!(
        options
            .write(&batch.entries[1].source, Some(&output.0), "Today", |_| {
                false
            })
            .is_err()
    );
    options.markdown = true;
    let copy = options.write(source, None, "Today", |_| false).unwrap();
    assert_eq!(fs::read_to_string(copy).unwrap(), original);
    assert_eq!(fs::read_to_string(path).unwrap(), original);
    let mut release = Release::start(&output.0, "Today".into(), "2027-02-07", true).unwrap();
    release.pattern = "{document_number} rev {revision}".into();
    let file = release.add(source, |_| false).unwrap();
    assert_eq!(file.file_name().unwrap(), "Q-0001 rev B.1.pdf");
    release.finish(1, 1).unwrap();
    assert!(
        fs::read_to_string(release.folder.join("Index.md"))
            .unwrap()
            .contains("Q-0001%20rev%20B.1.pdf")
    );
}

#[test]
fn a_one_time_batch_keeps_the_existing_folder_and_selection_independent() {
    let project = Folder::new("project");
    let files = Folder::new("ad-hoc");
    let original = project.put("Current.md", "# Current");
    let one = files.put("Øvelse.md", "# Batch");
    let two = files.put("Part/Other.md", "# Other");
    let ctx = Context::default();
    let mut studio = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    studio.open(&ctx, project.0.clone());
    let wait = |s: &mut Studio| {
        let deadline = Instant::now() + Duration::from_secs(5);
        while s.job.is_some() {
            s.poll(&ctx);
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(4));
        }
    };
    wait(&mut studio);
    assert_eq!(studio.targets()[0].path, original);
    let recent = studio.preferences.recent.clone();
    studio.begin(
        &ctx,
        Work::Collect(vec![files.0.clone(), one.clone(), two.clone()], false),
    );
    wait(&mut studio);
    let paths = studio
        .targets()
        .into_iter()
        .map(|s| s.path)
        .collect::<Vec<_>>();
    assert_eq!(paths.len(), 2);
    assert!(paths.contains(&one) && paths.contains(&two));
    assert_eq!(studio.preferences.recent, recent);
    studio.panel = None;
    let _ = ark_desktop::desktop::test_frame(&ctx, Default::default(), |root| studio.frame(root));
    assert_eq!(studio.targets()[0].path, original);
    assert!(studio.batch.is_none());
}

#[test]
fn identifiers_remain_separate_across_a_mixed_batch() {
    let temp = Folder::new("grid");
    let one = temp.put("A/Chapter.md", "# A");
    let two = temp.put("B/Chapter.md", "# B");
    temp.put(
        "Appendix.md",
        "# Table\n\n| Document control | Comments |\n| --- | --- |\n| A | B |\n",
    );
    let mut changes = Changes {
        tags: Some("Book".into()),
        ..Default::default()
    };
    for (path, number, revision) in [(&one, "001", "I"), (&two, "A-02", "3.01")] {
        changes
            .batch
            .set(path, batch::Field::Number, Some(number.into()));
        changes
            .batch
            .set(path, batch::Field::Revision, Some(revision.into()));
    }
    let scan = temp.scan();
    assert_eq!(scan.entries.len(), 3);
    for entry in scan.entries {
        apply(&entry.source, &changes).unwrap();
    }
    for entry in temp.scan().entries {
        if entry.source.path == one {
            assert_eq!(entry.fields.number, "001");
            assert_eq!(entry.fields.revision, "I");
        } else if entry.source.path == two {
            assert_eq!(entry.fields.number, "A-02");
            assert_eq!(entry.fields.revision, "3.01");
        } else {
            assert_eq!(entry.fields.number, "");
            assert_eq!(entry.fields.revision, "");
        }
    }
}

#[test]
fn one_time_cards_have_identical_page_settings_and_untouched_markdown() {
    use ark_desktop::document::{MarginFields, PageLayout};
    let root = Folder::new("Julekort");
    let output = Folder::new("Kort PDF");
    let first = root.put("Åse.md", "# God jul\n\nHei Åse!");
    let other=root.put("Lee.md","<!-- linje:document\n{\"layout\":{\"top\":50,\"body_size\":17,\"landscape\":false},\"header\":{\"left\":\"Other company\"}}\n-->\n\n# God jul\n\nHei Lee!");
    let originals = [fs::read(&first).unwrap(), fs::read(&other).unwrap()];
    let options = publish::Export {
        layout: Changes {
            style: Some(DocumentStyle::Literary),
            paper: Some(PaperSize::A5),
            landscape: Some(true),
            measures: Some(PageLayout::default()),
            header: Some(MarginFields::default()),
            footer: Some(MarginFields::default()),
            ..Default::default()
        },
        ..Default::default()
    };
    let mut size = None;
    for e in root.scan().entries {
        let preview = options.preview(&e.source, "Today").unwrap();
        assert_eq!(preview.paper.page_count(), 1);
        let (w, h) = preview.paper.dimensions();
        assert!(w > h);
        assert_eq!(*size.get_or_insert((w, h)), (w, h));
        let file = options
            .write(&e.source, Some(&output.0), "Today", |_| false)
            .unwrap();
        let actual = native::pdf_page_text(&fs::read(file).unwrap(), 0);
        assert_eq!(
            actual,
            native::pdf_page_text(&preview.paper.pdf().unwrap(), 0)
        );
        assert!(!actual.contains("Other company"));
    }
    assert_eq!(
        [fs::read(first).unwrap(), fs::read(other).unwrap()],
        originals
    );
    assert!(!root.0.join(project::FILE).exists());
}

#[test]
fn company_series_reuses_linje_layout_and_reviews_terms_across_one_hundred_files() {
    use ark_desktop::document::PageLayout;
    let root = Folder::new("Company");
    for n in 0..50 {
        root.put(&format!("Team {n:03}.md"),"# Old term\n\nOld term in **bold**. Old terms stay.\n\n`Old term`\n\n[Old term](https://example.org/old)\n\n```\nOld term\n```");
    }
    let mut project = project::Project::open(&root.0).unwrap();
    project.values.on_pages = false;
    project.rules.style = Some(DocumentStyle::Technical);
    project.rules.paper = Some(PaperSize::Letter);
    project.rules.measures = Some(PageLayout {
        top: Some(60.),
        body_size: Some(12.),
        ..Default::default()
    });
    project.rules.terms = vec![
        ["Old".into(), "Short".into()],
        ["Old term".into(), "Preferred".into()],
    ];
    project.save().unwrap();
    for n in 50..100 {
        let path = root.0.join(format!("Old term {n:03}.md"));
        library::create_markdown(&path, Some(&project)).unwrap();
        assert!(library::create_markdown(&path, Some(&project)).is_err());
    }
    let mut app = Studio::new(
        &Context::default(),
        Some("unused.png".into()),
        VecDeque::new(),
    );
    app.library = root.scan();
    app.filter();
    assert_eq!(app.visible.len(), 100);
    let mut editor = panels::ProjectEditor::new(project, options::ProjectTab::Terms);
    editor
        .data
        .rules
        .terms
        .push(["Schedule".into(), "Calendar".into()]);
    editor.prepare(&app.library).unwrap();
    editor.plan.as_mut().unwrap().terms = true;
    let Output::Review(mut ready, changes, report, _) =
        jobs::run(editor.review(&app).unwrap(), |_| true).unwrap()
    else {
        panic!()
    };
    assert_eq!(ready.len(), 100, "{:?}", &report[..2]);
    editor.save_for_update(&mut ready).unwrap();
    let Output::Report(report) = jobs::run(Work::Update(ready, *changes), |_| true).unwrap() else {
        panic!()
    };
    assert_eq!(report.backups.len(), 100);
    for e in root.scan().entries {
        let doc = Document::load(e.source.path).unwrap();
        assert!(doc.text.starts_with("# Preferred"), "{}", doc.text);
        assert_eq!(doc.settings.style_id(), DocumentStyle::Technical);
        assert_eq!(doc.settings.layout.body_size, Some(12.));
        assert_eq!(doc.settings.layout.top, Some(60.));
        assert_eq!(doc.settings.layout.paper, PaperSize::Letter);
        if doc.text.contains("bold") {
            assert!(
                doc.text
                    .contains("Preferred in **bold**. Short terms stay.")
            );
            assert!(
                doc.text.contains("`Old term`")
                    && doc.text.contains("[Old term](https://example.org/old)")
                    && doc.text.contains("```\nOld term\n```")
            );
        }
    }
}

#[test]
fn batch_paste_targets_only_edited_paths_and_shared_changes_include_the_selection() {
    use batch::{Field, Scope};
    let root = Folder::new("batch paste");
    for i in 0..100 {
        root.put(
            &format!("Del {i:03}/Øvelse.md"),
            "# Chapter\r\n\r\nBody\r\n",
        );
    }
    let mut app = Studio::new(
        &Context::default(),
        Some("unused.png".into()),
        VecDeque::new(),
    );
    app.library = root.scan();
    app.filter();
    app.visible.reverse();
    let entries = app.edit_entries(Scope::Visible);
    let mut c = Changes::default();
    c.batch.scope = Scope::Visible;
    let mut shared = c.shared();
    c.batch
        .paste(
            &entries,
            &mut shared,
            "0001\t01\t17.12.2026\r\n\t\t\r\nB-02",
        )
        .unwrap();
    assert_eq!(app.edit_targets(&c).len(), 2);
    c.history.push(change_log::Entry::default());
    assert_eq!(app.edit_targets(&c).len(), 2);
    c.history[0].description = "Common history".into();
    assert_eq!(app.edit_targets(&c).len(), 100);
    c.history.clear();
    let saved = c.batch.rows.clone();
    for invalid in [
        "X\t02\t31/02/2026",
        "X\t1\t17.12.2026\tY",
        &"X\n".repeat(101),
    ] {
        assert!(c.batch.paste(&entries, &mut shared, invalid).is_err());
        assert!(c.batch.rows == saved);
    }
    let all = (0..100)
        .map(|i| format!("{i:04}"))
        .collect::<Vec<_>>()
        .join("\n");
    c.batch.paste(&entries, &mut shared, &all).unwrap();
    c.batch.tab = batch::Tab::Details;
    c.batch
        .paste(&entries, &mut shared, "\tÅse\t\tbook,short\n\tBjørn")
        .unwrap();
    c.batch.tab = batch::Tab::Review;
    let saved = c.batch.rows.clone();
    assert!(
        c.batch
            .paste(&entries, &mut shared, "\tLee\t15.12.2026")
            .is_err()
    );
    assert!(c.batch.rows == saved);
    c.status = Some(Stage::Approved);
    c.approval_date = Some("2026-12-16".into());
    c.approved_by = Some("Robin".into());
    shared = c.shared();
    assert!(
        c.batch
            .paste(
                &entries,
                &mut shared,
                "\tLee\t\t\t2027-01-01\n\tSam\t\t\t2027-02-29"
            )
            .is_err()
    );
    assert!(c.batch.rows == saved);
    c.batch
        .paste(
            &entries,
            &mut shared,
            "\tLee\t15.12.2026\t01.07.2027\t2027-01-01",
        )
        .unwrap();
    c.author = Some("Shared".into());
    c.revision = Some("02".into());
    c.header = Some(ark_desktop::document::MarginFields {
        left: "{document_number} · {author}".into(),
        ..Default::default()
    });
    let Output::Review(ready, c, _, _) =
        jobs::run(Work::Review(app.edit_targets(&c), c), |_| true).unwrap()
    else {
        panic!()
    };
    assert_eq!(ready.len(), 100);
    for (i, s) in ready.iter().enumerate() {
        let proposal = c.propose(s).unwrap().unwrap();
        let doc = Document::from_markdown(&proposal.text);
        let f = library::Properties::read(&doc).unwrap();
        assert_eq!(f.number, format!("{i:04}"));
        assert_eq!(
            f.approval_date,
            if i == 0 { "2026-12-15" } else { "2026-12-16" }
        );
        if i == 0 {
            assert_eq!(f.review_date, "2027-07-01");
            assert_eq!(f.valid_from, "2027-01-01");
        }
        assert_eq!(
            f.author,
            match i {
                0 => "Åse",
                1 => "Bjørn",
                _ => "Shared",
            }
        );
        assert_eq!(f.revision, if i == 0 { "01" } else { "02" });
        assert_eq!(doc.settings.header.left, format!("{i:04} · {}", f.author));
        assert_eq!(doc.text, "# Chapter\n\nBody\n");
        assert_eq!(
            fs::read_to_string(&s.path).unwrap(),
            "# Chapter\r\n\r\nBody\r\n"
        );
    }
    assert_eq!(
        c.batch.rows[&ready[0].path][&Field::RevisionDate],
        "17.12.2026"
    );
    assert_eq!(app.selection.marked.len(), 0);
}

#[test]
fn batch_keyboard_paste_scroll_back_and_insert_today_in_output_names() {
    use egui::{Event, Pos2};
    let root = Folder::new("keyboard");
    for i in 1..=35 {
        root.put(&format!("File {i:02}.md"), "# Short");
    }
    let ctx = Context::default();
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let data = Folder::new("draft UI");
    let draft = data.0.join("Recovery/draft.json");
    app.drafts = drafts::Session::open(Some(&data.0), &mut app.notice);
    app.root = Some(root.0.clone());
    app.library = root.scan();
    app.filter();
    let height = std::cell::Cell::new(600.);
    let run = |app: &mut Studio, events| {
        ark_desktop::desktop::test_frame(
            &ctx,
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    Pos2::ZERO,
                    egui::vec2(760., height.get()),
                )),
                events,
                ..Default::default()
            },
            |root| app.frame(root),
        )
    };
    let wait_for_job = |app: &mut Studio| {
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.job.is_some() {
            run(app, vec![]);
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    let label = |app: &mut Studio, label: &str| {
        for _ in 0..4 {
            run(app, vec![]);
        }
        let frame = run(app, vec![]);
        frame
            .shapes
            .iter()
            .rev()
            .find_map(|item| {
                let egui::Shape::Text(t) = &item.shape else {
                    return None;
                };
                let rect = egui::Rect::from_min_size(t.pos, t.galley.size());
                (t.galley.text() == label && item.clip_rect.contains_rect(rect))
                    .then_some(rect.center())
            })
            .unwrap_or_else(|| panic!("Missing {label}"))
    };
    let click = |app: &mut Studio, pos: Pos2| {
        for pressed in [true, false] {
            run(
                app,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
    };
    let press = |app: &mut Studio, name: &str| {
        let pos = label(app, name);
        click(app, pos);
    };
    let scroll = |app: &mut Studio, over: &str, delta| {
        let pos = label(app, over);
        run(
            app,
            vec![
                Event::PointerMoved(pos),
                Event::MouseWheel {
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0., delta),
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        for _ in 0..24 {
            run(app, vec![]);
        }
    };
    app.selection.collective = true;
    app.action(&ctx, native::STUDIO_UPDATE);
    // The platform menu and font metrics affect how many sections fit at once.
    scroll(&mut app, "Paper size", -700.);
    press(&mut app, "Tags");
    label(&mut app, "Separate tags with commas");
    assert!(!draft.exists());
    height.set(900.);
    press(&mut app, "Document control");
    press(&mut app, "Draft");
    press(&mut app, "Approved");
    let Some(Panel::Properties(changes)) = &app.panel else {
        panic!()
    };
    assert_eq!(changes.approval_date, Some(crate::library::today()));
    app.layout_at = Instant::now();
    run(&mut app, vec![]);
    assert!(app.desk.proposed.is_none() && matches!(app.preview, Some(Ok(_))));
    press(&mut app, "Review Changes");
    assert!(app.job.is_none() && matches!(app.panel, Some(Panel::Properties(_))));
    run(
        &mut app,
        vec![egui::Event::Key {
            key: Key::Z,
            pressed: true,
            physical_key: None,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }],
    );
    height.set(540.);
    press(&mut app, "Edit by file…");
    press(&mut app, "Status, approval & dates");
    let status_x = label(&mut app, "Status").x;
    let first_y = label(&mut app, "File 01.md").y;
    click(&mut app, egui::pos2(status_x, first_y));
    press(&mut app, "Approved");
    let Some(Panel::Task(c, panels::Task::Cells)) = &app.panel else {
        panic!()
    };
    let first = &app.library.entries[0].source.path;
    assert_eq!(
        c.batch.rows[first][&batch::Field::ApprovalDate],
        crate::library::today()
    );
    assert!(c.batch.validate(&app.target_entries(), c).is_err());
    press(&mut app, "Fill down");
    assert!(matches!(&app.panel,Some(Panel::Task(c,_)) if c.batch.rows.len()==35));
    run(
        &mut app,
        vec![egui::Event::Key {
            key: Key::Z,
            pressed: true,
            physical_key: None,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }],
    );
    let name_x = label(&mut app, "Approved by").x;
    click(&mut app, egui::pos2(name_x, first_y));
    run(&mut app, vec![Event::Text("Kari".into())]);
    let Some(Panel::Task(c, _)) = &app.panel else {
        panic!()
    };
    assert!(c.batch.validate(&app.target_entries(), c).is_ok());
    assert_eq!(app.edit_targets(c).len(), 1);
    press(&mut app, "Apply");
    press(&mut app, "Review Changes");
    wait_for_job(&mut app);
    label(&mut app, "Update & Approve · 1");
    press(&mut app, "Back");
    press(&mut app, "Edit by file…");
    press(&mut app, "Reset cells");
    press(&mut app, "Details");
    press(&mut app, "Status, approval & dates");
    run(
        &mut app,
        vec![Event::Paste("Approved\tErik\t2026-12-14\nIn review".into())],
    );
    assert!(matches!(&app.panel,Some(Panel::Task(c,_)) if c.batch.rows.len()==2));
    press(&mut app, "Apply");
    press(&mut app, "Review Changes");
    wait_for_job(&mut app);
    label(&mut app, "Approval selected for 1 of 2 ready files.");
    press(&mut app, "Back");
    press(&mut app, "Edit by file…");
    press(&mut app, "Reset cells");
    press(&mut app, "Numbers");
    assert!(!draft.exists());
    let x = label(&mut app, "Document number").x;
    let y = label(&mut app, "File 01.md").y;
    click(&mut app, egui::pos2(x, y));
    run(&mut app, vec![Event::Text("K-001".into())]);
    press(&mut app, "Number series");
    label(&mut app, "K-002  →  K-003  →  K-004  →  …  →  K-035");
    press(&mut app, "Fill blanks · 34");
    let Some(Panel::Task(c, panels::Task::Cells)) = &app.panel else {
        panic!()
    };
    assert_eq!(c.batch.rows.len(), 35);
    assert_eq!(
        c.batch.rows[&app.library.entries[34].source.path][&batch::Field::Number],
        "K-035"
    );
    run(
        &mut app,
        vec![egui::Event::Key {
            key: Key::Z,
            pressed: true,
            physical_key: None,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }],
    );
    let Some(Panel::Task(c, panels::Task::Cells)) = &app.panel else {
        panic!()
    };
    assert_eq!(c.batch.rows.len(), 1);
    assert_eq!(
        c.batch.rows[&app.library.entries[0].source.path][&batch::Field::Number],
        "K-001"
    );
    let grip = label(&mut app, "Edit by file");
    let to = grip + egui::vec2(-10., 8.);
    let drag = |pos, pressed| Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    run(&mut app, vec![Event::PointerMoved(grip), drag(grip, true)]);
    run(&mut app, vec![Event::PointerMoved(to)]);
    run(&mut app, vec![drag(to, false)]);
    assert_eq!(label(&mut app, "Edit by file"), to);
    assert!(app.drafts.prompt.is_none());
    let Some(Panel::Task(c, panels::Task::Cells)) = &app.panel else {
        panic!()
    };
    assert_eq!(
        c.batch.rows[&app.library.entries[0].source.path][&batch::Field::Number],
        "K-001"
    );
    let x = label(&mut app, "Document number").x;
    let y = label(&mut app, "File 01.md").y;
    click(&mut app, egui::pos2(x, y));
    run(&mut app, vec![Event::Paste("001\tV1\r\n002\tV2".into())]);
    for i in 2..=23 {
        for pressed in [true, false] {
            run(
                &mut app,
                vec![Event::Key {
                    key: Key::Enter,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }],
            );
        }
        run(&mut app, vec![Event::Text(format!("Ø-{i}"))]);
    }
    let Some(Panel::Task(c, panels::Task::Cells)) = &app.panel else {
        panic!()
    };
    assert_eq!(c.batch.rows.len(), 23);
    let row = |i: usize| &c.batch.rows[&app.library.entries[i].source.path];
    assert_eq!(row(0)[&batch::Field::Number], "001");
    assert_eq!(row(1)[&batch::Field::Number], "Ø-2");
    assert_eq!(row(1)[&batch::Field::Revision], "V2");
    assert_eq!(row(22)[&batch::Field::Number], "Ø-23");
    assert!(draft.is_file());
    press(&mut app, "Apply");
    assert!(matches!(app.panel, Some(Panel::Properties(_))));
    press(&mut app, "Edit by file…");
    press(&mut app, "Reset cells");
    press(&mut app, "Cancel");
    assert!(matches!(&app.panel,Some(Panel::Properties(c)) if c.batch.rows.len()==23));
    label(&mut app, "23 of 35 files edited");
    label(&mut app, "Review Changes");
    let mut close = egui::RawInput::default();
    close
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap()
        .events
        .push(egui::ViewportEvent::Close);
    let _ = ark_desktop::desktop::test_frame(&ctx, close, |root| app.frame(root));
    label(&mut app, "Save Draft & Quit");
    label(&mut app, "Discard & Quit");
    for pressed in [true, false] {
        run(
            &mut app,
            vec![Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
    }
    assert!(app.drafts.prompt.is_none());
    press(&mut app, "Review Changes");
    wait_for_job(&mut app);
    assert!(matches!(app.panel, Some(Panel::Review { .. })));
    // Lose the entire window mid-review. Resume must start in the editor.
    drop(app);
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.drafts = drafts::Session::open(Some(&data.0), &mut app.notice);
    press(&mut app, "Discard");
    press(&mut app, "Go Back");
    press(&mut app, "Resume");
    wait_for_job(&mut app);
    assert!(matches!(&app.panel, Some(Panel::Properties(c)) if c.batch.rows.len() == 23));
    press(&mut app, "Review Changes");
    wait_for_job(&mut app);
    press(&mut app, "Back");
    let Some(Panel::Properties(c)) = &app.panel else {
        panic!()
    };
    assert_eq!(c.batch.rows.len(), 23);
    press(&mut app, "Cancel");
    press(&mut app, "Keep Editing");
    assert!(matches!(&app.panel, Some(Panel::Properties(c)) if c.batch.rows.len() == 23));
    press(&mut app, "Cancel");
    press(&mut app, "Discard Changes");
    assert!(!draft.exists());
    assert!(app.selection.marked.is_empty());
    assert!(
        app.library
            .entries
            .iter()
            .all(|e| e.source.verify().is_ok())
    );
    chrome::install(&ctx, true);
    app.day = "2026-12-17".to_string();
    for button in ["Project Package…", "Individual PDFs…"] {
        press(&mut app, "Export");
        press(&mut app, button);
        for (label, expected) in [
            ("PDF/X-4", ark_desktop::pdf::Format::PdfX4),
            ("PDF/A-2b", ark_desktop::pdf::Format::PdfA2b),
        ] {
            press(&mut app, label);
            match app.panel.as_ref().unwrap() {
                Panel::Publish { format, .. } => assert_eq!(*format, expected),
                Panel::Export { options, .. } => assert_eq!(options.format, expected),
                _ => panic!(),
            }
        }
        press(&mut app, "Insert Field");
        press(&mut app, "Today's Date");
        let pattern = match app.panel.as_ref().unwrap() {
            Panel::Publish { pattern, .. } => pattern,
            Panel::Export { options, .. } => &options.pattern,
            _ => panic!(),
        };
        assert_eq!(pattern, "{filename}12-17-2026");
        press(&mut app, "Cancel");
        press(&mut app, "Discard Changes");
    }
    // Return to the highlighted row after the group edit.
    app.selection.collective = false;
    // A book can start from the visible set, without changing checkmarks.
    press(&mut app, "Export");
    press(&mut app, "Combined PDF…");
    assert!(
        matches!(&app.panel, Some(Panel::Export {options, order, ..}) if options.visible && options.combined && order.len() == 35)
    );
    assert!(app.selection.marked.is_empty());
    press(&mut app, "Table of contents");
    scroll(&mut app, "Table of contents", -140.);
    press(&mut app, "Heading 2");
    press(&mut app, "Heading 6");
    press(&mut app, "Title page");
    assert!(
        matches!(&app.panel, Some(Panel::Export {options, ..}) if options.front.as_ref().is_some_and(|f| f.cover.enabled && f.contents && f.contents_depth.label() == "Heading 6"))
    );
    press(&mut app, "Cancel");
    press(&mut app, "Discard Changes");
    press(&mut app, "Export");
    press(&mut app, "Markdown Files…");
    assert!(
        matches!(&app.panel, Some(Panel::Export { options, .. }) if options.markdown && !options.combined)
    );
    assert_eq!(app.target_entries().len(), 1);
    press(&mut app, "Cancel");
    app.selection.marked.extend([1, 4]);
    for (item, combined, markdown) in [
        ("Combined PDF…", true, false),
        ("Individual PDFs…", false, false),
        ("Markdown Files…", false, true),
    ] {
        press(&mut app, "Export");
        press(&mut app, item);
        let Some(Panel::Export {
            options, beside, ..
        }) = &app.panel
        else {
            panic!()
        };
        assert_eq!(
            (options.combined, options.markdown, *beside),
            (combined, markdown, false)
        );
        assert_eq!(
            options.pattern,
            if combined { "Combined" } else { "{filename}" }
        );
        assert_eq!(
            app.targets()
                .iter()
                .map(|s| s.path.clone())
                .collect::<Vec<_>>(),
            [1, 4].map(|i| app.library.entries[i].source.path.clone())
        );
        press(&mut app, "Cancel");
    }
    press(&mut app, "Export");
    press(&mut app, "Project Overview…");
    assert!(matches!(&app.panel, Some(Panel::Overview(_))));
    label(&mut app, "Text above title");
    label(&mut app, "Overview title");
    press(&mut app, "Project overview");
    run(&mut app, vec![Event::Text("New".into())]);
    press(&mut app, "Cancel");
    press(&mut app, "Discard Changes");
    assert!(!root.0.join(project::FILE).exists());
    app.action(&ctx, native::STUDIO_UPDATE);
    label(&mut app, "Changes apply to all 2 selected files.");
    assert!(app.panel.is_none());
    app.desk.properties = Some(false);
    press(&mut app, "Clear");
    assert!(app.selection.marked.is_empty());
    app.selection.marked.insert(4);
    app.action(&ctx, native::STUDIO_UPDATE);
    app.desk.sections = options::Sections::with_open(4);
    press(&mut app, "Edit entries…");
    let Some(Panel::Task(changes, panels::Task::Log)) = &app.panel else {
        panic!()
    };
    assert_eq!(app.edit_targets(changes).len(), 1);
    assert_eq!(
        app.edit_targets(changes)[0].path,
        app.library.entries[4].source.path
    );
    press(&mut app, "Add earlier revision");
    run(&mut app, vec![Event::Text("K-01".into())]);
    press(&mut app, "Apply");
    let Some(Panel::Properties(changes)) = &app.panel else {
        panic!()
    };
    assert_eq!(changes.history[0].revision, "K-01");
    press(&mut app, "Cancel");
}

#[test]
fn temporary_properties_keep_mixed_values_and_confirm_before_changing_files() {
    use egui::{Event, Pos2, vec2};
    let files = Folder::new("Temporary properties");
    let a = files.put("Møte A/Å.md", "# Start");
    let b = files.put("Møte B/Å.md", "# Start");
    for (entry, owner) in files.scan().entries.iter().zip(["Mia", "Aksel"]) {
        apply(
            &entry.source,
            &Changes {
                owner: Some(owner.into()),
                ..Default::default()
            },
        )
        .unwrap();
    }
    let original = [&a, &b].map(|p| fs::read(p).unwrap());
    let ctx = Context::default();
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.batch = Some(files.scan());
    app.panel = Some(Panel::Pick(false));
    let render = |app: &mut Studio, events| {
        ark_desktop::desktop::test_frame(
            &ctx,
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(1120., 990.))),
                events,
                ..Default::default()
            },
            |root| app.frame(root),
        )
    };
    let click = |app: &mut Studio, name: &str, dy: f32| {
        for _ in 0..4 {
            render(app, vec![]);
        }
        let frame = render(app, vec![]);
        let pos = frame
            .shapes
            .iter()
            .rev()
            .find_map(|item| {
                let egui::Shape::Text(t) = &item.shape else {
                    return None;
                };
                let rect = egui::Rect::from_min_size(t.pos, t.galley.size());
                (t.galley.text() == name && item.clip_rect.contains_rect(rect))
                    .then_some(rect.center() + vec2(0., dy))
            })
            .unwrap_or_else(|| panic!("Missing {name}"));
        for pressed in [true, false] {
            render(
                app,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
    };
    click(&mut app, "Properties", 0.);
    assert!(app.root.is_none() && matches!(app.panel, Some(Panel::Properties(_))));
    click(&mut app, "Document control", 0.);
    click(&mut app, "Clear", 0.);
    assert!(matches!(&app.panel,Some(Panel::Properties(c)) if c.owner.as_deref()==Some("")));
    render(
        &mut app,
        vec![egui::Event::Key {
            key: Key::Z,
            pressed: true,
            physical_key: None,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }],
    );
    assert!(!app.drafts.dirty());
    click(&mut app, "Hidden", 0.);
    click(&mut app, "Visible", 0.);
    click(&mut app, "Rows and labels…", 0.);
    assert!(matches!(
        app.panel,
        Some(Panel::Task(_, panels::Task::Table))
    ));
    click(&mut app, "Apply", 0.);
    click(&mut app, "Document control  •", 0.);
    click(&mut app, "Page layout", 0.);
    click(&mut app, "Edit…", 0.);
    click(&mut app, "Update filled positions only", 0.);
    click(&mut app, "Replace all positions", 0.);
    click(&mut app, "Apply", 0.);
    click(&mut app, "Find & replace…", 0.);
    click(&mut app, "Find", 24.);
    render(&mut app, vec![Event::Text("Start".into())]);
    click(&mut app, "Replace with", 24.);
    render(&mut app, vec![Event::Text("Slutt".into())]);
    click(&mut app, "Apply", 0.);
    click(&mut app, "Review Changes", 0.);
    let deadline = Instant::now() + Duration::from_secs(5);
    while app.job.is_some() {
        render(&mut app, vec![]);
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    let Some(Panel::Review { ready, changes, .. }) = &app.panel else {
        panic!()
    };
    assert_eq!(ready.len(), 2);
    assert!(
        changes.owner.is_none()
            && changes.footer.is_some()
            && changes.table == control::Table::Insert
    );
    for (source, owner) in ready.iter().zip(["Mia", "Aksel"]) {
        let result = changes.propose(source).unwrap().unwrap();
        assert!(result.text.contains(owner) && result.text.contains("# Slutt"));
    }
    click(&mut app, "Back", 0.);
    click(&mut app, "Change Files", 0.);
    click(&mut app, "Keep Editing", 0.);
    assert!(matches!(&app.panel,Some(Panel::Properties(c)) if c.replacement=="Slutt"));
    click(&mut app, "Change Files", 0.);
    click(&mut app, "Discard Changes", 0.);
    assert!(matches!(app.panel, Some(Panel::Pick(false))));
    assert_eq!(app.batch.as_ref().unwrap().entries.len(), 2);
    assert_eq!(original, [a, b].map(|p| fs::read(p).unwrap()));
}

#[test]
fn matching_measurements_preserves_writer_adjustments() {
    let root = Folder::new("Sidefylling");
    root.put("Åpen.md", "<!-- linje:document\n{\"layout\":{\"pagination_balance\":1,\"disable_fine_tuning\":true,\"fine_tuning_strength\":1,\"heading1_break\":\"prefer\",\"body_tracking\":-8,\"heading_tracking\":50}}\n-->\n\n# Hei");
    let changes = Changes {
        measures: Some(ark_desktop::document::PageLayout {
            body_size: Some(16.),
            ..Default::default()
        }),
        ..Default::default()
    };
    let proposal = changes
        .propose(&root.scan().entries[0].source)
        .unwrap()
        .unwrap();
    let layout = Document::from_markdown(&proposal.text).settings.layout;
    assert_eq!(layout.body_size, Some(16.));
    assert!(layout.disable_fine_tuning);
    assert_eq!(layout.fine_tuning_strength, 1);
    assert_eq!(
        layout.heading1_break,
        ark_desktop::document::Heading1Break::Prefer
    );
    assert_eq!(
        (
            layout.pagination_balance,
            layout.body_tracking,
            layout.heading_tracking
        ),
        (1, -8, 50)
    );
}
