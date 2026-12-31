use super::*;
use eframe::App;
use std::{fs, path::PathBuf};

struct Sample(PathBuf);
impl Drop for Sample {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
fn sample(tag: &str, body: &str) -> (Sample, Vec<u8>) {
    let path = std::env::temp_dir().join(format!(
        "Linje PDF-leser ø {tag} {}.PDF",
        std::process::id()
    ));
    let mut doc = Document::from_markdown(body);
    doc.settings.pdf_metadata.author = "Åse & Øystein".into();
    doc.settings.pdf_metadata.revision = "L-1".into();
    let bytes = Paper::compose(&doc, &markdown::parse(body, None), "", None, Some("nb"))
        .pdf()
        .unwrap();
    file_io::write_checked(&path, &bytes, None).unwrap();
    (Sample(path), bytes)
}
fn frame(
    ed: &mut Editor,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
    w: f32,
) -> egui::FullOutput {
    frame_at_size(ed, ctx, events, vec2(w, 760.))
}

fn frame_at_size(
    ed: &mut Editor,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
    size: Vec2,
) -> egui::FullOutput {
    desktop::test_frame(
        ctx,
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)),
            events,
            ..Default::default()
        },
        |root| ed.ui(root, &mut eframe::Frame::_new_kittest()),
    )
}
fn until(ed: &mut Editor, ctx: &egui::Context, done: impl Fn(&Reader) -> bool) {
    let start = Instant::now();
    loop {
        let _ = frame(ed, ctx, vec![], 1120.);
        let r = ed.tab.reader.as_ref().unwrap();
        assert!(!r.error, "PDF reader failed");
        if done(r) {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "reader timed out"
        );
        thread::sleep(Duration::from_millis(1));
    }
}
const SAMPLE: &str = "# First\n\n[Jump to the next page](#second) and [site](https://example.com).\n\n<!-- linje:pagebreak -->\n\n## Second\n\nRødgrøt. Another line.";

