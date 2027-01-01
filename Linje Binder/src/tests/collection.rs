use super::*;

#[test]
fn library_and_deadlines_preserve_regular_files() {
    let root = Folder::new("library");
    let doc = root.put("Drift/Øvelse.MD", "# Ærlig tittel\n\nTilgjengelig for alle");
    root.put(".hidden/no.md", "hidden");
    root.put("Demo.app/Resources/input.md", "x");
    root.put("dummy.solve", "2+2");
    root.put("Øvelse.MD.bak", "x");
    root.put("unreadable.md", "x\0y");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&root.0, root.0.join("loop")).unwrap();
    let library = root.scan();
    assert_eq!(library.entries.len(), 1);
    assert_eq!(library.errors.len(), 1);
    let e = &library.entries[0];
    assert!(e.matches("øvelse tilgjengelig"));
    assert!(e.matches("ærlig drift"));
    assert!(!e.due("2027-01-01"));
    assert_eq!(e.source.path, doc);
    assert!(Library::scan(&root.0, |_| false).is_err());
    assert!(library::valid_date("2028-02-29"));
    for bad in [
        "2027-02-29",
        "2027-06-31",
        "2027-12-00",
        "2222-00-01",
        "2ø7-04-01",
    ] {
        assert!(!library::valid_date(bad))
    }
}

#[test]
fn diagnostics_follow_the_chapter_and_book_preview() {
    let ctx = Context::default();
    let root = Folder::new("preview warnings");
    let path = root.put("Åpen.md", "# Test\n\nTekst[^missing]");
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.library = root.scan();
    app.root = Some(root.0.clone());
    app.filter();
    app.selection.current = Some(0);
    app.layout_at = Instant::now();
    draw_workspace(&ctx, &mut app, vec![]);
    let preview = app.preview.as_ref().unwrap().as_ref().unwrap();
    let chapter = preview.issues.first().unwrap().clone();
    click_label(&ctx, &mut app, "1 warning", 0.);
    assert!(app.warnings.open);
    let mut book = Preview::load_entry(app.selected().unwrap(), &app.date).unwrap();
    book.issues = ["Åpen.md · Book warning".to_owned()].into();
    app.book_preview = Some(Ok(book));
    let output = draw_workspace(&ctx, &mut app, vec![]);
    let visible = |text: &str| {
        output
            .shapes
            .iter()
            .any(|shape| matches!(&shape.shape,egui::Shape::Text(t) if t.galley.text()==text))
    };
    assert!(visible("Preview Warnings") && visible("Åpen.md · Book warning") && !visible(&chapter));
    app.book_preview = None;
    app.action(&ctx, Action::Diagnostics);
    assert!(!app.warnings.open);
    click_label(&ctx, &mut app, &chapter, 0.);
    assert!(app.warnings.open);
    assert_eq!(
        std::fs::read_to_string(path).unwrap(),
        "# Test\n\nTekst[^missing]"
    );
}

#[test]
fn layout_search_shortcuts_and_modal_states() {
    let ctx = Context::default();
    let root = Folder::new("ui");
    root.put("Første.md", "# Åpen sak\n\nFirst");
    root.put("Other.md", "# Another");
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.library = root.scan();
    app.root = Some(root.0.clone());
    app.filter();
    let frame = |app: &mut Studio, events: Vec<egui::Event>| {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(690., 460.),
            )),
            events,
            ..Default::default()
        };
        let output = ark_desktop::desktop::test_frame(&ctx, raw, |root| app.frame(root));
        assert!(!output.shapes.is_empty());
    };
    frame(&mut app, vec![]);
    app.action(&ctx, Action::Find);
    frame(&mut app, vec![]);
    frame(&mut app, vec![egui::Event::Paste("ÅPEN".into())]);
    assert_eq!(app.visible, [0]);
    app.search.query.clear();
    app.filter();
    app.selection.marked.insert(0);
    app.step(true);
    assert_eq!(app.targets()[0].path, app.library.entries[0].source.path);
    app.search.query = "other".into();
    app.filter();
    assert!(app.selection.marked.is_empty());
    assert_eq!(app.targets()[0].path, app.library.entries[1].source.path);
    for dark in [true, false] {
        chrome::install(&ctx, dark);
        ctx.set_pixels_per_point(if dark { 1.5 } else { 1. });
        app.layout_at = Instant::now();
        frame(&mut app, vec![]);
        assert!(matches!(app.preview, Some(Ok(_))));
        use options::ProjectTab::*;
        for tab in [Details, Layout, Margins, Labels, Status, Terms, Book] {
            let data = project::Project::open(&root.0).unwrap();
            app.panel = Some(Panel::Project(Box::new(panels::ProjectEditor::new(
                data, tab,
            ))));
            frame(&mut app, vec![]);
            frame(&mut app, vec![]);
            app.panel = None;
            app.drafts.finish(&mut app.notice);
        }
        for action in [
            Action::New,
            native::STUDIO_UPDATE,
            native::STUDIO_EXPORT_SELECTION,
            native::STUDIO_PUBLISH,
            Action::BatchUpdate,
            Action::BatchExport,
            Action::Preferences,
            Action::Help,
            Action::About,
        ] {
            app.action(&ctx, action);
            frame(&mut app, vec![]);
            frame(&mut app, vec![]);
            if action == native::STUDIO_UPDATE {
                assert_eq!(app.desk.properties, Some(true));
                assert!(!app.busy());
            } else {
                assert!(app.busy());
            }
            app.panel = None;
            app.drafts.finish(&mut app.notice);
        }
    }
}

#[test]
fn demo_and_markdown_register_are_portable() {
    let temp = Folder::new("examples");
    let dir = library::examples(&temp.0).unwrap();
    assert!(library::examples(&temp.0).is_err());
    let docs = Library::scan(&dir, |_| true).unwrap();
    let register = publish::register(docs.entries.iter());
    assert!(register.contains("Team onboarding.md | People team | 1.3 | Draft"));
    assert_eq!(register.lines().filter(|s| s.starts_with('|')).count(), 6);
    let workshop = &docs.entries[2];
    assert_eq!(workshop.status(), "Approved");
}

#[test]
fn new_in_linje_starts_in_the_open_folder_and_respects_the_chosen_location() {
    let parent = Folder::new("New in Linje Writer");
    let folder = parent.0.join("Åpent prosjekt");
    fs::create_dir(&folder).unwrap();
    let ctx = Context::default();
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let wait = |app: &mut Studio| {
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.job.is_some() {
            app.poll(&ctx);
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(3));
        }
    };
    app.open(&ctx, folder.clone());
    wait(&mut app);
    let root = folder.canonicalize().unwrap();
    assert!(app.library.project.is_none());
    assert!(
        app.create_markdown(&ctx, |dir, title| {
            assert_eq!(dir, root);
            assert_eq!(title, "Untitled.md");
            None
        })
        .is_none()
    );
    assert!(app.job.is_none() && fs::read_dir(&root).unwrap().next().is_none());

    let first = app
        .create_markdown(&ctx, |dir, _| Some(dir.join("Første utkast")))
        .unwrap();
    assert_eq!(first, root.join("Første utkast.md"));
    wait(&mut app);
    assert_eq!(
        app.selected().unwrap().source.path,
        first.canonicalize().unwrap()
    );
    assert!(!root.join(project::FILE).exists());

    let mut settings = project::Project::open(&root).unwrap();
    settings.rules.style = Some(DocumentStyle::Technical);
    settings.save().unwrap();
    app.refresh(&ctx);
    wait(&mut app);
    let outside = parent.0.join("Separate.md");
    app.create_markdown(&ctx, |dir, _| {
        assert_eq!(dir, root);
        Some(outside.clone())
    })
    .unwrap();
    let outside = Document::load(outside).unwrap();
    assert_eq!(outside.text, "# Separate\n\n");
    assert_eq!(outside.settings.style_id(), DocumentStyle::Contemporary);
    assert_eq!(
        Document::load(first).unwrap().settings.style_id(),
        DocumentStyle::Contemporary
    );
    assert!(app.job.is_none());
    let sub = root.join("Kapittel");
    fs::create_dir(&sub).unwrap();
    let next = app
        .create_markdown(&ctx, |dir, _| {
            assert_eq!(dir, root);
            Some(sub.join("Andre.md"))
        })
        .unwrap();
    wait(&mut app);
    assert_eq!(
        app.selected().unwrap().source.path,
        next.canonicalize().unwrap()
    );
    assert_eq!(
        Document::load(next).unwrap().settings.style_id(),
        DocumentStyle::Technical
    );
}

