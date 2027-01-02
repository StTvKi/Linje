use super::{tests::frame, *};
use egui::{Event, Pos2};

#[cfg(target_os = "macos")]
#[test]
fn editor_accepts_typing_when_focus_returns_before_visibility() {
    let ctx = Context::default();
    let mut editor = Editor::new(&ctx, None, None);
    editor.replace(&ctx, Document::default());
    for (covered, focused) in [(false, true), (true, false), (true, true)] {
        let mut input = egui::RawInput {
            focused,
            events: vec![Event::WindowFocused(focused)],
            ..Default::default()
        };
        let info = input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap();
        info.occluded = Some(covered);
        info.focused = Some(focused);
        if covered && focused {
            input.events.push(Event::Text("Øvelse".into()));
        }
        let output = ark_desktop::desktop::test_frame(&ctx, input, |ui| editor.workspace(ui));
        // eframe skips the next covered frame unless the previous one requested it.
        assert!(
            output.viewport_output[&egui::ViewportId::ROOT]
                .commands
                .contains(&egui::ViewportCommand::RequestPaintWhileHidden)
        );
    }
    assert_eq!(editor.doc.text, "Øvelse");
}

fn label(ctx: &Context, e: &mut Editor, size: egui::Vec2, title: &str) -> Pos2 {
    frame(ctx, e, size, vec![]);
    let output = frame(ctx, e, size, vec![]);
    output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == title => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("Missing {title} at line {}", e.line))
}
fn click(ctx: &Context, e: &mut Editor, size: egui::Vec2, title: &str) -> egui::PlatformOutput {
    let pos = label(ctx, e, size, title);
    click_at(ctx, e, size, pos)
}

fn quick(ctx: &Context, e: &mut Editor, size: egui::Vec2, title: &str) {
    let pos = label(ctx, e, size, title);
    for pressed in [true, false] {
        frame(
            ctx,
            e,
            size,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Secondary,
                    pressed,
                    modifiers: Default::default(),
                },
            ],
        );
    }
}
fn click_at(ctx: &Context, e: &mut Editor, size: egui::Vec2, pos: Pos2) -> egui::PlatformOutput {
    let mut send = |pressed| {
        frame(
            ctx,
            e,
            size,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ],
        )
        .platform_output
    };
    send(true);
    send(false)
}

#[test]
fn zoom_from_fit_and_tool_toggle_keep_the_same_manual_scale() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    e.perform(&ctx, Action::Example).unwrap();
    let size = vec2(1100., 750.);
    frame(&ctx, &mut e, size, vec![]);
    let scale = e.zoom.scale();
    e.perform(&ctx, Action::Larger).unwrap();
    let manual = chrome::Zoom::Fixed(scale * ark_desktop::ZOOM_STEP);
    assert_eq!(e.zoom, manual);
    click(&ctx, &mut e, size, "Tools");
    assert!(!e.tools_open);
    let small = vec2(690., 460.);
    frame(&ctx, &mut e, small, vec![]);
    assert_eq!(e.zoom, manual);
    click(&ctx, &mut e, small, "Tools");
    assert!(e.tools_open);
    e.perform(&ctx, Action::Fit).unwrap();
    frame(&ctx, &mut e, small, vec![]);
    assert!(matches!(e.zoom, chrome::Zoom::Fit(z) if z < scale));
}

#[test]
fn outline_and_preview_toggle_independently_and_navigation_stays_open() {
    for size in [vec2(730., 490.), vec2(1240., 820.)] {
        let ctx = Context::default();
        let mut e = Editor::new(&ctx, None, None);
        let src = "Row\n  Box\n\n    First\nEnd Row";
        e.replace(
            &ctx,
            Document {
                text: src.into(),
                saved: src.into(),
                ..Default::default()
            },
        );
        click(&ctx, &mut e, size, "Navigator");
        assert!(e.split && e.outline_open);
        let x = label(&ctx, &mut e, size, "Navigator").x;
        assert!(x > 72. && x < size.x * 0.4);
        click(&ctx, &mut e, size, "Source");
        assert!(!e.split && e.outline_open);
        click(&ctx, &mut e, size, "2   Box · First");
        assert_eq!(e.line, 2);
        assert!(e.outline_open);
        click(&ctx, &mut e, size, "PDF");
        assert!(e.split && e.pdf_only);
        click(&ctx, &mut e, size, "Navigator");
        assert!(!e.pdf_only && e.outline_open);
        click(&ctx, &mut e, size, "PDF");
        click(&ctx, &mut e, size, "Split");
        assert!(!e.pdf_only);
        click(&ctx, &mut e, size, "Navigator");
        assert!(e.split && !e.outline_open);
        assert!(!e.doc.dirty());
    }
}

#[test]
fn row_tools_act_on_the_parent_and_columns_act_on_only_one_box() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    let size = vec2(1150., 800.);
    let src = "Row\n  gap: 6\n  Box\n\n    First\n  Box\n\n    Second\nEnd Row\nOutside";
    e.replace(
        &ctx,
        Document {
            text: src.into(),
            ..Default::default()
        },
    );
    e.jump = Some(5);
    label(&ctx, &mut e, size, "Edit Box");
    quick(&ctx, &mut e, size, "Columns");
    click(&ctx, &mut e, size, "2 columns");
    assert_eq!(
        e.doc.text,
        src.replacen("  Box\n", "  Box\n    columns: 2\n", 1)
    );
    assert_eq!(e.paper.blocks[0].frame.columns, 2);
    assert_eq!(e.paper.blocks[1].frame.columns, 1);
    quick(&ctx, &mut e, size, "Edit Row");
    click(&ctx, &mut e, size, "Duplicate row");
    assert_eq!(e.paper.blocks.len(), 5);
    assert!(e.doc.text.ends_with("End Row\nOutside"));
    quick(&ctx, &mut e, size, "Edit Row");
    click(&ctx, &mut e, size, "Add box to row");
    assert_eq!(e.paper.blocks.len(), 6);
    assert_eq!(e.paper.blocks[4].frame.text.trim(), "New box");
    e.jump = Some(e.doc.text.lines().count());
    label(&ctx, &mut e, size, "Box");
    label(&ctx, &mut e, size, "Row");
}

#[test]
fn row_and_document_properties_use_only_the_selected_header() {
    use actions::Edit::*;
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    let src = "Defaults\n  margin: 18\nRow\n  gap: 4\n  Box\n    gap: 2\n\n    One\nEnd Row";
    e.replace(
        &ctx,
        Document {
            text: src.into(),
            ..Default::default()
        },
    );
    e.layout_edit(&ctx, 3, Set("gap", "8")).unwrap();
    e.layout_edit(&ctx, 1, Set("mode", "flow")).unwrap();
    assert_eq!(
        e.doc.text,
        src.replace("gap: 4", "gap: 8")
            .replace("Defaults", "Defaults\n  mode: flow")
    );
    assert!(e.paper.issues.is_empty());
    e.replace(
        &ctx,
        Document {
            text: "Row\nBox\n~~~\nEnd Row\n~~~\n".into(),
            ..Default::default()
        },
    );
    e.line = 6;
    assert_eq!(e.selection(), (2, Some(1)));
    assert!(e.layout_edit(&ctx, 1, Duplicate).is_err());
}

#[test]
fn end_markers_release_only_the_structure_they_close() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    e.replace(
        &ctx,
        Document {
            text: "Row\n  Box\n    Story\n  End Box\n\nEnd Row\n".into(),
            ..Default::default()
        },
    );
    for (i, expected) in [
        (1, (1, Some(1))),
        (3, (2, Some(1))),
        (4, (2, Some(1))),
        (5, (1, Some(1))),
        (6, (1, Some(1))),
        (7, (0, None)),
    ] {
        e.line = i;
        assert_eq!(e.selection(), expected);
    }
}

#[test]
fn box_tool_uses_the_current_box_and_undo_restores_it() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    let size = vec2(960., 720.);
    let src = "Box\n\nCentre\nEnd Box\n\nOutside";
    e.replace(
        &ctx,
        Document {
            text: src.into(),
            ..Default::default()
        },
    );
    e.jump = Some(3);
    quick(&ctx, &mut e, size, "Edit Box");
    click(&ctx, &mut e, size, "Add beside");
    assert!(e.doc.text.starts_with("Row\n  Box"));
    assert!(e.doc.text.ends_with("End Row\n\nOutside"));
    frame(
        &ctx,
        &mut e,
        size,
        vec![Event::Key {
            key: egui::Key::Z,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        }],
    );
    assert_eq!(e.doc.text, src);
}

fn copied_text(out: egui::PlatformOutput) -> Option<String> {
    out.commands.into_iter().find_map(|cmd| match cmd {
        egui::OutputCommand::CopyText(text) => Some(text),
        _ => None,
    })
}

#[test]
fn error_panel_follows_edits_and_jumps_without_replacing_the_first_warning() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    let size = vec2(730., 490.);
    let src = "Box\n  fill: tåke\n  align: sideways\n\nText";
    e.replace(
        &ctx,
        Document {
            text: src.into(),
            saved: src.into(),
            ..Default::default()
        },
    );
    assert_eq!(e.paper.issues.len(), 2);
    let first = e.paper.issues[0].to_string();
    let second = e.paper.issues[1].message.clone();
    click(&ctx, &mut e, size, "2 errors");
    assert!(e.errors.open);
    label(&ctx, &mut e, size, "2 errors on 2 lines");
    click(&ctx, &mut e, size, &second);
    assert_eq!(e.line, 3);
    assert!(e.errors.open);
    assert_eq!(
        copied_text(click(&ctx, &mut e, size, "Copy")),
        Some(first.clone())
    );
    click(&ctx, &mut e, size, &first);
    assert_eq!(e.line, 2);
    assert!(!e.doc.dirty());
    e.doc.text = src.replace("tåke", "mint");
    e.refresh(&ctx);
    label(&ctx, &mut e, size, "1 error on 1 line");
    let report = copied_text(click(&ctx, &mut e, size, "Copy All")).unwrap();
    assert_eq!(
        report,
        format!("Untitled.layout — 1 error\n\nLine 3 · {second}\n")
    );
    e.doc.text = "Box\n\nText".into();
    e.refresh(&ctx);
    label(&ctx, &mut e, size, "No errors in this document.");
    assert!(copied_text(click(&ctx, &mut e, size, "Copy All")).is_none());
    click(&ctx, &mut e, size, "Close");
    assert!(!e.errors.open);
    e.perform(&ctx, Action::Errors).unwrap();
    assert!(e.errors.open);
    e.replace(&ctx, Document::example());
    assert!(!e.errors.open);
}

