use super::*;
use std::fmt::Write;

// Exercise the split editor and the real parser thread. The test driver
// stands in for the event loop, so no window or user files are required.
#[test]
#[ignore = "measure input through preview in an optimized build"]
fn input_to_preview() {
    for count in [120, 1200, 6000] {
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
        accessible_frame(&mut editor, &ctx, vec![]);
        let pages = editor.tab.md().paper.page_count();
        println!("Editing {pages} pages, {count} unique paragraphs");
        let mut samples = [[0.; 7]; 7];
        for run in 0..7 {
            let revision = editor.tab.md().source_revision;
            let start = Instant::now();
            accessible_frame(&mut editor, &ctx, vec![egui::Event::Text("ø".into())]);
            let input = start.elapsed();
            assert_ne!(revision, editor.tab.md().source_revision);
            let mut layout = Duration::ZERO;
            while let Some(deadline) = editor.tab.md().next_layout {
                assert!(start.elapsed() < Duration::from_secs(60));
                thread::sleep(deadline.saturating_duration_since(Instant::now()));
                let tick = Instant::now();
                editor.update_layout(&ctx);
                layout += tick.elapsed();
                if editor.tab.md().parse_job.is_some() {
                    thread::sleep(Duration::from_millis(1));
                }
            }
            let paint = Instant::now();
            accessible_frame(&mut editor, &ctx, vec![]);
            let first_frame = paint.elapsed();
            let total = start.elapsed();
            assert_eq!(
                editor.tab.md().parsed_revision,
                editor.tab.md().source_revision
            );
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
        let published = Paper::compose(
            &tab.document,
            &tab.blocks,
            &tab.date,
            Some(&tab.remote_images),
            editor.preferences.proofing_language.identifier(),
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