#[test]
fn folder_worker_and_keyboard_navigation_refresh_the_right_preview() {
    let temp = Folder::new("worker");
    let path = temp.put("1.md", "# First");
    temp.put("2.md", "# Second");
    let ctx = Context::default();
    let mut app = Studio::new(
        &ctx,
        Some("unused.png".into()),
        VecDeque::from([temp.0.clone()]),
    );
    let frame = |app: &mut Studio, events| {
        let _ = ark_desktop::desktop::test_frame(
            &ctx,
            egui::RawInput {
                events,
                ..Default::default()
            },
            |root| app.frame(root),
        );
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    while app.library.entries.is_empty() {
        frame(&mut app, vec![]);
        std::thread::sleep(Duration::from_millis(5));
        assert!(Instant::now() < deadline, "{}", app.notice);
    }
    assert!(app.active_view() == ui::View::Dashboard);
    click_label(&ctx, &mut app, "Document", 0.);
    assert!(app.active_view() == ui::View::Document);
    while app.preview.is_none() {
        frame(&mut app, vec![]);
        std::thread::sleep(Duration::from_millis(5));
        assert!(Instant::now() < deadline, "{}", app.notice);
    }
    let key = |modifiers| egui::Event::Key {
        key: Key::ArrowDown,
        pressed: true,
        repeat: false,
        physical_key: None,
        modifiers,
    };
    frame(&mut app, vec![key(Modifiers::CTRL | Modifiers::ALT)]);
    assert_eq!(app.selection.current, Some(0));
    frame(&mut app, vec![key(Modifiers::NONE)]);
    assert_eq!(app.selection.current, Some(1));
    assert!(app.preview.is_none());
    app.layout_at = Instant::now();
    frame(&mut app, vec![]);
    let pdf = app
        .preview
        .as_ref()
        .unwrap()
        .as_ref()
        .unwrap()
        .paper
        .pdf()
        .unwrap();
    assert!(native::pdf_page_text(&pdf, 0).contains("Second"));
    app.step(false);
    fs::write(path, "External edit").unwrap();
    app.was_focused = false;
    while app.job.is_some() || !app.library.entries[0].matches("external edit") {
        frame(&mut app, vec![]);
        std::thread::sleep(Duration::from_millis(5));
        assert!(Instant::now() < deadline);
    }
    assert_eq!(app.selection.current, Some(0));
    // A late Linje Writer autosave arrives after Binder has already regained focus.
    app.selection.marked.insert(0);
    app.view.zoom = ark_desktop::toolbar::Zoom::Fixed(1.4);
    let mut doc = Document::load(app.selected().unwrap().source.path.clone()).unwrap();
    doc.text = "# Saved after focus".into();
    doc.save(doc.path.clone().unwrap()).unwrap();
    while app.job.is_some() || !app.library.entries[0].matches("saved after focus") {
        frame(&mut app, vec![]);
        std::thread::sleep(Duration::from_millis(10));
        assert!(Instant::now() < deadline);
    }
    assert_eq!(app.selection.current, Some(0));
    assert!(app.selection.marked.contains(&0));
    assert_eq!(app.view.zoom, ark_desktop::toolbar::Zoom::Fixed(1.4));
    assert!(!app.sync.reset_preview);
}

#[test]
#[ignore = "measure a local folder in release mode"]
fn library_performance() {
    let temp = Folder::new("performance");
    let text = include_str!("../../examples/01 - Document control.md").repeat(5);
    for i in 0..1000 {
        temp.put(&format!("{}/Document {i}.md", i / 100), &text);
    }
    let start = Instant::now();
    let library = temp.scan();
    let indexed = start.elapsed();
    let search = Instant::now();
    let n = library
        .entries
        .iter()
        .filter(|e| e.matches("document release review"))
        .count();
    assert_eq!(n, 1000);
    let searched = search.elapsed();
    let ctx = Context::default();
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.root = Some(temp.0.clone());
    app.library = library;
    app.selection.collective = true;
    app.filter();
    let draw = |app: &mut Studio| {
        ark_desktop::desktop::test_frame(
            &ctx,
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1200., 800.),
                )),
                ..Default::default()
            },
            |root| app.workspace(root),
        )
    };
    draw(&mut app);
    let start = Instant::now();
    for _ in 0..20 {
        draw(&mut app);
    }
    let frame = start.elapsed() / 20;
    for (view, label) in [
        (ui::View::Dashboard, "dashboard"),
        (ui::View::Gallery, "gallery"),
    ] {
        app.switch_view(view);
        let start = Instant::now();
        draw(&mut app);
        let initial = start.elapsed();
        let start = Instant::now();
        for _ in 0..20 {
            draw(&mut app);
        }
        println!(
            "1000 documents · {label} first frame {initial:?} · subsequent frame {:?}",
            start.elapsed() / 20
        );
    }
    app.switch_view(ui::View::Document);
    app.start_search();
    app.search.query = "document".into();
    let start = Instant::now();
    app.rebuild_search();
    assert_eq!(app.visible.len(), 1000);
    println!(
        "1000 documents · index {indexed:?} · filter {searched:?} · preview frame {frame:?} · full text search {:?}",
        start.elapsed()
    );
    let start = Instant::now();
    app.queue_search(&ctx);
    let dispatch = start.elapsed();
    while !app.poll_search() {
        assert!(start.elapsed().as_secs() < 30);
        std::thread::yield_now();
    }
    assert_eq!(app.visible.len(), 1000);
    println!(
        "Search dispatch {dispatch:?} · complete {:?}",
        start.elapsed()
    );
}

#[test]
fn dates_are_validated_and_sorted() {
    for value in [
        "17.2.2028",
        "17-02-2028",
        "17/2/2028",
        "2028-02-17",
        " 2028.2.17 ",
    ] {
        assert_eq!(library::date(value).as_deref(), Some("2028-02-17"));
    }
    assert_eq!(library::date("1/2/2028").unwrap(), "2028-01-02");
    assert_eq!(library::date("29/02/2028").unwrap(), "2028-02-29");
    for value in [
        "2/31/2028",
        "29/2/2027",
        "31.4.2027",
        "1/2-2027",
        "2027-01-001",
        "0.4.2027",
        "1.1.27",
        "01.01.0000",
    ] {
        assert_eq!(library::date(value), None, "{value}");
    }
}