#[test]
fn copy_all_includes_layout_and_syntax_errors_outside_the_viewport_in_line_order() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    let size = vec2(1180., 820.);
    let text = format!(
        "Row\n  widths: 1, 2\n  Box\n\n    Alone\nEnd Row\nBox\n{}\nPrivate story",
        "  fill: skye\n".repeat(40)
    );
    e.replace(
        &ctx,
        Document {
            path: Some("/private/folder/Øya.layout".into()),
            saved: text.clone(),
            text,
            ..Default::default()
        },
    );
    assert_eq!(e.paper.issues.len(), 41);
    assert!(e.paper.issues[0].line < 8);
    click(&ctx, &mut e, size, "41 errors");
    let copy = copied_text(click(&ctx, &mut e, size, "Copy All")).unwrap();
    let mut lines = copy.lines();
    assert_eq!(lines.next(), Some("Øya.layout — 41 errors"));
    assert_eq!(lines.next(), Some(""));
    assert!(lines.eq(e.paper.issues.iter().map(ToString::to_string)));
    assert!(!copy.contains("Private story"));
    assert!(!e.doc.dirty());
    assert!(e.paper.pdf("Invalid").is_err());
}

#[test]
fn appearance_buttons_switch_in_place_without_editing_the_example() {
    use ark_desktop::chrome::Theme;
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    e.perform(&ctx, Action::Example).unwrap();
    let paper = e.paper.preview(300);
    e.perform(&ctx, Action::Settings).unwrap();
    let size = vec2(730., 490.);
    let editor = label(&ctx, &mut e, size, "Editor");
    for (label_text, choice) in [
        ("Dark", Theme::Dark),
        ("Midnight", Theme::Midnight),
        ("Office", Theme::Office),
        ("High contrast", Theme::HighContrast),
        ("Light", Theme::Light),
        ("System", Theme::System),
    ] {
        click(&ctx, &mut e, size, label_text);
        assert_eq!(e.prefs.theme, choice);
        assert_eq!(label(&ctx, &mut e, size, "Editor"), editor);
        assert_eq!(e.doc.text, EXAMPLE);
        assert!(!e.doc.dirty());
        assert_eq!(paper.pixels(), e.paper.preview(300).pixels());
    }
}

#[test]
fn settings_affect_only_the_editor_and_new_document_source() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    e.perform(&ctx, Action::Example).unwrap();
    let size = vec2(730., 490.);
    let original = e.paper.preview(300);
    frame(&ctx, &mut e, size, vec![]);
    let id = egui::Id::unique(("source", e.generation));
    let mut state = TextEditState::load(&ctx, id).unwrap();
    ark_desktop::writing::set_selection(&mut state, 2..6);
    state.store(&ctx, id);
    ctx.memory_mut(|m| m.request_focus(id));
    e.perform(&ctx, Action::Settings).unwrap();
    frame(&ctx, &mut e, size, vec![]);
    let _ =
        ark_desktop::desktop::test_frame(&ctx, Default::default(), |root| e.show_settings(root));
    assert!(e.settings_open);
    e.perform(&ctx, Action::Close).unwrap();
    assert!(!e.settings_open && !e.closing);
    e.prefs = settings::Preferences {
        editor_size: 15,
        paper: "A5",
        landscape: true,
        flow: true,
        ..e.prefs
    };
    frame(&ctx, &mut e, size, vec![]);
    frame(&ctx, &mut e, size, vec![]);
    assert!(ctx.memory(|m| m.has_focus(id)));
    let cursor = TextEditState::load(&ctx, id)
        .unwrap()
        .cursor
        .char_range()
        .unwrap();
    assert_eq!(cursor.sorted_cursors().map(|c| c.index.0), [2, 6]);
    assert_eq!(e.doc.text, EXAMPLE);
    assert_eq!(e.paper.preview(300).pixels(), original.pixels());

    e.perform(&ctx, Action::New).unwrap();
    frame(&ctx, &mut e, size, vec![]);
    assert!(!e.doc.dirty());
    assert_eq!(
        e.doc.text,
        "Defaults\n  paper: A5\n  orientation: landscape\n  mode: flow\n  margin: 25\n  body: Georgia\n  h1: 19\n  h2: 14\n  h3: 11.5\n\n"
    );
    assert_eq!(e.line, 11);
    assert_eq!(e.paper.sheet.dimensions(), "210 × 148 mm");
    e.perform(&ctx, Action::Example).unwrap();
    assert_eq!(e.paper.sheet, source::Page::default());
}

#[test]
fn export_ends_a_drag_even_before_the_next_mouse_move() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    e.perform(&ctx, Action::Example).unwrap();
    let size = vec2(1180., 820.);
    let id = egui::Id::unique(("source", e.generation));
    let selection = || {
        TextEditState::load(&ctx, id)
            .unwrap()
            .cursor
            .char_range()
            .unwrap()
    };
    frame(&ctx, &mut e, size, vec![]);
    frame(&ctx, &mut e, size, vec![]);
    let start = egui::pos2(208., 67.);
    let press = Event::PointerButton {
        pos: start,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Default::default(),
    };
    frame(
        &ctx,
        &mut e,
        size,
        vec![Event::PointerMoved(start), press.clone()],
    );
    frame(
        &ctx,
        &mut e,
        size,
        vec![Event::PointerMoved(egui::pos2(253., 87.))],
    );
    assert!(ctx.is_being_dragged(id));
    let selected = selection();
    // macOS cancels off the main thread. Simulate the same response on Windows.
    #[cfg(windows)]
    native::CANCEL_EXPORT.set(true);
    e.perform(&ctx, Action::Export).unwrap();
    assert!(!ctx.is_being_dragged(id));
    assert!(!ctx.input(|i| i.pointer.any_down()));
    assert_eq!(selection(), selected);
    e.reconcile_pointer(&ctx, &mut vec![], || 0);
    let hover = Event::PointerMoved(egui::pos2(278., 199.));
    let mut events = vec![Event::WindowFocused(true), press, hover.clone()];
    e.reconcile_pointer(&ctx, &mut events, || 0);
    frame(&ctx, &mut e, size, events);
    frame(&ctx, &mut e, size, vec![hover]);
    assert_eq!(selection(), selected);
    assert!(!ctx.input(|i| i.pointer.any_down() || i.pointer.any_click()));
    assert!(!e.doc.dirty());
}

#[test]
fn toolbar_export_allows_a_new_click_or_drag_after_the_panel() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    e.perform(&ctx, Action::Example).unwrap();
    let size = vec2(1180., 820.);
    let start = egui::pos2(208., 67.);
    let button = |pressed| Event::PointerButton {
        pos: start,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    for held in [false, true] {
        #[cfg(windows)]
        native::CANCEL_EXPORT.set(true);
        click(&ctx, &mut e, size, "Export PDF");
        assert!(e.after_panel);
        let mut events = vec![Event::PointerMoved(start), button(true)];
        if !held {
            events.push(button(false));
        }
        let expected = events.clone();
        e.reconcile_pointer(&ctx, &mut events, || usize::from(held));
        assert_eq!(events, expected);
        frame(&ctx, &mut e, size, events);
        assert_eq!(ctx.input(|i| i.pointer.primary_down()), held);
        assert_eq!(ctx.input(|i| i.pointer.primary_clicked()), !held);
    }
}

#[test]
fn typography_changes_fonts_and_sizes_as_one_local_edit() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    let text = "Defaults\n  body: Georgia\n  headings: Baskerville\nRow\n  Box\n\n    # North\n    Coast\n  Box\n\n    South\nEnd Row";
    e.replace(
        &ctx,
        Document {
            text: text.into(),
            ..Default::default()
        },
    );
    e.open_type(5);
    let dialog = e.typography.as_ref().unwrap();
    assert_eq!(
        &dialog.status().0[7..],
        [
            "Georgia",
            source::fonts::Family::parse("Baskerville")
                .unwrap()
                .face(true, false)
        ]
    );
    let mut fields = dialog.fields.clone();
    fields[7] = "No such typeface".into();
    e.edit_type(&ctx, fields.clone(), true);
    assert!(!e.typography.as_ref().unwrap().status().2);
    assert_eq!(e.doc.text, text);
    fields[0] = "12".into();
    fields[7] = "Avenir Next".into();
    fields[8] = "auto".into();
    e.edit_type(&ctx, fields.clone(), false);
    assert_eq!(
        &e.typography.as_ref().unwrap().status().0[7..],
        [false, true].map(|b| source::fonts::Family::parse("Avenir Next")
            .unwrap()
            .face(b, false))
    );
    e.edit_type(&ctx, fields, true);
    assert_eq!(
        e.doc.text,
        text.replacen(
            "  Box\n",
            "  Box\n    font: 12\n    body: Avenir Next\n    headings: auto\n",
            1
        )
    );
    assert_eq!(e.paper.blocks[1].frame.body.name, "Georgia");
    assert_eq!(
        e.paper.preview(500).pixels(),
        Paper::layout(&e.doc.text).preview(500).pixels()
    );
    history_tests::drive(&ctx, &mut e, Action::Undo);
    assert_eq!(e.doc.text, text);
}

#[test]
fn tour_typography_changes_reflow_in_one_undo_step() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    e.perform(&ctx, Action::Example).unwrap();
    e.prefs.numbers = false;
    assert!(e.doc.path.is_none() && !e.doc.dirty());
    let size = vec2(730., 490.);
    let before = e.paper.blocks.last().unwrap().frame.rect.y;
    e.jump = Some(
        EXAMPLE
            .lines()
            .position(|l| l.trim_start().starts_with("# "))
            .unwrap()
            + 1,
    );
    label(
        &ctx,
        &mut e,
        size,
        "Heading 1  ·  Baskerville Bold  ·  34 pt",
    );
    click(&ctx, &mut e, size, "Type");
    let mut fields = e.typography.as_ref().unwrap().fields.clone();
    assert_eq!(fields[1], "34");
    fields[1] = "42".into();
    e.edit_type(&ctx, fields.clone(), false);
    assert_eq!(e.typography.as_ref().unwrap().status().0[1], "42 pt");
    e.edit_type(&ctx, fields, true);
    assert_eq!(e.doc.text, EXAMPLE.replace("h1: 34", "h1: 42"));
    assert!(e.doc.dirty() && e.doc.path.is_none());
    assert!(e.paper.blocks.last().unwrap().frame.rect.y > before);
    assert_eq!(e.paper.pages, 1);
    assert!(e.paper.pdf("Headings").is_ok());
    assert_eq!(
        e.paper.preview(600).pixels(),
        Paper::layout(&e.doc.text).preview(600).pixels()
    );
    frame(&ctx, &mut e, size, vec![]);
    history_tests::drive(&ctx, &mut e, Action::Undo);
    frame(&ctx, &mut e, size, vec![]);
    assert_eq!(e.doc.text, EXAMPLE);
}

#[test]
fn typography_rejects_invalid_sizes_and_discards_stale_edits() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    e.perform(&ctx, Action::Example).unwrap();
    e.open_type(1);
    let mut fields = e.typography.as_ref().unwrap().fields.clone();
    fields[0] = "200".into();
    e.edit_type(&ctx, fields.clone(), true);
    let (_, message, enabled) = e.typography.as_ref().unwrap().status();
    assert!(!enabled && !message.is_empty());
    assert_eq!(e.doc.text, EXAMPLE);
    fields[0] = "12".into();
    e.edit_type(&ctx, fields.clone(), false);
    assert!(e.typography.as_ref().unwrap().status().2);
    e.invalidate_type();
    let draft = e.typography.as_ref().unwrap();
    assert_eq!(draft.fields, fields);
    assert!(!draft.status().2);
    e.edit_type(&ctx, fields.clone(), true);
    assert_eq!(e.doc.text, EXAMPLE);
    e.replace(&ctx, Document::default());
    assert!(e.typography.is_none());
    e.edit_type(&ctx, fields, true);
    assert!(e.doc.text.is_empty() && !e.doc.dirty());
}

