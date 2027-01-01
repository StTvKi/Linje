use super::*;

#[test]
fn callouts_use_each_chapters_language_in_preview_and_combined_pdf() {
    let root = Folder::new("Språk");
    let text =
        "<!-- linje:document\n{\"proofing_language\":\"norwegian\"}\n-->\n\n> [!WARNING]\n> A";
    let first = root.put("A.md", text);
    let read_title = |source: &Source| {
        let preview = Preview::load(source, "Today").unwrap();
        native::pdf_page_text(&preview.paper.pdf().unwrap(), 0)
    };
    assert!(read_title(&root.first()).contains("Advarsel"));
    let mut project = project::Project::open(&root.0).unwrap();
    project.rules.document_language = Some(library::DocumentLanguage::English);
    project.save().unwrap();
    root.put(
        "B.md",
        r#"<!-- linje:document
{"studio":{"document_language":"nb","override_language":true}}
-->

> [!WARNING]
> B"#,
    );
    let mut items: Vec<_> = root.scan().entries.into_iter().map(|e| e.source).collect();
    items.sort_by_key(|s| s.path.clone());
    let book = publish::Export::default()
        .book(&items, "Today", |_| true)
        .unwrap();
    let pdf = book.paper.pdf().unwrap();
    for (page, title) in ["Warning", "Advarsel"].into_iter().enumerate() {
        assert!(read_title(&items[page]).contains(title));
        assert!(native::pdf_page_text(&pdf, page).contains(title));
    }
    assert_eq!(fs::read_to_string(first).unwrap(), text);
}

#[test]
fn one_book_orders_chapters_renumbers_footnotes_and_checks_each_source() {
    let root = Folder::new("Book");
    let output = Folder::new("Book PDF");
    let last = root.put(
        "A/Ending.md",
        "# Ending\n\nFinal note[^a].\n\n[^a]: The second reference.",
    );
    root.put(
        "B/Opening.md",
        "# Opening\n\nFirst note[^a].\n\n[^a]: The first reference.",
    );
    let mut items = root
        .scan()
        .entries
        .into_iter()
        .map(|e| e.source)
        .collect::<Vec<_>>();
    items.reverse();
    let mut options = publish::Export {
        pattern: "Two chapters".into(),
        combined: true,
        ..Default::default()
    };
    options.layout.numbered = Some(true);
    let preview = options.book(&items, "Today", |_| true).unwrap();
    assert_eq!(preview.paper.page_count(), 2);
    let path = options
        .write_book(&items, &output.0, "Today", |_| true, |_| false)
        .unwrap();
    let bytes = fs::read(path).unwrap();
    let first = native::pdf_page_text(&bytes, 0);
    let second = native::pdf_page_text(&bytes, 1);
    assert!(
        first.contains("Opening") && first.contains("first reference") && !first.contains("Ending"),
        "{first}"
    );
    assert!(
        second.contains("Ending")
            && second.contains("second reference")
            && !second.contains("first reference"),
        "{second}"
    );
    assert_eq!(
        second,
        native::pdf_page_text(&preview.paper.pdf().unwrap(), 1)
    );
    assert!(
        options
            .write_book(&items, &output.0, "Today", |_| true, |_| false)
            .is_err()
    );
    options.layout.contents = Some(true);
    let preview = options.book(&items, "Today", |_| true).unwrap();
    assert!(preview.paper.page_count() >= 3);
    let bytes = preview.paper.pdf().unwrap();
    let toc = native::pdf_page_text(&bytes, 0);
    assert!(toc.contains("Opening") && toc.contains("Ending"), "{toc}");
    if let Some(dir) = std::env::var_os("ARK_STUDIO_SAMPLES") {
        fs::create_dir_all(&dir).unwrap();
        fs::write(Path::new(&dir).join("Book.pdf"), bytes).unwrap();
    }
    fs::write(last, "New version").unwrap();
    assert!(options.book(&items, "Today", |_| true).is_err());
}