#[test]
fn document_and_search_controls_distinguish_identical_titles() {
    use egui::accesskit::{Action, ActionRequest, Role, Toggled, TreeId, TreeUpdate};
    let root = Folder::new("Accessible rows");
    root.put("A/Plan.md", "# Plan\n\nBåt");
    root.put("B/Plan.md", "# Plan\n\nBåt og båt");
    let lost = root.put("Lost.md", "# Lost");
    let before = root.scan();
    fs::remove_file(lost).unwrap();
    let ctx = Context::default();
    ctx.enable_accesskit();
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.root = Some(root.0.clone());
    app.library = root.scan();
    app.library.compare(&before, &BTreeSet::new(), &[0, 1, 2]);
    app.filter();
    let draw = |app: &mut Studio, events| {
        draw_workspace(&ctx, app, events)
            .platform_output
            .accesskit_update
            .unwrap()
    };
    let control = |tree: &TreeUpdate, role, label: &str, state| {
        let (id, node) = tree
            .nodes
            .iter()
            .find(|(_, n)| n.role() == role && n.label() == Some(label))
            .unwrap_or_else(|| panic!("Missing {role:?} {label}"));
        assert_eq!(node.toggled(), Some(state));
        *id
    };
    let request = |target_node, action| {
        egui::Event::AccessKitActionRequest(ActionRequest {
            target_node,
            action,
            target_tree: TreeId::ROOT,
            data: None,
        })
    };
    let names =
        ["A", "B"].map(|folder| format!("Plan · {}", Path::new(folder).join("Plan.md").display()));
    let [first, second] = &names;
    let hint = tr(
        "Include in edits and exports",
        "Ta med i redigering og eksport",
    );
    let mark = format!("{hint} · {second}");
    let tree = draw(&mut app, vec![]);
    let status = app.library.entries[0].status();
    control(
        &tree,
        Role::Button,
        &format!("{first} · {status}"),
        Toggled::True,
    );
    control(
        &tree,
        Role::Button,
        &format!("{second} · {status}"),
        Toggled::False,
    );
    let check = control(&tree, Role::CheckBox, &mark, Toggled::False);
    let warning = tr("⚠ Missing · Lost.md", "⚠ Mangler · Lost.md");
    assert!(tree.nodes.iter().any(|(_, node)| {
        node.role() == Role::CheckBox
            && tree.nodes.iter().any(|(id, label)| {
                node.labelled_by().contains(id) && label.value() == Some(warning)
            })
    }));
    let tree = draw(&mut app, vec![request(check, Action::Click)]);
    control(&tree, Role::CheckBox, &mark, Toggled::True);
    assert_eq!(app.selection.marked, BTreeSet::from([1]));
    assert_eq!(app.selection.current, Some(0));

    app.start_search();
    app.search.query = "båt".into();
    app.rebuild_search();
    let tree = draw(&mut app, vec![]);
    let one = format!("{first} · {}", tr("1 match", "1 treff"));
    let two = format!("{second} · {}", tr("2 matches", "2 treff"));
    control(&tree, Role::Button, &one, Toggled::True);
    let row = control(&tree, Role::Button, &two, Toggled::False);
    assert_eq!(draw(&mut app, vec![request(row, Action::Focus)]).focus, row);
    draw(&mut app, vec![request(row, Action::Click)]);
    assert_eq!(app.selection.current, Some(1));
    control(&draw(&mut app, vec![]), Role::Button, &two, Toggled::True);
}

#[test]
fn sidebar_drag_double_click_and_approval_target_the_intended_row() {
    use egui::{Event, Pos2};
    let root = Folder::new("Sidebar gestures");
    root.put("01.md", "# First title");
    root.put("02.md", "# Second title");
    let original = "<!-- linje:document\n{\"studio\":{\"status\":\"Approved\",\"approval_date\":\"2026-12-01\"}}\n-->\n\n# Third title";
    let path = root.put("03.md", original);
    let ctx = Context::default();
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.root = Some(root.0.clone());
    app.library = root.scan();
    app.filter();
    app.selection.marked.insert(1);
    let frame = |app: &mut Studio, events| {
        ark_desktop::desktop::test_frame(
            &ctx,
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    Pos2::ZERO,
                    egui::vec2(1220., 830.),
                )),
                events,
                ..Default::default()
            },
            |root| app.frame(root),
        )
    };
    let pos = |app: &mut Studio, name: &str| {
        for _ in 0..3 {
            frame(app, vec![]);
        }
        frame(app, vec![])
            .shapes
            .iter()
            .filter_map(|item| {
                let egui::Shape::Text(t) = &item.shape else {
                    return None;
                };
                (t.galley.text() == name)
                    .then(|| egui::Rect::from_min_size(t.pos, t.galley.size()).center())
            })
            .max_by(|a, b| a.y.total_cmp(&b.y))
            .unwrap_or_else(|| panic!("Missing {name}"))
    };
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let click = |app: &mut Studio, p| {
        frame(app, vec![Event::PointerMoved(p), button(p, true)]);
        frame(app, vec![button(p, false)]);
    };
    let from = pos(&mut app, "Third title");
    let to = pos(&mut app, "First title");
    frame(
        &mut app,
        vec![Event::PointerMoved(from), button(from, true)],
    );
    frame(&mut app, vec![Event::PointerMoved(to)]);
    frame(&mut app, vec![button(to, false)]);
    assert_eq!(app.visible, [2, 0, 1], "{}", app.notice);
    assert_eq!(app.selection.marked, BTreeSet::from([1]));
    let title = pos(&mut app, "First title");
    click(&mut app, title);
    click(&mut app, title);
    let Some(Panel::Properties(c)) = &app.panel else {
        panic!("Expected current file properties")
    };
    assert_eq!(app.edit_targets(c)[0].relative, Path::new("01.md"));
    assert_eq!(app.edit_targets(c).len(), 1);
    app.panel = None;
    let status = pos(&mut app, "Needs approval");
    click(&mut app, status);
    let Some(Panel::Properties(c)) = &app.panel else {
        panic!("Expected approval settings")
    };
    assert_eq!(app.edit_targets(c)[0].path, path);
    assert!(c.status == Some(Stage::Approved) && c.validate().is_err());
    assert_eq!(fs::read_to_string(path).unwrap(), original);
}

fn draw_workspace(ctx: &Context, app: &mut Studio, events: Vec<egui::Event>) -> egui::FullOutput {
    draw_workspace_at_height(ctx, app, events, 820.)
}