#[test]
fn typography_dialog_can_cancel_or_reset_an_inherited_size_locally() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    let size = vec2(1024., 720.);
    let src = "Defaults\n  h1: 33\nRow\n  Box\n\n    # One\n  Box\n\n    # Two\nEnd Row";
    e.replace(
        &ctx,
        Document {
            text: src.into(),
            saved: src.into(),
            ..Default::default()
        },
    );
    e.jump = Some(6);
    for button in ["Cancel", "Apply"] {
        quick(&ctx, &mut e, size, "Edit Box");
        click(&ctx, &mut e, size, "Typography…");
        let dialog = e.typography.as_ref().unwrap();
        assert_eq!(dialog.status().0[1], "33 pt");
        let mut fields = dialog.fields.clone();
        fields[1] = "auto".into();
        e.edit_type(&ctx, fields.clone(), false);
        assert_eq!(e.typography.as_ref().unwrap().status().0[1], "23 pt");
        if button == "Cancel" {
            e.close_type();
        } else {
            e.edit_type(&ctx, fields, true);
        }
        frame(&ctx, &mut e, size, vec![]);
        assert!(e.typography.is_none());
        if button == "Cancel" {
            assert_eq!(e.doc.text, src);
        }
    }
    assert_eq!(
        e.doc.text,
        src.replacen("  Box\n", "  Box\n    h1: auto\n", 1)
    );
    assert_eq!(e.paper.blocks[0].frame.sizes.headings[0], None);
    assert_eq!(e.paper.blocks[1].frame.sizes.headings[0], Some(33.));
    // Leave the toolbar so its hover hint no longer replaces the status.
    frame(&ctx, &mut e, size, vec![Event::PointerGone]);
    label(
        &ctx,
        &mut e,
        size,
        "Heading 1  ·  Helvetica Neue Bold  ·  23 pt",
    );
    assert_eq!(e.line, 7);
    assert!(ctx.memory(|m| m.has_focus(egui::Id::unique(("source", e.generation)))));
}

#[test]
fn preview_divider_stays_put_from_blank_startup_through_edits_and_resize() {
    let size = vec2(1200., 820.);
    for (outline, values) in [(false, false), (true, false), (false, true)] {
        let ctx = Context::default();
        let mut e = Editor::new(&ctx, None, None);
        e.outline_open = outline;
        e.values_open = values;
        let divider = |e: &mut Editor, size, events| {
            let out = frame(&ctx, e, size, events);
            let fill =
                ark_desktop::chrome::color("workspace", ctx.global_style().visuals.dark_mode);
            out.shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Rect(r) if r.fill == fill && r.rect.height() > size.y / 2. => {
                        assert!((r.rect.right() - size.x).abs() < 2., "{:?}", r.rect);
                        Some(r.rect.left())
                    }
                    _ => None,
                })
                .expect("preview background")
        };
        let initial = divider(&mut e, size, vec![]);
        assert!(
            initial < size.x * 0.65,
            "preview starts too narrow at {initial}"
        );
        for _ in 0..8 {
            assert_eq!(divider(&mut e, size, vec![]), initial);
        }
        assert_eq!(
            divider(&mut e, size, vec![Event::Text("Hello".into())]),
            initial
        );
        assert!(e.doc.text.ends_with("Hello"));
        assert_eq!(divider(&mut e, size, vec![]), initial);
        e.perform(&ctx, Action::Larger).unwrap();
        assert_eq!(divider(&mut e, size, vec![]), initial);

        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let start = egui::pos2(initial - 0.5, size.y / 2.);
        let end = start + vec2(90., 0.);
        divider(
            &mut e,
            size,
            vec![Event::PointerMoved(start), button(start, true)],
        );
        divider(&mut e, size, vec![Event::PointerMoved(end)]);
        divider(&mut e, size, vec![button(end, false)]);
        let moved = divider(&mut e, size, vec![]);
        assert!((moved - initial - 90.).abs() < 2., "{initial} -> {moved}");
        e.replace(&ctx, e.prefs.new_document());
        for _ in 0..5 {
            assert_eq!(divider(&mut e, size, vec![]), moved);
        }
        divider(&mut e, vec2(730., 490.), vec![]);
        assert_eq!(divider(&mut e, size, vec![]), moved);
        e.perform(&ctx, Action::Example).unwrap();
        assert_eq!(divider(&mut e, size, vec![]), moved);
    }
}

#[test]
fn preview_recovers_after_narrowing_and_reuses_its_bitmap_while_resizing() {
    for outline in [false, true] {
        let ctx = Context::default();
        let mut e = Editor::new(&ctx, None, None);
        e.perform(&ctx, Action::Example).unwrap();
        e.outline_open = outline;
        let mut bounds = |width| {
            let result = frame(&ctx, &mut e, vec2(width, 960.), vec![]);
            let id = e.texture.as_ref().unwrap().id();
            let rect = result
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Mesh(m) if m.texture_id == id => Some(m.calc_bounds()),
                    _ => None,
                })
                .unwrap();
            (rect.width(), id)
        };
        let wide = bounds(1200.);
        let narrow = bounds(730.);
        assert!(narrow.0 < wide.0);
        assert_eq!(narrow.1, wide.1);
        let mut settled = narrow;
        for _ in 0..10 {
            settled = bounds(730.);
        }
        assert_ne!(settled.1, narrow.1);
        let restored = bounds(1200.);
        assert!((wide.0 - restored.0).abs() < 1., "{wide:?} {restored:?}");
        assert_eq!(restored.1, settled.1);
    }
}

#[test]
fn first_line_number_stays_visible_when_typing_in_a_blank_document() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    let size = vec2(730., 490.);
    let number = |output: egui::FullOutput| {
        output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(t) if t.galley.text() == "1" => {
                    let bounds = t.visual_bounding_rect();
                    assert!(shape.clip_rect.contains_rect(bounds));
                    Some(bounds.center().y)
                }
                _ => None,
            })
            .unwrap()
    };
    frame(&ctx, &mut e, size, vec![]);
    let before = number(frame(&ctx, &mut e, size, vec![]));
    frame(&ctx, &mut e, size, vec![Event::Text("Hello".into())]);
    assert_eq!(e.doc.text, e.prefs.new_document().text + "Hello");
    assert_eq!(before, number(frame(&ctx, &mut e, size, vec![])));
}

#[test]
fn clicking_insert_box_stages_the_story_until_confirmed() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    e.replace(&ctx, Document::default());
    let size = vec2(840., 600.);
    click(&ctx, &mut e, size, "Box");
    label(&ctx, &mut e, size, "Insert");
    frame(&ctx, &mut e, size, vec![Event::Text("Title".into())]);
    assert!(e.doc.text.is_empty());
    std::thread::sleep(std::time::Duration::from_millis(115));
    click(&ctx, &mut e, size, "Insert");
    assert!(e.doc.text.contains("Title"), "{}", e.doc.text);
    assert!(e.paper.issues.is_empty());
}

#[test]
fn long_column_story_keeps_its_guide_and_cursor_through_resize() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    let story = "Write one continuous story. Linje Layout balances the lines across both columns and keeps the reading order from left to right. One line with **Tromsø**, Ålesund and `code`.";
    let src = format!("Box\n  columns: 2\n\n{story}\n\nEnd Box\n");
    e.replace(
        &ctx,
        Document {
            text: src.clone(),
            saved: src.clone(),
            ..Default::default()
        },
    );
    e.prefs.numbers = true;
    e.jump = Some(4);
    let mut counts = Vec::new();
    for width in [1260., 800., 1260.] {
        let size = vec2(width, 850.);
        frame(&ctx, &mut e, size, vec![]);
        let output = frame(&ctx, &mut e, size, vec![]);
        let text = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == src => Some(t),
                _ => None,
            })
            .unwrap();
        // The source frame reserves the full gutter even after a resize.
        for n in 1..=6 {
            assert!(
                output.shapes.iter().any(|s| matches!(&s.shape,
                    egui::Shape::Text(label) if label.galley.text() == n.to_string()
                        && s.clip_rect.contains_rect(label.visual_bounding_rect())
                        && label.visual_bounding_rect().right() < text.pos.x
                )),
                "clipped line number {n} at width {width}"
            );
        }
        let galley = &text.galley;
        let groups: Vec<_> = galley
            .rows
            .split_inclusive(|r| r.ends_with_newline)
            .collect();
        let rows = groups[3];
        assert_eq!(groups.len(), 7);
        assert!(rows.len() > 1);
        counts.push(rows.len());
        assert_eq!(rows.iter().map(|r| r.text()).collect::<String>(), story);
        let indent = rows[0].pos.x + rows[0].x_offset(0.into());
        assert!(indent > 0.);
        let mut at = src.find(story).unwrap();
        for row in rows {
            assert_eq!(row.pos.x + row.x_offset(0.into()), indent);
            let pos = vec2(indent, row.rect().center().y);
            let cursor = galley.cursor_from_pos(pos);
            assert_eq!(cursor.index.0, at);
            assert_eq!(ark_desktop::writing::line_column(galley, cursor).0, 3);
            assert_eq!(galley.pos_from_cursor(cursor).left(), indent);
            at += row.glyphs.len();
            assert!(output.shapes.iter().any(|s| matches!(&s.shape,
                egui::Shape::LineSegment { points, .. }
                  if (points[0].x - (text.pos.x - 2.)).abs() < 0.6
                    && points[0].y <= text.pos.y + row.rect().center().y
                    && points[1].y >= text.pos.y + row.rect().center().y)));
        }
        assert_eq!(groups[5][0].rect().left(), 0.);
        // Drag over the whole paragraph, including every soft break.
        let point =
            |row: &egui::epaint::text::PlacedRow, x| text.pos + vec2(x, row.rect().center().y);
        let start = point(&rows[0], indent);
        let end = point(rows.last().unwrap(), rows.last().unwrap().rect().right());
        let button = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: Default::default(),
        };
        frame(
            &ctx,
            &mut e,
            size,
            vec![Event::PointerMoved(start), button(start, true)],
        );
        frame(&ctx, &mut e, size, vec![Event::PointerMoved(end)]);
        frame(&ctx, &mut e, size, vec![button(end, false)]);
        let copied = frame(&ctx, &mut e, size, vec![Event::Copy]);
        assert_eq!(copied_text(copied.platform_output).as_deref(), Some(story));
        assert!(!e.doc.dirty());
    }
    assert!(counts[1] > counts[0]);
    assert_eq!(counts[0], counts[2]);
}