#[test]
fn pdf_reader_is_read_only_and_preserves_sibling_edits() {
    let (file, bytes) = sample("sibling", SAMPLE);
    let ctx = egui::Context::default();
    let mut ed = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    ed.preferences.open_in_tabs = true;
    ed.tab.document.text = "Ulagret".into();
    ed.document_changed(true);
    ed.open(&ctx, file.0.clone()).unwrap();
    assert_eq!(ed.tabs.others.len(), 1);
    assert!(!ed.can_reuse_blank());
    assert!(ed.tab.document.path.is_none());
    for action in [
        Action::Save,
        Action::SaveAs,
        Action::Export,
        Action::ExportArchive,
        Action::ExportMarkdown,
        Action::Replace,
        Action::PageLayout,
        Action::Spelling,
    ] {
        assert!(!ed.tab_menu().allows(action));
        ed.perform(&ctx, action).unwrap();
        assert!(ed.pending.is_none());
    }
    assert!(ed.save_to(file.0.clone(), None).is_err());
    until(&mut ed, &ctx, |r| r.view.text.contains_key(&0));
    let r = ed.tab.reader.as_mut().unwrap();
    assert_eq!(r.doc.as_ref().unwrap().count, 2);
    assert!(r.view.images[&0].texture.is_some());
    let text = &r.view.text[&0];
    assert!(text.string.contains("First"), "{}", text.string);
    let i = text.string[..text.string.find("First").unwrap()]
        .chars()
        .count();
    assert!(text.boxes[i].is_positive());
    r.view.selection = Some((0, i, i + 4));
    let copy = frame(&mut ed, &ctx, vec![egui::Event::Copy], 1120.);
    assert!(
        copy.platform_output
            .commands
            .iter()
            .any(|c| matches!(c,egui::OutputCommand::CopyText(s) if s=="First"))
    );
    ed.open(&ctx, file.0.clone()).unwrap();
    assert_eq!(ed.tabs.others.len(), 1);
    ed.perform(&ctx, Action::CloseTab).unwrap();
    assert!(ed.tab.reader.is_none());
    assert!(ed.tab.document.dirty());
    assert_eq!(ed.tab.document.text, "Ulagret");
    assert!(
        ed.save_to(file.0.clone(), Some(file_io::revision(&file.0).unwrap()))
            .is_err()
    );
    assert_eq!(fs::read(&file.0).unwrap(), bytes);
}
#[test]
fn pdf_reader_export_reload_navigation_and_metadata() {
    let (file, bytes) = sample("export", SAMPLE);
    let ctx = egui::Context::default();
    let mut ed = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    ed.preferences.open_in_tabs = true;
    assert!(!ed.preferences.open_pdf);
    ed.tab.document.text = "Keep the source".into();
    ed.document_changed(true);
    ed.export_to(
        &ctx,
        SaveTarget::inspect(file.0.clone()).unwrap(),
        bytes.clone(),
    )
    .unwrap();
    assert!(ed.tab.reader.is_none() && ed.tab.exported.is_some());
    ed.preferences.open_pdf = true;
    ed.export_to(
        &ctx,
        SaveTarget::inspect(file.0.clone()).unwrap(),
        bytes.clone(),
    )
    .unwrap();
    until(&mut ed, &ctx, |r| r.view.images.contains_key(&0));
    let r = ed.tab.reader.as_mut().unwrap();
    assert!(r.technical.value.is_none() && r.info.value.is_none());
    r.view.info = true;
    r.view.technical = true;
    r.view.sidebar = Some(Sidebar::Bookmarks);
    until(&mut ed, &ctx, |r| {
        r.info.value.is_some() && r.technical.value.is_some() && r.navigation.value.is_some()
    });
    let r = ed.tab.reader.as_mut().unwrap();
    let info = r.info.value.as_ref().unwrap().as_ref().unwrap();
    assert_eq!(info["Author"], "Åse & Øystein");
    assert_eq!(info["Revision"], "L-1");
    let tech = r.technical.value.as_ref().unwrap().as_ref().unwrap();
    assert!(!tech["Embedded"].is_empty());
    let nav = r.navigation.value.as_ref().unwrap().as_ref().unwrap();
    assert!(
        nav.bookmarks
            .iter()
            .any(|b| b.destination.is_some_and(|d| d.page == 1))
    );
    assert!(
        nav.links[&0].iter().any(|(rect, t)| rect.is_positive()
            && matches!(t, Target::Page(Destination { page: 1, .. })))
    );
    assert!(
        nav.links[&0]
            .iter()
            .any(|(_, t)| matches!(t, Target::Url(_)))
    );
    r.view.sidebar = Some(Sidebar::Pages);
    r.view.find.open = true;
    r.view.find.query = "second".into();
    until(&mut ed, &ctx, |r| {
        r.view.find.next == 2 && r.view.current == 1 && !r.view.thumbs.is_empty()
    });
    assert_eq!(ed.tab.reader.as_ref().unwrap().view.find.hits[0].0, 1);
    ed.tab.reader.as_mut().unwrap().view.zoom = toolbar::Zoom::Fixed(1.4);
    let _ = frame(&mut ed, &ctx, vec![], 658.);
    ed.cycle_tab(&ctx, false);
    ed.export_to(&ctx, SaveTarget::inspect(file.0.clone()).unwrap(), bytes)
        .unwrap();
    until(&mut ed, &ctx, |r| r.view.images.contains_key(&1));
    // A fast renderer can finish before a stray scroll animation changes the page.
    let offset = ed.tab.reader.as_ref().unwrap().view.geometry.offset;
    for _ in 0..30 {
        let _ = frame(&mut ed, &ctx, vec![], 1120.);
    }
    let r = ed.tab.reader.as_ref().unwrap();
    assert_eq!(r.view.current, 1);
    assert_eq!(r.view.geometry.offset, offset);
    assert_eq!(r.view.zoom, toolbar::Zoom::Fixed(1.4));
    assert_eq!(ed.tabs.others.len(), 1);
}