fn draw_workspace_at_height(
    ctx: &Context,
    app: &mut Studio,
    events: Vec<egui::Event>,
    height: f32,
) -> egui::FullOutput {
    use egui::Pos2;
    ark_desktop::desktop::test_frame(
        ctx,
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                Pos2::ZERO,
                egui::vec2(1190., height),
            )),
            events,
            ..Default::default()
        },
        |root| app.frame(root),
    )
}
fn click_label(ctx: &Context, app: &mut Studio, name: &str, offset: f32) {
    click_label_during(ctx, app, name, offset, |_| {});
}
fn click_label_during(
    ctx: &Context,
    app: &mut Studio,
    name: &str,
    offset: f32,
    mut between: impl FnMut(&mut Studio),
) {
    use egui::Event;
    let run = |app: &mut Studio, events| draw_workspace(ctx, app, events);
    for _ in 0..3 {
        run(app, vec![]);
    }
    let frame = run(app, vec![]);
    let pos = frame
        .shapes
        .iter()
        .rev()
        .find_map(|shape| {
            let egui::Shape::Text(t) = &shape.shape else {
                return None;
            };
            (name == t.galley.text() && (name != "Document owner" || t.pos.x > 875.))
                .then(|| t.pos + t.galley.size() * 0.5 + egui::vec2(0., offset))
        })
        .unwrap_or_else(|| panic!("Missing {name}"));
    for pressed in [true, false] {
        if !pressed {
            between(app);
        }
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
}

#[test]
fn status_warning_opens_review_and_only_confirm_removes_the_missing_document() {
    for fixed in [false, true] {
        let root = Folder::new("Accept missing");
        let name = "Kapittel ø.md";
        let removed = root.put(name, "# Earlier");
        let keep = root.put("Intro.md", "# Intro");
        let mut project = project::Project::open(&root.0).unwrap();
        project.rules.reading_order = vec![name.into(), "Intro.md".into()];
        let category = project.rules.categories.create("", "Book").unwrap();
        for key in &project.rules.reading_order {
            project
                .rules
                .categories
                .documents
                .insert(key.clone(), category.clone());
        }
        if fixed {
            project.rules.document_list = Some(crate::membership::DocumentList::new(
                project.rules.reading_order.clone(),
            ));
        }
        project.save().unwrap();
        let original = fs::read(&project.path).unwrap();
        let ctx = Context::default();
        let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
        chrome::install(&ctx, fixed);
        app.root = Some(root.0.clone());
        app.library = root.scan();
        app.desk.navigation = false;
        app.filter();
        app.mark_visible();
        fs::remove_file(&removed).unwrap();
        let refresh = |app: &mut Studio| {
            let deadline = Instant::now() + Duration::from_secs(5);
            while app.job.is_some() {
                app.poll(&ctx);
                assert!(Instant::now() < deadline);
                std::thread::yield_now();
            }
        };
        app.refresh(&ctx);
        refresh(&mut app);
        let warning = format!("Missing · {name}");
        let output = draw_workspace(&ctx, &mut app, vec![]);
        assert!(
            output
                .shapes
                .iter()
                .any(|s| matches!(&s.shape,egui::Shape::Text(t)
            if t.galley.text()==warning && t.pos.x<40. && t.pos.y>770.
            && t.galley.job.sections[0].format.color==ctx.global_style().visuals.error_fg_color))
        );
        let click = |app: &mut Studio, label: &str| click_label(&ctx, app, label, 0.);
        // A preview can finish between pressing the warning and releasing it.
        app.preview = None;
        app.layout_at = Instant::now() + Duration::from_secs(60);
        click_label_during(&ctx, &mut app, &warning, 0., |app| {
            assert!(app.preview.is_none());
            app.preview = Some(Ok(
                Preview::load_entry(app.selected().unwrap(), &app.date).unwrap()
            ));
        });
        assert!(matches!(app.panel, Some(Panel::Documents(_))));
        click(&mut app, "Remove from project");
        click(&mut app, "Back");
        assert_eq!(app.checked_paths().count(), 2);
        assert_eq!(fs::read(&project.path).unwrap(), original);
        click(&mut app, "Remove from project");
        click(&mut app, "Confirm");
        refresh(&mut app);
        assert!(app.panel.is_none());
        assert!(app.inventory_warning().is_none());
        assert_eq!(
            app.checked_paths().collect::<Vec<_>>(),
            std::slice::from_ref(&keep)
        );
        assert_eq!(fs::read_to_string(keep).unwrap(), "# Intro");
        let saved = project::Project::open(&root.0).unwrap();
        assert_eq!(saved.rules.reading_order, ["Intro.md"]);
        assert_eq!(saved.rules.categories.documents.len(), 1);
        assert_eq!(saved.rules.categories.documents["Intro.md"], category);
        assert_eq!(saved.rules.document_list.is_some(), fixed);
        root.put(name, "# Returned");
        app.refresh(&ctx);
        refresh(&mut app);
        assert_eq!(app.library.entries.len(), if fixed { 1 } else { 2 });
        assert!(app.inventory_warning().is_none());
    }
}

#[test]
fn continuous_preview_preserves_selection_zoom_and_drafts() {
    let root = Folder::new("Continuous preview");
    let first = root.put("Safety/A.md", "# First");
    root.put("Safety/B.md", "# Second");
    root.put("Third.md", "# Hidden");
    let ctx = Context::default();
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.library = root.scan();
    app.root = Some(root.0.clone());
    app.folder = Some("Safety".into());
    app.order = Sort::Title;
    app.filter();
    assert_eq!(app.visible.len(), 2);
    app.selection.marked.extend(&app.visible);
    app.layout_at = Instant::now();
    app.view.zoom = ark_desktop::toolbar::Zoom::Fixed(1.2);
    let visible = app.visible.clone();
    let checked = app.selection.marked.clone();
    let current = app.selection.current;
    // Only visible headings are painted. Check their full order with enough
    // height for both platforms' fonts, then exercise a scrolled inspector.
    for _ in 0..4 {
        let output = draw_workspace_at_height(&ctx, &mut app, vec![], 1120.);
        let labels = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(t) => Some(t.galley.text()),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert!(!labels.contains(&"Preview") && !labels.contains(&"Overview"));
        assert_eq!(labels.iter().filter(|&&s| s == "Documents").count(), 2);
        let sections = [
            "Page layout",
            "Document style",
            "Paper size",
            "Document structure",
            "Number headings",
            "Header",
            "Footer",
            "Document control",
            "Change log",
            "Language & dates",
            "Tags",
        ];
        assert_eq!(
            labels
                .iter()
                .copied()
                .filter(|s| sections.contains(s))
                .collect::<Vec<_>>(),
            sections
        );
    }
    let compact = |app: &mut Studio, events| draw_workspace_at_height(&ctx, app, events, 600.);
    let before = compact(&mut app, vec![]);
    let heading = |frame: &egui::FullOutput, label: &str| {
        frame.shapes.iter().find_map(|shape| {
            let egui::Shape::Text(text) = &shape.shape else {
                return None;
            };
            let center = text.pos + text.galley.size() * 0.5;
            (text.galley.text() == label && shape.clip_rect.contains(center)).then_some(center)
        })
    };
    let pointer = heading(&before, "Paper size").unwrap();
    assert!(heading(&before, "Tags").is_none());
    compact(
        &mut app,
        vec![
            egui::Event::PointerMoved(pointer),
            egui::Event::MouseWheel {
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0., -700.),
                modifiers: Modifiers::NONE,
            },
        ],
    );
    for _ in 0..24 {
        compact(&mut app, vec![]);
    }
    let after = compact(&mut app, vec![]);
    assert!(heading(&after, "Tags").is_some());
    assert!(matches!(app.preview, Some(Ok(_))));
    assert_eq!(app.view.zoom, ark_desktop::toolbar::Zoom::Fixed(1.2));
    assert_eq!(app.visible, visible);
    assert_eq!(app.selection.current, current);
    assert!(app.order == Sort::Title && app.folder.as_deref() == Some(Path::new("Safety")));
    app.panel = Some(Panel::Properties(Box::new(Changes {
        owner: Some("Anna".into()),
        ..Default::default()
    })));
    for key in [Key::Num1, Key::Num2] {
        draw_workspace(
            &ctx,
            &mut app,
            vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::COMMAND,
            }],
        );
        assert!(matches!(app.preview, Some(Ok(_))));
        assert!(
            matches!(&app.panel,Some(Panel::Properties(c)) if c.owner.as_deref()==Some("Anna"))
        );
        assert_eq!(app.selection.marked, checked);
    }
    assert_eq!(fs::read_to_string(first).unwrap(), "# First");
}

#[test]
fn documents_reveals_a_document_chosen_below_the_first_screen() {
    let root = Folder::new("Long register");
    for i in 1..=60 {
        root.put(&format!("{i:02}.md"), &format!("# Note {i:02}"));
    }
    let ctx = Context::default();
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.library = root.scan();
    app.root = Some(root.0.clone());
    app.desk.navigation = true;
    app.filter();
    app.select(Some(58));
    click_label(&ctx, &mut app, "Note 58", 0.);
    assert_eq!(app.selection.current, Some(57));
}

