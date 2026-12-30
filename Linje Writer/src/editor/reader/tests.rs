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
    desktop::test_frame(
        ctx,
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(w, 760.))),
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
    assert!(nav.bookmarks.iter().any(|(_, _, i)| *i == 1));
    assert!(
        nav.links[&0]
            .iter()
            .any(|(rect, t)| rect.is_positive() && matches!(t, Target::Page(1)))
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
    let r = ed.tab.reader.as_ref().unwrap();
    assert_eq!(r.view.current, 1);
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
