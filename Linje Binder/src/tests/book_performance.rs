use super::*;
use std::fmt::Write;

fn chapter(number: usize, revision: usize) -> String {
    // Let the book paginate naturally. Distinct paragraphs prevent the line
    // cache from treating the entire manuscript as one repeated paragraph.
    let mut text = format!("# Kapittel {number:03} utgave {revision}\n\n");
    for i in 0..52 {
        writeln!(
            text,
            "Avsnitt {number:03}.{i:02}. {}\n",
            "En linje med norske tegn og en **utheving**. ".repeat(4)
        )
        .unwrap();
    }
    text
}

fn frame(app: &mut Studio, ctx: &Context) {
    // PageView must rasterize a visible page again after each edit or jump.
    assert!(draw(app, ctx, 1200., vec![]));
}

fn draw(app: &mut Studio, ctx: &Context, width: f32, events: Vec<egui::Event>) -> bool {
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, 800.),
            )),
            events,
            ..Default::default()
        },
        |root| app.frame(root),
    );
    let rendered = output
        .textures_delta
        .set
        .values()
        .flatten()
        .any(|delta| delta.image.height() > 400);
    output.textures_delta.clear();
    rendered
}

fn paper(app: &Studio) -> &paper::Paper {
    &app.book_preview.as_ref().unwrap().as_ref().unwrap().paper
}

fn open_book(root: &Folder) -> (Context, Studio, Duration) {
    let ctx = Context::default();
    ctx.enable_accesskit();
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.root = Some(root.0.clone());
    app.library = root.scan();
    app.filter();
    app.select(Some(0));
    app.selection.marked.insert(0);
    app.was_focused = true;
    app.book_view.zoom = ark_desktop::toolbar::Zoom::Fixed(1.);
    let start = Instant::now();
    app.switch_view(ui::View::Book);
    let first = start.elapsed();
    frame(&mut app, &ctx);
    (ctx, app, first)
}

// Independently compose the publication from disk, outside the timings.
fn assert_matches_publication(app: &Studio, root: &Folder) {
    let sources: Vec<_> = root.scan().entries.into_iter().map(|e| e.source).collect();
    let published = publish::Export {
        combined: true,
        ..Default::default()
    }
    .book(&sources, &app.date, |_| true)
    .unwrap();
    let pages = paper(app).page_count();
    assert_eq!(published.paper.page_count(), pages);
    for number in 1..=pages {
        assert_eq!(
            paper(app).inspect_layout(number).unwrap(),
            published.paper.inspect_layout(number).unwrap(),
            "page {number}"
        );
    }
}