#[test]
fn search_results_replace_and_cancel_leave_the_files_and_selection_intact() {
    use egui::Event;
    let ctx = Context::default();
    let root = Folder::new("Search interaction");
    let a = root.put("A.md", "# Alpha\n\nBåt og båt");
    let b = root.put("B.md", "# Beta\n\nBåt");
    let data = Folder::new("search and replace draft");
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.drafts = drafts::Session::open(Some(&data.0), &mut app.notice);
    app.root = Some(root.0.clone());
    app.library = root.scan();
    app.filter();
    app.selection.marked.insert(1);
    let run = |app: &mut Studio, events| draw_workspace(&ctx, app, events);
    let click = |app: &mut Studio, name: &str, offset: f32| click_label(&ctx, app, name, offset);

    run(&mut app, vec![]);
    app.action(&ctx, Action::Find);
    run(&mut app, vec![]);
    run(&mut app, vec![Event::Text("båt".into())]);
    assert_eq!(app.visible, [0, 1]);
    click(&mut app, "Beta", 0.);
    assert_eq!(app.selection.current, Some(1));
    app.select_visible(0);
    assert!(app.selection.current == Some(0));
    app.step(true);
    assert_eq!(app.selection.current, Some(0));
    click(&mut app, "Current", 0.);
    assert_eq!(app.visible, [0]);
    click(&mut app, "Selected (1)", 0.);
    assert_eq!(app.visible, [1]);
    click(&mut app, "Replace…", 0.);
    click(&mut app, "Replace with", 24.);
    run(&mut app, vec![Event::Text("Skip".into())]);
    click(&mut app, "Review Changes", 0.);
    let deadline = Instant::now() + Duration::from_secs(5);
    while app.job.is_some() {
        run(&mut app, vec![]);
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    let Some(Panel::Review { ready, .. }) = &app.panel else {
        panic!("Missing review")
    };
    assert_eq!(ready.len(), 1);
    assert_eq!(ready[0].path, b);
    click(&mut app, "Back", 0.);
    assert!(
        matches!(&app.panel,Some(Panel::Task(c,panels::Task::Search)) if c.replacement=="Skip")
    );
    click(&mut app, "Cancel", 0.);
    click(&mut app, "Discard Changes", 0.);
    assert!(!app.drafts.dirty() && app.panel.is_none());
    click(&mut app, "Back to list", 0.);
    assert_eq!(app.selection.current, Some(0));
    click(&mut app, "Search text and documents", 0.);
    click(&mut app, "Current", 0.);
    assert!(app.search.open && app.search.query.is_empty());
    click(&mut app, "Properties", 0.);
    assert!(!app.search.open);
    assert_eq!(app.selection.marked, BTreeSet::from([1]));
    assert_eq!(fs::read_to_string(a).unwrap(), "# Alpha\n\nBåt og båt");
    assert_eq!(fs::read_to_string(b).unwrap(), "# Beta\n\nBåt");
}

fn close_with_changes(
    ctx: &Context,
    app: &mut Studio,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let mut input = egui::RawInput {
        events,
        ..Default::default()
    };
    let info = input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap();
    info.events.push(egui::ViewportEvent::Close);
    let out = ark_desktop::desktop::test_frame(ctx, input, |root| app.frame(root));
    assert!(
        out.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .contains(&egui::ViewportCommand::CancelClose)
    );
    assert!(app.drafts.prompt == Some(drafts::Prompt::Quit) && !app.window.closing);
    out
}

fn text_top(frame: &egui::FullOutput, label: &str) -> Option<f32> {
    frame.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Text(t) if t.galley.text().starts_with(label) => Some(t.pos.y),
        _ => None,
    })
}

#[test]
fn export_dialog_separates_external_image_permission_from_its_warning() {
    let ctx = Context::default();
    let root = Folder::new("Image warning");
    root.put(
        "Images.md",
        "# Test\n\n![example](https://example.org/picture.png)",
    );
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.library = root.scan();
    app.root = Some(root.0.clone());
    app.filter();
    app.action(&ctx, native::STUDIO_EXPORT_SELECTION);
    draw_workspace(&ctx, &mut app, vec![]);
    let shown = draw_workspace(&ctx, &mut app, vec![]);
    let warning = text_top(&shown, "External images blocked").unwrap();
    assert!(text_top(&shown, "Load External Images").unwrap() < warning - 100.);
    assert!((text_top(&shown, "Cancel").unwrap() - warning).abs() < 6.);
    assert!(!app.images.loading());
}

#[test]
fn folder_dialog_keeps_failed_draft_and_retry_in_the_footer() {
    let ctx = Context::default();
    let data = Folder::new("Form footer retry");
    let blocked = data.put("Unavailable", "Not a directory");
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.drafts = drafts::Session::open(Some(&blocked), &mut app.notice);
    app.panel = Some(Panel::NewFolder(String::new(), String::new()));
    click_label(&ctx, &mut app, "Folder name", 0.);
    let focused = ctx.memory(|m| m.focused()).unwrap();
    let before = draw_workspace(&ctx, &mut app, vec![]);
    let footer = text_top(&before, "Choose Location").unwrap();
    draw_workspace(&ctx, &mut app, vec![egui::Event::Text("Åpen".into())]);
    let failed = draw_workspace(&ctx, &mut app, vec![]);
    assert_eq!(ctx.memory(|m| m.focused()), Some(focused));
    assert_eq!(text_top(&failed, "Choose Location"), Some(footer));
    for label in ["Draft not saved", "Retry"] {
        assert!((text_top(&failed, label).unwrap() - footer).abs() < 6.);
    }
    fs::remove_file(&blocked).unwrap();
    fs::create_dir(&blocked).unwrap();
    click_label(&ctx, &mut app, "Retry", 0.);
    let saved = draw_workspace(&ctx, &mut app, vec![]);
    assert_eq!(text_top(&saved, "Choose Location"), Some(footer));
    assert!(text_top(&saved, "Draft not saved").is_none());
    assert!(text_top(&saved, "Retry").is_none());
    drop(app);
    let recovered = drafts::Session::open(Some(&blocked), &mut String::new());
    assert!(recovered.prompt == Some(drafts::Prompt::Resume));
}

#[test]
fn quitting_includes_the_first_keystrokes_received_with_the_close_request() {
    let ctx = Context::default();
    let data = Folder::new("First edit");
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.drafts = drafts::Session::open(Some(&data.0), &mut app.notice);
    app.panel = Some(Panel::NewFolder(String::new(), String::new()));
    click_label(&ctx, &mut app, "Folder name", 0.);
    assert!(!app.has_form_changes());
    close_with_changes(&ctx, &mut app, vec![egui::Event::Text("Åpen mappe".into())]);
    click_label(&ctx, &mut app, "Keep Editing", 0.);
    assert!(matches!(&app.panel, Some(Panel::NewFolder(name, _)) if name == "Åpen mappe"));
    assert!(app.has_form_changes() && !app.window.closing);
}

#[test]
fn quitting_can_keep_editing_or_discard_only_the_local_form() {
    let ctx = Context::default();
    let root = Folder::new("Exit Binder");
    let path = root.put("A.md", "# Test");
    let data = Folder::new("Exit draft");
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.drafts = drafts::Session::open(Some(&data.0), &mut app.notice);
    app.root = Some(root.0.clone());
    app.library = root.scan();
    app.filter();
    let panel = Panel::Properties(Box::new(Changes {
        owner: Some("Ada".into()),
        ..Default::default()
    }));
    app.checkpoint_form(&panel);
    app.panel = Some(panel);
    let out = close_with_changes(&ctx, &mut app, vec![]);
    assert!(
        out.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .iter()
            .any(|cmd| matches!(cmd, egui::ViewportCommand::Title(t) if t.starts_with("• ")))
    );
    click_label(&ctx, &mut app, "Keep Editing", 0.);
    assert!(app.drafts.dirty() && app.drafts.prompt.is_none() && !app.window.closing);
    let properties = app.panel.take().unwrap();
    app.edit_project_fields(&ctx, properties);
    assert!(app.has_form_changes() && !app.drafts.dirty() && app.paused_properties.is_some());
    close_with_changes(&ctx, &mut app, vec![]);
    assert!(matches!(&app.panel, Some(Panel::Properties(c)) if c.owner.as_deref() == Some("Ada")));
    click_label(&ctx, &mut app, "Discard & Quit", 0.);
    assert!(app.window.closing && !app.drafts.dirty());
    drop(app);
    let session = drafts::Session::open(Some(&data.0), &mut String::new());
    assert!(!session.dirty());
    assert_eq!(fs::read_to_string(path).unwrap(), "# Test");
}