#[test]
fn source_theme_preserves_layout_properties_and_signed_values() {
    use ark_desktop::chrome::Theme;
    let ctx = Context::default();
    let text = "Box\n  width: 48%\n  offset: -5, 0\n\n  Øya";
    for theme in [Theme::Midnight, Theme::Office] {
        theme.apply(&ctx);
        let _ = ark_desktop::desktop::test_frame(&ctx, Default::default(), |ui| {
            let font = chrome::theme(ui).source_font(16.);
            let galley = structure::highlight(ui, text, 160., &font, None);
            assert_eq!(galley.text(), text);
            let color = |part: &str| {
                let byte = text.find(part).unwrap();
                let section = galley
                    .job
                    .sections
                    .iter()
                    .find(|s| s.byte_range.contains(&byte.into()))
                    .unwrap();
                assert_eq!(section.format.font_id, font);
                section.format.color
            };
            assert_eq!(color("Øya"), theme.color("text"));
            assert_eq!(color("48"), theme.color("number"));
            if theme == Theme::Midnight {
                assert_eq!(color("-5"), theme.color("number"));
                assert_eq!(color("%"), theme.color("keyword"));
                assert_eq!(color("width"), theme.color("property"));
            }
        });
    }
}

#[test]
fn wrapped_rows_keep_real_indentation_styles_and_source_offsets() {
    let ctx = Context::default();
    let src = "Row\n  Box\n\n    **Words** with æøå and `inline code` that wrap across a few lines.  \n    ~~~\n    abcdefghijklmnopqrstuvwxyz0123456789\n    ~~~\nEnd Row\nBox\n\nabcdefghijklmnopqrstuvwxyz0123456789\nEnd Box\nPlain prose can still wrap at the left edge.";
    let _ = ark_desktop::desktop::test_frame(&ctx, Default::default(), |root| {
        egui::CentralPanel::default().show(root, |ui| {
            let font = FontId::monospace(14.);
            let galley = structure::highlight(ui, src, 140., &font, None);
            for (fragment, key) in [
                ("Row", "directive"),
                ("Box", "directive"),
                ("**Words**", "keyword"),
                ("`inline code`", "property"),
                ("Plain prose", "text"),
            ] {
                let at = src.find(fragment).unwrap();
                let section = galley
                    .job
                    .sections
                    .iter()
                    .find(|s| s.byte_range.contains(&at.into()))
                    .unwrap();
                assert_eq!(section.format.color, chrome::ink(ui, key), "{fragment}");
            }
            let groups: Vec<_> = galley
                .rows
                .split_inclusive(|r| r.ends_with_newline)
                .collect();
            assert_eq!(groups.len(), src.lines().count());
            for index in [3, 5, 10, 12] {
                let rows = groups[index];
                assert!(rows.len() > 1);
                let left = rows[0].pos.x + rows[0].x_offset((if index < 6 { 4 } else { 0 }).into());
                assert_eq!(
                    left > 0.,
                    index != 12,
                    "group {index}, left {left}, first {:?}",
                    rows[0].rect()
                );
                assert!(rows.iter().all(|row| !row.glyphs.is_empty()));
                for row in &rows[1..] {
                    assert_eq!(row.rect().left(), left);
                    assert!(row.rect().right() <= 141.);
                }
            }
            let mut byte = 0;
            let mut y = 0.;
            for row in &galley.rows {
                assert_eq!(row.rect().top(), y);
                y = row.rect().bottom();
                for g in &row.glyphs {
                    assert!(
                        galley
                            .job
                            .sections
                            .iter()
                            .any(|section| section.byte_range.contains(&byte.into()))
                    );
                    assert!(src[byte..].starts_with(g.chr));
                    byte += g.chr.len_utf8();
                }
                if row.ends_with_newline {
                    assert!(src[byte..].starts_with('\n'));
                    byte += 1;
                }
            }
            assert_eq!(byte, src.len());
            assert_eq!(y, galley.rect.bottom());
        });
    });
}

#[test]
fn element_tools_apply_accent_and_upright_text_together() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    let size = vec2(1040., 750.);
    let text = "Box\n  size: 50, 65\n  accent: teal\n  fill: mist\n\nOSLO\n\nEnd Box\n";
    e.replace(
        &ctx,
        Document {
            text: text.into(),
            saved: text.into(),
            ..Default::default()
        },
    );
    e.open_element(Action::Add, Some(1));
    click(&ctx, &mut e, size, "Vertical");
    click(&ctx, &mut e, size, "Border & Accent");
    let color = label(&ctx, &mut e, size, "teal");
    click_at(&ctx, &mut e, size, color - vec2(33., 0.));
    click(&ctx, &mut e, size, "  navy  ");
    click(&ctx, &mut e, size, "Right");
    assert_eq!(e.doc.text, text);
    std::thread::sleep(std::time::Duration::from_millis(110));
    click(&ctx, &mut e, size, "Update");
    assert!(e.element.is_none());
    assert!(e.paper.issues.is_empty());
    let f = &e.paper.blocks[0].frame;
    assert!(f.vertical);
    assert_eq!((f.rotation, f.text_rotation), (0., 0.));
    assert_eq!(f.decoration.accent_side, source::Side::Right);
    assert_eq!(f.decoration.accent, source::values::swatch("navy"));
    assert!(e.doc.text.contains("text direction: vertical"));
    assert!(!e.doc.text.contains("rotation:"));
    history_tests::drive(&ctx, &mut e, Action::Undo);
    assert_eq!(e.doc.text, text);
}

#[test]
fn element_tools_respect_defaults_and_local_exceptions_in_a_row() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    let size = vec2(1060., 780.);
    let text = "Defaults\n  $tone: teal\n  accent: $tone\n\nRow\n\n  Box\n\n    Å\n\n  Box\n    accent side: bottom\n    text direction: horizontal\n\n    B\nEnd Row\n";
    e.replace(
        &ctx,
        Document {
            text: text.into(),
            saved: text.into(),
            ..Default::default()
        },
    );
    e.open_element(Action::Defaults, None);
    click(&ctx, &mut e, size, "Border & Accent");
    label(&ctx, &mut e, size, "Accent width (mm)");
    click(&ctx, &mut e, size, "Left");
    click(&ctx, &mut e, size, "Cancel");
    e.open_element(Action::Appearance, Some(5));
    label(&ctx, &mut e, size, "Shared by 2 boxes");
    click(&ctx, &mut e, size, "Text");
    click(&ctx, &mut e, size, "Vertical");
    click(&ctx, &mut e, size, "Border & Accent");
    label(&ctx, &mut e, size, "Local values · 2");
    click(&ctx, &mut e, size, "Top");
    assert_eq!(e.doc.text, text);
    std::thread::sleep(std::time::Duration::from_millis(110));
    click(&ctx, &mut e, size, "Update");
    assert!(e.element.is_none());
    assert!(e.paper.issues.is_empty());
    let a = &e.paper.blocks[0].frame;
    let b = &e.paper.blocks[1].frame;
    assert!(a.vertical && !b.vertical);
    assert_eq!(a.decoration.accent_side, source::Side::Top);
    assert_eq!(b.decoration.accent_side, source::Side::Bottom);
    for f in [a, b] {
        assert_eq!(f.decoration.accent, source::values::swatch("teal"));
    }
    assert_eq!(e.doc.text.matches("accent: $tone").count(), 1);
    history_tests::drive(&ctx, &mut e, Action::Undo);
    assert_eq!(e.doc.text, text);
}

#[test]
fn element_tools_position_the_selected_line_and_add_lines_inside_layers() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    let size = vec2(1030., 740.);
    let text = "Box\n  size: 90, 0.75\n  line style: dashed\n\nEnd Box\n";
    e.replace(
        &ctx,
        Document {
            text: text.into(),
            ..Default::default()
        },
    );
    click(&ctx, &mut e, size, "Size & Position");
    label(&ctx, &mut e, size, "Thickness (mm)");
    click(&ctx, &mut e, size, "Set position");
    label(&ctx, &mut e, size, "From left (mm)");
    std::thread::sleep(std::time::Duration::from_millis(110));
    click(&ctx, &mut e, size, "Update");
    assert!(e.element.is_none());
    assert_eq!(e.paper.blocks.len(), 1);
    assert!(e.doc.text.contains("size: 90, 0.75"));
    assert!(e.doc.text.contains("x: 18"));
    assert!(!e.doc.text.contains("height:"));
    history_tests::drive(&ctx, &mut e, Action::Undo);
    assert_eq!(e.doc.text, text);

    let text = "Layers\n  height: 65\n\n  Box\n    fill: mist\n\n    Under\nEnd Layers\n";
    e.replace(
        &ctx,
        Document {
            text: text.into(),
            ..Default::default()
        },
    );
    click(&ctx, &mut e, size, "Line");
    label(&ctx, &mut e, size, "Layer anchor");
    click(&ctx, &mut e, size, "Insert");
    assert!(e.element.is_none());
    assert_eq!(e.paper.blocks.len(), 2);
    assert!(e.paper.blocks[1].frame.line_style.is_some());
    assert!(e.doc.text.ends_with("End Layers\n"));
    assert!(e.paper.issues.is_empty());
    history_tests::drive(&ctx, &mut e, Action::Undo);
    assert_eq!(e.doc.text, text);
}

#[test]
fn line_tool_selects_thickness_and_edits_only_the_divider() {
    use actions::Edit::Set;
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    let size = vec2(730., 490.);
    let defaults = "Defaults\n  margin: 20\n  size: 80, 25\n  pad: 4\n  fill: sand";
    e.replace(
        &ctx,
        Document {
            text: defaults.into(),
            ..Default::default()
        },
    );
    e.perform(&ctx, Action::Divider).unwrap();
    frame(&ctx, &mut e, size, vec![]);
    let line = e.paper.blocks[0].frame.line;
    assert_eq!(e.paper.blocks[0].frame.fill, Some([0; 3]));
    assert!((e.paper.blocks[0].frame.rect.w / source::MM - 170.).abs() < 1e-6);
    assert!((e.paper.blocks[0].frame.rect.h / source::MM - 0.5).abs() < 1e-6);
    frame(&ctx, &mut e, size, vec![Event::Text("1.25".into())]);
    assert!(e.doc.text.contains("height: 1.25"), "{}", e.doc.text);
    quick(&ctx, &mut e, size, "Edit Line");
    label(&ctx, &mut e, size, "Thickness (mm)");
    label(&ctx, &mut e, size, "Color");
    let before = e.doc.text.clone();
    click(&ctx, &mut e, size, "Line style");
    click(&ctx, &mut e, size, "dashed");
    assert_eq!(e.doc.text, before.replace("solid", "dashed"));
    history_tests::drive(&ctx, &mut e, Action::Undo);
    assert_eq!(e.doc.text, before);
    history_tests::drive(&ctx, &mut e, Action::Redo);
    e.layout_edit(&ctx, line, Set("fill", "teal")).unwrap();
    assert_eq!(e.paper.blocks[0].frame.fill, Some([12, 103, 103]));
    assert!(e.doc.text.starts_with(defaults));
    let pair = "Box\n  size: 80,5, 1\n  line style: dotted\nEnd Box";
    e.replace(
        &ctx,
        Document {
            text: pair.into(),
            ..Default::default()
        },
    );
    e.layout_edit(&ctx, 1, Set("height", "0.75")).unwrap();
    assert_eq!(e.doc.text, pair.replace(", 1", ", 0.75"));
}