// Simulate returning to Binder after another application saved an unselected
// chapter. The driver polls the production folder check and scan workers.
fn refresh(app: &mut Studio, ctx: &Context) -> [Duration; 4] {
    let start = Instant::now();
    app.was_focused = false;
    while app.job.is_none() {
        assert!(start.elapsed() < Duration::from_secs(60), "{}", app.notice);
        app.check_workspace(ctx, true);
        app.was_focused = true;
        if app.job.is_none() {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    let ready = loop {
        assert!(start.elapsed() < Duration::from_secs(60), "{}", app.notice);
        let tick = Instant::now();
        app.poll(ctx);
        if app.job.is_none() {
            break tick;
        }
        std::thread::sleep(Duration::from_millis(1));
    };
    let update = ready.elapsed();
    let paint = Instant::now();
    frame(app, ctx);
    [ready - start, update, paint.elapsed(), start.elapsed()]
}

fn navigate(app: &mut Studio, ctx: &Context, page: usize, scale: f32) -> [Duration; 4] {
    let start = Instant::now();
    app.book_sync.destination = Some(paper::PagePosition { page, y: 250. });
    frame(app, ctx);
    let jump = start.elapsed();
    assert!(app.book_sync.destination.is_none());
    let wheel = Instant::now();
    draw(
        app,
        ctx,
        1200.,
        vec![
            egui::Event::PointerMoved(egui::pos2(830., 310.)),
            egui::Event::MouseWheel {
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0., -320.),
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    let scroll = wheel.elapsed();
    let zoom = Instant::now();
    app.book_view.zoom = ark_desktop::toolbar::Zoom::Fixed(scale);
    draw(app, ctx, 1200., vec![]);
    let zoom = zoom.elapsed();
    let resize = Instant::now();
    draw(app, ctx, 960., vec![]);
    let resize = resize.elapsed();
    draw(app, ctx, 1200., vec![]);
    [jump, scroll, zoom, resize]
}

fn report(pages: usize, names: [&str; 4], samples: [[Duration; 7]; 4]) {
    for (name, mut values) in names.into_iter().zip(samples) {
        values.sort_unstable();
        println!(
            "{pages},{name},median_ms={:.2},max_ms={:.2}",
            values[3].as_secs_f64() * 1000.,
            values[6].as_secs_f64() * 1000.
        );
    }
}

#[test]
fn returning_to_document_shows_the_updated_chapter_and_search_hit() {
    let root = Folder::new("Book selection");
    let first = root.put("A.md", "# Before\n\nSøkeord.");
    root.put("B.md", "# Other");
    let (ctx, mut app, _) = open_book(&root);
    app.start_search();
    app.search.query = "søkeord".into();
    app.rebuild_search();
    fs::write(&first, "# After\n\n<!-- linje:pagebreak -->\n\nSøkeord.").unwrap();
    refresh(&mut app, &ctx);
    assert_eq!(paper(&app).page_count(), 3);
    assert!(app.preview.is_none());
    assert!(app.sync.highlight.is_none());
    app.switch_view(ui::View::Document);
    frame(&mut app, &ctx);
    assert_eq!(app.selected().unwrap().source.path, first);
    let chapter = &app.preview.as_ref().unwrap().as_ref().unwrap().paper;
    assert_eq!(chapter.page_count(), 2);
    assert_eq!(
        chapter.inspect_layout(1).unwrap()["headings"][0]["title"],
        "After"
    );
    assert_eq!(app.sync.highlight.unwrap().0.page, 1);
}

#[test]
fn saved_chapter_reflows_following_content_in_the_open_book() {
    let root = Folder::new("Reflow");
    root.put("A.md", "# Start\n\nFirst paragraph.");
    let middle = root.put("B.md", "# Middle\n\nOriginal paragraph.");
    root.put("C.md", "# End\n\nLast **paragraph**.");
    let (ctx, mut app, _) = open_book(&root);
    assert_eq!(paper(&app).page_count(), 3);
    for (chapter, pages) in [
        (
            "# Middle\n\nNew text.\n\n<!-- linje:pagebreak -->\n\nExtra page.",
            4,
        ),
        ("# Short\n\nBack to one page.", 3),
    ] {
        fs::write(&middle, chapter).unwrap();
        refresh(&mut app, &ctx);
        assert_eq!(paper(&app).page_count(), pages);
        assert_eq!(
            paper(&app).inspect_layout(pages).unwrap()["headings"][0]["title"],
            "End"
        );
        assert_matches_publication(&app, &root);
    }
}

#[test]
#[ignore = "measure saved chapter to book preview in an optimized build"]
fn saved_chapter_book_refresh() {
    for chapters in [2, 20, 100] {
        let root = Folder::new("Book refresh");
        project::Project::open(&root.0).unwrap().save().unwrap();
        let paths: Vec<_> = (0..chapters)
            .map(|i| root.put(&format!("{i:03}.md"), &chapter(i, 0)))
            .collect();
        let (ctx, mut app, first) = open_book(&root);
        let pages = paper(&app).page_count();
        println!("Book {chapters} chapters, {pages} pages, initial layout {first:?}");
        let middle = chapters / 2;
        // Font metrics can move a chapter to another page on Windows.
        let title = format!("Kapittel {middle:03} utgave 0");
        let page = (0..pages)
            .find(|&p| paper(&app).inspect_layout(p + 1).unwrap()["headings"][0]["title"] == title)
            .expect("the changed chapter must be present before editing");
        app.book_sync.destination = Some(paper::PagePosition { page, y: 0. });
        frame(&mut app, &ctx);

        let mut samples = [[Duration::ZERO; 7]; 4];
        for run in 0..7 {
            let revision = run + 1;
            fs::write(&paths[middle], chapter(middle, revision)).unwrap();
            for (sample, elapsed) in samples.iter_mut().zip(refresh(&mut app, &ctx)) {
                sample[run] = elapsed;
            }
            assert_eq!(app.selected().unwrap().source.path, paths[0]);
            assert!(app.selection.marked.contains(&0));
            assert_eq!(app.book_view.zoom, ark_desktop::toolbar::Zoom::Fixed(1.));
            assert_eq!(paper(&app).page_count(), pages);
            let layout = paper(&app).inspect_layout(page + 1).unwrap();
            assert_eq!(
                layout["headings"][0]["title"],
                format!("Kapittel {middle:03} utgave {revision}")
            );
        }
        report(
            pages,
            ["detect_scan", "update", "first_frame", "total"],
            samples,
        );
        assert_matches_publication(&app, &root);
        for run in 0..7 {
            let target = if run % 2 == 0 { 0 } else { pages - 2 };
            let timings = navigate(&mut app, &ctx, target, 0.85 + run as f32 * 0.1);
            for (sample, elapsed) in samples.iter_mut().zip(timings) {
                sample[run] = elapsed;
            }
        }
        report(pages, ["jump", "scroll", "zoom", "resize"], samples);
    }
}
