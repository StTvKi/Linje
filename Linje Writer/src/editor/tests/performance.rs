use super::*;
use std::fmt::Write;

fn manuscript(count: usize) -> (String, usize) {
    let mut text = String::new();
    let mut middle = 0;
    for i in 0..count {
        if i == count / 2 {
            middle = text.chars().count();
        }
        writeln!(
            text,
            "Avsnitt {i}. {}\n",
            "En linje med norske tegn og en **utheving**. ".repeat(4)
        )
        .unwrap();
    }
    (text, middle)
}

fn open_manuscript(count: usize) -> (Editor, egui::Context, String, usize) {
    let (text, middle) = manuscript(count);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    editor
        .replace_document(&ctx, Document::from_markdown(&text))
        .unwrap();
    editor
        .tab
        .md_mut()
        .select_in_document(&ctx, middle..middle, true);
    for _ in 0..3 {
        accessible_frame(&mut editor, &ctx, vec![]);
    }
    (editor, ctx, text, middle)
}

fn paragraph(tree: &egui::accesskit::TreeUpdate, number: usize) -> egui::Pos2 {
    let prefix = format!("Avsnitt {number}.");
    let bounds = tree
        .nodes
        .iter()
        .find_map(|(_, node)| {
            (node.role() == egui::accesskit::Role::TextRun && node.value()?.starts_with(&prefix))
                .then(|| node.bounds())
                .flatten()
        })
        .expect("the paragraph at the reading position");
    assert!(bounds.y0 >= 0. && bounds.y1 <= 750., "{bounds:?}");
    egui::pos2(
        bounds.x0 as f32 + 4.,
        ((bounds.y0 + bounds.y1) * 0.5) as f32,
    )
}

#[test]
#[ignore = "measure continuous resizing and completion in an optimized build"]
fn source_resize() {
    let (mut editor, ctx, _, middle) = open_manuscript(6000);
    let anchor = editor.tab.md().scroll_sync.editor_anchor.unwrap();
    let mut frames = Vec::new();
    for width in [1080., 1060., 1040., 1020., 1000., 980., 960.] {
        let start = Instant::now();
        let tree = accessible_frame_at_width(&mut editor, &ctx, vec![], width);
        frames.push(start.elapsed());
        paragraph(&tree, 3000);
        assert_eq!(editor.tab.md().scroll_sync.editor_anchor, Some(anchor));
    }
    let start = Instant::now();
    let mut passes = 0;
    while editor.tab.md().reflow_pending() {
        assert!(passes < 32);
        let tree = accessible_frame_at_width(&mut editor, &ctx, vec![], 960.);
        paragraph(&tree, 3000);
        passes += 1;
    }
    let elapsed = start.elapsed();
    frames.sort_unstable();
    println!(
        "resize median {:?}, max {:?}, settled in {passes} more frames and {elapsed:?}",
        frames[3], frames[6]
    );
    assert_eq!(editor.tab.md().scroll_sync.caret, Some(middle));
}