#[test]
fn layers_tool_selects_adds_reorders_and_undoes() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    let size = vec2(730., 490.);
    e.replace(&ctx, Document::default());
    e.perform(&ctx, Action::Layers).unwrap();
    let inserted = e.doc.text.clone();
    assert_eq!(e.paper.blocks.len(), 2);
    quick(&ctx, &mut e, size, "Edit Layers");
    click(&ctx, &mut e, size, "Add layer");
    assert_eq!(e.paper.blocks.len(), 3);
    assert_eq!(e.paper.blocks[2].frame.text.trim(), "New layer");
    let added = e.doc.text.clone();
    quick(&ctx, &mut e, size, "Edit Box");
    click(&ctx, &mut e, size, "Send backward");
    assert_eq!(e.paper.blocks[1].frame.text.trim(), "New layer");
    history_tests::drive(&ctx, &mut e, Action::Undo);
    assert_eq!(e.doc.text, added);
    history_tests::drive(&ctx, &mut e, Action::Undo);
    assert_eq!(e.doc.text, inserted);
    e.jump = Some(1);
    quick(&ctx, &mut e, size, "Edit Layers");
    click(&ctx, &mut e, size, "Add line layer");
    label(&ctx, &mut e, size, "Edit Line");
    assert!(e.paper.blocks[2].frame.line_style.is_some());
    assert!(e.paper.pdf("Layers").is_ok());
}

#[test]
fn preview_picks_the_front_box_and_outline_can_reach_the_back() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    let size = vec2(1180., 820.);
    let src = "Layers\n  Box\n    height: 60\n\n    Back\n  Box\n    height: 60\n    fill: navy\n\n    Front\nEnd Layers";
    e.replace(
        &ctx,
        Document {
            text: src.into(),
            saved: src.into(),
            ..Default::default()
        },
    );
    frame(&ctx, &mut e, size, vec![]);
    let out = frame(&ctx, &mut e, size, vec![]);
    let page = out
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Mesh(m) if m.texture_id == e.texture.as_ref().unwrap().id() => {
                Some(m.calc_bounds())
            }
            _ => None,
        })
        .unwrap();
    let pos = page.min + page.size() * vec2(0.5, 0.15);
    frame(&ctx, &mut e, size, vec![Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        frame(
            &ctx,
            &mut e,
            size,
            vec![Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            }],
        );
    }
    frame(&ctx, &mut e, size, vec![]);
    assert_eq!(e.line, 6);
    click(&ctx, &mut e, size, "Navigator");
    click(&ctx, &mut e, size, "2   Box · Back");
    assert_eq!(e.line, 2);
    quick(&ctx, &mut e, size, "Edit Box");
    click(&ctx, &mut e, size, "Bring forward");
    assert_eq!(e.paper.blocks[1].frame.text.trim(), "Back");
}

#[test]
fn values_sidebar_edits_a_definition_and_reviews_repeated_colors() {
    for size in [vec2(730., 490.), vec2(1180., 820.)] {
        let ctx = Context::default();
        let mut e = Editor::new(&ctx, None, None);
        e.perform(&ctx, Action::Example).unwrap();
        click(&ctx, &mut e, size, "Styles");
        assert!(e.values_open && !e.outline_open);
        click(&ctx, &mut e, size, "teal");
        label(&ctx, &mut e, size, "Edit value");
        frame(&ctx, &mut e, size, vec![Event::Text("blue".into())]);
        assert_eq!(e.doc.text, EXAMPLE);
        click(&ctx, &mut e, size, "Update");
        assert_eq!(
            e.doc.text,
            EXAMPLE.replace("$accent: teal", "$accent: blue")
        );
        let before = e.paper.preview(400);
        click(&ctx, &mut e, size, "Share…");
        assert!(!e.doc.text.contains("$color"));
        click(&ctx, &mut e, size, "Share");
        assert!(e.doc.text.contains("$color: navy"));
        assert_eq!(e.paper.preview(400).pixels(), before.pixels());
        click(&ctx, &mut e, size, "Navigator");
        assert!(e.outline_open && !e.values_open);
        e.perform(&ctx, Action::Values).unwrap();
        assert!(e.values_open && !e.outline_open);
    }
}

#[test]
fn tour_swatch_changes_both_references_in_one_step() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    e.perform(&ctx, Action::Example).unwrap();
    let size = vec2(1180., 820.);
    click(&ctx, &mut e, size, "Styles");
    let y = label(&ctx, &mut e, size, "teal").y;
    click_at(&ctx, &mut e, size, egui::pos2(171., y));
    click(&ctx, &mut e, size, "  blue  ");
    assert_eq!(
        e.doc.text,
        EXAMPLE.replace("$accent: teal", "$accent: blue")
    );
    let blue = source::values::swatch("blue");
    assert!(e.paper.blocks.iter().any(|b| b.frame.fill == blue));
    assert_eq!(e.paper.blocks.last().unwrap().frame.ink, blue);
    assert_eq!(e.paper.pages, 1);
    assert!(e.paper.pdf("Tour").is_ok());
    assert_eq!(
        e.paper.preview(500).pixels(),
        Paper::layout(&e.doc.text).preview(500).pixels()
    );
    history_tests::drive(&ctx, &mut e, Action::Undo);
    assert_eq!(e.doc.text, EXAMPLE);
}

fn value_key(key: egui::Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    }
}

#[test]
fn values_create_use_edit_and_cancel_without_typing_in_source() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    let size = vec2(1180., 820.);
    let src = "Row\n  Box\n\n    Morning  \nEnd Row";
    e.replace(
        &ctx,
        Document {
            text: src.into(),
            ..Default::default()
        },
    );
    e.jump = Some(4);
    click(&ctx, &mut e, size, "Styles");
    click(&ctx, &mut e, size, "+ New value");
    label(&ctx, &mut e, size, "Name");
    frame(&ctx, &mut e, size, vec![Event::Text("brand".into())]);
    click(&ctx, &mut e, size, "Pick a color");
    click(&ctx, &mut e, size, "  teal  ");
    assert_eq!(e.doc.text, src);
    click(&ctx, &mut e, size, "Create");
    let created = format!("Defaults\n  $brand: teal\n\n{src}");
    assert_eq!(e.doc.text, created);
    assert_eq!(e.owner(), 5);
    click(&ctx, &mut e, size, "Use ⏷");
    click(&ctx, &mut e, size, "Text color");
    let applied = created.replace("  Box\n", "  Box\n    ink: $brand\n");
    assert_eq!(e.doc.text, applied);
    assert_eq!(e.paper.blocks[0].frame.ink, source::values::swatch("teal"));
    click(&ctx, &mut e, size, "teal");
    label(&ctx, &mut e, size, "Edit value");
    frame(&ctx, &mut e, size, vec![Event::Text("12".into())]);
    click(&ctx, &mut e, size, "Update");
    assert!(e.value_form.is_some());
    assert_eq!(e.doc.text, applied);
    click(&ctx, &mut e, size, "Cancel");
    click(&ctx, &mut e, size, "teal");
    label(&ctx, &mut e, size, "Edit value");
    frame(&ctx, &mut e, size, vec![Event::Text("navy".into())]);
    frame(&ctx, &mut e, size, vec![value_key(egui::Key::Enter)]);
    assert_eq!(e.doc.text, applied.replace("teal", "navy"));
    history_tests::drive(&ctx, &mut e, Action::Undo);
    assert_eq!(e.doc.text, applied);
    history_tests::drive(&ctx, &mut e, Action::Undo);
    assert_eq!(e.doc.text, created);
    history_tests::drive(&ctx, &mut e, Action::Undo);
    assert_eq!(e.doc.text, src);
}

#[test]
fn values_create_style_from_box_and_apply_with_local_overrides() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    let size = vec2(1180., 820.);
    let src = "Box\n  ink: teal\n  pad: 4\n  width: 120\n\nFirst\nBox\n  ink: navy\n  align: right\n\nSecond";
    e.replace(
        &ctx,
        Document {
            text: src.into(),
            ..Default::default()
        },
    );
    click(&ctx, &mut e, size, "Styles");
    click(&ctx, &mut e, size, "+ New style");
    label(&ctx, &mut e, size, "New box style");
    frame(&ctx, &mut e, size, vec![Event::Text("Card".into())]);
    click(&ctx, &mut e, size, "Create");
    let created = format!(
        "Style Card\n  ink: teal\n  pad: 4\n\n{}",
        src.replace("Box\n  ink: teal\n  pad: 4", "Box Card")
    );
    assert_eq!(e.doc.text, created);
    assert_eq!(e.owner(), 5);
    e.jump = Some(13);
    click(&ctx, &mut e, size, "Apply ⏷");
    click(&ctx, &mut e, size, "Replace with style");
    assert_eq!(e.doc.text, created.replace("Box\n  ink: navy", "Box Card"));
    assert_eq!(e.paper.blocks[1].frame.ink, source::values::swatch("teal"));
    assert_eq!(
        e.paper.preview(500).pixels(),
        Paper::layout(&e.doc.text).preview(500).pixels()
    );
    assert!(e.paper.pdf("Card").is_ok());
    click(&ctx, &mut e, size, "Edit");
    label(&ctx, &mut e, size, "Edit box style");
    frame(&ctx, &mut e, size, vec![Event::Text("Note".into())]);
    click(&ctx, &mut e, size, "Update");
    assert!(e.doc.text.contains("Style Note\n"));
    assert!(e.doc.text.contains("Box Note\n"));
    click(&ctx, &mut e, size, "2 uses");
    click(&ctx, &mut e, size, "Definition · line 1");
    assert_eq!(e.line, 1);
}

#[test]
fn values_create_a_style_from_scratch_using_a_shared_color() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    let size = vec2(1180., 820.);
    let src = "Defaults\n  $brand: blue\n\nBox\n\nFirst";
    e.replace(
        &ctx,
        Document {
            text: src.into(),
            ..Default::default()
        },
    );
    click(&ctx, &mut e, size, "Styles");
    click(&ctx, &mut e, size, "+ New style");
    label(&ctx, &mut e, size, "New box style");
    frame(&ctx, &mut e, size, vec![Event::Text("Card".into())]);
    click(&ctx, &mut e, size, "+ Add property");
    click(&ctx, &mut e, size, "Fill");
    click(&ctx, &mut e, size, "⏷");
    click(&ctx, &mut e, size, "$brand · blue");
    click(&ctx, &mut e, size, "Create");
    assert_eq!(
        e.doc.text,
        src.replace("Box", "Style Card\n  fill: $brand\n\nBox")
    );
    e.jump = Some(7);
    click(&ctx, &mut e, size, "Apply ⏷");
    click(&ctx, &mut e, size, "Apply Card");
    assert!(e.doc.text.contains("Box Card\n"));
    assert_eq!(e.paper.blocks[0].frame.fill, source::values::swatch("blue"));
}

