use super::*;

pub(super) fn drive(ctx: &Context, e: &mut Editor, a: Action) {
    let _ = ark_desktop::desktop::test_frame(
        ctx,
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                vec2(960., 720.),
            )),
            ..Default::default()
        },
        |root| {
            let ctx = &root.ctx().clone();
            e.perform(ctx, a).unwrap();
            e.workspace(root);
        },
    );
}
#[test]
fn formatting_and_insertion_share_the_editor_history() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    let before = "Row\nBox\nÆ\nEnd Row";
    e.replace(
        &ctx,
        Document {
            text: before.into(),
            ..Default::default()
        },
    );
    drive(&ctx, &mut e, Action::Format);
    let formatted = e.doc.text.clone();
    assert_eq!(formatted, "Row\n  Box\n    Æ\nEnd Row");
    drive(&ctx, &mut e, Action::Undo);
    assert_eq!(e.doc.text, before);
    drive(&ctx, &mut e, Action::Redo);
    assert_eq!(e.doc.text, formatted);
    drive(&ctx, &mut e, Action::Add);
    assert_eq!(e.paper.blocks.len(), 2);
    drive(&ctx, &mut e, Action::Undo);
    assert_eq!(e.doc.text, formatted);
    drive(&ctx, &mut e, Action::Redo);
    assert_eq!(e.paper.blocks.len(), 2);
}
#[test]
fn preview_actions_undo_and_redo_as_one_edit() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    e.replace(&ctx, Document::default());
    drive(&ctx, &mut e, Action::Add);
    let before = e.doc.text.clone();
    e.layout_edit(&ctx, 1, actions::Edit::Beside).unwrap();
    let after = e.doc.text.clone();
    drive(&ctx, &mut e, Action::Undo);
    assert_eq!(e.doc.text, before);
    drive(&ctx, &mut e, Action::Redo);
    assert_eq!(e.doc.text, after);
}

#[test]
fn templates_are_editable_automatic_documents() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    for a in [Action::Corporate, Action::Editorial, Action::Minimal] {
        e.perform(&ctx, a).unwrap();
        assert!(e.doc.path.is_none() && !e.doc.dirty());
        assert_eq!(e.paper.pages, 1, "{a:?}");
        assert_eq!(e.doc.text, source::structure::format_document(&e.doc.text));
        assert!(e.paper.pdf("New").is_ok(), "{:?}", e.paper.issues);
    }
}

#[test]
fn typing_undo_redo_and_new_document_histories_are_isolated() {
    let ctx = Context::default();
    let mut editor = Editor::new(&ctx, None, None);
    editor.replace(&ctx, Document::default());
    for events in [vec![], vec![egui::Event::Text("Ærlig tekst".into())]] {
        let _ = ark_desktop::desktop::test_frame(
            &ctx,
            egui::RawInput {
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(740., 520.),
                )),
                ..Default::default()
            },
            |root| editor.workspace(root),
        );
    }
    assert_eq!(editor.doc.text, "Ærlig tekst");
    drive(&ctx, &mut editor, Action::Undo);
    assert!(editor.doc.text.is_empty());
    drive(&ctx, &mut editor, Action::Redo);
    assert_eq!(editor.doc.text, "Ærlig tekst");
    editor.replace(&ctx, Document::default());
    drive(&ctx, &mut editor, Action::Undo);
    assert!(editor.doc.text.is_empty());
}

#[test]
fn paper_and_shape_controls_are_individually_reversible() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    let src = "Defaults\n  paper: A4\nBox\n  width: 42\n  fill: mint\n\nNote";
    e.replace(
        &ctx,
        Document {
            text: src.into(),
            ..Default::default()
        },
    );
    for (line, key, value) in [
        (1, "paper", "A5"),
        (1, "orientation", "landscape"),
        (4, "shape", "triangle"),
    ] {
        e.layout_edit(&ctx, line, actions::Edit::Set(key, value))
            .unwrap();
    }
    assert_eq!(e.paper.blocks[0].frame.shape, source::Shape::Triangle);
    assert_eq!(e.paper.sheet.dimensions(), "210 × 148 mm");
    drive(&ctx, &mut e, Action::Undo);
    assert_eq!(e.paper.blocks[0].frame.shape, source::Shape::Rectangle);
    drive(&ctx, &mut e, Action::Undo);
    assert_eq!(e.paper.sheet.dimensions(), "148 × 210 mm");
    drive(&ctx, &mut e, Action::Undo);
    assert_eq!(e.doc.text, src);
}

#[test]
fn tour_color_edit_and_padding_edit_have_separate_undo_steps() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    e.perform(&ctx, Action::Example).unwrap();
    let date = e
        .paper
        .blocks
        .iter()
        .position(|b| b.frame.text.contains("Saturday 12 June"))
        .unwrap();
    let line = e.paper.blocks[date].frame.line;
    let rects = |e: &Editor| {
        e.paper
            .blocks
            .iter()
            .map(|b| b.frame.rect)
            .collect::<Vec<_>>()
    };
    let before = rects(&e);
    e.layout_edit(&ctx, line, actions::Edit::Set("fill", "none"))
        .unwrap();
    assert_eq!(
        e.doc.text,
        EXAMPLE.replacen("  fill: mint", "  fill: none", 1)
    );
    assert!(e.doc.dirty() && e.doc.path.is_none());
    assert_eq!(rects(&e), before);
    e.layout_edit(&ctx, line, actions::Edit::Set("pad", "8"))
        .unwrap();
    assert!(e.paper.blocks[date].frame.rect.h > before[date].h);
    assert!(e.paper.blocks.last().unwrap().frame.rect.y > before.last().unwrap().y);
    assert_eq!(e.paper.pages, 1);
    assert!(e.paper.pdf("Edited tour").is_ok());
    drive(&ctx, &mut e, Action::Undo);
    assert_eq!(rects(&e), before);
    assert_eq!(e.paper.blocks[date].frame.fill, None);
    drive(&ctx, &mut e, Action::Undo);
    assert_eq!(e.doc.text, EXAMPLE);
}