#[test]
fn click_and_type_while_the_rest_of_the_source_is_wrapping() {
    let (mut editor, ctx, text, middle) = open_manuscript(1600);
    let tree = accessible_frame_at_width(&mut editor, &ctx, vec![], 960.);
    // Click a visible row while earlier paragraphs still have the previous
    // width. The click must land on the source character shown on screen.
    let pos = paragraph(&tree, 800);
    assert!(editor.tab.md().reflow_pending());
    for pressed in [true, false] {
        accessible_frame_at_width(
            &mut editor,
            &ctx,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
            960.,
        );
    }
    let caret = editor.tab.md().scroll_sync.caret.unwrap();
    assert!(caret.abs_diff(middle) <= 1, "{caret} vs {middle}");
    accessible_frame_at_width(&mut editor, &ctx, vec![egui::Event::Text("ø".into())], 960.);
    assert!(!editor.tab.md().reflow_pending());
    assert_eq!(editor.tab.md().document.text.chars().nth(caret), Some('ø'));
    accessible_frame_at_width(&mut editor, &ctx, vec![history_shortcut(false)], 960.);
    assert_eq!(editor.tab.md().document.text, text);
    assert!(!editor.tab.md().document.dirty());

    let pos = paragraph(&accessible_frame(&mut editor, &ctx, vec![]), 800);
    assert!(editor.tab.md().reflow_pending());
    let end = pos + egui::vec2(42., 0.);
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    accessible_frame(
        &mut editor,
        &ctx,
        vec![egui::Event::PointerMoved(pos), button(pos, true)],
    );
    accessible_frame(&mut editor, &ctx, vec![egui::Event::PointerMoved(end)]);
    accessible_frame(&mut editor, &ctx, vec![button(end, false)]);
    let selection = TextEditState::load(&ctx, Editor::text_id())
        .unwrap()
        .cursor
        .char_range()
        .unwrap()
        .as_sorted_char_range();
    assert!(
        selection.start.0.abs_diff(middle) <= 1
            && (middle + 2..middle + 10).contains(&selection.end.0),
        "{selection:?} vs {middle}"
    );
}

fn wait_for_preview(editor: &mut Editor, ctx: &egui::Context, start: Instant) -> Duration {
    let mut layout = Duration::ZERO;
    while let Some(deadline) = editor.tab.md().next_layout {
        assert!(start.elapsed() < Duration::from_secs(60));
        thread::sleep(deadline.saturating_duration_since(Instant::now()));
        let tick = Instant::now();
        editor.update_layout(ctx);
        layout += tick.elapsed();
        if editor.tab.md().parse_job.is_some() {
            thread::sleep(Duration::from_millis(1));
        }
    }
    assert_eq!(
        editor.tab.md().parsed_revision,
        editor.tab.md().source_revision
    );
    layout
}