#[test]
fn values_keyboard_input_and_history_stay_in_the_active_field() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    e.perform(&ctx, Action::Example).unwrap();
    let size = vec2(960., 720.);
    click(&ctx, &mut e, size, "Styles");
    click(&ctx, &mut e, size, "teal");
    label(&ctx, &mut e, size, "Edit value");
    frame(&ctx, &mut e, size, vec![Event::Text("blue".into())]);
    history_tests::drive(&ctx, &mut e, Action::SelectAll);
    frame(
        &ctx,
        &mut e,
        size,
        vec![Event::Paste("navy".into()), value_key(egui::Key::Enter)],
    );
    assert_eq!(
        e.doc.text,
        EXAMPLE.replace("$accent: teal", "$accent: navy")
    );
    click(&ctx, &mut e, size, "navy");
    label(&ctx, &mut e, size, "Edit value");
    frame(&ctx, &mut e, size, vec![Event::Text("mint".into())]);
    frame(&ctx, &mut e, size, vec![value_key(egui::Key::Escape)]);
    assert!(e.value_form.is_none());
    assert_eq!(
        e.doc.text,
        EXAMPLE.replace("$accent: teal", "$accent: navy")
    );
    history_tests::drive(&ctx, &mut e, Action::Undo);
    assert_eq!(e.doc.text, EXAMPLE);
}

#[test]
fn values_file_save_keeps_unconfirmed_edits_separate_and_reopens_committed_ones() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    let size = vec2(960., 720.);
    let path = PathBuf::from(format!(
        "../target/values-save-{}.layout",
        std::process::id()
    ));
    file_io::write_checked(&path, EXAMPLE.as_bytes(), None).unwrap();
    e.replace(&ctx, Document::read(path.clone()).unwrap());
    click(&ctx, &mut e, size, "Styles");
    click(&ctx, &mut e, size, "teal");
    label(&ctx, &mut e, size, "Edit value");
    frame(&ctx, &mut e, size, vec![Event::Text("navy".into())]);
    history_tests::drive(&ctx, &mut e, Action::Save);
    assert_eq!(Document::read(path.clone()).unwrap().text, EXAMPLE);
    click(&ctx, &mut e, size, "Update");
    history_tests::drive(&ctx, &mut e, Action::Save);
    let saved = Document::read(path.clone()).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(
        saved.text,
        EXAMPLE.replace("$accent: teal", "$accent: navy")
    );
    let before = e.paper.preview(400);
    click(&ctx, &mut e, size, "navy");
    e.replace(&ctx, saved);
    assert!(e.value_form.is_none());
    assert_eq!(e.paper.preview(400).pixels(), before.pixels());
}

#[test]
fn find_navigates_unicode_source_and_invalidates_matches_on_edit() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    let size = vec2(720., 490.);
    e.doc.text = "🌄 Blå

Blå"
    .into();
    e.refresh(&ctx);
    click(&ctx, &mut e, size, "Find");
    assert!(e.find.open);
    frame(&ctx, &mut e, size, vec![]);
    frame(&ctx, &mut e, size, vec![Event::Text("blå".into())]);
    assert_eq!(e.find.matches.len(), 2);
    e.perform(&ctx, Action::FindPrevious).unwrap();
    frame(&ctx, &mut e, size, vec![]);
    assert_eq!(e.find.current, Some(1));
    assert_eq!(e.line, 3);
    e.perform(&ctx, Action::FindNext).unwrap();
    frame(&ctx, &mut e, size, vec![]);
    assert_eq!(e.line, 1);
    e.doc.text.clear();
    e.refresh(&ctx);
    frame(&ctx, &mut e, size, vec![]);
    assert!(e.find.matches.is_empty());
    click(&ctx, &mut e, size, "Find");
    assert!(!e.find.open);
}

#[test]
fn defaults_keeps_colors_separate_from_type_and_export() {
    let size = vec2(1090., 760.);
    for text in [
        "",
        "Defaults\n  body: Georgia\n  headings: Baskerville\n  font: 13\n  ink: teal\n\nBox\n\nNorth",
    ] {
        let ctx = Context::default();
        let mut e = Editor::new(&ctx, None, None);
        e.replace(
            &ctx,
            Document {
                text: text.into(),
                ..Default::default()
            },
        );
        click(&ctx, &mut e, size, "Defaults");
        click(&ctx, &mut e, size, "Colors");
        label(&ctx, &mut e, size, "Text color");
        label(&ctx, &mut e, size, "Box fill");
        let out = frame(&ctx, &mut e, size, vec![]);
        for s in &out.shapes {
            if let egui::Shape::Text(t) = &s.shape {
                assert!(!matches!(
                    t.galley.text(),
                    "Apply & Export PDF"
                        | "Typography"
                        | "Body font"
                        | "Heading font"
                        | "Size (pt)"
                ));
            }
        }
        if text.is_empty() {
            click(&ctx, &mut e, size, "Cancel");
        } else {
            click(&ctx, &mut e, size, "×");
            std::thread::sleep(std::time::Duration::from_millis(110));
            click(&ctx, &mut e, size, "Apply");
            assert_eq!(e.doc.text, text.replace("  ink: teal\n", ""));
            history_tests::drive(&ctx, &mut e, Action::Undo);
        }
        assert!(e.element.is_none());
        assert_eq!(e.doc.text, text);
    }
}

#[test]
fn type_edits_document_fonts_from_a_blank_page_or_a_box_without_changing_local_fonts() {
    let size = vec2(1090., 760.);
    for text in [
        "",
        "Box\n  body: Baskerville\n\nNorth",
        "Defaults\n  body: Georgia\n  ink: teal\n\nBox\n  body: Baskerville\n\nNorth",
    ] {
        let ctx = Context::default();
        let mut e = Editor::new(&ctx, None, None);
        e.replace(
            &ctx,
            Document {
                text: text.into(),
                ..Default::default()
            },
        );
        if text.is_empty() {
            click(&ctx, &mut e, size, "Type");
        } else {
            e.jump = Some(text.lines().count());
            click(&ctx, &mut e, size, "Type");
            assert_eq!(e.typography.as_ref().unwrap().fields[7], "Baskerville");
            e.close_type();
            quick(&ctx, &mut e, size, "Type");
            click(&ctx, &mut e, size, "Document fonts…");
        }
        let mut fields = e.typography.as_ref().unwrap().fields.clone();
        fields[7] = "Avenir Next".into();
        e.edit_type(&ctx, fields, true);
        let expected = if text.starts_with("Defaults") {
            text.replace("Georgia", "Avenir Next")
        } else {
            format!("Defaults\n  body: Avenir Next\n\n{text}")
        };
        assert_eq!(e.doc.text, expected);
        history_tests::drive(&ctx, &mut e, Action::Undo);
        assert_eq!(e.doc.text, text);
    }
}

#[test]
fn defaults_dialog_preserves_the_status_bar_and_compact_sidebar() {
    for dark in [true, false] {
        let ctx = Context::default();
        let mut e = Editor::new(&ctx, None, None);
        ctx.set_theme(if dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        e.outline_open = true;
        let size = vec2(710., 465.);
        let source = e.doc.text.clone();
        e.open_element(Action::Defaults, None);
        let sync = label(&ctx, &mut e, size, "Preview sync on");
        assert!(sync.x > 20. && sync.y < size.y && sync.y > size.y - 80.);
        assert!(label(&ctx, &mut e, size, "Apply").x > size.x / 2.);
        click(&ctx, &mut e, size, "Cancel");
        assert!(e.element.is_none() && e.outline_open);
        assert_eq!(source, e.doc.text);
    }
}

#[test]
fn status_controls_work_in_both_widths_and_keep_the_document_clean() {
    for size in [vec2(730., 490.), vec2(1650., 900.)] {
        let ctx = Context::default();
        let mut e = Editor::new(&ctx, None, None);
        for show in [true, false] {
            e.prefs.word_count = show;
            frame(&ctx, &mut e, size, vec![]);
            let out = frame(&ctx, &mut e, size, vec![]);
            let labels: Vec<_> = out
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => Some(t.galley.text()),
                    _ => None,
                })
                .collect();
            assert_eq!(
                labels
                    .iter()
                    .any(|text| text.starts_with("Source ") && text.contains("words")),
                show
            );
            let cursor = format!("Line {} of", e.doc.text.lines().count() + 1);
            assert!(labels.iter().any(|text| text.contains(&cursor)));
            assert!(labels.iter().any(|text| text.contains("boxes")));
        }
        click(&ctx, &mut e, size, "Auto Save paused");
        assert!(!e.prefs.auto_save);
        click(&ctx, &mut e, size, "Preview sync on");
        assert!(e.sync.paused && e.prefs.sync_paused);
        e.replace(&ctx, Document::default());
        click(&ctx, &mut e, size, "Auto Save off");
        click(&ctx, &mut e, size, "Preview sync off");
        assert!(e.prefs.auto_save && !e.sync.paused && !e.prefs.sync_paused);
        assert!(!e.doc.dirty());
    }
}

#[test]
fn scrolling_a_story_in_either_pane_preserves_the_caret_and_respects_pause() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    let text = format!(
        "Defaults\n  mode: flow\n\nBox\n\n{}",
        "Ærlig tekst over flere sider. ".repeat(700)
    );
    e.replace(
        &ctx,
        Document {
            saved: text.clone(),
            text,
            ..Default::default()
        },
    );
    let size = vec2(1220., 720.);
    assert!(e.paper.pages >= 3);
    let wheel = |editor: &mut Editor, x, delta| {
        frame(
            &ctx,
            editor,
            size,
            vec![
                Event::PointerMoved(egui::pos2(x, 300.)),
                Event::MouseWheel {
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0., delta),
                    modifiers: Default::default(),
                },
            ],
        );
        for _ in 0..15 {
            frame(&ctx, editor, size, vec![]);
        }
    };
    frame(&ctx, &mut e, size, vec![]);
    frame(&ctx, &mut e, size, vec![]);
    let id = egui::Id::unique(("source", e.generation));
    let selection = || {
        TextEditState::load(&ctx, id)
            .unwrap()
            .cursor
            .char_range()
            .unwrap()
    };
    let caret = selection();
    wheel(&mut e, 920., -1100.);
    assert!(e.sync.editor_anchor.unwrap() > 0);
    assert_eq!(selection(), caret);
    wheel(&mut e, 320., 15000.);
    assert!(e.texture.is_some());
    click(&ctx, &mut e, size, "Preview sync on");
    let anchor = e.sync.editor_anchor;
    wheel(&mut e, 920., -1700.);
    assert!(e.texture.is_none());
    assert_eq!(e.sync.editor_anchor, anchor);
    wheel(&mut e, 320., -12000.);
    assert!(e.texture.is_none());
    assert_eq!(selection(), caret);
    click(&ctx, &mut e, size, "Preview sync off");
    wheel(&mut e, 320., 20000.);
    assert!(e.texture.is_some());
    assert!(!e.doc.dirty());
}