#[test]
fn pdf_reader_handles_unicode_matches_and_invalid_files() {
    assert_eq!(worker::matches("ø å ÆØÅ æøå", "ÆØÅ"), vec![4..7, 8..11]);
    let (file, _) = sample("invalid", "# Hello");
    fs::write(&file.0, b"%PDF-corrupt").unwrap();
    let ctx = egui::Context::default();
    let mut ed = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    ed.open(&ctx, file.0.clone()).unwrap();
    for _ in 0..500 {
        let _ = frame(&mut ed, &ctx, vec![], 680.);
        if ed.tab.reader.as_ref().unwrap().error {
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }
    assert!(ed.tab.reader.as_ref().unwrap().error);
    assert_eq!(fs::read(&file.0).unwrap(), b"%PDF-corrupt");
}

#[test]
#[ignore = "Measure from opening a local file to the first ready texture in an existing editor"]
fn pdf_reader_first_page() {
    let ctx = egui::Context::default();
    let mut ed = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let _ = frame(&mut ed, &ctx, vec![], 1120.);
    for pages in [1, 100, 1000] {
        let (file, bytes) = sample(
            &pages.to_string(),
            &vec!["# Introduction\n\nPDF sample text for the first screen."; pages]
                .join("\n\n<!-- linje:pagebreak -->\n\n"),
        );
        let mut results = vec![];
        for _ in 0..7 {
            let start = Instant::now();
            ed.open(&ctx, file.0.clone()).unwrap();
            until(&mut ed, &ctx, |r| {
                r.view.images.get(&0).is_some_and(|t| t.texture.is_some())
            });
            results.push(start.elapsed());
        }
        results.sort();
        eprintln!(
            "{} pages, {} bytes. Median to first texture {:?}",
            ed.tab.reader.as_ref().unwrap().doc.as_ref().unwrap().count,
            bytes.len(),
            results[3]
        );
        ed.tab.reader = None;
    }
}

fn label(out: &egui::FullOutput, title: &str) -> Option<Rect> {
    out.shapes.iter().find_map(|s| {
        let egui::Shape::Text(t) = &s.shape else {
            return None;
        };
        (t.galley.text() == title).then(|| t.galley.rect.translate(t.pos.to_vec2()))
    })
}

fn click(
    ed: &mut Editor,
    ctx: &egui::Context,
    pos: egui::Pos2,
    button: egui::PointerButton,
) -> egui::FullOutput {
    let press = |pressed| egui::Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Default::default(),
    };
    frame(
        ed,
        ctx,
        vec![egui::Event::PointerMoved(pos), press(true)],
        1120.,
    );
    frame(ed, ctx, vec![press(false)], 1120.)
}

#[test]
fn pdf_reader_outline_distinguishes_sections_on_one_page() {
    let source = format!(
        "# Chapter\n\nOpening\n\n## Background\n\n{}### Details\n\nText\n\n## Costs\n\nEnd",
        "A line of text.\n\n".repeat(6)
    );
    let (file, bytes) = sample("outline", &source);
    let ctx = egui::Context::default();
    let mut ed = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    ed.open(&ctx, file.0.clone()).unwrap();
    let v = &mut ed.tab.reader.as_mut().unwrap().view;
    v.sidebar = Some(Sidebar::Bookmarks);
    v.zoom = toolbar::Zoom::Fixed(2.);
    until(&mut ed, &ctx, |r| {
        r.navigation.value.is_some() && r.view.images.contains_key(&0)
    });
    let out = frame(&mut ed, &ctx, vec![], 1120.);
    let nav = ed
        .tab
        .reader
        .as_ref()
        .unwrap()
        .navigation
        .value
        .as_ref()
        .unwrap()
        .as_ref()
        .unwrap();
    let entries = &nav.bookmarks;
    assert_eq!(
        entries.iter().map(|b| b.depth).collect::<Vec<_>>(),
        [0, 1, 2, 1]
    );
    let points: Vec<_> = entries
        .iter()
        .map(|b| {
            let d = b.destination.unwrap();
            assert_eq!(d.page, 0);
            d.top.unwrap()
        })
        .collect();
    assert!(points.windows(2).all(|p| p[0] < p[1]), "{points:?}");
    let chapter = label(&out, "Chapter").unwrap();
    let group = label(&out, "Background").unwrap();
    let details = label(&out, "Details").unwrap();
    let costs = label(&out, "Costs").unwrap();
    assert!(chapter.left() < group.left() && group.left() < details.left());
    assert_eq!(group.left(), costs.left());
    let left = egui::PointerButton::Primary;
    click(&mut ed, &ctx, chapter.center(), left);
    let before = ed.tab.reader.as_ref().unwrap().view.geometry.offset.y;
    for (i, bounds) in [(1, group), (3, costs), (2, details)] {
        click(&mut ed, &ctx, bounds.center(), left);
        assert_eq!(
            ed.tab.reader.as_ref().unwrap().view.outline.selected(),
            Some(i)
        );
    }
    let v = &ed.tab.reader.as_ref().unwrap().view;
    assert_eq!(v.zoom, toolbar::Zoom::Fixed(2.));
    assert!(v.geometry.offset.y > before + 70., "{points:?}");
    let arrow = group.left_center() - vec2(12., 0.);
    click(&mut ed, &ctx, arrow, left);
    let out = frame(&mut ed, &ctx, vec![], 1120.);
    assert!(label(&out, "Details").is_none());
    assert!(label(&out, "Costs").is_some());
    assert_eq!(
        ed.tab.reader.as_ref().unwrap().view.outline.selected(),
        Some(1)
    );
    click(&mut ed, &ctx, arrow, left);
    let out = frame(&mut ed, &ctx, vec![], 1120.);
    assert!(label(&out, "Details").is_some());
    assert_eq!(
        ed.tab.reader.as_ref().unwrap().view.outline.selected(),
        Some(2)
    );
    let _ = frame(
        &mut ed,
        &ctx,
        vec![
            egui::Event::PointerMoved(pos2(570., 375.)),
            egui::Event::Zoom(1.25),
        ],
        1120.,
    );
    assert_eq!(
        ed.tab.reader.as_ref().unwrap().view.zoom,
        toolbar::Zoom::Fixed(2.5)
    );
    assert_eq!(fs::read(&file.0).unwrap(), bytes);
}