#[test]
fn inserted_rows_supply_padding_only_when_defaults_omit_it() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    for (src, mm) in [
        ("", 5.),
        ("Defaults\n  font: 11", 5.),
        ("Defaults\n  pad: 7", 7.),
        ("Defaults\n  pad: auto", 0.),
    ] {
        e.replace(
            &ctx,
            Document {
                text: src.into(),
                ..Default::default()
            },
        );
        e.insert(&ctx, Action::Row).unwrap();
        assert_eq!(e.doc.text.matches("pad:").count(), 1);
        assert_eq!(e.paper.blocks.len(), 3);
        let line = e.paper.blocks[0].frame.line;
        e.layout_edit(&ctx, line, actions::Edit::Set("fill", "none"))
            .unwrap();
        assert!(
            e.paper
                .blocks
                .iter()
                .all(|b| b.frame.pad == mm * source::MM)
        );
    }
}

#[test]
fn star_opacity_reveals_the_circle_and_preserves_the_label_and_layout() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    e.replace(&ctx, tests::shape_document());
    let star = e
        .paper
        .blocks
        .iter()
        .position(|b| b.frame.shape == source::Shape::Star)
        .unwrap();
    let frame = &e.paper.blocks[star].frame;
    let rect = frame.rect;
    let line = frame.line;
    let initial = e.paper.preview(600);
    assert_eq!(frame.opacity, 0.85);
    e.layout_edit(&ctx, line, actions::Edit::Set("opacity", "50%"))
        .unwrap();
    let frame = &e.paper.blocks[star].frame;
    assert_eq!(frame.rect, rect);
    assert_eq!(frame.opacity, 0.5);
    assert_eq!(frame.text.trim(), "**Aa**");
    assert_ne!(initial.pixels(), e.paper.preview(600).pixels());
    assert!(e.doc.dirty() && e.doc.path.is_none() && e.paper.pages == 1);
    assert!(e.paper.pdf("Edited tour").is_ok());
    assert_eq!(
        e.paper.preview(600).pixels(),
        Paper::layout(&e.doc.text).preview(600).pixels()
    );
    drive(&ctx, &mut e, Action::Undo);
    assert_eq!(e.doc.text, e.doc.saved);
}

#[test]
fn rotation_and_vertical_edits_reflow_and_undo() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    e.replace(&ctx, tests::shape_document());
    e.guides = true;
    let arrow = e
        .paper
        .blocks
        .iter()
        .find(|b| b.frame.shape == source::Shape::Arrow)
        .unwrap()
        .frame
        .line;
    let before = e.paper.preview(600);
    e.layout_edit(&ctx, arrow, actions::Edit::Set("rotation", "15"))
        .unwrap();
    assert_eq!(
        e.doc.text,
        e.doc.saved.replacen("rotation: -15", "rotation: 15", 1)
    );
    assert_ne!(e.paper.preview(600).pixels(), before.pixels());
    drive(&ctx, &mut e, Action::Undo);
    assert_eq!(e.doc.text, e.doc.saved);
    let bottom = e.paper.blocks.last().unwrap().frame.rect.y;
    let edited = e.doc.saved.replacen("**DOWN**", "**LINJE**", 1);
    let p = Paper::layout_at(&edited, None, Some(&e.paper));
    assert!(p.blocks.last().unwrap().frame.rect.y > bottom);
    assert_eq!(p.pages, 1);
    assert!(p.pdf("Longer word").is_ok());
    assert_eq!(
        p.preview(600).pixels(),
        Paper::layout(&edited).preview(600).pixels()
    );
}

#[test]
fn inserting_selects_the_first_placeholder_and_preserves_markup() {
    use super::tests::frame;
    let ctx = Context::default();
    let size = vec2(960., 720.);
    let mut e = Editor::new(&ctx, None, None);
    for (action, expected) in [
        (Action::Add, "## Øya\nChange this text."),
        (Action::Columns, "Box\n  columns: 2\n\nØya\n\nEnd Box"),
        (Action::Row, "    **Øya**"),
        (Action::Defaults, "  margin: Øya"),
    ] {
        e.replace(
            &ctx,
            Document {
                text: "Intro æøå".into(),
                ..Default::default()
            },
        );
        drive(&ctx, &mut e, action);
        frame(&ctx, &mut e, size, vec![egui::Event::Text("Øya".into())]);
        assert!(e.doc.text.contains(expected), "{}", e.doc.text);
    }
    for edit in [actions::Edit::Beside, actions::Edit::Below] {
        e.replace(
            &ctx,
            Document {
                text: "Box\n\nÅlesund".into(),
                ..Default::default()
            },
        );
        e.layout_edit(&ctx, 1, edit).unwrap();
        frame(&ctx, &mut e, size, vec![egui::Event::Text("Next".into())]);
        assert!(
            e.doc.text.contains("Next") && !e.doc.text.contains("New box"),
            "{}",
            e.doc.text
        );
        assert!(e.paper.issues.is_empty());
    }
}