#[test]
fn quitting_requires_a_successful_local_save_and_leaves_the_chapter_untouched() {
    let ctx = Context::default();
    let root = Folder::new("Exit Binder retry");
    let path = root.put("Øvelse 1.md", "# Test");
    let data = Folder::new("Exit draft retry");
    let blocked = data.put("Unavailable", "Not a directory");
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.drafts = drafts::Session::open(Some(&blocked), &mut app.notice);
    app.root = Some(root.0.clone());
    app.library = root.scan();
    app.filter();
    app.drafts.start(&Panel::Properties(Box::default()));
    let properties = Panel::Properties(Box::new(Changes {
        owner: Some("Åse".into()),
        ..Default::default()
    }));
    app.edit_project_fields(&ctx, properties);
    assert!(app.paused_properties.is_none() && matches!(app.panel, Some(Panel::Properties(_))));
    close_with_changes(&ctx, &mut app, vec![]);
    click_label(&ctx, &mut app, "Save Draft & Quit", 0.);
    assert!(!app.window.closing && app.drafts.dirty() && !app.drafts.error.is_empty());
    fs::remove_file(&blocked).unwrap();
    fs::create_dir(&blocked).unwrap();
    click_label(&ctx, &mut app, "Save Draft & Quit", 0.);
    assert!(app.window.closing);
    drop(app);
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.drafts = drafts::Session::open(Some(&blocked), &mut app.notice);
    assert!(app.drafts.prompt == Some(drafts::Prompt::Resume));
    click_label(&ctx, &mut app, "Resume", 0.);
    let deadline = Instant::now() + Duration::from_secs(5);
    while app.job.is_some() {
        app.poll(&ctx);
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(matches!(&app.panel, Some(Panel::Properties(c)) if c.owner.as_deref() == Some("Åse")));
    assert_eq!(fs::read_to_string(path).unwrap(), "# Test");
}

#[test]
fn group_properties_preview_and_review_only_the_active_selection() {
    use egui::Event;
    let root = Folder::new("properties interaction");
    let a = root.put("Manual/1.md", "# Intro");
    let b = root.put("Manual/2.md", "# Safety");
    root.put("Other.md", "# Other");
    let ctx = Context::default();
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let data = Folder::new("properties draft");
    app.drafts = drafts::Session::open(Some(&data.0), &mut app.notice);
    app.root = Some(root.0.clone());
    app.library = root.scan();
    app.filter();
    let run = |app: &mut Studio, events| draw_workspace(&ctx, app, events);
    let click = |app: &mut Studio, name: &str, offset: f32| click_label(&ctx, app, name, offset);
    click(&mut app, "Manual", 0.);
    assert!(app.group_active());
    assert_eq!(app.targets().len(), 2);
    click(&mut app, "Document control", 0.);
    click(&mut app, "Document owner", 23.);
    run(&mut app, vec![Event::Text("Lise".into())]);
    run(&mut app, vec![Event::Text(" Ø".into())]);
    assert!(matches!(&app.panel,Some(Panel::Properties(c)) if c.owner.as_deref()==Some("Lise Ø")));
    assert!(app.drafts.dirty());
    let undo = || Event::Key {
        key: Key::Z,
        pressed: true,
        physical_key: None,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    };
    click(&mut app, "Hidden", 0.);
    click(&mut app, "Visible", 0.);
    assert!(matches!(&app.panel,Some(Panel::Properties(c)) if c.table != control::Table::Keep));
    run(&mut app, vec![undo()]);
    assert!(
        matches!(&app.panel,Some(Panel::Properties(c)) if c.table == control::Table::Keep && c.owner.as_deref()==Some("Lise Ø"))
    );
    run(&mut app, vec![undo()]);
    assert!(app.panel.is_none() && !app.drafts.dirty());
    click(&mut app, "Document owner", 23.);
    run(&mut app, vec![Event::Text("Lise Ø".into())]);
    assert!(app.group_active());
    app.layout_at = Instant::now();
    run(&mut app, vec![]);
    assert!(app.desk.proposed.is_some() && matches!(&app.preview, Some(Ok(_))));
    click(&mut app, "Review Changes", 0.);
    let deadline = Instant::now() + Duration::from_secs(5);
    while app.job.is_some() {
        run(&mut app, vec![]);
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    let Some(Panel::Review { ready, .. }) = &app.panel else {
        panic!("Missing review")
    };
    assert_eq!(ready.iter().map(|s| &s.path).collect::<Vec<_>>(), [&a, &b]);
    assert_eq!(fs::read_to_string(a).unwrap(), "# Intro");
    assert_eq!(fs::read_to_string(b).unwrap(), "# Safety");
}

#[test]
fn header_editor_keeps_the_width_after_dragging() {
    use egui::{Event, Pos2, vec2};
    let root = Folder::new("approval size");
    root.put("Generelt/01-innledning.md", "# Innledning");
    for (width, height, scale, dark) in [
        (1710., 1042., 2., false),
        (760., 540., 1., true),
        (1100., 750., 1.25, false),
    ] {
        let ctx = Context::default();
        let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
        chrome::install(&ctx, dark);
        ctx.set_pixels_per_point(scale);
        app.root = Some(root.0.clone());
        app.library = root.scan();
        app.filter();

        app.panel = Some(Panel::Task(
            Box::new(Changes {
                header: Some(Default::default()),
                ..Default::default()
            }),
            panels::Task::Header,
        ));
        let mut render = |events| {
            let _ = ark_desktop::desktop::test_frame(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(width, height))),
                    events,
                    ..Default::default()
                },
                |root| app.dialog(root.ctx()),
            );
            ctx.memory(|m| m.area_rect(egui::Id::unique("document-header")))
                .unwrap()
        };
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        render(vec![]);
        let initial = render(vec![]);
        for _ in 0..15 {
            render(vec![]);
        }
        let before = render(vec![]);
        let corner = before.right_bottom() - vec2(6., 6.);
        let target = corner - vec2(110., 30.);
        render(vec![Event::PointerMoved(corner)]);
        render(vec![button(corner, true)]);
        render(vec![Event::PointerMoved(target)]);
        render(vec![button(target, false)]);
        let resized = render(vec![]);
        for _ in 0..60 {
            render(vec![]);
        }
        let after = render(vec![]);
        assert_eq!(
            resized.width(),
            after.width(),
            "{initial:?} {before:?} {resized:?} {after:?}"
        );
        assert_eq!(initial.width(), before.width());
        assert!(resized.width() < before.width() - 90.);
    }
}

#[test]
fn preview_keeps_the_page_until_a_valid_edit_is_ready() {
    let root = Folder::new("continuous preview");
    root.put("Åpen fil.md", "# Intro\n\nBody");
    let ctx = Context::default();
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let data = Folder::new("preview draft");
    app.drafts = drafts::Session::open(Some(&data.0), &mut app.notice);
    app.root = Some(root.0.clone());
    app.library = root.scan();
    app.filter();
    app.layout_at = Instant::now();
    let draw = |app: &mut Studio| draw_workspace(&ctx, app, vec![]);
    let page = |app: &mut Studio| {
        let frame = draw(app);
        assert!(matches!(app.preview, Some(Ok(_))));
        ctx.tessellate(frame.shapes, frame.pixels_per_point)
            .iter()
            .find_map(|shape| match &shape.primitive {
                egui::epaint::Primitive::Mesh(m) if m.texture_id != egui::TextureId::default() => {
                    Some((m.texture_id, m.calc_bounds()))
                }
                _ => None,
            })
            .expect("the preview must paint the page in every frame")
    };
    draw(&mut app);
    draw(&mut app);
    let original = page(&mut app);
    let edit = |app: &mut Studio, date: &str| {
        app.panel = Some(Panel::Properties(Box::new(Changes {
            table: control::Table::Insert,
            revision_date: Some(date.into()),
            ..Default::default()
        })));
    };
    edit(&mut app, "2026-12-18");
    assert_eq!(page(&mut app), original);
    assert!(app.desk.preview_pending);
    edit(&mut app, "12/19/202");
    assert_eq!(page(&mut app), original);
    assert!(app.desk.preview_error.is_some());
    edit(&mut app, "2026-12-19");
    assert_eq!(page(&mut app), original);
    app.layout_at = Instant::now();
    let updated = page(&mut app);
    assert_ne!(updated.0, original.0);
    assert_eq!(updated.1, original.1);
    assert!(!app.desk.preview_pending && app.desk.preview_error.is_none());
    app.panel = None;
    app.drafts.finish(&mut app.notice);
    assert_eq!(page(&mut app).1, original.1);
}