#[test]
fn pdf_reader_info_columns_and_copy_preserve_the_original_path() {
    let (file, _) = sample("columns", SAMPLE);
    let ctx = egui::Context::default();
    let mut ed = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    ed.open(&ctx, file.0.clone()).unwrap();
    ed.tab.reader.as_mut().unwrap().view.info = true;
    until(&mut ed, &ctx, |r| r.info.value.is_some());
    let out = frame(&mut ed, &ctx, vec![], 1120.);
    let author = label(&out, "Author").unwrap();
    let revision = label(&out, "Revision").unwrap();
    let name = label(&out, "Åse & Øystein").unwrap();
    assert_eq!(author.left(), revision.left());
    assert!(author.right() < name.left());
    assert!((author.center().y - name.center().y).abs() < 1.);
    let file_name = label(&out, file.0.file_name().unwrap().to_str().unwrap()).unwrap();
    click(
        &mut ed,
        &ctx,
        file_name.center(),
        egui::PointerButton::Secondary,
    );
    let popup = frame(&mut ed, &ctx, vec![], 1120.);
    let button = label(&popup, "Copy file path").unwrap();
    let out = click(&mut ed, &ctx, button.center(), egui::PointerButton::Primary);
    let expected = &ed.tab.reader.as_ref().unwrap().path;
    assert_eq!(
        expected.canonicalize().unwrap(),
        file.0.canonicalize().unwrap()
    );
    assert!(out.platform_output.commands.iter().any(|cmd|
        matches!(cmd, egui::OutputCommand::CopyText(text) if text == &expected.display().to_string())));
}

#[test]
fn pdf_reader_conformance_note_introduces_technical_information() {
    let (file, _) = sample("conformance", SAMPLE);
    let ctx = egui::Context::default();
    let mut ed = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    ed.open(&ctx, file.0.clone()).unwrap();
    let view = &mut ed.tab.reader.as_mut().unwrap().view;
    view.info = true;
    view.file_closed = true;
    view.metadata_closed = true;
    view.technical = true;
    until(&mut ed, &ctx, |r| r.technical.value.is_some());

    let note = "Reported by the file. Conformance has not been validated.";
    for (dark, width) in [(false, 1120.), (true, 690.)] {
        chrome::install(&ctx, dark);
        let out = frame(&mut ed, &ctx, vec![], width);
        let heading = label(&out, "Technical Information").unwrap();
        let message = label(&out, note).unwrap();
        let tagged = label(&out, "Tagged PDF").unwrap();
        let fonts = label(&out, "Embedded fonts").unwrap();
        assert!(heading.bottom() < message.top());
        assert!(message.bottom() < tagged.top() && tagged.bottom() < fonts.top());
    }
    ed.tab.reader.as_mut().unwrap().view.technical = false;
    assert!(label(&frame(&mut ed, &ctx, vec![], 690.), note).is_none());
}