#[test]
fn combined_pdf_keeps_chapter_fields_and_has_an_independent_name() {
    use panels::ExportFormat;
    let root = Folder::new("Chapter fields");
    let output = Folder::new("Chapter fields PDF");
    root.put("Alpha.md", r#"<!-- linje:document
{"header":{"left":"North {filename}","right":"Only here"},"footer":{"left":"Oslo","right":"{page}/{pages}"},"studio":{"number":"Q-1"}}
-->

# Introduction

First page

<!-- linje:pagebreak -->

Second page"#);
    root.put("Beta.md", r#"<!-- linje:document
{"header":{"left":"South {filename}"},"footer":{"left":"Paris","right":"{page}/{pages}"},"studio":{"number":"Q-2"}}
-->

# Instructions

Last page"#);
    let mut project = project::Project::open(&root.0).unwrap();
    project.values.name = "Håndbok Ø".into();
    project.values.on_pages = false;
    project.save().unwrap();
    let mut items = root
        .scan()
        .entries
        .into_iter()
        .map(|e| e.source)
        .collect::<Vec<_>>();
    let Panel::Export {
        mut options,
        mut beside,
        ..
    } = Panel::export(Some(&project))
    else {
        unreachable!()
    };
    ExportFormat::Combined.select(&mut options, &mut beside);
    let preview = options.book(&items, "Today", |_| true).unwrap();
    assert_eq!(preview.combined_name.as_deref(), Some("Håndbok Ø.pdf"));
    assert_eq!(preview.paper.page_count(), 3);
    let path = options
        .write_book(&items, &output.0, "Today", |_| true, |_| false)
        .unwrap();
    assert!(path.ends_with("Håndbok Ø.pdf"));
    let bytes = fs::read(path).unwrap();
    let shown = preview.paper.pdf().unwrap();
    for i in 0..3 {
        let page = native::pdf_page_text(&bytes, i);
        assert_eq!(page, native::pdf_page_text(&shown, i));
        assert!(page.contains(&format!("{}/3", i + 1)), "{page}");
        for text in ["North Alpha.md", "Only here", "Oslo"] {
            assert_eq!(page.contains(text), i < 2, "{page}");
        }
        for text in ["South Beta.md", "Paris"] {
            assert_eq!(page.contains(text), i == 2, "{page}");
        }
    }
    if let Some(dir) = std::env::var_os("ARK_STUDIO_SAMPLES") {
        fs::create_dir_all(&dir).unwrap();
        fs::write(Path::new(&dir).join("Chapter fields.pdf"), bytes).unwrap();
    }
    items.reverse();
    options.pattern = "Custom".into();
    ExportFormat::Individual.select(&mut options, &mut beside);
    assert_eq!(options.pattern, "{filename}");
    ExportFormat::Combined.select(&mut options, &mut beside);
    assert_eq!(options.pattern, "Custom");
    options.layout.contents = Some(true);
    options.layout.footer_patch = true;
    options.layout.footer = Some(ark_desktop::document::MarginFields {
        center: "{document_number}".into(),
        ..Default::default()
    });
    let preview = options.book(&items, "Today", |_| true).unwrap();
    assert_eq!(preview.combined_name.as_deref(), Some("Custom.pdf"));
    let bytes = preview.paper.pdf().unwrap();
    for (i, tokens) in [
        ["South Beta.md", "Paris", "Q-2", "2/4"],
        ["North Alpha.md", "Oslo", "Q-1", "3/4"],
        ["North Alpha.md", "Oslo", "Q-1", "4/4"],
    ]
    .iter()
    .enumerate()
    {
        let page = native::pdf_page_text(&bytes, i + 1);
        assert!(tokens.iter().all(|token| page.contains(token)), "{page}");
    }
    options.layout.header = Some(Default::default());
    options.layout.footer = Some(Default::default());
    options.layout.footer_patch = false;
    let preview = options.book(&items, "Today", |_| true).unwrap();
    let bytes = preview.paper.pdf().unwrap();
    for i in 1..4 {
        let page = native::pdf_page_text(&bytes, i);
        assert!(
            !page.contains(".md") && !page.contains("Oslo") && !page.contains("Paris"),
            "{page}"
        );
    }
}

#[test]
fn manual_checks_assets_per_chapter_and_skips_broken_combined_outputs() {
    let root = Folder::new("Manual");
    let output = Folder::new("Manual PDF");
    root.put("One/First.md", "# First");
    root.put("Two/Second.md", "# Second\n\n![photo](image.png)");
    let items = root
        .scan()
        .entries
        .into_iter()
        .map(|e| e.source)
        .collect::<Vec<_>>();
    let options = publish::Export {
        combined: true,
        pattern: "Manual".into(),
        ..Default::default()
    };
    assert!(
        options
            .write_book(&items, &output.0, "Today", |_| true, |_| false)
            .is_err()
    );
    assert!(!output.0.join("Manual.pdf").exists());
    fs::write(
        root.0.join("Two/image.png"),
        include_bytes!("../../../Shared/assets/Writer.png"),
    )
    .unwrap();
    assert!(
        options
            .write_book(&items, &output.0, "Today", |i| i == 0, |_| false)
            .is_err()
    );
    assert!(!output.0.join("Manual.pdf").exists());
    options
        .write_book(&items, &output.0, "Today", |_| true, |_| false)
        .unwrap();
}

#[test]
fn combined_warning_waits_for_the_user_and_preserves_the_preview_and_order() {
    use egui::{Event, PointerButton, Pos2, RawInput, Rect};
    let root = Folder::new("combined warnings");
    let folder = Folder::new("warning output");
    root.put("04-feltrapport.md", "# Field report\n\n![Map](map.png)");
    root.put("06-avvik.md", "# Findings\n\n![Photo](photo.png)");
    let ctx = Context::default();
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.batch = Some(root.scan());
    let mut panel = Panel::export(None);
    let Panel::Export { options, order, .. } = &mut panel else {
        unreachable!()
    };
    options.combined = true;
    options.pattern = "Rapport ø".into();
    *order = vec![1, 0];
    let mut items = app.targets();
    items.reverse();
    let options = options.clone();
    app.panel = Some(panel);
    let path = folder.0.join("Rapport ø.pdf");
    let preview = options.book(&items, &paper::today(), |_| true).unwrap();
    let expected = preview.paper.pdf().unwrap();
    let frame = |app: &mut Studio, events| {
        ark_desktop::desktop::test_frame(
            &ctx,
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(760., 540.))),
                events,
                ..Default::default()
            },
            |root| app.frame(root),
        )
    };
    let wait = |app: &mut Studio| {
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.job.as_ref().is_some_and(|j| j.warning.is_none()) {
            frame(app, vec![]);
            std::thread::sleep(Duration::from_millis(3));
            assert!(Instant::now() < deadline);
        }
    };
    for button in ["Back", "Export Anyway"] {
        app.begin(
            &ctx,
            Work::Export(items.clone(), Some(folder.0.clone()), options.clone()),
        );
        wait(&mut app);
        let warning = app.job.as_ref().unwrap().warning.as_ref().unwrap();
        assert!(
            warning
                .messages
                .iter()
                .any(|m| m.contains("04-feltrapport.md") && m.contains("map.png"))
        );
        assert!(
            warning
                .messages
                .iter()
                .any(|m| m.contains("06-avvik.md") && m.contains("photo.png"))
        );
        assert!(!path.exists());
        for _ in 0..3 {
            frame(&mut app, vec![]);
        }
        let out = frame(&mut app, vec![]);
        let pos = out
            .shapes
            .iter()
            .find_map(|s| {
                let egui::Shape::Text(t) = &s.shape else {
                    return None;
                };
                (t.galley.text() == button).then(|| t.pos + t.galley.size() * 0.5)
            })
            .unwrap();
        for pressed in [true, false] {
            frame(
                &mut app,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
        wait(&mut app);
        if button == "Back" {
            assert!(!path.exists());
            let Some(Panel::Export { order, options, .. }) = &app.panel else {
                panic!()
            };
            assert_eq!(order, &[1, 0]);
            assert_eq!(options.pattern, "Rapport ø");
        }
    }
    let Some(Panel::Report(report)) = app.panel else {
        panic!()
    };
    assert!(!report.nothing_written);
    assert!(report.messages.iter().any(|m| m.contains("map.png")));
    let written = fs::read(path).unwrap();
    for i in 0..2 {
        assert_eq!(
            native::pdf_page_text(&written, i),
            native::pdf_page_text(&expected, i)
        );
    }
    assert!(native::pdf_page_text(&written, 0).contains("Findings"));
    assert!(native::pdf_page_text(&written, 1).contains("Field report"));
}

#[test]
fn reading_order_and_book_front_matter_follow_the_project() {
    let root = Folder::new("Publishing");
    let out = Folder::new("Book files");
    let originals = [
        ("01.md", "# Appendix\n\nLast page"),
        ("02.md", "# An interlude\n\nA photograph"),
        ("03.md", "# First light\n\nThe opening"),
        ("04/Field notes.md", "An article without a heading."),
    ];
    for (name, text) in originals {
        root.put(name, text);
    }
    let ctx = Context::default();
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.root = Some(root.0.clone());
    app.library = root.scan();
    app.filter();
    app.desk.flat = true;
    app.visible = vec![0, 2, 3];
    app.selection.marked.extend([0, 2]);
    app.select(Some(2));
    app.move_document(0, 2).unwrap();
    assert_eq!(app.visible, [2, 3, 0]);
    assert_eq!(app.selection.current, Some(2));
    assert_eq!(
        app.targets()
            .iter()
            .map(|s| s.relative.to_str().unwrap())
            .collect::<Vec<_>>(),
        ["03.md", "01.md"]
    );
    app.filter();
    assert_eq!(app.visible, [2, 1, 3, 0]);
    let mut project = project::Project::open(&root.0).unwrap();
    project.rules.publication = Some(publication::Publication {
        pdf_metadata: ark_desktop::pdf::Metadata {
            subject: "Northern waters".into(),
            ..Default::default()
        },
        cover: ark_desktop::document::TitlePage {
            enabled: true,
            title: "Tide tables".into(),
            subtitle: "Northern waters".into(),
            details: "Jo Berg\nWinter edition".into(),
            ..Default::default()
        },
        contents: true,
        contents_title: "Innhold".into(),
        project_title: false,
        contents_depth: Default::default(),
        own_page: true,
        add_missing_titles: true,
        groups: Default::default(),
        margins: Default::default(),
    });
    project.save().unwrap();
    assert!(app.move_document(3, 0).is_err());
    assert_eq!(app.visible, [2, 1, 3, 0]);
    app.open(&ctx, root.0.clone());
    let deadline = Instant::now() + Duration::from_secs(5);
    while app.job.is_some() {
        app.poll(&ctx);
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(app.order == Sort::Reading);
    assert_eq!(app.visible, [2, 1, 3, 0]);
    app.selection.marked.extend([0, 1, 2, 3]);
    let sources = app.targets();
    let mut options = publish::Export {
        combined: true,
        pattern: "Winter".into(),
        ..Default::default()
    };
    let preview = options.book(&sources, "Today", |_| true).unwrap();
    assert_eq!(preview.paper.page_count(), 6);
    let pdf = options
        .write_book(&sources, &out.0, "Today", |_| true, |_| false)
        .unwrap();
    let bytes = fs::read(pdf).unwrap();
    let preview_bytes = preview.paper.pdf().unwrap();
    let details = ark_desktop::pdf::inspect(&preview_bytes).unwrap();
    assert_eq!(details["metadata"]["Creator"], "Linje Binder");
    assert_eq!(details["metadata"]["Subject"], "Northern waters");
    let pages = (0..6)
        .map(|i| {
            let text = native::pdf_page_text(&bytes, i);
            assert_eq!(text, native::pdf_page_text(&preview_bytes, i));
            text
        })
        .collect::<Vec<_>>();
    assert!(
        pages[0].contains("Tide tables") && pages[0].contains("Jo Berg"),
        "{pages:?}"
    );
    assert!(pages[1].contains("Innhold"), "{pages:?}");
    let mut offset = 0;
    for (i, title) in ["First light", "An interlude", "Field notes", "Appendix"]
        .iter()
        .enumerate()
    {
        assert!(pages[i + 2].contains(title), "{pages:?}");
        offset += pages[1][offset..].find(title).unwrap() + title.len();
    }
    if let Some(dir) = std::env::var_os("ARK_STUDIO_SAMPLES") {
        fs::create_dir_all(&dir).unwrap();
        fs::write(Path::new(&dir).join("Publication.pdf"), bytes).unwrap();
    }
    options.front = project.rules.publication.clone();
    options.front.as_mut().unwrap().add_missing_titles = false;
    let missing = options.book(&sources, "Today", |_| true).unwrap();
    assert_eq!(missing.issues.len(), 1);
    assert!(missing.issues.first().unwrap().contains("Field notes.md"));
    options.front = Some(publication::Publication::from_settings(&Default::default()));
    assert_eq!(
        options
            .book(&sources, "Today", |_| true)
            .unwrap()
            .paper
            .page_count(),
        4
    );
    assert_eq!(
        options
            .preview(&sources[0], "Today")
            .unwrap()
            .paper
            .page_count(),
        1
    );
    for (name, text) in originals {
        assert_eq!(fs::read_to_string(root.0.join(name)).unwrap(), text);
    }
}

#[test]
fn combined_group_headings_only_change_the_contents() {
    use publication::{ContentsGroups, Publication};
    let root = Folder::new("grouped book");
    let originals = [
        ("Parts/A.md", "# Opening\n\n## Detail"),
        ("Parts/B.md", "# Safety"),
        ("Parts/C.md", "# Drills"),
    ];
    for (name, text) in originals {
        root.put(name, text);
    }
    let mut project = project::Project::open(&root.0).unwrap();
    let library = root.scan();
    let groups = &mut project.rules.categories;
    groups.create("", "General").unwrap();
    groups.create("General", "Training").unwrap();
    groups.assign(&[&library.entries[0]], "General").unwrap();
    groups
        .assign(
            &[&library.entries[1], &library.entries[2]],
            "General/Training",
        )
        .unwrap();
    let mut front = Publication::from_settings(&Default::default());
    front.contents = true;
    front.own_page = true;
    front.contents_depth = ContentsDepth::try_from(1).unwrap();
    let legacy = serde_json::to_string(&front).unwrap();
    assert!(!legacy.contains("groups"));
    assert!(serde_json::from_str::<Publication>(&legacy).unwrap() == front);
    front.groups = ContentsGroups::Categories;
    project.rules.publication = Some(front.clone());
    project.save().unwrap();
    let sources = root
        .scan()
        .entries
        .into_iter()
        .map(|e| e.source)
        .collect::<Vec<_>>();
    let render = |front| {
        let export = publish::Export {
            pattern: "Manual".into(),
            combined: true,
            front,
            ..Default::default()
        };
        let book = export.book(&sources, "Today", |_| true).unwrap();
        assert_eq!(book.paper.page_count(), 4);
        book.paper.pdf().unwrap()
    };
    let grouped = render(None);
    let toc = native::pdf_page_text(&grouped, 0);
    for label in ["General", "Training", "Opening", "Safety", "Drills"] {
        assert_eq!(toc.matches(label).count(), 1, "{toc}");
    }
    assert!(!toc.contains("Detail") && !toc.contains("Parts"));
    // PDF text extraction may group bold labels together. Check the visual
    // row order and destinations in the same page model used by the viewer.
    let chapters = publish::Export {
        pattern: "Manual".into(),
        combined: true,
        ..Default::default()
    }
    .book(&sources, "Today", |_| true)
    .unwrap();
    let mut heights = [0; 4];
    let mut rows = vec![];
    for y in 0..850 {
        if let Some(paper::PreviewLink::Internal(dest)) =
            chapters.paper.preview_link(0, 200., y as f64)
        {
            heights[dest.page] += 1;
            if rows.last() != Some(&dest.page) {
                rows.push(dest.page);
            }
        }
    }
    assert_eq!(rows, [1, 2, 3]);
    assert!(heights[1] > heights[3] && heights[2] > heights[3]);
    front.groups = ContentsGroups::Folders;
    let folders = render(Some(front.clone()));
    assert_eq!(
        native::pdf_page_text(&folders, 0).matches("Parts").count(),
        1
    );
    front.groups = ContentsGroups::None;
    let flat = render(Some(front));
    let text = native::pdf_page_text(&flat, 0);
    assert!(
        !text.contains("General")
            && !text.contains("Training")
            && !text.contains("Parts")
            && text.contains("Opening")
    );
    for page in 1..4 {
        let body = native::pdf_page_text(&flat, page);
        assert_eq!(body, native::pdf_page_text(&grouped, page));
        assert_eq!(body, native::pdf_page_text(&folders, page));
    }
    for (name, text) in originals {
        assert_eq!(fs::read_to_string(root.0.join(name)).unwrap(), text);
    }
    if let Some(dir) = std::env::var_os("ARK_STUDIO_SAMPLES") {
        fs::create_dir_all(&dir).unwrap();
        fs::write(PathBuf::from(dir).join("Grouped contents.pdf"), grouped).unwrap();
    }
}

#[test]
fn combined_cover_follows_only_automatic_project_titles() {
    let root = Folder::new("Cover title");
    root.put("Chapter.md", "# Introduction");
    let mut p = project::Project::open(&root.0).unwrap();
    p.values.name = "Original".into();
    let mut front = publication::Publication::from_settings(&Default::default());
    front.cover.enabled = true;
    front.project_title = true;
    p.rules.publication = Some(front.clone());
    p.save().unwrap();
    let cover = |override_front| {
        let export = publish::Export {
            pattern: "Filename".into(),
            combined: true,
            front: override_front,
            ..Default::default()
        };
        let book = export.book(&[root.first()], "Today", |_| true).unwrap();
        native::pdf_page_text(&book.paper.pdf().unwrap(), 0)
    };
    assert!(cover(None).contains("Original"));
    p.values.name = "Renamed".into();
    p.save().unwrap();
    assert!(cover(None).contains("Renamed"));
    front.project_title = false;
    assert!(cover(Some(front.clone())).contains("Filename"));
    front.cover.title = "Renamed".into();
    assert!(
        serde_json::to_value(&front)
            .unwrap()
            .get("project_title")
            .is_none()
    );
    p.rules.publication = Some(front);
    p.values.name = "New project".into();
    p.save().unwrap();
    assert!(cover(None).contains("Renamed"));
}

#[test]
fn combined_front_margins_are_independent_of_individual_pages() {
    use ark_desktop::document::{MarginFields, Settings};
    let root = Folder::new("Generated pages");
    let a = root.put("Åpning.md", "# Chapter one");
    root.put("B.md", "# Chapter two");
    let mut p = project::Project::open(&root.0).unwrap();
    p.rules.header = Some(MarginFields {
        left: "HEADMARK".into(),
        show_on_contents: true,
        ..Default::default()
    });
    p.rules.footer = Some(MarginFields {
        left: "FOOTMARK".into(),
        ..Default::default()
    });
    p.rules.contents = Some(true);
    let mut front = publication::Publication::from_settings(&Settings::default());
    front.cover.enabled = true;
    front.cover.title = "Cover title".into();
    front.contents = true;
    front.contents_title = "Index title".into();
    front.margins.title = [Some(true), Some(false)];
    front.margins.contents = [Some(false), Some(true)];
    p.rules.publication = Some(front.clone());
    p.save().unwrap();
    let sources = root
        .scan()
        .entries
        .into_iter()
        .map(|e| e.source)
        .collect::<Vec<_>>();
    let mut export = publish::Export {
        pattern: "Combined".into(),
        ..Default::default()
    };
    let pdf = export
        .preview(&sources[0], "Today")
        .unwrap()
        .paper
        .pdf()
        .unwrap();
    let toc = native::pdf_page_text(&pdf, 0);
    assert!(
        toc.contains("HEADMARK") && !toc.contains("FOOTMARK"),
        "{toc}"
    );
    export.combined = true;
    for (title, contents) in [(true, true), (true, false), (false, true), (false, false)] {
        if !(title && contents) {
            front.cover.enabled = title;
            front.contents = contents;
            export.front = Some(front.clone());
        }
        let book = export.book(&sources, "Today", |_| true).unwrap();
        let body = usize::from(title) + usize::from(contents);
        assert_eq!(book.paper.page_count(), body + 2);
        let bytes = book.paper.pdf().unwrap();
        for i in 0..body + 2 {
            let page = native::pdf_page_text(&bytes, i);
            assert_eq!(
                page.contains("HEADMARK"),
                i >= body || (title && i == 0),
                "{page}"
            );
            assert_eq!(
                page.contains("FOOTMARK"),
                i >= body || (contents && i == usize::from(title)),
                "{page}"
            );
        }
        if let Some(dir) = std::env::var_os("ARK_STUDIO_SAMPLES") {
            fs::create_dir_all(&dir).unwrap();
            fs::write(
                Path::new(&dir).join(format!("Book-{title}-{contents}.pdf")),
                bytes,
            )
            .unwrap();
        }
    }
    apply(
        &sources[0],
        &Changes {
            header: Some(MarginFields {
                left: "EXCEPTION".into(),
                ..Default::default()
            }),
            ..Default::default()
        },
    )
    .unwrap();
    let sources = root
        .scan()
        .entries
        .into_iter()
        .map(|e| e.source)
        .collect::<Vec<_>>();
    export.front = None;
    let book = export
        .book(&sources, "Today", |_| true)
        .unwrap()
        .paper
        .pdf()
        .unwrap();
    assert!(native::pdf_page_text(&book, 0).contains("HEADMARK"));
    assert!(native::pdf_page_text(&book, 2).contains("EXCEPTION"));
    assert!(native::pdf_page_text(&book, 3).contains("HEADMARK"));
    assert_eq!(Document::load(a).unwrap().text, "# Chapter one");
    assert!(
        project::Project::open(&root.0)
            .unwrap()
            .rules
            .publication
            .unwrap()
            .contents
    );
}

#[test]
fn combined_book_keeps_numbered_titles_and_limits_local_contents_to_each_file() {
    let root = Folder::new("Placed pages");
    root.put("A.md","<!-- linje:document\n{\"title_pages\":{\"1\":{\"title\":\"Section A\"}}}\n-->\n\n# First\n\n<!-- linje:pagebreak -->\n\n<!-- linje:contents -->\n\n<!-- linje:pagebreak -->\n\nBody\n\n<!-- linje:title 1 -->\n\n<!-- linje:contents local 2 | Chapter list -->\n\n## Inside\n\n## SkipMe {-toc}");
    root.put("B.md", "## Outside");
    let mut front = publication::Publication::from_settings(&Default::default());
    front.cover.enabled = true;
    front.cover.title = "Whole book".into();
    front.contents = true;
    front.contents_title = "Index".into();
    front.own_page = true;
    let mut sources: Vec<_> = root.scan().entries.into_iter().map(|e| e.source).collect();
    sources.sort_by_key(|s| s.path.clone());
    let options = publish::Export {
        combined: true,
        front: Some(front),
        ..Default::default()
    };
    let book = options.book(&sources, "Today", |_| true).unwrap();
    let pdf = book.paper.pdf().unwrap();
    let page = |i| native::pdf_page_text(&pdf, i);
    assert_eq!(book.paper.page_count(), 6);
    assert!(page(0).contains("Whole book"));
    assert!(page(1).contains("Inside") && page(1).contains("Outside"));
    assert!(page(2).contains("Body") && !page(2).contains("Index"));
    assert!(page(3).contains("Section A"));
    assert!(
        page(4).contains("Chapter list")
            && !page(1).contains("SkipMe")
            && page(4).matches("SkipMe").count() == 1
            && page(4).matches("Inside").count() == 2
            && !page(4).contains("Outside")
    );
    assert!(page(5).contains("Outside"));
}

#[test]
fn numbered_title_pages_stay_local_to_each_chapter() {
    let root = Folder::new("Title numbers");
    for name in ["Nord", "Vest"] {
        root.put(
            &format!("{name}.md"),
            &format!(
                r#"<!-- linje:document
{{"title_pages":{{"1":{{"title":"{name}"}},"2":{{"title":"Tillegg {name}"}}}}}}
-->

<!-- linje:title 1 -->

# Start

<!-- linje:title 2 -->"#
            ),
        );
    }
    let mut sources: Vec<_> = root.scan().entries.into_iter().map(|e| e.source).collect();
    sources.sort_by_key(|s| s.path.clone());
    let options = publish::Export {
        combined: true,
        ..Default::default()
    };
    let book = options.book(&sources, "Today", |_| true).unwrap();
    let pdf = book.paper.pdf().unwrap();
    assert_eq!(book.paper.page_count(), 6);
    for (i, name) in [
        (0, "Nord"),
        (2, "Tillegg Nord"),
        (3, "Vest"),
        (5, "Tillegg Vest"),
    ] {
        assert!(native::pdf_page_text(&pdf, i).contains(name), "{name}");
    }
}

#[test]
fn generated_headings_use_individual_covers_and_ignore_code_examples() {
    let root = Folder::new("Headings");
    root.put("A.md", "<!-- linje:document\n{\"title_page\":{\"enabled\":true,\"title\":\"Own title\"}}\n-->\n\nPlain chapter.");
    root.put("B.md", "~~~md\n# Not a heading\n~~~");
    root.put(
        "C.md",
        "<!-- linje:document\n{\"studio\":{\"name\":\"Named chapter\"}}\n-->\n\nNo heading.",
    );
    root.put("D.md", "# Existing");
    let files = root.scan();
    let mut front = publication::Publication::from_settings(&Default::default());
    front.cover.enabled = true;
    front.cover.title = "Book title".into();
    front.add_missing_titles = true;
    let options = publish::Export {
        combined: true,
        front: Some(front),
        ..Default::default()
    };
    let sources = files
        .entries
        .into_iter()
        .map(|e| e.source)
        .collect::<Vec<_>>();
    let result = options.book(&sources, &paper::today(), |_| true).unwrap();
    assert_eq!(
        result.generated_titles,
        ["A.md → Own title", "B.md → B", "C.md → Named chapter"]
    );
}

#[test]
fn exported_book_keeps_short_notes_in_table_and_body() {
    let folder = Folder::new("Målinger");
    let out = Folder::new("PDF");
    folder.put("01.md","# Volum\n\n| Post | Resultat |\n| --- | ---: |\n| Volum[^1] | **30,00 m³** |\n\n[^1]: Anslag");
    folder.put("02.md", "# Kilder\n\nKilde[^1]\n\n[^1]: SSB.");
    let mut items = folder
        .scan()
        .entries
        .into_iter()
        .map(|e| e.source)
        .collect::<Vec<_>>();
    items.sort_by_key(|s| s.path.clone());
    let export = publish::Export {
        combined: true,
        pattern: "Bok".into(),
        ..Default::default()
    };
    let pdf = fs::read(
        export
            .write_book(&items, &out.0, "Today", |_| true, |_| false)
            .unwrap(),
    )
    .unwrap();
    for (page, label, note) in [(0, "Volum1", "Anslag"), (1, "Kilde2", "SSB.")] {
        let text = native::pdf_page_text(&pdf, page);
        assert!(
            text.contains(note) && text.split_whitespace().collect::<String>().contains(label),
            "{text}"
        );
    }
}

#[test]
fn pdf_covers_are_independent_for_chapters_and_project_and_pin_approval() {
    use ark_desktop::document::PdfCover;
    let root = Folder::new("PDF forside");
    let a = root.put("Kapittel/A.md", "# First");
    let cover = root.0.join("Kapittel/Årets bok.pdf");
    let create = |text: &str| {
        let doc = Document::from_markdown(text);
        paper::Paper::compose(
            &doc,
            &ark_desktop::markdown::parse(text, None),
            "Today",
            None,
            None,
        )
        .pdf()
        .unwrap()
    };
    fs::write(&cover, create("# Chapter PDF")).unwrap();
    let changes = Changes {
        cover: Some(update::CoverChange::Pdf(
            PdfCover::select(&cover, None, &Default::default()).unwrap(),
        )),
        status: Some(Stage::Approved),
        approved_by: Some("Avery".into()),
        approval_date: Some("2026-12-01".into()),
        ..Default::default()
    };
    apply(&root.first(), &changes).unwrap();
    assert_eq!(root.scan().entries[0].status(), "Approved");
    let loaded = Document::load(a).unwrap();
    assert_eq!(
        loaded.settings.title_page.imported().unwrap().path,
        "Årets bok.pdf"
    );
    let chapter = publish::Preview::load(&root.first(), "Today").unwrap();
    assert_eq!(chapter.paper.page_count(), 2);
    root.put("Kapittel/B.md", "# Second");
    let sources = || {
        root.scan()
            .entries
            .into_iter()
            .map(|e| e.source)
            .collect::<Vec<_>>()
    };
    let mut export = publish::Export {
        combined: true,
        pattern: "Bok".into(),
        ..Default::default()
    };
    assert_eq!(
        export
            .book(&sources(), "Today", |_| true)
            .unwrap()
            .paper
            .page_count(),
        2
    );
    let mut project = project::Project::open(&root.0).unwrap();
    let path = root.0.join("Hele boken.pdf");
    fs::write(&path, create("# Project PDF")).unwrap();
    let mut front = publication::Publication::from_settings(&Default::default());
    front.cover.enabled = true;
    front.cover.pdf =
        Some(PdfCover::select(&path, Some(&project.path), &Default::default()).unwrap());
    front.contents = true;
    project.rules.publication = Some(front);
    project.save().unwrap();
    let book = export.book(&sources(), "Today", |_| true).unwrap();
    assert_eq!(book.paper.page_count(), 4);
    let bytes = book.paper.pdf().unwrap();
    #[cfg(target_os = "macos")]
    assert!(native::pdf_page_text(&bytes, 0).contains("Project PDF"));
    assert!(native::pdf_page_text(&bytes, 2).contains("First"));
    export.layout.landscape = Some(true);
    assert!(export.book(&sources(), "Today", |_| true).is_err());
    fs::write(cover, create("# Replacement")).unwrap();
    assert!(root.scan().entries[0].changed);
    assert!(chapter.paper.pdf().is_err());
    fs::remove_file(&path).unwrap();
    assert!(book.paper.pdf().is_err());
}

#[test]
fn book_notes_keep_each_files_placement_for_the_same_markdown_label() {
    let root = Folder::new("Notes");
    root.put("A.md", "<!-- linje:document\n{\"notes\":{\"overrides\":{\"x\":\"document\"}}}\n-->\n\n# Alpha\n\nSee[^x].\n\n[^x]: Book source.");
    root.put("B.md", "# Beta\n\nSee[^x].\n\n[^x]: Local source.");
    let sources = root
        .scan()
        .entries
        .into_iter()
        .map(|e| e.source)
        .collect::<Vec<_>>();
    let book = publish::Export {
        combined: true,
        ..Default::default()
    }
    .book(&sources, "Today", |_| true)
    .unwrap();
    let pdf = book.paper.pdf().unwrap();
    assert!(!native::pdf_page_text(&pdf, 0).contains("Book source"));
    let second = native::pdf_page_text(&pdf, 1);
    assert!(
        second.contains("Book source") && second.contains("Local source"),
        "{second}"
    );
}

#[test]
fn saved_book_preview_follows_chapter_saves_without_changing_selection() {
    let root = Folder::new("Book view");
    let path = root.put("A.md", "# First");
    root.put("B.md", "# Last");
    let ctx = Context::default();
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.library = root.scan();
    app.select(Some(1));
    app.refresh_book();
    let pdf = |s: &Studio| {
        s.book_preview
            .as_ref()
            .unwrap()
            .as_ref()
            .unwrap()
            .paper
            .pdf()
            .unwrap()
    };
    assert!(native::pdf_page_text(&pdf(&app), 0).contains("First"));
    fs::write(&path, "# Revised").unwrap();
    app.refresh_book();
    assert!(app.book_preview.as_ref().unwrap().is_err());
    app.library = root.scan();
    app.refresh_book();
    assert!(native::pdf_page_text(&pdf(&app), 0).contains("Revised"));
    assert_eq!(app.selection.current, Some(1));
}

#[test]
fn repeated_book_previews_resolve_notes_and_links_in_the_current_order() {
    let root = Folder::new("Book order");
    root.put(
        "A.md",
        "# Start\n\n[Next](B.md#end)[^a].\n\n[^a]: First note.",
    );
    root.put(
        "B.md",
        "# End\n\n[Back](A.md#start)[^a].\n\n[^a]: Second note.",
    );
    let mut sources: Vec<_> = root.scan().entries.into_iter().map(|e| e.source).collect();
    let mut layout = publish::BookLayout::default();
    let export = publish::Export {
        combined: true,
        ..Default::default()
    };
    for _ in 0..3 {
        let warm = Preview::saved_book(&sources, "Today", &mut layout).unwrap();
        let fresh = export.book(&sources, "Today", |_| true).unwrap();
        assert_eq!(warm.issues, fresh.issues);
        assert!(warm.issues.is_empty(), "{:?}", warm.issues);
        assert_eq!(warm.paper.page_count(), 2);
        let pdf = warm.paper.pdf().unwrap();
        let expected = fresh.paper.pdf().unwrap();
        for page in 0..2 {
            assert_eq!(
                warm.paper.inspect_layout(page + 1).unwrap(),
                fresh.paper.inspect_layout(page + 1).unwrap()
            );
            assert_eq!(
                native::pdf_page_text(&pdf, page),
                native::pdf_page_text(&expected, page)
            );
        }
        sources.reverse();
    }
}

#[test]
fn book_links_follow_files_and_local_headings_after_reordering() {
    use ark_desktop::paper::PreviewLink;
    let root = Folder::new("Chapter navigation");
    let text = "# Mål\n\n[Second heading](../B/Bl%C3%A5%20plan.md#m%C3%A5l-1)\n\n[No heading](../C.md)\n\n[Website](https://example.org/chapter.md#test)";
    let original = root.put("A/Start.md", text);
    root.put("B/Blå plan.md", "# Mål\n\n[Local heading](#m%C3%A5l)\n\n## Mål\n\n| Link |\n| --- |\n| [Back](../A/Start.md) |");
    root.put("C.md", "Text only");
    let mut sources: Vec<_> = root.scan().entries.into_iter().map(|e| e.source).collect();
    sources.sort_by_key(|s| s.path.clone());
    let mut options = publish::Export::default();
    options.layout.contents = Some(false);
    for (start, other, plain) in [(0, 1, 2), (2, 1, 0)] {
        let book = options.book(&sources, "Today", |_| true).unwrap();
        assert!(book.issues.is_empty(), "{:?}", book.issues);
        let paper = &book.paper;
        assert_eq!(paper.page_count(), 3);
        let links = |page| {
            let mut targets = vec![];
            for y in (0..paper.dimensions().1 as usize).step_by(3) {
                for x in (0..paper.dimensions().0 as usize).step_by(8) {
                    if let Some(PreviewLink::Internal(dest)) =
                        paper.preview_link(page, x as f64, y as f64)
                    {
                        let target = (dest.page, dest.y);
                        if !targets.contains(&target) {
                            targets.push(target);
                        }
                    }
                }
            }
            targets
        };
        let a = links(start);
        let b = links(other);
        assert_eq!(a.iter().map(|t| t.0).collect::<Vec<_>>(), [other, plain]);
        assert_eq!(b.iter().map(|t| t.0).collect::<Vec<_>>(), [other, start]);
        assert!(a[0].1 > b[0].1);
        let bytes = paper.pdf().unwrap();
        assert_eq!(ark_desktop::pdf::inspect(&bytes).unwrap()["links"], 5);
        if let Some(dir) = std::env::var_os("ARK_STUDIO_SAMPLES") {
            fs::create_dir_all(&dir).unwrap();
            fs::write(Path::new(&dir).join(format!("Links-{start}.pdf")), bytes).unwrap();
        }
        sources.reverse();
    }
    assert_eq!(fs::read_to_string(original).unwrap(), text);
}

#[test]
fn book_links_warn_about_missing_files_or_headings_without_opening_them() {
    let root = Folder::new("Missing chapter");
    root.put("Start.md", "# Start\n\n[Missing](Other.md#missing)\n\n[Not selected](Hidden.md)\n\n[Unrelated](picture.png)");
    root.put("Other.md", "# Other");
    root.put("Hidden.md", "# Private");
    let sources: Vec<_> = root
        .scan()
        .entries
        .into_iter()
        .map(|e| e.source)
        .filter(|s| s.relative != Path::new("Hidden.md"))
        .collect();
    let options = publish::Export::default();
    let preview = options.book(&sources, "Today", |_| true).unwrap();
    assert_eq!(preview.issues.len(), 2, "{:?}", preview.issues);
    for key in ["Other.md#missing", "Hidden.md"] {
        assert!(preview.problems().contains(key), "{}", preview.problems());
    }
    let details = ark_desktop::pdf::inspect(&preview.paper.pdf().unwrap()).unwrap();
    assert_eq!(details["links"], 0);
    let output = Folder::new("Declined");
    assert!(
        options
            .write_book(&sources, &output.0, "Today", |_| true, |_| false)
            .is_err()
    );
    assert_eq!(fs::read_dir(&output.0).unwrap().count(), 0);
}