#[test]
fn label_reset_repaints_visible_values_and_survives_return_to_properties() {
    let root = Folder::new("Label edit");
    let path = root.put("Custom.md", "# A");
    let labels = control::Labels {
        title: "Custom title".into(),
        written_by: Some("Author name".into()),
        ..Default::default()
    };
    apply(
        &root.first(),
        &Changes {
            table: control::Table::Insert,
            labels: Some(labels),
            ..Default::default()
        },
    )
    .unwrap();
    let saved = fs::read(&path).unwrap();
    let ctx = Context::default();
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let data = Folder::new("Table drafts");
    app.drafts = drafts::Session::open(Some(&data.0), &mut app.notice);
    app.root = Some(root.0.clone());
    app.library = root.scan();
    app.filter();
    app.panel = Some(Panel::Task(Box::default(), panels::Task::Table));
    let click = |app: &mut Studio, name| click_label(&ctx, app, name, 0.);
    click(&mut app, "Reset");
    let out = draw_workspace(&ctx, &mut app, vec![]);
    let shown = |name: &str| {
        out.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()==name && s.clip_rect.contains(t.pos)))
    };
    assert!(!shown("Custom title") && !shown("Author name"));
    assert!(shown("Written by") && shown("Document control"));
    click(&mut app, "Apply");
    let Some(Panel::Properties(c)) = &app.panel else {
        panic!()
    };
    let proposal = c.propose(&app.library.entries[0].source).unwrap().unwrap();
    assert!(proposal.text.contains("| Written by: |"));
    assert_eq!(fs::read(path).unwrap(), saved);
}

#[test]
fn project_book_preview_includes_unticked_files_and_returns_without_saving() {
    let root = Folder::new("Book preview");
    root.put("A.md", "# Introduction");
    root.put("Møte 2.md", "No main heading");
    let ctx = Context::default();
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let data = Folder::new("Book drafts");
    app.drafts = drafts::Session::open(Some(&data.0), &mut app.notice);
    app.root = Some(root.0.clone());
    app.library = root.scan();
    app.filter();
    app.selection.marked.insert(0);
    let project = project::Project::open(&root.0).unwrap();
    app.panel = Some(Panel::Project(Box::new(panels::ProjectEditor::new(
        project,
        options::ProjectTab::Book,
    ))));
    let click = |app: &mut Studio, name| click_label(&ctx, app, name, 0.);
    click(
        &mut app,
        "Use the document name for chapters without a level 1 heading",
    );
    click(&mut app, "Preview Pages");
    click(&mut app, "Added chapter headings · 1");
    for _ in 0..16 {
        draw_workspace(&ctx, &mut app, vec![]);
    }
    let frame = draw_workspace(&ctx, &mut app, vec![]);
    assert!(
        frame.shapes.iter().any(
            |s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="Møte 2.md → Møte 2")
        )
    );
    click(&mut app, "Back");
    assert!(
        matches!(&app.panel, Some(Panel::Project(editor)) if editor.data.rules.publication.as_ref().unwrap().add_missing_titles)
    );
    assert!(!root.0.join(project::FILE).exists());
    assert!(
        app.library
            .entries
            .iter()
            .all(|e| e.source.verify().is_ok())
    );
}