#[test]
fn default_window_has_one_status_row_and_paused_clicks_still_navigate() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    let size = vec2(1100., 750.);
    let sync = label(&ctx, &mut e, size, "Preview sync on");
    let save = label(&ctx, &mut e, size, "Auto Save paused");
    let out = frame(&ctx, &mut e, size, vec![]);
    for name in ["Source ", "Preview ", "A4 ", "Not saved yet", "Fit"] {
        let bounds = out
            .shapes
            .iter()
            .find_map(|item| match &item.shape {
                egui::Shape::Text(t) if t.galley.text().starts_with(name) && t.pos.y > 600. => {
                    Some(t.visual_bounding_rect())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("Missing {name}"));
        assert!((bounds.center().y - sync.y).abs() < 2.);
        assert!(bounds.left() > 0. && bounds.right() < size.x);
    }
    assert!((save.y - sync.y).abs() < 2.);
    click(&ctx, &mut e, size, "Preview sync on");
    let text = format!(
        "Defaults\n  mode: flow\n\nBox\n\n{}",
        "A walk on the pier. ".repeat(1200)
    );
    e.replace(
        &ctx,
        Document {
            text: text.clone(),
            saved: text,
            ..Default::default()
        },
    );
    e.jump = Some(5);
    frame(&ctx, &mut e, size, vec![]);
    frame(&ctx, &mut e, size, vec![]);
    assert!(e.sync.paused);
    let output = frame(&ctx, &mut e, size, vec![]);
    let page = output
        .shapes
        .iter()
        .find_map(|item| match &item.shape {
            egui::Shape::Mesh(m) if m.texture_id == e.texture.as_ref().unwrap().id() => {
                Some(m.calc_bounds())
            }
            _ => None,
        })
        .unwrap();
    click_at(&ctx, &mut e, size, page.center());
    assert_eq!(e.line, 4);
    click_at(&ctx, &mut e, size, egui::pos2(245., 225.));
    assert!(e.sync.paused && e.sync.preview_movement.is_some());
    frame(&ctx, &mut e, size, vec![]);
    assert!(e.sync.preview_movement.is_none());
}

#[test]
fn language_switch_preserves_source_and_updates_settings_and_diagnostics() {
    // Locale also affects rendering workers. Isolate it from other document tests.
    const CHILD: &str = "FOLIO_LOCALE_TEST";
    if std::env::var_os(CHILD).is_none() {
        assert!(
            std::process::Command::new(std::env::current_exe().unwrap())
                .arg("language_switch_preserves_source_and_updates_settings_and_diagnostics")
                .env(CHILD, "1")
                .status()
                .unwrap()
                .success()
        );
        return;
    }
    use ark_desktop::locale::Language;
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    let text = "Box\n  columns: 9\n\nNorsk tekst – blå".to_owned();
    e.replace(
        &ctx,
        Document {
            text: text.clone(),
            saved: text.clone(),
            ..Default::default()
        },
    );
    let size = vec2(1100., 900.);
    for (language, heading, problem, menu) in [
        (
            Language::Bokmal,
            "Utseende",
            "Bruk 1 til 6 spalter.",
            "Lagre",
        ),
        (
            Language::English,
            "Appearance",
            "Use 1 to 6 columns.",
            "Save",
        ),
    ] {
        let before = e.prefs;
        e.prefs.locale.language = language;
        e.apply_preferences(&ctx, before);
        assert_eq!(crate::native::labels::label("Save"), menu);
        assert_eq!(actions::choice("portrait"), tr("portrait", "Stående"));
        assert!(e.prefs.new_document().text.contains("body: Georgia"));
        assert!(
            settings::Preferences {
                landscape: true,
                ..e.prefs
            }
            .new_document()
            .text
            .contains("orientation: landscape")
        );
        assert!(e.paper.issues[0].to_string().contains(problem));
        assert_eq!(e.doc.text, text);
        assert!(!e.doc.dirty());
        e.settings_open = true;
        for screen in [size, vec2(730., 490.)] {
            let ctx = Context::default();
            ark_desktop::fonts::install_fonts(&ctx);
            e.prefs.apply_theme(&ctx);
            let mut render = || {
                ark_desktop::desktop::test_frame(
                    &ctx,
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, screen)),
                        ..Default::default()
                    },
                    |root| e.show_settings(root),
                )
            };
            render();
            let output = render();
            let labels: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => Some(t.galley.text()),
                    _ => None,
                })
                .collect();
            assert!(labels.contains(&heading), "{labels:?}");
            for choice in [
                "System",
                tr("Light", "Lys"),
                tr("Dark", "Mørk"),
                tr("High contrast", "Høy kontrast"),
                tr("Midnight", "Midnatt"),
                tr("Office", "Kontor"),
            ] {
                assert!(labels.contains(&choice), "{labels:?}");
            }
            assert!(labels.contains(&tr("Done", "Ferdig")));
            if screen == size {
                let positions = [
                    "Appearance",
                    "Editor",
                    "Language",
                    "Sharing",
                    "New Documents",
                ];
                let titles = if language == Language::English {
                    positions
                } else {
                    [
                        "Utseende",
                        "Redigering",
                        "Språk",
                        "Deling",
                        "Nye dokumenter",
                    ]
                };
                assert!(
                    titles
                        .map(|t| labels
                            .iter()
                            .position(|s| s == &t)
                            .unwrap_or_else(|| panic!("{labels:?}")))
                        .is_sorted()
                );
            }
        }
        e.settings_open = false;
    }
}

#[test]
fn a_decimal_comma_in_a_size_field_keeps_both_editors_and_the_caret() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    let size = vec2(950., 700.);
    let text = "Box\n  size: 83, 26\n\nText";
    e.replace(
        &ctx,
        Document {
            text: text.into(),
            saved: text.into(),
            ..Default::default()
        },
    );
    frame(&ctx, &mut e, size, vec![]);
    e.open_element(Action::Geometry, Some(1));
    let width = label(&ctx, &mut e, size, "83");
    let height = label(&ctx, &mut e, size, "26");
    click_at(&ctx, &mut e, size, width + vec2(13., 0.));
    let focused = ctx.memory(|m| m.focused().unwrap());
    frame(&ctx, &mut e, size, vec![Event::Text(",".into())]);
    assert_eq!(label(&ctx, &mut e, size, "26"), height);
    assert_eq!(ctx.memory(|m| m.focused()), Some(focused));
    frame(&ctx, &mut e, size, vec![Event::Text("5".into())]);
    label(&ctx, &mut e, size, "83,5");
    assert_eq!(ctx.memory(|m| m.focused()), Some(focused));
    assert_eq!(e.doc.text, text);
}

#[test]
fn picture_links_panel_lists_missing_images_and_cancels_cleanly() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    let text = "Box\n  image: missing.png\n\nImage caption".to_owned();
    e.replace(
        &ctx,
        Document {
            path: Some(std::env::temp_dir().join("folio-absent.layout")),
            text: text.clone(),
            saved: text,
            ..Default::default()
        },
    );
    for (size, theme) in [
        (vec2(760., 520.), egui::ThemePreference::Dark),
        (vec2(1180., 820.), egui::ThemePreference::Light),
    ] {
        ctx.set_theme(theme);
        let columns = label(&ctx, &mut e, size, "Columns");
        let image = label(&ctx, &mut e, size, "Image");
        let line = label(&ctx, &mut e, size, "Line");
        assert!(image.x < 72. && image.y < line.y && line.y < columns.y);
        click_at(&ctx, &mut e, size, image);
        click(&ctx, &mut e, size, "Check image · 2 · missing.png");
        let field = label(&ctx, &mut e, size, "Alternative text");
        let cancel = label(&ctx, &mut e, size, "Cancel");
        let hint = label(
            &ctx,
            &mut e,
            size,
            "Add alt text or mark as decorative. You can still export.",
        );
        assert!((hint.y - cancel.y).abs() < 4.);
        click(&ctx, &mut e, size, "Decorative image");
        assert_eq!(label(&ctx, &mut e, size, "Alternative text"), field);
        assert_eq!(label(&ctx, &mut e, size, "Cancel"), cancel);
        click(&ctx, &mut e, size, "Cancel");
        assert!(e.pictures.is_none() && !e.doc.dirty());
    }
}

#[test]
fn picture_description_edits_are_one_undo_step() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    let size = vec2(760., 520.);
    let text = "Box\n  image: lost.png\n  image alt: Blå fjell\n\nCaption".to_owned();
    e.replace(
        &ctx,
        Document {
            path: Some(std::env::temp_dir().join("folio-missing-link.layout")),
            text: text.clone(),
            saved: text.clone(),
            ..Default::default()
        },
    );
    click(&ctx, &mut e, size, "Image");
    click(&ctx, &mut e, size, "Check image · 2 · lost.png");
    click(&ctx, &mut e, size, "Decorative image");
    click(&ctx, &mut e, size, "Open Size & Position after applying");
    click(&ctx, &mut e, size, "Apply");
    label(&ctx, &mut e, size, "Set position");
    click(&ctx, &mut e, size, "Cancel");
    assert_eq!(
        e.doc.text,
        text.replace("image alt: Blå fjell", "image decorative: yes")
    );
    history_tests::drive(&ctx, &mut e, Action::Undo);
    assert_eq!(e.doc.text, text);
}

#[test]
fn all_tools_remain_reachable_beside_errors_with_find_open() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    e.replace(
        &ctx,
        Document {
            path: Some(std::env::temp_dir().join("folio-tools.layout")),
            ..Default::default()
        },
    );
    e.errors.open = true;
    e.find.open = true;
    let size = vec2(690., 460.);
    let errors = label(&ctx, &mut e, size, "Document Errors");
    let bottom = size.y - 28.;
    assert!(errors.x > 62. && errors.y < bottom);
    let mut tools = Vec::new();
    for y in (0..bottom as usize).step_by(10) {
        let pos = egui::pos2(36., y as f32);
        frame(&ctx, &mut e, size, vec![Event::PointerMoved(pos)]);
        if let Some(hint) = &e.tool_hint
            && tools.last().is_none_or(|(last, _)| last != hint)
        {
            tools.push((hint.clone(), pos));
        }
    }
    assert_eq!(tools.len(), 11, "{tools:?}");
    assert!(tools[10].0.contains("fonts"));
    click_at(&ctx, &mut e, size, tools[3].1);
    assert!(e.pictures.is_some());
    label(&ctx, &mut e, size, "New image box");
}