// Exercise the split editor and the real parser thread. The test driver
// stands in for the event loop, so no window or user files are required.
#[test]
#[ignore = "measure input through preview in an optimized build"]
fn input_to_preview() {
    for count in [120, 1200, 6000] {
        let (text, middle) = manuscript(count);
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
        let open = Instant::now();
        editor
            .replace_document(&ctx, Document::from_markdown(&text))
            .unwrap();
        let open = open.elapsed();
        #[cfg(target_os = "macos")]
        let opened_bytes = footprint();
        editor
            .tab
            .md_mut()
            .select_in_document(&ctx, middle..middle, true);
        accessible_frame(&mut editor, &ctx, vec![]);
        let pages = editor.tab.md().paper.page_count();
        println!("Editing {pages} pages, {count} unique paragraphs");
        println!("{pages},open_ms={:.2}", open.as_secs_f64() * 1000.);
        #[cfg(target_os = "macos")]
        let first_bytes = footprint();
        let mut samples = [[0.; 7]; 7];
        for run in 0..7 {
            let revision = editor.tab.md().source_revision;
            let start = Instant::now();
            accessible_frame(&mut editor, &ctx, vec![egui::Event::Text("ø".into())]);
            let input = start.elapsed();
            assert_ne!(revision, editor.tab.md().source_revision);
            let layout = wait_for_preview(&mut editor, &ctx, start);
            let paint = Instant::now();
            accessible_frame(&mut editor, &ctx, vec![]);
            let first_frame = paint.elapsed();
            let total = start.elapsed();
            let scroll = Instant::now();
            accessible_frame(
                &mut editor,
                &ctx,
                vec![
                    egui::Event::PointerMoved(egui::pos2(830., 310.)),
                    egui::Event::MouseWheel {
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Unknown,
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(0., -320.),
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
            let scroll = scroll.elapsed();
            let zoom = Instant::now();
            editor.tab.md_mut().view.zoom = toolbar::Zoom::Fixed(0.8 + run as f32 * 0.1);
            accessible_frame(&mut editor, &ctx, vec![]);
            let zoom = zoom.elapsed();
            let resize = Instant::now();
            accessible_frame_at_width(&mut editor, &ctx, vec![], 960.);
            let resize = resize.elapsed();
            accessible_frame(&mut editor, &ctx, vec![]);
            for (sample, elapsed) in
                samples
                    .iter_mut()
                    .zip([input, layout, first_frame, total, scroll, zoom, resize])
            {
                sample[run] = elapsed.as_secs_f64() * 1000.;
            }
        }
        let tab = editor.tab.md();
        #[cfg(target_os = "macos")]
        println!(
            "{pages},footprint_bytes,opened={opened_bytes},first_frame={first_bytes},edited={}",
            footprint()
        );
        let fresh = Instant::now();
        let published = Paper::compose(
            &tab.document,
            &tab.blocks,
            &tab.date,
            Some(&tab.remote_images),
            editor.preferences.proofing_language.identifier(),
        );
        println!(
            "{pages},compose_ms={:.2}",
            fresh.elapsed().as_secs_f64() * 1000.
        );
        assert_eq!(tab.paper.page_count(), published.page_count());
        for page in 1..=published.page_count() {
            assert_eq!(
                tab.paper.inspect_layout(page).unwrap(),
                published.inspect_layout(page).unwrap(),
                "page {page}"
            );
        }

        // Jump far enough that the previous frame has no texture for the target.
        let mut jumps = [0.; 7];
        for (run, elapsed) in jumps.iter_mut().enumerate() {
            let page = if run % 2 == 0 { 0 } else { pages - 2 };
            let start = Instant::now();
            editor.tab.md_mut().scroll_sync.destination =
                Some(paper::PagePosition { page, y: 250. });
            let tree = accessible_frame(&mut editor, &ctx, vec![]);
            *elapsed = start.elapsed().as_secs_f64() * 1000.;
            let label = tr_format!("PDF page {}", "PDF-side {}", page + 1);
            assert!(tree.nodes.iter().any(|(_, n)| n.label() == Some(&label)));
        }
        for (name, mut values) in [
            "input",
            "layout",
            "first_frame",
            "total",
            "scroll",
            "zoom",
            "resize",
            "jump",
        ]
        .into_iter()
        .zip(samples.into_iter().chain([jumps]))
        {
            values.sort_by(f64::total_cmp);
            println!(
                "{pages},{name},median_ms={:.2},max_ms={:.2}",
                values[3], values[6]
            );
        }
    }
}

// Several complete parser updates and repeated resizing used to leave
// successive allocations of the source colour buffer resident on macOS.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "measure styled source memory in an isolated macOS release test process"]
fn styled_source_memory() {
    let (mut editor, ctx, _, _) = open_manuscript(6000);
    let mut warm = 0;
    for edit in 1..=32 {
        accessible_frame(&mut editor, &ctx, vec![egui::Event::Text("ø".into())]);
        wait_for_preview(&mut editor, &ctx, Instant::now());
        accessible_frame(&mut editor, &ctx, vec![]);
        if edit > 16 {
            editor.tab.md_mut().view.zoom = toolbar::Zoom::Fixed(0.8 + (edit % 7) as f32 * 0.1);
            accessible_frame(&mut editor, &ctx, vec![]);
            accessible_frame_at_width(&mut editor, &ctx, vec![], 960.);
        }
        accessible_frame(&mut editor, &ctx, vec![]);
        if edit == 8 {
            warm = footprint();
        }
        if matches!(edit, 8 | 16 | 24 | 32) {
            println!("footprint after {edit} edits: {} bytes", footprint());
        }
    }
    assert_eq!(editor.tab.md().document.text.matches('ø').count(), 32);
    // Allow for font caches, the current preview textures and allocator variation.
    assert!(footprint() <= warm + 128 * 1024 * 1024);
}