#[test]
fn pdf_reader_status_navigation_and_width() {
    let (file, _) = sample("status", SAMPLE);
    let ctx = egui::Context::default();
    let mut ed = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    ed.open(&ctx, file.0.clone()).unwrap();
    until(&mut ed, &ctx, |r| r.view.images.contains_key(&0));
    let view = |ed: &Editor| ed.tab.reader.as_ref().unwrap().view.current;
    let width = tr("Fit Width", "Tilpass bredde");
    let primary = egui::PointerButton::Primary;
    for dark in [false, true] {
        chrome::install(&ctx, dark);
        let out = frame(&mut ed, &ctx, vec![], 690.);
        let page = label(&out, tr("Page", "Side")).unwrap();
        let fit = label(&out, width).unwrap();
        assert!(label(&out, tr("Fit", "Tilpass")).is_none());
        let scale = ed.tab.reader.as_ref().unwrap().view.zoom.scale();
        let out = frame(&mut ed, &ctx, vec![], 690.);
        let percent = label(&out, &format!("{:.0}%", scale * 100.)).unwrap();
        assert!(percent.left() > fit.right());
        assert_eq!(percent.height(), fit.height());
        assert_eq!(fit.height(), page.height());
        assert!(fit.left() > label(&out, tr("of 2", "av 2")).unwrap().right());
        assert!((page.center().y - fit.center().y).abs() < 1.5);
    }
    let out = frame(&mut ed, &ctx, vec![], 1120.);
    let page = label(&out, tr("Page", "Side")).unwrap();
    let buttons = out
        .shapes
        .iter()
        .filter_map(|shape| {
            let egui::Shape::Rect(r) = &shape.shape else {
                return None;
            };
            (r.rect.right() < page.left()
                && r.rect.y_range().contains(page.center().y)
                && r.rect.width() >= 34.
                && r.rect.height() >= 25.)
                .then_some(r.rect)
        })
        .collect::<Vec<_>>();
    assert_eq!(buttons.len(), 2, "{buttons:?}");
    let previous = buttons[0].min + vec2(3., 3.);
    let next = buttons[1].max - vec2(3., 3.);
    click(&mut ed, &ctx, previous, primary);
    assert_eq!(view(&ed), 0);
    click(&mut ed, &ctx, next, primary);
    assert_eq!(view(&ed), 1);
    click(&mut ed, &ctx, next, primary);
    assert_eq!(view(&ed), 1);
    click(&mut ed, &ctx, previous, primary);
    assert_eq!(view(&ed), 0);

    for (key, expected) in [(Key::Escape, 0), (Key::Enter, 1)] {
        let out = frame(&mut ed, &ctx, vec![], 1120.);
        let number = label(&out, "1").unwrap().center();
        click(&mut ed, &ctx, number, primary);
        frame(&mut ed, &ctx, vec![egui::Event::Text("2".into())], 1120.);
        frame(
            &mut ed,
            &ctx,
            vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
            1120.,
        );
        assert_eq!(view(&ed), expected);
    }

    let fit = label(&out, width).unwrap();
    click(&mut ed, &ctx, fit.center(), primary);
    for size in [
        vec2(1120., 760.),
        vec2(1710., 1072.),
        vec2(3440., 1440.),
        vec2(5120., 1440.),
    ] {
        let out = frame_at_size(&mut ed, &ctx, vec![], size);
        let r = ed.tab.reader.as_ref().unwrap();
        let v = &r.view;
        assert!(v.width);
        let w = v.zoom.scale() * r.doc.as_ref().unwrap().first.x;
        assert!((w - (size.x - 52.).min(1600.)).abs() < 1., "{size:?} {w}");
        let sheet = out
            .shapes
            .iter()
            .find_map(|shape| {
                let egui::Shape::Rect(r) = &shape.shape else {
                    return None;
                };
                (r.fill == egui::Color32::WHITE && (r.rect.width() - w).abs() < 1.)
                    .then_some(r.rect)
            })
            .unwrap();
        assert!((sheet.center().x - size.x / 2.).abs() < 1.);
    }
    let _ = frame(&mut ed, &ctx, vec![], 1120.);
    let out = frame(&mut ed, &ctx, vec![], 1120.);
    let scale = ed.tab.reader.as_ref().unwrap().view.zoom.scale();
    let percent = label(&out, &format!("{:.0}%", scale * 100.)).unwrap();
    click(&mut ed, &ctx, percent.center(), primary);
    let v = &ed.tab.reader.as_ref().unwrap().view;
    assert!(!v.width);
    assert_eq!(v.zoom, toolbar::Zoom::Fixed(1.));
}