#[test]
fn visual_tools_insert_and_edit_a_shape_in_one_undo_step() {
    let ctx = Context::default();
    let size = vec2(1020., 690.);
    let mut editor = Editor::new(&ctx, None, None);
    editor.replace(&ctx, Document::default());
    click(&ctx, &mut editor, size, "Shape");
    click(&ctx, &mut editor, size, "Star");
    assert!(editor.doc.text.is_empty());
    std::thread::sleep(std::time::Duration::from_millis(110));
    click(&ctx, &mut editor, size, "Insert");
    assert_eq!(editor.paper.blocks[0].frame.shape, source::Shape::Star);
    assert!(editor.paper.issues.is_empty());
    let first = editor.doc.text.clone();
    click(&ctx, &mut editor, size, "Size & Position");
    click(&ctx, &mut editor, size, "Set position");
    label(&ctx, &mut editor, size, "From left (mm)");
    label(&ctx, &mut editor, size, "From top (mm)");
    std::thread::sleep(std::time::Duration::from_millis(105));
    click(&ctx, &mut editor, size, "Update");
    assert!(editor.doc.text.contains("  x: ") && editor.doc.text.contains("  y: "));
    history_tests::drive(&ctx, &mut editor, Action::Undo);
    assert_eq!(editor.doc.text, first);
    click(&ctx, &mut editor, size, "Size & Position");
    click(&ctx, &mut editor, size, "Cancel");
    click(&ctx, &mut editor, size, "Appearance");
    click(&ctx, &mut editor, size, "Rectangle");
    std::thread::sleep(std::time::Duration::from_millis(110));
    label(&ctx, &mut editor, size, "Corner radius (mm)");
    click(&ctx, &mut editor, size, "Update");
    assert_eq!(editor.paper.blocks[0].frame.shape, source::Shape::Rectangle);
    history_tests::drive(&ctx, &mut editor, Action::Undo);
    assert_eq!(editor.doc.text, first);
    history_tests::drive(&ctx, &mut editor, Action::Undo);
    assert_eq!(editor.doc.text, "");
}

#[test]
fn menu_defaults_wait_for_apply_and_navigator_sorts_without_reordering_source() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    let size = vec2(1050., 680.);
    let text = "Box\n\n# Zulu\n\nBox\n\n# Alpha";
    e.replace(
        &ctx,
        Document {
            text: text.into(),
            ..Default::default()
        },
    );
    e.perform(&ctx, Action::Defaults).unwrap();
    label(&ctx, &mut e, size, "Paper");
    assert_eq!(e.doc.text, text);
    click(&ctx, &mut e, size, "Apply");
    assert_eq!(e.doc.text, format!("Defaults\n\n{text}"));
    history_tests::drive(&ctx, &mut e, Action::Undo);
    assert_eq!(e.doc.text, text);
    click(&ctx, &mut e, size, "Navigator");
    click(&ctx, &mut e, size, "Document");
    click(&ctx, &mut e, size, "Headings");
    let y = label(&ctx, &mut e, size, "3   Zulu").y;
    assert!(y < label(&ctx, &mut e, size, "7   Alpha").y);
    click(&ctx, &mut e, size, "A–Z");
    assert!(label(&ctx, &mut e, size, "3   Zulu").y > label(&ctx, &mut e, size, "7   Alpha").y);
    click(&ctx, &mut e, size, "7   Alpha");
    frame(&ctx, &mut e, size, vec![]);
    assert_eq!(e.line, 7);
    assert_eq!(e.doc.text, text);
}

#[test]
fn split_export_opens_image_preview_and_cancels_without_touching_source() {
    for size in [vec2(690., 460.), vec2(1160., 760.)] {
        let ctx = Context::default();
        let mut e = Editor::new(&ctx, None, None);
        e.perform(&ctx, Action::Example).unwrap();
        let primary = label(&ctx, &mut e, size, "Export PDF");
        click_at(&ctx, &mut e, size, egui::pos2(size.x - 26., primary.y));
        let svg = label(&ctx, &mut e, size, "SVG\nScalable graphics");
        assert!(svg.x < size.x && svg.y < size.y && svg.y > primary.y);
        click_at(&ctx, &mut e, size, svg);
        assert!(e.image_export.is_some());
        label(&ctx, &mut e, size, "Scalable graphics");
        click(&ctx, &mut e, size, "WebP");
        label(&ctx, &mut e, size, "Width");
        click(&ctx, &mut e, size, "Cancel");
        assert!(e.image_export.is_none());
        assert_eq!(e.doc.text, EXAMPLE);
    }
}

#[test]
fn native_menu_actions_cannot_change_the_document_behind_a_modal_editor() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    e.perform(&ctx, Action::Example).unwrap();
    for action in [Action::Defaults, Action::Shape, Action::ExportPng] {
        e.perform(&ctx, action).unwrap();
        frame(&ctx, &mut e, vec2(950., 640.), vec![]);
        for blocked in [
            Action::Add,
            Action::New,
            Action::Export,
            Action::Format,
            Action::Undo,
        ] {
            e.perform(&ctx, blocked).unwrap();
        }
        assert_eq!(e.doc.text, EXAMPLE);
        assert!(!e.after_panel);
        e.perform(&ctx, Action::Close).unwrap();
        assert!(!e.closing && e.element.is_none() && e.image_export.is_none());
    }
}

#[test]
fn new_row_edits_every_box_from_the_preview_before_insert() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    e.replace(&ctx, Document::default());
    ctx.set_theme(egui::ThemePreference::Dark);
    let size = vec2(1090., 785.);
    for title in ["Row", "3", "Wide left", "Box 1"] {
        click(&ctx, &mut e, size, title);
    }
    for (x, value) in [(0., "Første"), (0.625, "Andre"), (0.875, "Tredje")] {
        if x > 0. {
            std::thread::sleep(std::time::Duration::from_millis(100));
            frame(&ctx, &mut e, size, vec![]);
            let out = frame(&ctx, &mut e, size, vec![]);
            let rect = out
                .shapes
                .iter()
                .find_map(|s| {
                    let r = s.shape.visual_bounding_rect();
                    if s.shape.texture_id() == egui::TextureId::default() {
                        return None;
                    }
                    (r.width() > 340. && r.height() < 120. && r.left() > size.x * 0.48).then_some(r)
                })
                .expect("row detail");
            click_at(
                &ctx,
                &mut e,
                size,
                egui::pos2(rect.left() + x * rect.width(), rect.center().y),
            );
        }
        label(&ctx, &mut e, size, "Content");
        frame(&ctx, &mut e, size, vec![Event::Text(value.into())]);
        assert!(e.doc.text.is_empty());
    }
    std::thread::sleep(std::time::Duration::from_millis(100));
    click(&ctx, &mut e, size, "Insert");
    let text = e.doc.text.clone();
    let boxes: Vec<_> = text.split("  Box\n").skip(1).collect();
    assert_eq!(boxes.len(), 3, "{text}");
    for (i, value) in ["Første", "Andre", "Tredje"].iter().enumerate() {
        assert!(boxes[i].contains(value), "{text}");
    }
    assert!(e.paper.issues.is_empty());
    let blocks = &e.paper.blocks;
    assert!((blocks[0].frame.rect.w - 2. * blocks[2].frame.rect.w).abs() < 0.01);
    history_tests::drive(&ctx, &mut e, Action::Undo);
    assert!(e.doc.text.is_empty());
    history_tests::drive(&ctx, &mut e, Action::Redo);
    assert_eq!(e.doc.text, text);
}

#[test]
fn row_shared_setting_removes_only_the_chosen_exception_and_moves_keep_appearance() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    ctx.set_theme(egui::ThemePreference::Light);
    let size = vec2(1030., 740.);
    let text = "Row\n  pad: 4\n\n  Box\n    pad: 1\n    fill: mist\n\n    Første\n\n  Box\n    fill: slate\n\n    Andre\nEnd Row\n";
    e.replace(
        &ctx,
        Document {
            text: text.into(),
            saved: text.into(),
            ..Default::default()
        },
    );
    frame(&ctx, &mut e, size, vec![]);
    assert_eq!(e.element_target(10), "Row · Box 2 · line 10");
    e.open_element(Action::Appearance, Some(10));
    label(&ctx, &mut e, size, "Corner radius (mm)");
    click(&ctx, &mut e, size, "Shared settings");
    label(&ctx, &mut e, size, "Local values · 1");
    click(&ctx, &mut e, size, "Use for all");
    click(&ctx, &mut e, size, "Box 1");
    click(&ctx, &mut e, size, "Move right");
    assert_eq!(e.doc.text, text);
    std::thread::sleep(std::time::Duration::from_millis(100));
    click(&ctx, &mut e, size, "Update");
    assert_eq!(
        e.doc.text,
        "Row\n  pad: 4\n\n  Box\n    fill: slate\n\n    Andre\n\n  Box\n    fill: mist\n\n    Første\nEnd Row\n"
    );
    history_tests::drive(&ctx, &mut e, Action::Undo);
    assert_eq!(e.doc.text, text);
    let compact = vec2(700., 495.);
    e.open_element(Action::Add, Some(10));
    click(&ctx, &mut e, compact, "Move left");
    click(&ctx, &mut e, compact, "Cancel");
    assert!(e.element.is_none());
    assert_eq!(e.doc.text, text);
}

#[test]
fn row_can_share_repeated_values_or_choose_an_existing_box() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    let size = vec2(1070., 800.);
    let text = "Row\n\n  Box\n    fill: mist\n    pad: 2\n\n    A\n\n  Box\n    fill: mint\n    pad: 2\n\n    B\nEnd Row\n";
    e.replace(
        &ctx,
        Document {
            text: text.into(),
            ..Default::default()
        },
    );
    e.open_element(Action::Row, Some(1));
    for title in [
        "Shared settings",
        "Use 2 for all",
        "Use value from…",
        "Box 2 · mint",
    ] {
        click(&ctx, &mut e, size, title);
    }
    std::thread::sleep(std::time::Duration::from_millis(110));
    click(&ctx, &mut e, size, "Update");
    assert_eq!(
        e.doc.text,
        "Row\n  pad: 2\n  fill: mint\n\n  Box\n\n    A\n\n  Box\n\n    B\nEnd Row\n"
    );
    assert!(e.paper.issues.is_empty());
    history_tests::drive(&ctx, &mut e, Action::Undo);
    assert_eq!(e.doc.text, text);
}

#[test]
fn image_destination_identifies_a_nested_box_and_protects_pending_edits() {
    let ctx = Context::default();
    let mut e = Editor::new(&ctx, None, None);
    let size = vec2(860., 640.);
    let text = "Row\n\n  Box\n\n    A\n\n  Box\n    image: missing.png\n\n    B\nEnd Row\n";
    e.replace(
        &ctx,
        Document {
            path: Some(std::env::temp_dir().join("linje-row-images.layout")),
            text: text.into(),
            saved: text.into(),
            ..Default::default()
        },
    );
    e.jump = Some(3);
    label(&ctx, &mut e, size, "Edit Box");
    click(&ctx, &mut e, size, "Image");
    click(&ctx, &mut e, size, "Row · Box 1 · line 3");
    click(&ctx, &mut e, size, "Row · Box 2 · line 7");
    click(&ctx, &mut e, size, "Decorative image");
    click(&ctx, &mut e, size, "Row · Box 2 · line 7");
    click(&ctx, &mut e, size, "New image box");
    label(
        &ctx,
        &mut e,
        size,
        "Apply or cancel your changes before choosing another box.",
    );
    click(&ctx, &mut e, size, "Cancel");
    assert_eq!(e.doc.text, text);
}