#[test]
fn project_fields_can_be_filled_from_review_without_losing_properties() {
    use ark_desktop::document::MarginFields;
    let ctx = Context::default();
    let data = Folder::new("Project field drafts");
    let root = Folder::new("Project fields");
    let path = root.put("Åpent dokument.md", "# Nordlys");
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.drafts = drafts::Session::open(Some(&data.0), &mut app.notice);
    app.root = Some(root.0.clone());
    app.library = root.scan();
    app.filter();
    let press = |app: &mut Studio, name: &str| {
        click_label(&ctx, app, name, 0.);
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.job.is_some() {
            draw_workspace(&ctx, app, vec![]);
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
        draw_workspace(&ctx, app, vec![]);
    };
    let changes = Changes {
        header: Some(MarginFields {
            left: "{company}".into(),
            ..Default::default()
        }),
        footer: Some(MarginFields {
            right: "{client} · {page}".into(),
            ..Default::default()
        }),
        author: Some("Åse".into()),
        ..Default::default()
    };
    app.drafts.start(&Panel::Properties(Box::default()));
    app.panel = Some(Panel::Task(Box::new(changes.clone()), panels::Task::Footer));
    press(&mut app, "Project Settings");
    assert!(matches!(app.panel, Some(Panel::Project(_))));
    assert!(!app.drafts.dirty());
    let Some(Panel::Project(editor)) = &mut app.panel else {
        unreachable!()
    };
    editor.data.values.company = "Discard this".into();
    press(&mut app, "Cancel");
    press(&mut app, "Discard Changes");
    assert!(matches!(&app.panel, Some(Panel::Task(c, panels::Task::Footer)) if **c == changes));
    assert!(app.drafts.dirty());
    assert!(!root.0.join(project::FILE).exists());
    press(&mut app, "Apply");
    // The toolbar gear must be usable with an open Properties draft too.
    let gear = draw_workspace(&ctx, &mut app, vec![])
        .shapes
        .windows(2)
        .find_map(|pair| match (&pair[0].shape, &pair[1].shape) {
            // The Windows menu shifts the toolbar down. Identify the gear
            // by its outline and hub instead of a fixed screen coordinate.
            (egui::Shape::Path(p), egui::Shape::Circle(c))
                if p.closed && p.points.len() == 32 && c.radius == 2.5 =>
            {
                Some(c.center)
            }
            _ => None,
        })
        .expect("Project settings gear");
    for pressed in [true, false] {
        draw_workspace(
            &ctx,
            &mut app,
            vec![
                egui::Event::PointerMoved(gear),
                egui::Event::PointerButton {
                    pos: gear,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
    }
    assert!(matches!(app.panel, Some(Panel::Project(_))));
    press(&mut app, "Cancel");
    assert!(matches!(&app.panel, Some(Panel::Properties(c)) if **c == changes));
    press(&mut app, "Review Changes");
    let Some(Panel::Review {
        ready, messages, ..
    }) = &app.panel
    else {
        panic!("Expected blocked review")
    };
    assert!(ready.is_empty());
    assert!(
        messages[0].contains("Missing Company")
            && messages[0].contains("Project Settings → General")
            && !messages[0].contains("Properties"),
        "{messages:?}"
    );
    press(&mut app, "Project Settings");
    let Some(Panel::Project(editor)) = &mut app.panel else {
        panic!("Expected project settings")
    };
    assert_eq!(editor.tab, options::ProjectTab::Details);
    assert!(editor.data.values.company.is_empty());
    editor.data.values.company = "Nord AS".into();
    editor.data.values.client = "Sør".into();
    press(&mut app, "Save Project");
    press(&mut app, "Save Project");
    assert!(
        matches!(&app.panel, Some(Panel::Properties(c)) if **c == changes),
        "{}",
        app.notice
    );
    assert!(app.drafts.dirty());
    assert_eq!(fs::read_to_string(&path).unwrap(), "# Nordlys");
    press(&mut app, "Review Changes");
    assert!(matches!(&app.panel, Some(Panel::Review {ready, ..}) if ready.len()==1));
    press(&mut app, "Update Files · 1");
    let doc = Document::load(path).unwrap();
    assert_eq!(doc.settings.header.left, "Nord AS");
    assert_eq!(doc.settings.footer.right, "Sør · {page}");
    assert_eq!(library::Properties::read(&doc).unwrap().author, "Åse");
    assert!(!app.drafts.dirty());
}

#[test]
fn create_from_folder_save_and_return_to_library_from_project_menu() {
    let root = Folder::new("Project collection");
    root.put("A.md", "# Kapittel");
    let ctx = Context::default();
    let mut app = Studio::new(&ctx, Some("unused.png".into()), Default::default());
    app.root = Some(root.0.clone());
    app.library = root.scan();
    app.filter();
    let click = |app: &mut Studio, name: &str| click_label(&ctx, app, name, 0.);
    click(&mut app, "Folder only · Create project…");
    let Some(Panel::Project(editor)) = &mut app.panel else {
        panic!("expected creation")
    };
    editor.data.values.name = "Existing folder".into();
    assert!(editor.data.rules.document_list.is_some());
    click(&mut app, "Save Project");
    if app.panel.is_some() {
        click(&mut app, "Save Project");
    }
    let until = Instant::now() + Duration::from_secs(5);
    while app.job.is_some() {
        app.poll(&ctx);
        assert!(Instant::now() < until);
        std::thread::yield_now();
    }
    assert!(app.library.fixed().is_some());
    click(&mut app, "Existing folder");
    click(&mut app, "Close Project and Show Library");
    assert!(app.root.is_none());
    click(&mut app, "…");
    click(&mut app, "Archive");
    assert!(app.preferences.project_info[&root.0].archived);
    click(&mut app, "Archived");
    click(&mut app, "…");
    click(&mut app, "Restore to Active");
    assert!(!app.preferences.project_info[&root.0].archived);
    assert_eq!(
        fs::read_to_string(root.0.join("A.md")).unwrap(),
        "# Kapittel"
    );
}

fn workspace_has(output: &egui::FullOutput, text: &str) -> bool {
    output.shapes.iter().any(|item| {
        matches!(&item.shape, egui::Shape::Text(t)
        if t.galley.text() == text && item.clip_rect.contains(t.pos+t.galley.size()*0.5))
    })
}

#[test]
fn project_gallery_and_comparison_keep_file_selection_and_saved_contents() {
    let folder = Folder::new("Bok med mellomrom");
    let first = folder.put("A.md", "# Alpha\n\nSame\n\nOne");
    let second = folder.put("B.md", "# Beta\n\nSame\n\nTwo");
    let third = folder.put("C Å.md", "# Gamma\n\nSame\n\nThree");
    let mut project = project::Project::open(&folder.0).unwrap();
    project.values.name = "Lesetest".into();
    project.rules.reading_order = vec!["C Å.md".into(), "A.md".into(), "B.md".into()];
    project.save().unwrap();
    let original = [&first, &second, &third, &project.path].map(|p| fs::read(p).unwrap());
    let ctx = Context::default();
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.root = Some(folder.0.clone());
    app.library = folder.scan();
    app.filter();
    app.select(Some(0));
    app.selection.marked.insert(1);
    app.switch_view(ui::View::Dashboard);
    for _ in 0..3 {
        draw_workspace(&ctx, &mut app, vec![]);
    }
    let dashboard = draw_workspace(&ctx, &mut app, vec![]);
    for label in ["Alpha", "Beta", "Gamma", "Where changes are saved"] {
        assert!(workspace_has(&dashboard, label), "Missing {label}");
    }
    click_label(&ctx, &mut app, "Gallery", 0.);
    click_label(&ctx, &mut app, "Select two to compare", 0.);
    click_label(&ctx, &mut app, "Gamma", 0.);
    assert!(app.active_view() == ui::View::Gallery);
    click_label(&ctx, &mut app, "Alpha", 0.);
    assert!(app.active_view() == ui::View::Compare);
    let pages = draw_workspace(&ctx, &mut app, vec![]);
    for text in ["Alpha", "Gamma", "1 page"] {
        assert!(workspace_has(&pages, text), "{text}");
    }
    assert!(!workspace_has(&pages, "Beta"));
    click_label(&ctx, &mut app, "Source", 0.);
    click_label(&ctx, &mut app, "Next", 0.);
    let source = draw_workspace(&ctx, &mut app, vec![]);
    assert!(
        workspace_has(&source, "Same")
            && workspace_has(&source, "One")
            && workspace_has(&source, "Three")
    );
    click_label(&ctx, &mut app, "Select in gallery", 0.);
    click_label(&ctx, &mut app, "Cancel", 0.);
    assert!(app.active_view() == ui::View::Compare);
    click_label(&ctx, &mut app, "Swap sides", 0.);
    click_label(&ctx, &mut app, "Preview", 0.);
    assert_eq!(app.selection.marked, BTreeSet::from([1]));
    assert_eq!(app.selection.current, Some(0));
    assert_eq!(app.targets()[0].path, second);
    assert_eq!(
        original,
        [&first, &second, &third, &project.path].map(|p| fs::read(p).unwrap())
    );
    // A saved edit and another file appearing before the pair in scan order
    // must update both views without silently changing which files are compared.
    folder.put("00.md", "# Inserted");
    fs::write(&third, "# Gamma\n\nRevised").unwrap();
    let refresh = |app: &mut Studio| {
        app.refresh(&ctx);
        let deadline = Instant::now() + Duration::from_secs(6);
        while app.job.is_some() {
            app.poll(&ctx);
            std::thread::sleep(Duration::from_millis(3));
            assert!(Instant::now() < deadline);
        }
    };
    refresh(&mut app);
    click_label(&ctx, &mut app, "Source", 0.);
    let refreshed = draw_workspace(&ctx, &mut app, vec![]);
    assert!(workspace_has(&refreshed, "Revised") && workspace_has(&refreshed, "One"));
    assert_eq!(app.targets()[0].path, second);
    fs::remove_file(&first).unwrap();
    refresh(&mut app);
    let missing = draw_workspace(&ctx, &mut app, vec![]);
    assert!(workspace_has(
        &missing,
        "File unavailable. Choose another file."
    ));
    assert!(!workspace_has(&missing, "One"));
    click_label(&ctx, &mut app, "Project", 0.);
    click_label(&ctx, &mut app, "Gamma", 0.);
    assert!(app.active_view() == ui::View::Document);
    assert_eq!(app.selected().unwrap().source.path, third);
    assert_eq!(app.targets()[0].path, second);
}

#[test]
fn gallery_opens_a_filtered_document_and_compare_handles_a_single_file() {
    let root = Folder::new("Browse");
    root.put("One.md", "# One");
    let other = root.put("Sub/Two.md", "# Two");
    let ctx = Context::default();
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.root = Some(root.0.clone());
    app.library = root.scan();
    app.folder = Some(PathBuf::new());
    app.filter();
    assert_eq!(app.visible.len(), 1);
    app.switch_view(ui::View::Gallery);
    click_label(&ctx, &mut app, "Two", 0.);
    assert_eq!(app.selected().unwrap().source.path, other);
    assert!(app.active_view() == ui::View::Document);
    assert_eq!(app.visible.len(), 2);
    click_label(&ctx, &mut app, "Book", 0.);
    assert!(app.book_preview.as_ref().unwrap().is_ok());
    click_label(&ctx, &mut app, "Project", 0.);
    assert!(app.book_preview.is_none());
    app.close_project();
    fs::remove_file(other).unwrap();
    app.library = root.scan();
    app.root = Some(root.0.clone());
    app.filter();
    app.switch_view(ui::View::Compare);
    click_label(&ctx, &mut app, "Show project", 0.);
    assert!(app.active_view() == ui::View::Dashboard);
}

#[test]
fn dashboard_arranges_a_folder_without_rewriting_chapters() {
    let folder = Folder::new("Ordne");
    let a = folder.put("A.md", "# First");
    let b = folder.put("B.md", "# Second");
    let ctx = Context::default();
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.root = Some(folder.0.clone());
    app.library = folder.scan();
    app.filter();
    app.switch_view(ui::View::Dashboard);
    click_label(&ctx, &mut app, "Arrange chapters", 0.);
    assert!(app.active_view() == ui::View::Document && app.desk.flat);
    assert!(app.notice.contains("creates a project file"));
    assert!(!folder.0.join(project::FILE).exists());
    app.move_document(1, 0).unwrap();
    click_label(&ctx, &mut app, "Project", 0.);
    let output = draw_workspace(&ctx, &mut app, vec![]);
    let y = |label: &str| {
        output
            .shapes
            .iter()
            .find_map(|item| match &item.shape {
                egui::Shape::Text(t) if t.galley.text() == label => Some(t.pos.y),
                _ => None,
            })
            .unwrap()
    };
    assert!(y("Second") < y("First"));
    let reopened = folder.scan();
    let mut order = [0, 1];
    reopened.reading_order(&mut order);
    assert_eq!(reopened.entries[order[0]].source.path, b);
    assert_eq!(fs::read_to_string(a).unwrap(), "# First");
    assert_eq!(fs::read_to_string(b).unwrap(), "# Second");
}
