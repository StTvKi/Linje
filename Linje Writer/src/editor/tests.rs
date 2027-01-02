use super::*;
use document::Recovery;
use egui::{Key, Modifiers};

mod performance;

impl Tab {
    pub(super) fn md(&self) -> &MarkdownTab {
        self.markdown().expect("expected a Markdown tab")
    }
    pub(super) fn md_mut(&mut self) -> &mut MarkdownTab {
        self.markdown_mut().expect("expected a Markdown tab")
    }
}

#[test]
fn failed_export_dialog_keeps_edits_and_does_not_continue_a_close() {
    let ctx = egui::Context::default();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    editor.tab.md_mut().document.text = "Åpen kladd".into();
    let reply = dialog_reply(|| panic!("panel service disconnected"));
    assert!(
        editor
            .finish_dialog(&ctx, reply, Some(Replacement::Close))
            .is_err()
    );
    assert_eq!(editor.tab.md().document.text, "Åpen kladd");
    assert!(editor.tab.md().document.dirty() && !editor.window.closing);
    assert!(matches!(dialog_reply(|| Reply::Message), Reply::Message));
}

fn accessible_frame(
    editor: &mut Editor,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
) -> egui::accesskit::TreeUpdate {
    accessible_frame_at_width(editor, ctx, events, 1100.)
}

fn accessible_frame_at_width(
    editor: &mut Editor,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
    width: f32,
) -> egui::accesskit::TreeUpdate {
    use eframe::App;
    let output = ark_desktop::desktop::test_frame(
        ctx,
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, 750.),
            )),
            events,
            ..Default::default()
        },
        |root| editor.ui(root, &mut eframe::Frame::_new_kittest()),
    );
    // Each egui pass emits a complete tree. AccessKit rejects a focus
    // target that isn't in that tree, even for a single transition frame.
    let tree = output.platform_output.accesskit_update.unwrap();
    assert!(
        tree.nodes.iter().any(|(id, _)| *id == tree.focus),
        "missing focus target {:?} in {:?}",
        tree.focus,
        PRODUCT
    );
    tree
}

#[test]
fn tools_toggle_is_left_of_outline_and_independent_of_view_and_source() {
    use egui::accesskit::{Action, ActionRequest};
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    editor.preferences.outline = true;
    editor
        .replace_document(&ctx, Document::from_markdown("# Tittel"))
        .unwrap();
    accessible_frame(&mut editor, &ctx, vec![]);
    let tree = accessible_frame(&mut editor, &ctx, vec![]);
    let button = |label: &str| {
        tree.nodes
            .iter()
            .find(|(_, node)| node.label() == Some(label))
            .unwrap()
    };
    let (id, tools) = button("Tools");
    assert!(tools.bounds().unwrap().x1 < button("Navigator").1.bounds().unwrap().x0);
    let click = egui::Event::AccessKitActionRequest(ActionRequest {
        action: Action::Click,
        target_node: *id,
        target_tree: egui::accesskit::TreeId::ROOT,
        data: None,
    });
    let hidden = accessible_frame(&mut editor, &ctx, vec![click.clone()]);
    assert!(!editor.tools_open && editor.preferences.outline);
    assert!(
        !hidden
            .nodes
            .iter()
            .any(|(_, node)| node.label() == Some("Insert a table"))
    );
    editor.tab.md_mut().preview_only = true;
    accessible_frame(&mut editor, &ctx, vec![]);
    accessible_frame(&mut editor, &ctx, vec![click]);
    assert!(editor.tools_open && !editor.tab.md().preview_only && editor.tab.md().split);
    assert_eq!(editor.tab.md().document.text, "# Tittel");
    assert!(!editor.tab.md().document.dirty());
}

#[test]
fn local_tracking_from_adjustment_section_edits_the_selection_in_one_undo_step() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let source = "Et avsnitt.\n\nEnda et avsnitt.\n\nSiste.";
    editor
        .replace_document(&ctx, Document::from_markdown(source))
        .unwrap();
    editor
        .tab
        .md_mut()
        .select_in_document(&ctx, 0..source.find("Siste").unwrap(), true);
    accessible_frame(&mut editor, &ctx, vec![]);
    editor.show_page_layout(&ctx, true);
    click_tool(&mut editor, &ctx, "Advanced Settings");
    click_tool(&mut editor, &ctx, "Local adjustment");
    assert!(editor.page_layout_open && editor.tab.md().layout_panel.local_adjustment_visible());
    assert_eq!(editor.tab.md().local_spacing(&ctx).unwrap().count, 2);
    click_tool(&mut editor, &ctx, "Custom letter spacing");
    assert_eq!(
        editor
            .tab
            .md()
            .document
            .text
            .matches("<!-- linje:tracking 0.0% -->")
            .count(),
        2
    );
    editor.tab.md_mut().apply_spacing(
        &ctx,
        page_layout::SpacingEdit::Override(-5),
        editor.preferences.auto_save,
        true,
    );
    assert_eq!(
        editor
            .tab
            .md()
            .document
            .text
            .matches("<!-- linje:tracking -0.5% -->")
            .count(),
        2
    );
    click_tool(&mut editor, &ctx, "Follow document");
    assert_eq!(editor.tab.md().document.text, source);
    ctx.memory_mut(|m| m.request_focus(Editor::text_id()));
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(false)]);
    assert_eq!(
        editor
            .tab
            .md()
            .document
            .text
            .matches("<!-- linje:tracking -0.5% -->")
            .count(),
        2
    );
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(true)]);
    assert_eq!(editor.tab.md().document.text, source);
}

#[test]
fn layout_reopens_with_adjacent_sections_and_notes_without_editing_the_document() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let source = "The first paragraph.";
    editor
        .replace_document(&ctx, Document::from_markdown(source))
        .unwrap();
    editor.show_page_layout(&ctx, true);
    for title in [
        "Advanced Settings",
        "Pagination",
        "Local adjustment",
        "Notes",
    ] {
        click_tool(&mut editor, &ctx, title);
    }
    editor.show_page_layout(&ctx, false);
    accessible_frame(&mut editor, &ctx, vec![]);
    editor.show_page_layout(&ctx, true);
    assert!(editor.tab.md().layout_panel.pagination_visible());
    assert!(editor.tab.md().layout_panel.local_adjustment_visible());
    click_tool(&mut editor, &ctx, "Note Settings…");
    assert!(matches!(
        editor.tool_editor,
        Some(element_editor::Editor::Note(_))
    ));
    assert_eq!(editor.tab.md().document.current_source().unwrap(), source);
    assert!(!editor.tab.md().document.dirty());
}

#[test]
fn reset_measure_inherits_style_and_supports_undo() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let mut doc = Document::from_markdown("Text.");
    let default_size = doc.settings.body_metrics().0;
    doc.settings.layout.body_size = Some(default_size);
    doc.settings.layout.leading_percent = Some(172.);
    editor.replace_document(&ctx, doc).unwrap();
    editor.show_page_layout(&ctx, true);
    click_tool(&mut editor, &ctx, "Advanced Settings");
    click_tool(&mut editor, &ctx, "Typography");
    click_tool(&mut editor, &ctx, "Reset body text size");
    assert_eq!(editor.tab.md().document.settings.layout.body_size, None);
    let source = editor.tab.md().document.current_source().unwrap();
    assert!(!source.contains("body_size"));
    assert_eq!(
        Document::from_markdown(&source)
            .settings
            .layout
            .leading_percent,
        Some(172.)
    );
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(false)]);
    assert_eq!(
        editor.tab.md().document.settings.layout.body_size,
        Some(default_size)
    );
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(true)]);
    assert_eq!(editor.tab.md().document.settings.layout.body_size, None);
}

fn slider_id(tree: &egui::accesskit::TreeUpdate, label: &str) -> egui::accesskit::NodeId {
    tree.nodes
        .iter()
        .find(|(_, node)| {
            node.role() == egui::accesskit::Role::Slider
                && tree.nodes.iter().any(|(id, n)| {
                    node.labelled_by().contains(id)
                        && (n.value() == Some(label) || n.label() == Some(label))
                })
        })
        .unwrap_or_else(|| panic!("Missing slider {label}"))
        .0
}

#[test]
fn fine_tuning_slider_is_a_single_layout_edit() {
    use egui::accesskit::{Action, ActionData, ActionRequest, TreeId};
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    #[cfg(target_os = "macos")]
    let source = "På nordsiden av fjorden ligger det gamle naustet helt nede ved sjøen. Når vinden snur, trekker de små båtene inn mot land. Det er her vi møtes med de andre i bygda før soloppgang.";
    #[cfg(not(target_os = "macos"))]
    let source = "Et avsnitt.";
    editor
        .replace_document(&ctx, Document::from_markdown(source))
        .unwrap();
    editor.show_page_layout(&ctx, true);
    click_tool(&mut editor, &ctx, "Advanced Settings");
    click_tool(&mut editor, &ctx, "Pagination");
    assert!(!editor.tab.md().document.settings.layout.disable_fine_tuning);
    let tree = accessible_frame(&mut editor, &ctx, vec![]);
    #[cfg(target_os = "macos")]
    assert_eq!(editor.tab.md().layout_panel.adjusted_paragraphs, Some(1));
    let id = slider_id(&tree, "Automatic fine-tuning");
    let slide = |step| {
        egui::Event::AccessKitActionRequest(ActionRequest {
            action: Action::SetValue,
            target_node: id,
            target_tree: TreeId::ROOT,
            data: Some(ActionData::NumericValue(step)),
        })
    };
    accessible_frame(&mut editor, &ctx, vec![slide(-2.)]);
    assert!(editor.tab.md().document.settings.layout.disable_fine_tuning);
    assert_eq!(editor.tab.md().document.text, source);
    assert_eq!(
        editor.tab.md().document.settings.layout.pagination_balance,
        0
    );
    assert_eq!(
        editor.tab.md().layout_panel.page_fill,
        page_layout::PageFillFeedback::Pending
    );
    #[cfg(target_os = "macos")]
    {
        editor.tab.md_mut().layout_document(&editor.preferences);
        accessible_frame(&mut editor, &ctx, vec![]);
        assert_eq!(editor.tab.md().layout_panel.adjusted_paragraphs, Some(0));
        assert_eq!(
            editor.tab.md().layout_panel.page_fill,
            page_layout::PageFillFeedback::Rewrapped(1)
        );
    }
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(false)]);
    assert!(!editor.tab.md().document.settings.layout.disable_fine_tuning);
    assert_eq!(editor.tab.md().document.current_source().unwrap(), source);
    // Undo can schedule an asynchronous reparse. Finish that layout before
    // testing the next comparison against the restored preview.
    editor.tab.md_mut().layout_document(&editor.preferences);
    assert!(editor.tab.md().next_layout.is_none());
    accessible_frame(&mut editor, &ctx, vec![slide(2.)]);
    assert_eq!(
        editor.tab.md().document.settings.layout.fine_tuning_step(),
        2
    );
    assert_eq!(
        editor.tab.md().layout_panel.page_fill,
        page_layout::PageFillFeedback::Pending
    );
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(false)]);
    assert_eq!(editor.tab.md().document.current_source().unwrap(), source);
}

#[test]
fn pagination_feedback_reports_column_changes_and_expires_with_layout_inputs() {
    use page_layout::PageFillFeedback::{Changed, ColumnChanged, Idle, Pending};
    let ctx = egui::Context::default();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let source = "Luft.\n\n".repeat(22);
    editor
        .replace_document(&ctx, Document::from_markdown(&source))
        .unwrap();
    // Use the same text and one physical page, with a newly introduced
    // column break. Line starts alone do not capture this change.
    editor.tab.md_mut().document.settings.document_style = Some(document::DocumentStyle::Editorial);
    editor.tab.md_mut().layout_panel.page_fill = Pending;
    editor.tab.md_mut().apply_layout(&editor.preferences);
    assert_eq!(editor.tab.md().paper.page_count(), 1);
    assert_eq!(editor.tab.md().layout_panel.page_fill, ColumnChanged(1));
    editor.tab.md_mut().layout_panel.page_fill = Pending;
    editor.tab.md_mut().apply_layout(&editor.preferences);
    assert_eq!(editor.tab.md().layout_panel.page_fill, Changed(0));
    editor.tab.md_mut().document.settings.layout.top = Some(210.);
    editor.tab.md_mut().document.settings.layout.bottom = Some(210.);
    editor.tab.md_mut().document.settings.document_style =
        Some(document::DocumentStyle::Contemporary);
    editor.tab.md_mut().layout_panel.page_fill = Pending;
    editor.tab.md_mut().apply_layout(&editor.preferences);
    assert!(matches!(
        editor.tab.md().layout_panel.page_fill,
        Changed(1..)
    ));

    editor.tab.md_mut().layout_panel.adjusted_paragraphs = Some(8);
    editor.tab.md_mut().layout_panel.page_fill = Pending;
    editor.tab.md_mut().date.clear();
    editor.tab.md_mut().refresh_date();
    assert_eq!(editor.tab.md().layout_panel.page_fill, Idle);
    assert_eq!(editor.tab.md().layout_panel.adjusted_paragraphs, None);
    editor.tab.md_mut().apply_layout(&editor.preferences);
    assert_eq!(editor.tab.md().layout_panel.page_fill, Idle);
}

#[test]
fn local_zero_survives_slider_changes_and_reopening_then_inherits_again() {
    use egui::accesskit::{Action, ActionData, ActionRequest, TreeId};
    use page_layout::PageFillFeedback::{Idle, Pending};
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let source = ["Når vinden snur, legger båtene til ved den andre brygga."; 5].join(" ");
    editor
        .replace_document(&ctx, Document::from_markdown(&source))
        .unwrap();
    editor.tab.md_mut().select_in_document(&ctx, 5..5, true);
    accessible_frame(&mut editor, &ctx, vec![]);
    editor.show_page_layout(&ctx, true);
    editor.tab.md_mut().layout_panel.open_local_adjustment();
    let slide = |editor: &mut Editor, name, value| {
        let tree = accessible_frame(editor, &ctx, vec![]);
        let id = slider_id(&tree, name);
        accessible_frame(
            editor,
            &ctx,
            vec![egui::Event::AccessKitActionRequest(ActionRequest {
                action: Action::SetValue,
                target_node: id,
                target_tree: TreeId::ROOT,
                data: Some(ActionData::NumericValue(value)),
            })],
        );
    };
    slide(&mut editor, "Spacing", 0.);
    assert_eq!(editor.tab.md().index.spacing.len(), 1);
    let marked = editor.tab.md().document.text.clone();
    assert_eq!(marked, format!("<!-- linje:tracking 0.0% -->\n\n{source}"));
    click_tool(&mut editor, &ctx, "Letter spacing");
    slide(&mut editor, "Body text", -0.5);
    assert_eq!(editor.tab.md().document.settings.layout.body_tracking, -5);
    editor.tab.md_mut().layout_document(&editor.preferences);
    let fixed = editor.tab.md().paper.inspect_layout(1).unwrap();
    click_tool(&mut editor, &ctx, "Pagination");
    for (control, value) in [
        ("Automatic fine-tuning", -2.),
        ("Page fill", 2.),
        ("Automatic fine-tuning", 2.),
        ("Page fill", 0.),
        ("Automatic fine-tuning", 0.),
    ] {
        slide(&mut editor, control, value);
        assert_eq!(editor.tab.md().layout_panel.page_fill, Pending);
        assert_eq!(editor.tab.md().layout_panel.adjusted_paragraphs, None);
        editor.tab.md_mut().apply_layout(&editor.preferences);
        assert_eq!(editor.tab.md().paper.adjusted_paragraphs, 0);
        assert_eq!(editor.tab.md().paper.inspect_layout(1).unwrap(), fixed);
        assert_eq!(editor.tab.md().document.text, marked);
    }
    let saved = editor.tab.md().document.current_source().unwrap();
    editor
        .replace_document(&ctx, Document::from_markdown(&saved))
        .unwrap();
    assert_eq!(editor.tab.md().paper.inspect_layout(1).unwrap(), fixed);
    assert_eq!(editor.tab.md().document.settings.layout.body_tracking, -5);
    editor.tab.md_mut().apply_spacing(
        &ctx,
        page_layout::SpacingEdit::Inherit,
        editor.preferences.auto_save,
        true,
    );
    assert_eq!(editor.tab.md().document.text, source);
    assert_eq!(editor.tab.md().layout_panel.page_fill, Idle);
    editor.tab.md_mut().layout_document(&editor.preferences);
    assert_ne!(editor.tab.md().paper.inspect_layout(1).unwrap(), fixed);
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(false)]);
    assert_eq!(editor.tab.md().document.current_source().unwrap(), saved);
    editor.tab.md_mut().layout_document(&editor.preferences);
    assert_eq!(editor.tab.md().paper.inspect_layout(1).unwrap(), fixed);
}

#[test]
fn page_fill_reports_real_break_changes_in_split_and_source_view() {
    use egui::accesskit::{Action, ActionData, ActionRequest, TreeId};
    use page_layout::PageFillFeedback::{Changed, Idle, Pending};
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let source = format!(
        "{}{}\n<!-- linje:pagebreak -->\n\n# Last",
        "Filler.\n\n".repeat(17),
        "- Material\n".repeat(18)
    );
    for split in [true, false] {
        editor.tab.md_mut().split = split;
        editor
            .replace_document(&ctx, Document::from_markdown(&source))
            .unwrap();
        editor.show_page_layout(&ctx, true);
        if split {
            click_tool(&mut editor, &ctx, "Advanced Settings");
            click_tool(&mut editor, &ctx, "Pagination");
        } else {
            assert!(editor.tab.md().layout_panel.pagination_visible());
        }
        let tree = accessible_frame(&mut editor, &ctx, vec![]);
        let id = slider_id(&tree, "Page fill");
        let slide = |value| {
            egui::Event::AccessKitActionRequest(ActionRequest {
                action: Action::SetValue,
                target_node: id,
                target_tree: TreeId::ROOT,
                data: Some(ActionData::NumericValue(value)),
            })
        };
        assert_eq!(editor.tab.md().paper.page_count(), 3);
        // The last heading follows a forced break. Only the list can move.
        // Count its rows independently of the feedback in the panel.
        let first_page_rows = |editor: &Editor| {
            source
                .match_indices("Material")
                .filter(|(at, _)| editor.tab.md().paper.position_for_source(*at).unwrap().page == 0)
                .count()
        };
        let mut previous = first_page_rows(&editor);
        assert_eq!(previous, 0);
        // Several changes can arrive before the debounce deadline. Compare
        // the last one to the preview that was actually visible.
        for step in [1., 2., 0.] {
            accessible_frame(&mut editor, &ctx, vec![slide(step)]);
            assert_eq!(editor.tab.md().layout_panel.page_fill, Pending);
            editor.tab.md_mut().next_layout = Some(Instant::now() + Duration::from_secs(30));
        }
        editor.tab.md_mut().next_layout = Some(Instant::now());
        accessible_frame(&mut editor, &ctx, vec![]);
        assert_eq!(editor.tab.md().layout_panel.page_fill, Changed(0));
        assert_eq!(first_page_rows(&editor), previous);
        for step in [-1, 1, 2, 0] {
            accessible_frame(&mut editor, &ctx, vec![slide(f64::from(step))]);
            assert_eq!(
                editor.tab.md().document.settings.layout.pagination_balance,
                step
            );
            assert_eq!(editor.tab.md().layout_panel.page_fill, Pending);
            editor.tab.md_mut().next_layout = Some(Instant::now());
            accessible_frame(&mut editor, &ctx, vec![]);
            let current = first_page_rows(&editor);
            match step {
                1 => assert!(current > 0 && current < 18),
                2 => assert!(current >= previous && current < 18),
                _ => assert_eq!(current, 0),
            }
            let count = usize::from(previous != current);
            assert_eq!(editor.tab.md().layout_panel.page_fill, Changed(count));
            previous = current;
            assert_eq!(editor.tab.md().paper.page_count(), 3);
            assert_eq!(editor.tab.md().document.text, source);
        }
        accessible_frame(&mut editor, &ctx, vec![history_shortcut(false)]);
        assert_eq!(editor.tab.md().layout_panel.page_fill, Idle);
        assert_eq!(
            editor.tab.md().document.settings.layout.pagination_balance,
            2
        );
        editor.show_page_layout(&ctx, false);
    }
}

#[test]
fn document_language_updates_callouts_and_undo_without_editing_the_source() {
    use preferences::ProofingLanguage::{English, Norwegian};
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    editor.preferences.proofing_language = English;
    let source = "> [!WARNING]\n> Sjekk målene.";
    editor
        .replace_document(&ctx, Document::from_markdown(source))
        .unwrap();
    accessible_frame(&mut editor, &ctx, vec![]);
    let rendered = |editor: &mut Editor| {
        editor.tab.md_mut().layout_document(&editor.preferences);
        assert_eq!(editor.tab.md().document.text, source);
        native::pdf_page_text(&editor.tab.md().paper.pdf().unwrap(), 0)
    };
    assert!(rendered(&mut editor).contains("Warning"));
    editor.tab.md_mut().document.proofing_language = Some(Norwegian);
    editor
        .tab
        .md_mut()
        .document_changed(false, editor.preferences.auto_save);
    assert!(editor.tab.md().document.dirty());
    assert!(rendered(&mut editor).contains("Advarsel"));
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(false)]);
    assert!(!editor.tab.md().document.dirty());
    assert!(rendered(&mut editor).contains("Warning"));
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(true)]);
    assert!(rendered(&mut editor).contains("Advarsel"));
    assert_eq!(editor.preferences.proofing_language, English);
}

#[test]
fn link_tool_below_images_preserves_selected_text_and_undo() {
    use egui::accesskit::{Action, ActionRequest};
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let source = "Se vår øy.";
    editor
        .replace_document(&ctx, Document::from_markdown(source))
        .unwrap();
    editor.tab.md_mut().select_in_document(&ctx, 3..9, true);
    accessible_frame(&mut editor, &ctx, vec![]);
    let tree = accessible_frame(&mut editor, &ctx, vec![]);
    let button = |prefix: &str| {
        tree.nodes
            .iter()
            .find(|(_, node)| node.label().is_some_and(|s| s.starts_with(prefix)))
            .unwrap()
    };
    let (id, link) = button("Insert a link");
    let (_, image) = button("Insert an image");
    let (_, page) = button("Insert a page break");
    assert!(image.bounds().unwrap().y1 <= link.bounds().unwrap().y0);
    let (_, title) = button("Insert a title page");
    let (_, contents) = button("Insert a table of contents");
    assert!(link.bounds().unwrap().y1 <= title.bounds().unwrap().y0);
    assert!(title.bounds().unwrap().y1 <= contents.bounds().unwrap().y0);
    assert!(contents.bounds().unwrap().y1 <= page.bounds().unwrap().y0);
    let click = egui::Event::AccessKitActionRequest(ActionRequest {
        action: Action::Click,
        target_node: *id,
        target_tree: egui::accesskit::TreeId::ROOT,
        data: None,
    });
    accessible_frame(&mut editor, &ctx, vec![click]);
    assert_eq!(editor.tab.md().document.text, source);
    click_tool(&mut editor, &ctx, "Cancel");
    assert_eq!(editor.tab.md().document.text, source);
    assert!(editor.tool_editor.is_none());
    accessible_frame(&mut editor, &ctx, vec![]);
    assert_eq!(
        TextEditState::load(&ctx, Editor::text_id())
            .unwrap()
            .cursor
            .char_range(),
        Some(writing::cursors(3..9))
    );
    click_tool(&mut editor, &ctx, "Insert a link");
    accessible_frame(&mut editor, &ctx, vec![]);
    accessible_frame(&mut editor, &ctx, vec![]);
    accessible_frame(
        &mut editor,
        &ctx,
        vec![egui::Event::Text("https://example.com".into())],
    );
    click_tool(&mut editor, &ctx, "Insert");
    assert_eq!(
        editor.tab.md().document.text,
        "Se [vår øy](https://example.com)."
    );
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(false)]);
    assert_eq!(editor.tab.md().document.text, source);
}

fn click_tool(editor: &mut Editor, ctx: &egui::Context, label: &str) {
    use egui::accesskit::{Action, ActionRequest};
    accessible_frame(editor, ctx, vec![]);
    let tree = accessible_frame(editor, ctx, vec![]);
    let (id, _) = tree
        .nodes
        .iter()
        .find(|(_, n)| {
            n.label()
                .is_some_and(|text| text == label || (label != "Insert" && text.starts_with(label)))
        })
        .unwrap_or_else(|| {
            panic!(
                "Missing {label}: {:?}",
                tree.nodes
                    .iter()
                    .filter_map(|(_, n)| n.label())
                    .collect::<Vec<_>>()
            )
        });
    accessible_frame(
        editor,
        ctx,
        vec![egui::Event::AccessKitActionRequest(ActionRequest {
            action: Action::Click,
            target_node: *id,
            target_tree: egui::accesskit::TreeId::ROOT,
            data: None,
        })],
    );
}

#[test]
fn navigator_local_adjustments_navigate_edit_reset_and_undo() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let src = "# Blå øy\n\n<!-- linje:tracking -0.5% -->\n\nLange **avsnitt**.\n\n<!-- linje:tracking 0.0% -->\n\n## Neste\n\nVanlig.";
    app.replace_document(&ctx, Document::from_markdown(src))
        .unwrap();
    assert_eq!(app.tab.md().index.spacing.len(), 2);
    app.preferences.outline = true;
    let click = |app: &mut Editor, label| click_tool(app, &ctx, label);
    click(&mut app, "Show in Navigator");
    click(&mut app, "Letter spacing (2)");
    click(&mut app, "Neste · 0 %");
    assert_eq!(
        Editor::caret(&ctx),
        src.split("## Neste").next().unwrap().chars().count()
    );
    click(&mut app, "Lange avsnitt. · −0.5 %");
    let start = src.split("Lange").next().unwrap().chars().count();
    assert_eq!(Editor::caret(&ctx), start);
    assert_eq!(
        app.tab.md().navigator.highlight.as_ref().unwrap().start,
        start
    );
    assert!(
        TextEditState::load(&ctx, Editor::text_id())
            .unwrap()
            .cursor
            .char_range()
            .unwrap()
            .is_empty()
    );
    click(&mut app, "Edit letter spacing");
    assert!(app.page_layout_open && app.tab.md().layout_panel.local_adjustment_visible());
    assert_eq!(app.tab.md().local_spacing(&ctx).unwrap().value, Some(-5));
    assert!(!app.tab.md().document.dirty());
    click(&mut app, "Custom letter spacing");
    assert_eq!(app.tab.md().index.spacing.len(), 1);
    assert!(app.tab.md().navigator.highlight.is_none());
    assert_eq!(
        app.tab.md().document.text,
        src.replace("<!-- linje:tracking -0.5% -->\n\n", "")
    );
    click(&mut app, "Navigator");
    assert!(!app.preferences.outline);
    click(&mut app, "Show local adjustments (1)");
    assert!(app.preferences.outline);
    assert_eq!(app.tab.md().navigator.mode, navigator::Mode::Spacing);
    accessible_frame(&mut app, &ctx, vec![history_shortcut(false)]);
    assert_eq!(app.tab.md().document.text, src);
}

#[test]
fn navigator_breaks_and_notes_use_the_first_reference_and_rendered_pages() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let src = "# Øya\n\nBlå[^b] og flere[^b].\n\n~~~\n<!-- linje:pagebreak -->\n~~~\n\n<!-- linje:pagebreak -->\n\n## Havn\n\nVed sjøen[^a].\n\n[^a]: Kartet.\n\n[^b]: Trappa.";
    app.replace_document(&ctx, Document::from_markdown(src))
        .unwrap();
    app.preferences.outline = true;
    app.tab.md_mut().navigator.mode = navigator::Mode::Breaks;
    let click = |app: &mut Editor, label| click_tool(app, &ctx, label);
    let offset = |s| src.split_once(s).unwrap().0.chars().count();
    click(&mut app, "Before “Havn” · Manual · p. 2");
    assert_eq!(
        Editor::caret(&ctx),
        offset("<!-- linje:pagebreak -->\n\n##")
    );
    click(&mut app, "Show in Navigator");
    click(&mut app, "Notes (2)");
    click(&mut app, "Trappa. · Footnote 1 · p. 1");
    assert_eq!(Editor::caret(&ctx), offset("[^b]"));
    click(&mut app, "Go to note text");
    assert_eq!(Editor::caret(&ctx), offset("[^b]:"));
    click(&mut app, "Go to reference");
    assert_eq!(Editor::caret(&ctx), offset("[^b]"));
    click(&mut app, "Kartet. · Footnote 2 · p. 2");
    assert_eq!(Editor::caret(&ctx), offset("[^a]"));
    assert!(!app.tab.md().document.dirty());
    app.tab.md_mut().document.settings.notes.numbering = document::NoteNumbering::Page;
    app.tab.md_mut().layout_document(&app.preferences);
    click(&mut app, "Kartet. · Footnote 1 · p. 2");
}

#[test]
fn navigator_compact_switch_reveals_the_current_adjustment_in_a_long_list() {
    use egui::accesskit::{Action, ActionRequest};
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    chrome::install(&ctx, true);
    let src = (1..=160)
        .map(|i| format!("<!-- linje:tracking 0.3% -->\n\nAvsnitt {i}.\n\n"))
        .collect::<String>();
    app.replace_document(&ctx, Document::from_markdown(&src))
        .unwrap();
    let pos = src.split_once("Avsnitt 158.").unwrap().0.chars().count();
    app.tab.md_mut().select_in_document(&ctx, pos..pos, true);
    app.show_page_layout(&ctx, true);
    app.tab.md_mut().layout_panel.open_local_adjustment();
    let mut time = 0.;
    let mut run = |app: &mut Editor, events| {
        time += 0.1;
        ark_desktop::desktop::test_frame(
            &ctx,
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(690., 520.),
                )),
                time: Some(time),
                events,
                ..Default::default()
            },
            |root| app.workspace(root, true, true),
        )
        .platform_output
        .accesskit_update
        .unwrap()
    };
    let mut click = |app: &mut Editor, label: &str| {
        for _ in 0..5 {
            run(app, vec![]);
        }
        let tree = run(app, vec![]);
        let (id, node) = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some(label))
            .unwrap_or_else(|| panic!("Missing {label}"));
        let bounds = node.bounds().unwrap();
        assert!(
            bounds.y0 >= 0. && bounds.y1 <= 520. && bounds.x0 >= 0. && bounds.x1 <= 690.,
            "{label} {bounds:?}"
        );
        run(
            app,
            vec![egui::Event::AccessKitActionRequest(ActionRequest {
                action: Action::Click,
                target_node: *id,
                target_tree: egui::accesskit::TreeId::ROOT,
                data: None,
            })],
        );
    };
    click(&mut app, "Show local adjustments (160)");
    assert!(app.navigator_visible(true) && !app.page_layout_open);
    click(&mut app, "Edit letter spacing");
    assert!(app.page_layout_open && !app.navigator_visible(true));
    assert_eq!(Editor::caret(&ctx), pos);
    click(&mut app, "Layout & Export");
    assert!(app.navigator_visible(true));
    click(&mut app, "Edit letter spacing");
    click(&mut app, "Custom letter spacing");
    assert_eq!(app.tab.md().index.spacing.len(), 159);
}

#[test]
fn structure_tools_use_drafts_and_the_selected_marker() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let source = "Først\n\n<!-- linje:title 2 -->\n\n# Slutt";
    let mut doc = Document::from_markdown(source);
    doc.settings.title_mut(2).title = "Del to".into();
    doc.settings.title_mut(2).subtitle = "Øya".into();
    editor.replace_document(&ctx, doc).unwrap();
    editor.tab.md_mut().select_in_document(&ctx, 5..5, true);
    let click = |editor: &mut Editor, label: &str| click_tool(editor, &ctx, label);
    editor.show_page_layout(&ctx, false);
    click(&mut editor, "Insert a title page");
    assert!(editor.tool_editor.is_some());
    click(&mut editor, "Cancel");
    assert_eq!(editor.tab.md().document.text, source);
    click(&mut editor, "Insert a title page");
    accessible_frame(&mut editor, &ctx, vec![]);
    accessible_frame(
        &mut editor,
        &ctx,
        vec![egui::Event::Text("Første øy".into())],
    );
    click(&mut editor, "Insert");
    assert!(!editor.page_layout_open);
    assert_eq!(
        editor.tab.md().document.settings.title(1).title,
        "Første øy"
    );
    assert_eq!(editor.tab.md().document.settings.title(2).subtitle, "Øya");
    assert_eq!(
        editor.tab.md().document.text,
        "Først\n\n<!-- linje:title 1 -->\n\n<!-- linje:title 2 -->\n\n# Slutt"
    );
    editor.tab.md_mut().select_in_document(&ctx, 15..15, true);
    click(&mut editor, "Edit Title Page");
    assert!(editor.tool_editor.is_some());
    click(&mut editor, "Cancel");
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(false)]);
    assert_eq!(editor.tab.md().document.text, source);
    assert!(
        !editor
            .tab
            .md()
            .document
            .settings
            .title_pages
            .contains_key(&1)
    );
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(true)]);
    let saved = Document::from_markdown(&editor.tab.md().document.current_source().unwrap());
    assert_eq!(saved.settings.title(1).title, "Første øy");

    editor.tab.md_mut().select_in_document(&ctx, 0..0, true);
    click(&mut editor, "Insert a table of contents");
    accessible_frame(&mut editor, &ctx, vec![]);
    accessible_frame(
        &mut editor,
        &ctx,
        vec![egui::Event::Text("Oversikt".into())],
    );
    click(&mut editor, "This section");
    click(&mut editor, "Insert");
    assert!(
        editor
            .tab
            .md()
            .document
            .text
            .starts_with("<!-- linje:contents local | Oversikt -->")
    );
    editor.tab.md_mut().layout_document(&editor.preferences);
    editor.tab.md_mut().select_in_document(&ctx, 8..8, true);
    click(&mut editor, "Edit Table of Contents");
    click(&mut editor, "Entire document");
    click(&mut editor, "Update");
    assert!(
        editor
            .tab
            .md()
            .document
            .text
            .starts_with("<!-- linje:contents | Oversikt -->")
    );
    assert_eq!(editor.tab.md().document.settings.title(2).title, "Del to");
}

#[test]
fn generated_front_matter_becomes_editable_lines_without_writing_on_open() {
    let ctx = egui::Context::default();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let source = "<!-- linje:document\n{\"title_page\":{\"enabled\":true,\"title\":\"Start\"},\"contents\":true,\"unknown\":\"keep\"}\n-->\n\n# Body\n\n<!-- linje:title 1 -->";
    let doc = Document::from_markdown(source);
    editor.replace_document(&ctx, doc).unwrap();
    let doc = &editor.tab.md().document;
    assert!(!doc.dirty());
    assert!(
        doc.text
            .starts_with("<!-- linje:title 2 -->\n\n<!-- linje:contents -->")
    );
    assert!(!doc.settings.title_page.enabled && !doc.settings.contents);
    assert_eq!(doc.settings.title(2).title, "Start");
    let reopened = Document::from_markdown(&doc.current_source().unwrap()).with_structure_lines();
    assert_eq!(reopened.text, doc.text);
    assert_eq!(reopened.settings, doc.settings);
    assert_eq!(reopened.metadata_field("unknown").unwrap(), "keep");
}

#[test]
fn only_the_left_toolbar_offers_to_edit_the_current_table() {
    use egui::accesskit::{Action, ActionRequest};
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let source = "| Item | Count |\n| --- | --- |\n| Pear | 3 |";
    editor
        .replace_document(
            &ctx,
            Document::from_template(Default::default(), source.into()),
        )
        .unwrap();
    editor.tab.md_mut().select_in_document(&ctx, 3..3, true);
    accessible_frame(&mut editor, &ctx, vec![]);
    let tree = accessible_frame(&mut editor, &ctx, vec![]);
    let mut buttons = tree
        .nodes
        .iter()
        .filter(|(_, node)| node.label() == Some(tr("Edit Table", "Rediger tabell")));
    let (id, button) = buttons.next().expect("table tool");
    assert!(buttons.next().is_none(), "duplicate Edit Table button");
    let panel = egui::containers::panel::PanelState::load(
        &ctx,
        ctx.viewport_id().root_ui_id().with("markdown-tools"),
    )
    .unwrap();
    let bounds = button.bounds().unwrap();
    assert!(
        panel
            .outer_rect
            .contains(egui::pos2(bounds.x0 as f32, bounds.y0 as f32))
    );
    let click = egui::Event::AccessKitActionRequest(ActionRequest {
        action: Action::Click,
        target_node: *id,
        target_tree: egui::accesskit::TreeId::ROOT,
        data: None,
    });
    accessible_frame(&mut editor, &ctx, vec![click]);
    let Some(element_editor::Editor::Table(table, None)) = editor.tool_editor else {
        panic!("expected the table editor");
    };
    assert_eq!(table.range, Some(0..source.len()));
}

#[test]
fn source_defers_pagination_and_rejects_an_earlier_documents_parse() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let doc = || Document::from_markdown("# Før\n\n<!-- linje:pagebreak -->\n\n# Etter");
    editor.replace_document(&ctx, doc()).unwrap();
    assert_eq!(editor.tab.md().paper.page_count(), 2);
    editor.perform(&ctx, Action::Markdown).unwrap();
    let (tx, rx) = mpsc::sync_channel(1);
    editor.tab.md_mut().parse_job = Some((editor.tab.md().source_revision, rx));
    editor.replace_document(&ctx, doc()).unwrap();
    assert!(tx.send(ParsedDocument::new(Arc::from([]), "")).is_err());
    accessible_frame(&mut editor, &ctx, vec![]);
    assert_eq!(
        editor.tab.md().parsed_revision,
        editor.tab.md().source_revision
    );
    assert_eq!(editor.tab.md().editor_content.headings.len(), 2);
    assert!(editor.tab.md().next_layout.is_some());
    assert_eq!(editor.tab.md().paper.page_count(), 1);
    editor.perform(&ctx, Action::Split).unwrap();
    accessible_frame(&mut editor, &ctx, vec![]);
    assert_eq!(editor.tab.md().paper.page_count(), 2);
    assert!(editor.tab.md().next_layout.is_none());
    editor.perform(&ctx, Action::Markdown).unwrap();
    editor.replace_document(&ctx, doc()).unwrap();
    editor.tab.md_mut().layout_document(&editor.preferences);
    let pdf = editor.tab.md().paper.pdf().unwrap();
    assert!(native::pdf_page_text(&pdf, 1).contains("Etter"));
}

#[test]
#[ignore = "measure Linje Writer input frames in release mode"]
fn editor_performance() {
    // Use the application frame with a warm preview. An untitled document in
    // screenshot mode keeps preferences, file checks and recovery off disk.
    let paragraph = "En linje med norske tegn og en **utheving**. ".repeat(4) + "\n\n";
    println!("chars,edit_frame_ms");
    for count in [10, 100, 400, 1000] {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
        let source = paragraph.repeat(count);
        let chars = source.chars().count();
        editor
            .replace_document(&ctx, Document::from_template(Default::default(), source))
            .unwrap();
        ctx.memory_mut(|m| m.request_focus(Editor::text_id()));
        accessible_frame(&mut editor, &ctx, vec![]);
        let mut samples = [0.0; 7];
        for run in 0..=samples.len() {
            let events = vec![egui::Event::Text("x".into())];
            let start = Instant::now();
            accessible_frame(&mut editor, &ctx, events);
            let elapsed = start.elapsed();
            assert_eq!(
                editor.tab.md().document.text.chars().count(),
                chars + run + 1
            );
            if run > 0 {
                samples[run - 1] = elapsed.as_secs_f64() * 1000.;
            }
        }
        samples.sort_by(f64::total_cmp);
        println!("{chars},{:.2}", samples[3]);
    }
}

fn preview_clip_contains_sheet(clip: egui::Rect, sheet: egui::Rect, scale: f32) -> bool {
    use egui::emath::GuiRounding;

    // ScrollArea snaps its content origin to pixels but leaves its clip in
    // points. Compare the pixel edges used by the renderer's scissor test.
    clip.round_to_pixels(scale)
        .contains_rect(sheet.round_to_pixels(scale))
}

#[test]
fn preview_clip_detects_a_missing_pixel_at_fractional_scale() {
    let clip = egui::Rect::from_min_max(egui::pos2(805., 89.), egui::pos2(1262., 669.));
    let sheet = egui::Rect::from_min_max(egui::pos2(835., 88.8), egui::pos2(1233.8, 652.8));
    // At 125%, 89 points and 88.8 points share the same pixel edge (111).
    assert!(!clip.contains_rect(sheet));
    assert!(preview_clip_contains_sheet(clip, sheet, 1.25));
    let cropped = sheet.translate(egui::vec2(0., -1. / 1.25));
    assert!(!preview_clip_contains_sheet(clip, cropped, 1.25));
}

#[test]
fn writer_dividers_drag_restore_and_reset_without_editing_the_document() {
    for scale in [1., 1.25, 1.5, 2.] {
        check_writer_dividers(scale);
    }
}

fn check_writer_dividers(scale: f32) {
    use egui::{Event, PointerButton, Pos2, Rect, containers::panel::PanelState, vec2};
    let ctx = egui::Context::default();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let text = "# Rapport\n\nInnhold med æ, ø og å.";
    editor
        .replace_document(&ctx, Document::from_markdown(text))
        .unwrap();
    editor.preferences.outline = true;
    editor.page_layout_open = true;
    editor.tab.md_mut().select_in_document(&ctx, 12..17, true);
    let panel = |name: &str| {
        PanelState::load(&ctx, ctx.viewport_id().root_ui_id().with(name))
            .unwrap()
            .outer_rect
    };
    let names = [
        "markdown-tools",
        "heading-outline",
        "preview",
        "page-layout",
    ];
    let widths = || names.map(|id| panel(id).width());
    let mut time = 0.;
    let mut frame = |app: &mut Editor, width, events| {
        time += 0.12;
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 720.))),
            time: Some(time),
            events,
            ..Default::default()
        };
        input
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(scale);
        let output = ark_desktop::desktop::test_frame(&ctx, input, |root| {
            eframe::App::ui(app, root, &mut eframe::Frame::_new_kittest())
        });
        assert_eq!(output.pixels_per_point, scale);
        if app.tab.md().split {
            let bounds = panel("preview");
            if app.page_layout_open {
                let layout = panel("page-layout");
                assert!(
                    (bounds.right() - layout.left()).abs() < 0.5,
                    "preview {bounds:?}, layout {layout:?} at {scale}x"
                );
            }
            let page = output
                .shapes
                .iter()
                .find(|s| s.shape.texture_id() != egui::TextureId::default())
                .expect("visible PDF page");
            let sheet = page.shape.visual_bounding_rect();
            let clip = page.clip_rect;
            assert!(
                bounds.contains_rect(sheet) && preview_clip_contains_sheet(clip, sheet, scale),
                "page {sheet:?}, panel {bounds:?}, clip {clip:?} at {scale}x"
            );
            assert!((sheet.center().x - bounds.center().x).abs() < 2.);
        }
        let selection = TextEditState::load(&ctx, Editor::text_id())
            .unwrap()
            .cursor
            .char_range()
            .unwrap();
        assert_eq!(selection.sorted_cursors().map(|c| c.index.0), [12, 17]);
    };
    let wide = 1600.;
    frame(&mut editor, wide, vec![]);
    let defaults = widths();
    assert_eq!((defaults[0], defaults[1], defaults[3]), (150., 218., 320.));
    let button = |pos, pressed| Event::PointerButton {
        pos,
        pressed,
        button: PointerButton::Primary,
        modifiers: Default::default(),
    };
    let edge = |i: usize| {
        let r = panel(names[i]);
        if i < 2 {
            r.right_center()
        } else {
            r.left_center()
        }
    };
    for (i, delta) in [(0, 40.), (1, 84.), (2, 80.), (3, -60.)] {
        let start = edge(i);
        let end = start + vec2(delta, 0.);
        frame(
            &mut editor,
            wide,
            vec![Event::PointerMoved(start), button(start, true)],
        );
        frame(&mut editor, wide, vec![Event::PointerMoved(end)]);
        assert!(
            (edge(i).x - end.x).abs() < 1.,
            "{} while dragging {:?}",
            names[i],
            widths()
        );
        frame(&mut editor, wide, vec![button(end, false)]);
        frame(&mut editor, wide, vec![]);
        assert!(
            (edge(i).x - end.x).abs() < 1.,
            "{} after release {:?}",
            names[i],
            widths()
        );
    }
    let chosen = widths();
    let ratio = chosen[2] / (wide - chosen[0] - chosen[1] - chosen[3]);
    editor.preferences.outline = false;
    editor.page_layout_open = false;
    frame(&mut editor, wide, vec![]);
    assert!((widths()[2] - ratio * (wide - chosen[0])).abs() < 1.);
    editor.tab.md_mut().split = false;
    editor.tools_open = false;
    frame(&mut editor, wide, vec![]);
    editor.tab.md_mut().split = true;
    editor.tools_open = true;
    editor.preferences.outline = true;
    editor.page_layout_open = true;
    chrome::install(&ctx, true);
    frame(&mut editor, 690., vec![]);
    assert!(panel("markdown-tools").width() < 60.);
    assert!(panel("preview").left() - panel("heading-outline").right() >= 130.);
    assert!(panel("preview").width() >= 75.);
    frame(&mut editor, wide, vec![]);
    assert_eq!(widths(), chosen);
    for i in [3, 0, 1, 2] {
        let pos = edge(i);
        for _ in 0..2 {
            frame(
                &mut editor,
                wide,
                vec![Event::PointerMoved(pos), button(pos, true)],
            );
            frame(&mut editor, wide, vec![button(pos, false)]);
        }
        frame(&mut editor, wide, vec![]);
        assert!(
            (widths()[i] - defaults[i]).abs() < 1.,
            "reset {} {:?} vs {:?}",
            names[i],
            widths(),
            defaults
        );
    }
    // With all panels open the PDF viewport can be narrower than 64 points.
    frame(&mut editor, 690., vec![]);
    for (i, delta) in [(3, -80.), (2, 160.)] {
        let start = edge(i);
        let end = start + vec2(delta, 0.);
        frame(
            &mut editor,
            690.,
            vec![Event::PointerMoved(start), button(start, true)],
        );
        frame(&mut editor, 690., vec![Event::PointerMoved(end)]);
        frame(&mut editor, 690., vec![button(end, false)]);
    }
    assert!(panel("preview").width() < 100.);
    assert_eq!(editor.tab.md().document.text, text);
    assert!(!editor.tab.md().document.dirty());
}

#[test]
fn outline_round_trip_preserves_the_divider_and_paper() {
    for width in [690., 960., 1100., 1710.] {
        for layout in [false, true] {
            let ctx = egui::Context::default();
            let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
            editor.tab.md_mut().document = Document::from_markdown("Sample");
            editor.tab.md_mut().source_revision += 1;
            editor.tab.md_mut().layout_document(&editor.preferences);
            editor.page_layout_open = layout;
            let mut render = |outline| {
                editor.preferences.outline = outline;
                let output = ark_desktop::desktop::test_frame(
                    &ctx,
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(width, 750.),
                        )),
                        ..Default::default()
                    },
                    |root| editor.workspace(root, true, true),
                );
                let id = "preview";
                let panel = egui::containers::panel::PanelState::load(
                    &ctx,
                    ctx.viewport_id().root_ui_id().with(id),
                )
                .unwrap()
                .outer_rect;
                let paper = output
                    .shapes
                    .iter()
                    .find(|s| s.shape.texture_id() != egui::TextureId::default())
                    .expect("visible page")
                    .shape
                    .visual_bounding_rect();
                assert!(panel.contains_rect(paper));
                (panel, paper)
            };
            let linje = render(false);
            let outline = render(true);
            assert!(outline.0.left() > linje.0.left());
            assert_eq!(linje, render(false));
        }
    }
}

#[test]
fn status_text_switches_persist() {
    let root = std::env::temp_dir().join(format!("ark-status-{}", std::process::id()));
    let ctx = egui::Context::default();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    editor.preferences_path = Some(root.join("Settings.json"));
    let mut time = 0.;
    for (width, dark) in [(690., false), (960., true)] {
        chrome::install(&ctx, dark);
        let mut frame = |events| {
            time += 0.1;
            ark_desktop::desktop::test_frame(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 560.),
                    )),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |root| editor.workspace(root, editor.tab.md().split, true),
            )
        };
        let path = root.clone();
        frame(vec![]);
        for (label, auto_save, paused) in [
            ("Auto Save paused", false, false),
            ("Preview sync on", false, true),
            ("Auto Save off", true, true),
            ("Preview sync off", true, false),
        ] {
            let output = frame(vec![]);
            let pos = output
                .shapes
                .iter()
                .find_map(|item| {
                    let egui::Shape::Text(text) = &item.shape else {
                        return None;
                    };
                    let rect = text.visual_bounding_rect();
                    (text.galley.text() == label && item.clip_rect.contains_rect(rect))
                        .then_some(rect.center())
                })
                .expect(label);
            let button = |pressed| egui::Event::PointerButton {
                pos,
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: Modifiers::NONE,
            };
            frame(vec![egui::Event::PointerMoved(pos), button(true)]);
            frame(vec![button(false)]);
            let settings: serde_json::Value =
                serde_json::from_slice(&std::fs::read(path.join("Settings.json")).unwrap())
                    .unwrap();
            assert_eq!(settings["auto_save"], auto_save, "{label}");
            assert_eq!(settings["scroll_sync_paused"], paused, "{label}");
        }
    }
    drop(editor);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn independent_panes_jump_once_on_click_and_ignore_mouse_motion_after_a_lost_release() {
    for style in [
        document::DocumentStyle::Signature,
        document::DocumentStyle::Contemporary,
    ] {
        check_pane_navigation(style);
    }
}

fn check_pane_navigation(style: document::DocumentStyle) {
    use egui::{Event, MouseWheelUnit, PointerButton, pos2, vec2};
    let ctx = egui::Context::default();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    editor.tab.md_mut().document = Document::from_template(
        document::Settings {
            document_style: Some(style),
            ..Default::default()
        },
        "## Målinger\n\nEn kort linje.\n\n".repeat(120),
    );
    editor.tab.md_mut().document.settings.contents = true;
    editor.tab.md_mut().document.settings.title_page.enabled = true;
    editor.tab.md_mut().source_revision += 1;
    editor.tab.md_mut().layout_document(&editor.preferences);
    editor.tab.md_mut().scroll_sync.reset_document();
    editor.tab.md_mut().scroll_sync.toggle();
    let mut time = 0.;
    let mut frame = |editor: &mut Editor, events| {
        time += 0.1;
        let mut offsets = [0.; 2];
        let _ = ark_desktop::desktop::test_frame(
            &ctx,
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(960., 600.),
                )),
                time: Some(time),
                events,
                ..Default::default()
            },
            |root| {
                let ctx = &root.ctx().clone();
                egui::CentralPanel::default().show(root, |ui| {
                    ui.columns(2, |cols| {
                        editor.preview(&mut cols[1], true);
                        editor.edit(&mut cols[0]);
                        for (i, name) in ["markdown", "pdf-pages"].into_iter().enumerate() {
                            let id = cols[i].make_persistent_id(egui::IdSalt::new(name));
                            offsets[i] = egui::scroll_area::State::load(ctx, id)
                                .unwrap()
                                .clamped_offset()
                                .y;
                        }
                    });
                });
            },
        );
        offsets
    };
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let scroll = |pos| {
        vec![
            Event::PointerMoved(pos),
            Event::MouseWheel {
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                unit: MouseWheelUnit::Point,
                delta: vec2(0., -500.),
                modifiers: Modifiers::NONE,
            },
        ]
    };
    let left = pos2(56., 110.);
    let right = pos2(700., 280.);
    frame(&mut editor, vec![]);
    frame(&mut editor, scroll(left));
    for _ in 0..12 {
        frame(&mut editor, vec![]);
    }
    let [before, preview] = frame(&mut editor, vec![]);
    assert!(before > 100. && preview == 0., "{before} {preview}");
    frame(&mut editor, vec![button(left, true)]);
    frame(&mut editor, vec![button(left, false)]);
    let [_, jumped] = frame(&mut editor, vec![]);
    assert!(jumped > 1000., "{jumped}");
    let caret = editor.tab.md().scroll_sync.caret;
    frame(&mut editor, scroll(right));
    for _ in 0..12 {
        frame(&mut editor, vec![]);
    }
    let [after, scrolled] = frame(&mut editor, vec![]);
    assert!((before - after).abs() < 1. && scrolled > jumped);
    frame(&mut editor, vec![button(right, true)]);
    frame(&mut editor, vec![button(right, false)]);
    let [moved, same] = frame(&mut editor, vec![]);
    assert!(moved > after && editor.tab.md().scroll_sync.caret > caret);
    assert!(editor.tab.md().scroll_sync.paused && (same - scrolled).abs() < 1.);
    frame(&mut editor, vec![button(right, true)]);
    ctx.stop_dragging();
    let [_, fixed] = frame(&mut editor, vec![Event::PointerMoved(pos2(700., 120.))]);
    assert!((fixed - same).abs() < 1.);
    frame(&mut editor, vec![button(pos2(700., 120.), false)]);
    editor.tab.md_mut().scroll_sync.toggle();
    frame(&mut editor, vec![]);
    let caret = editor.tab.md().scroll_sync.caret;
    frame(&mut editor, scroll(right));
    for _ in 0..12 {
        frame(&mut editor, vec![]);
    }
    let [linked, _] = frame(&mut editor, vec![]);
    assert!(linked > moved);
    assert_eq!(editor.tab.md().scroll_sync.caret, caret);
    let source = editor.tab.md().scroll_sync.source;
    let anchor = editor.tab.md().scroll_sync.editor_anchor.unwrap();
    let start = source.unwrap();
    // The preview interpolates between printed lines. Its reading point
    // can land on the intervening empty Markdown line in the editor.
    if style == document::DocumentStyle::Contemporary && anchor != start {
        let line = editor.tab.md().document.text.chars().skip(start);
        assert_eq!(anchor, start + line.take_while(|&c| c != '\n').count() + 1);
        assert_eq!(
            editor.tab.md().document.text.chars().nth(anchor),
            Some('\n')
        );
    } else {
        assert_eq!(anchor, start);
    }
    for front in [false, true] {
        editor.tab.md_mut().document.settings.title_page.enabled = front;
        editor.tab.md_mut().document.settings.contents = front;
        editor
            .tab
            .md_mut()
            .scroll_sync
            .layout_changed(page_layout::Change::Layout);
        editor.tab.md_mut().layout_document(&editor.preferences);
        let [same, pages] = frame(&mut editor, vec![]);
        assert!((same - linked).abs() < 1.);
        assert_eq!(editor.tab.md().scroll_sync.source, source);
        assert_eq!(pages > jumped, front);
    }
    frame(&mut editor, scroll(left));
    for _ in 0..12 {
        frame(&mut editor, vec![]);
    }
    assert!(editor.tab.md().scroll_sync.source > source);
    assert_eq!(
        editor.tab.md().scroll_sync.source,
        editor.tab.md().scroll_sync.editor_anchor
    );
}

fn history_shortcut(shift: bool) -> egui::Event {
    egui::Event::Key {
        key: Key::Z,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers {
            command: true,
            ctrl: cfg!(windows),
            shift,
            ..Default::default()
        },
    }
}

#[test]
fn live_markdown_edits_preserve_unicode_and_undo_across_layout_changes() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());

    let source = "# Ærlig **tekst**\n\n🙂 [lenke](https://example.com)\n\n- [ ] Punkt";
    editor
        .replace_document(
            &ctx,
            Document::from_template(Default::default(), source.into()),
        )
        .unwrap();
    let frame = |editor: &mut Editor, events| accessible_frame(editor, &ctx, events);
    ctx.memory_mut(|m| m.request_focus(Editor::text_id()));
    frame(&mut editor, vec![]);
    let at = source.split_once("[ ]").unwrap().0.chars().count() + 1;
    editor
        .tab
        .md_mut()
        .select_in_document(&ctx, at..at + 1, true);
    frame(&mut editor, vec![]);
    frame(&mut editor, vec![egui::Event::Text("x".into())]);
    assert_eq!(editor.tab.md().document.text, source.replace("[ ]", "[x]"));
    editor.tab.md_mut().document.settings.document_style = Some(document::DocumentStyle::Editorial);
    editor
        .tab
        .md_mut()
        .document_changed(false, editor.preferences.auto_save);
    editor.tab.md_mut().layout_document(&editor.preferences);
    assert_eq!(editor.tab.md().document.text, source.replace("[ ]", "[x]"));
    frame(&mut editor, vec![history_shortcut(false)]);
    assert_eq!(
        editor.tab.md().document.settings.style_id(),
        document::DocumentStyle::Contemporary
    );
    assert_eq!(editor.tab.md().document.text, source.replace("[ ]", "[x]"));
    frame(&mut editor, vec![history_shortcut(false)]);
    assert_eq!(editor.tab.md().document.text, source);
    assert!(!editor.tab.md().document.dirty());
    frame(&mut editor, vec![history_shortcut(true)]);
    assert_eq!(editor.tab.md().document.text, source.replace("[ ]", "[x]"));
    frame(&mut editor, vec![history_shortcut(true)]);
    assert_eq!(
        editor.tab.md().document.settings.style_id(),
        document::DocumentStyle::Editorial
    );
    assert!(editor.tab.md().document.dirty());
}

#[test]
fn copy_and_cut_send_the_selection_to_the_platform_and_paste_restores_it() {
    use eframe::App;
    let ctx = egui::Context::default();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let selected = "Blåbær 🙂\n**Øvelse**";
    let source = format!("Før {selected} etter");
    editor
        .replace_document(&ctx, Document::from_markdown(&source))
        .unwrap();
    let frame = |editor: &mut Editor, action: Option<Action>, events| {
        let mut action = action;
        let output = desktop::test_frame(
            &ctx,
            egui::RawInput {
                events,
                ..Default::default()
            },
            |root| {
                if let Some(action) = action.take() {
                    editor.action(&ctx, action);
                }
                editor.ui(root, &mut eframe::Frame::_new_kittest());
            },
        );
        output.platform_output.commands.into_iter().find_map(|cmd| {
            if let egui::OutputCommand::CopyText(text) = cmd {
                Some(text)
            } else {
                None
            }
        })
    };
    editor
        .tab
        .md_mut()
        .select_in_document(&ctx, 4..4 + selected.chars().count(), true);
    frame(&mut editor, None, vec![]);
    for theme in [
        chrome::Theme::Midnight,
        chrome::Theme::HighContrast,
        chrome::Theme::Office,
    ] {
        let before = editor.preferences.clone();
        editor.preferences.theme = theme;
        editor.apply_preferences(&ctx, before);
        frame(&mut editor, None, vec![]);
        let copy = frame(&mut editor, Some(Action::Copy), vec![]);
        assert_eq!(copy.as_deref(), Some(selected));
        assert!(!editor.tab.md().document.dirty());
    }
    let cut = frame(&mut editor, Some(Action::Cut), vec![]).unwrap();
    assert_eq!(cut, selected);
    assert_eq!(editor.tab.md().document.text, "Før  etter");
    frame(&mut editor, None, vec![egui::Event::Paste(cut)]);
    assert_eq!(editor.tab.md().document.text, source);
    frame(&mut editor, None, vec![history_shortcut(false)]);
    assert_eq!(editor.tab.md().document.text, "Før  etter");
}

#[test]
fn editing_a_match_in_a_long_wrapped_paragraph_preserves_unicode_and_undo() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    ctx.set_pixels_per_point(1.25);
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let source = format!(
        "{}🙂 Øvelse {}",
        "Åpen ".repeat(2730),
        "mer tekst ".repeat(2200)
    );
    editor
        .replace_document(&ctx, Document::from_markdown(&source))
        .unwrap();
    editor.tab.md_mut().find.open = true;
    editor.tab.md_mut().find.query = "🙂 Øvelse".into();
    accessible_frame(&mut editor, &ctx, vec![]);
    let range = editor.tab.md().find.matches[0].chars.clone();
    editor.tab.md_mut().select_in_document(&ctx, range, true);
    accessible_frame(&mut editor, &ctx, vec![]);
    editor.tab.md_mut().split = !editor.tab.md().split;
    accessible_frame(&mut editor, &ctx, vec![egui::Event::Paste("Blåbær".into())]);
    assert_eq!(
        editor.tab.md().document.text,
        source.replace("🙂 Øvelse", "Blåbær")
    );
    accessible_frame(&mut editor, &ctx, vec![]);
    assert!(editor.tab.md().find.matches.is_empty());
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(false)]);
    assert_eq!(editor.tab.md().document.text, source);
    assert!(!editor.tab.md().document.dirty());
}

#[test]
fn replacing_waits_for_a_successful_save_or_explicit_discard() {
    use UnsavedChoice::*;
    assert_eq!(may_replace(Cancel, || panic!("unexpected save")), Ok(false));
    assert_eq!(may_replace(Discard, || panic!("unexpected save")), Ok(true));
    for result in [Ok(true), Ok(false), Err("Write failed".to_owned())] {
        assert_eq!(may_replace(Save, || result.clone()), result);
    }
}

#[test]
fn pasted_blocks_save_choices_and_pending_writes_stay_in_order() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let root = std::env::temp_dir().join(format!("Linje Writer ø valg {}", std::process::id()));
    let file = root.join("Første tekst.md");
    let draft = root.join("Recovery/draft.json");
    let mut app = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.tab.md_mut().autosave = Autosave::open(Some(&root), Recovery::restore).0;
    let frame = |app: &mut Editor, events| accessible_frame(app, &ctx, events);
    let paste = |t: &str| egui::Event::Paste(t.into());
    let undo = |shift| egui::Event::Key {
        key: Key::Z,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers {
            command: true,
            shift,
            ..Default::default()
        },
    };
    frame(&mut app, vec![]);
    assert!(app.tab.md().document.text.is_empty());
    frame(
        &mut app,
        vec![
            paste("# Ø"),
            paste(
                "

- abc",
            ),
            undo(false),
        ],
    );
    frame(&mut app, vec![]);
    assert_eq!(app.tab.md().document.text, "# Ø");
    assert!(draft.exists());
    frame(&mut app, vec![undo(true)]);
    assert_eq!(
        app.tab.md().document.text,
        "# Ø

- abc"
    );
    app.apply_choice(&ctx, Replacement::Close, UnsavedChoice::Cancel)
        .unwrap();
    assert!(!app.window.closing && app.tab.md().document.dirty() && draft.exists());
    app.finish_dialog(&ctx, Reply::Save(Ok(None)), Some(Replacement::Close))
        .unwrap();
    assert!(!app.window.closing && app.tab.md().document.dirty() && draft.exists());
    assert!(
        app.finish_dialog(
            &ctx,
            Reply::Save(SaveTarget::inspect(root.join("missing/a.md")).map(Some)),
            Some(Replacement::Close)
        )
        .is_err()
    );
    assert!(!app.window.closing && app.tab.md().document.path.is_none() && draft.exists());
    assert_eq!(
        app.tab.md().autosave.label(true, &app.tab.md().document),
        "Could not save"
    );
    app.save_at(&ctx, file.clone()).unwrap();
    assert!(!draft.exists());
    frame(&mut app, vec![undo(false)]);
    assert_eq!(app.tab.md().document.text, "# Ø");
    assert_eq!(
        app.tab.md().autosave.label(true, &app.tab.md().document),
        "Unsaved changes"
    );
    frame(&mut app, vec![paste("!"), undo(true)]);
    frame(&mut app, vec![]);
    assert_eq!(app.tab.md().document.text, "# Ø!");
    assert!(!app.ready_to_replace(&ctx));
    assert!(draft.exists());
    assert_eq!(Document::load(file.clone()).unwrap().text, "# Ø\n\n- abc");
    app.apply_choice(
        &ctx,
        Replacement::Open(WriterWindow::New),
        UnsavedChoice::Save,
    )
    .unwrap();
    assert!(!draft.exists() && app.tab.md().document.text.is_empty());
    assert_eq!(Document::load(file.clone()).unwrap().text, "# Ø!");
    app.open(&ctx, file.clone()).unwrap();
    app.preferences.auto_save = false;
    frame(&mut app, vec![paste("edit")]);
    assert!(draft.exists());
    app.apply_choice(
        &ctx,
        Replacement::Open(WriterWindow::New),
        UnsavedChoice::Discard,
    )
    .unwrap();
    assert!(!draft.exists() && !app.tab.md().document.dirty());
    assert_eq!(Document::load(file).unwrap().text, "# Ø!");
    drop(app);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn first_save_suggestions_follow_the_latest_heading_and_respect_overrides() {
    let ctx = egui::Context::default();
    let mut app = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let root = std::env::temp_dir().join(format!("Linje Writer forslag ø {}", std::process::id()));
    let folder = root.join("Årsmøter");
    std::fs::create_dir_all(&folder).unwrap();
    app.preferences_path = Some(root.join("Settings.json"));
    assert_eq!(
        app.tab.md().save_suggestion(&app.preferences),
        (app.tab.md().document.title(), None)
    );
    app.preferences.suggested_name = preferences::SuggestedName::FirstHeading;
    app.finish_dialog(&ctx, Reply::DefaultFolder(Some(folder.clone())), None)
        .unwrap();
    app.finish_dialog(&ctx, Reply::DefaultFolder(None), None)
        .unwrap();
    assert_eq!(
        preferences::load::<Preferences>(&root).unwrap(),
        app.preferences
    );

    let text = "Likely title\n\n~~~\n# Code\n~~~\n\n## **Årsmøte**: [Tromsø](https://example.org) / 2026\n\n# Next";
    app.tab.md_mut().document.text = text.into();
    app.tab
        .md_mut()
        .document_changed(true, app.preferences.auto_save);
    let suggestion = ("Årsmøte Tromsø 2026.md".to_owned(), Some(folder.clone()));
    assert_eq!(app.tab.md().save_suggestion(&app.preferences), suggestion);
    assert_eq!(
        app.tab.md().markdown_export_suggestion(&app.preferences),
        (
            "Årsmøte Tromsø 2026 - export.md".into(),
            Some(folder.clone())
        )
    );
    app.tab.md_mut().layout_document(&app.preferences);
    assert_eq!(app.tab.md().save_suggestion(&app.preferences), suggestion);
    app.finish_dialog(&ctx, Reply::Save(Ok(None)), None)
        .unwrap();
    assert!(app.tab.md().document.dirty() && app.tab.md().document.path.is_none());
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
    std::fs::remove_dir(&folder).unwrap();
    assert_eq!(app.tab.md().save_suggestion(&app.preferences).1, None);
    std::fs::create_dir(&folder).unwrap();
    let selected = root.join("Eget navn.md");
    app.finish_dialog(
        &ctx,
        Reply::Save(Ok(Some(SaveTarget::inspect(selected.clone()).unwrap()))),
        None,
    )
    .unwrap();
    assert_eq!(Document::load(selected).unwrap().text, text);
    app.tab.md_mut().document.text = "# New heading".into();
    app.tab
        .md_mut()
        .document_changed(true, app.preferences.auto_save);
    let path = app.tab.md().document.path.as_deref().unwrap();
    assert_eq!(
        app.tab.md().save_suggestion(&app.preferences),
        (
            "Eget navn.md".into(),
            Some(path.parent().unwrap().to_owned())
        )
    );
    assert_eq!(app.preferences.default_folder, Some(folder));
    drop(app);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn failed_first_save_keeps_the_unsaved_document_and_recovery_draft() {
    let dir = std::env::temp_dir().join(format!("linje-unsaved-{}", std::process::id()));
    let recovery = Recovery::open(&dir).unwrap();
    let mut doc = Document::default();
    assert!(!doc.dirty());
    doc.text.push_str("First draft");
    recovery.checkpoint(&doc).unwrap();
    let target = dir.join("missing").join(doc.title());
    let result = may_replace(UnsavedChoice::Save, || {
        doc.save_checked(target, None)
            .map(|()| true)
            .map_err(|e| e.to_string())
    });
    assert!(result.is_err());
    assert!(doc.dirty() && doc.path.is_none());
    assert_eq!(recovery.restore().unwrap().unwrap().text, doc.text);
    drop(recovery);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn preview_zoom_buttons_keep_the_reading_position_near_the_end() {
    for paused in [true, false] {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
        let text = ["Text"; 16].join("\n\n<!-- linje:pagebreak -->\n\n");
        editor
            .replace_document(&ctx, Document::from_markdown(&text))
            .unwrap();
        editor.tab.md_mut().scroll_sync.paused = paused;
        editor.tab.md_mut().view.zoom = toolbar::Zoom::Fixed(1.);
        accessible_frame(&mut editor, &ctx, vec![]);
        editor.tab.md_mut().scroll_sync.destination =
            Some(paper::PagePosition { page: 14, y: 250. });
        let page_top = |editor: &mut Editor| {
            accessible_frame(editor, &ctx, vec![])
                .nodes
                .into_iter()
                .find(|(_, node)| node.label() == Some("PDF page 15"))
                .expect("page 15 stays visible")
                .1
                .bounds()
                .unwrap()
                .y0
        };
        let before = page_top(&mut editor);
        let source = editor.tab.md().scroll_sync.source;
        click_tool(&mut editor, &ctx, "Zoom In");
        assert!(editor.tab.md().view.zoom.scale() > 1.);
        let zoomed = page_top(&mut editor);
        for _ in 0..8 {
            let top = page_top(&mut editor);
            assert!((top - zoomed).abs() < 1., "{zoomed} -> {top}");
        }
        click_tool(&mut editor, &ctx, "Zoom Out");
        assert!((page_top(&mut editor) - before).abs() < 1.);
        click_tool(&mut editor, &ctx, "Zoom to Fit");
        assert!(matches!(editor.tab.md().view.zoom, toolbar::Zoom::Fit(_)));
        let fitted = page_top(&mut editor);
        click_tool(&mut editor, &ctx, "Zoom In");
        click_tool(&mut editor, &ctx, "Zoom Out");
        assert!((page_top(&mut editor) - fitted).abs() < 1.);
        assert_eq!(editor.tab.md().scroll_sync.source, source);
    }
}

#[test]
fn preview_style_change_keeps_the_source_when_pagination_grows() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let text = "A paragraph for measuring the preview. ".repeat(4) + "\n\n";
    let source = text.chars().count() * 112;
    let mut doc = Document::from_markdown(&text.repeat(120));
    doc.settings.document_style = Some(document::DocumentStyle::Technical);
    editor.replace_document(&ctx, doc).unwrap();
    accessible_frame(&mut editor, &ctx, vec![]);
    editor
        .tab
        .md_mut()
        .scroll_sync
        .editor_moved(source, PreviewMovement::Align);
    accessible_frame(&mut editor, &ctx, vec![]);
    let pages = editor.tab.md().paper.page_count();
    editor.tab.md_mut().document.settings.document_style = Some(document::DocumentStyle::Literary);
    editor
        .tab
        .md_mut()
        .scroll_sync
        .layout_changed(page_layout::Change::Layout);
    editor.tab.md_mut().apply_layout(&editor.preferences);
    let target = editor
        .tab
        .md()
        .paper
        .position_for_source(source)
        .unwrap()
        .page;
    assert!(target >= pages);
    let label = format!("PDF page {}", target + 1);
    for _ in 0..8 {
        let tree = accessible_frame(&mut editor, &ctx, vec![]);
        assert!(
            tree.nodes
                .iter()
                .any(|(_, node)| node.label() == Some(&label))
        );
        assert_eq!(editor.tab.md().scroll_sync.source, Some(source));
    }
}

#[test]
fn only_command_wheel_zooms_and_both_directions_are_bounded() {
    let wheel = |delta: f32, command| egui::Event::MouseWheel {
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        unit: egui::MouseWheelUnit::Line,
        delta: egui::Vec2::new(0.0, delta),
        modifiers: egui::Modifiers {
            mac_cmd: command,
            command,
            ..Default::default()
        },
    };
    assert_eq!(wheel_zoom(&[wheel(1.0, false)], 1.0), 1.0);
    assert_eq!(wheel_zoom(&[wheel(1.0, true)], 1.0), ZOOM_STEP);
    assert_eq!(wheel_zoom(&[wheel(100.0, true)], 1.0), MAX_ZOOM);
    assert_eq!(wheel_zoom(&[wheel(-100.0, true)], 1.0), MIN_ZOOM);

    let ctx = egui::Context::default();
    let mut app = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.tab.md_mut().document = Document::from_markdown("# Zoom");
    app.tab.md_mut().source_revision += 1;
    app.tab.md_mut().layout_document(&app.preferences);
    let mut frame = |width, events| {
        ark_desktop::desktop::test_frame(
            &ctx,
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::Vec2::new(width, 660.),
                )),
                events,
                ..Default::default()
            },
            |root| app.workspace(root, true, true),
        );
        app.tab.md().view.zoom
    };
    let fit = frame(1100., vec![]);
    let pointer = egui::Event::PointerMoved(egui::pos2(810., 310.));
    let scale = frame(1100., vec![pointer, wheel(1., true)]);
    assert_eq!(scale, toolbar::Zoom::Fixed(fit.scale() * ZOOM_STEP));
    assert_eq!(frame(700., vec![]), scale);
    assert_eq!(frame(1450., vec![]), scale);
}

#[test]
fn eframe_uses_the_ark_icon_at_startup() {
    let expected = eframe::icon_data::from_png_bytes(APP_ICON).unwrap();
    for capturing in [false, true] {
        let options = desktop::native_options(APP_ICON, capturing).unwrap();
        assert_eq!(options.viewport.icon.as_deref(), Some(&expected));
    }
}

#[test]
#[ignore = "measure opening and editing a one MiB paragraph in release mode"]
fn long_paragraph_performance() {
    // Use a detached document so the editing check can never write to the input.
    let source = if let Some(path) = std::env::var_os("LINJE_BENCHMARK_FILE") {
        std::fs::read_to_string(path).unwrap()
    } else {
        let phrase = "A paragraph with many words but no hard line breaks. ";
        let mut text = phrase.repeat((1_usize << 20).div_ceil(phrase.len()));
        text.truncate(1 << 20);
        text
    };
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let doc = Document::from_markdown(&source);
    let original = doc.text.clone();
    let end = original.chars().count();
    let start = Instant::now();
    editor.replace_document(&ctx, doc).unwrap();
    let layout = start.elapsed();
    accessible_frame(&mut editor, &ctx, vec![]);
    let opened = start.elapsed();
    let pages = editor.tab.md().paper.page_count();
    assert_eq!(
        editor.tab.md().paper.position_for_source(end).unwrap().page,
        pages - 1
    );
    assert!(!editor.tab.md().document.dirty());
    editor.tab.md_mut().select_in_document(&ctx, end..end, true);
    accessible_frame(&mut editor, &ctx, vec![]);
    let start = Instant::now();
    accessible_frame(&mut editor, &ctx, vec![egui::Event::Text("x".into())]);
    let edit = start.elapsed();
    assert!(editor.tab.md().document.text.strip_suffix('x') == Some(original.as_str()));
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(false)]);
    assert!(editor.tab.md().document.text == original && !editor.tab.md().document.dirty());
    println!(
        "{end} chars, {pages} pages, layout {layout:?}, through first frame {opened:?}, edit {edit:?}"
    );
    editor.perform(&ctx, Action::Markdown).unwrap();
    editor.replace_document(&ctx, Document::default()).unwrap();
    let doc = Document::from_markdown(&source);
    let start = Instant::now();
    editor.replace_document(&ctx, doc).unwrap();
    accessible_frame(&mut editor, &ctx, vec![]);
    println!("Source through first frame {:?}", start.elapsed());
    assert!(editor.tab.md().next_layout.is_some());
}

#[cfg(target_os = "macos")]
fn footprint() -> u64 {
    // macOS sys/resource.h, rusage_info_v0. Only the physical footprint
    // is needed, but the kernel writes the entire structure.
    #[repr(C)]
    #[derive(Default)]
    struct Usage {
        uuid: [u8; 16],
        counters: [u64; 7],
        physical_footprint: u64,
        timestamps: [u64; 2],
    }
    unsafe extern "C" {
        fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut Usage) -> i32;
    }
    let mut info = Usage::default();
    // SAFETY: flavor 0 writes a single rusage_info_v0 for this process.
    let status = unsafe { proc_pid_rusage(std::process::id() as i32, 0, &mut info) };
    assert_eq!(status, 0);
    info.physical_footprint
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "measure macOS memory growth in an isolated release test process"]
fn long_paragraph_memory() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let phrase = "a long paragraph ";
    let source = phrase.repeat((1 << 20) / phrase.len());
    let frame = |editor: &mut Editor, events| {
        accessible_frame(editor, &ctx, events);
        accessible_frame(editor, &ctx, vec![]);
    };
    let mut warm = 0;
    const SWITCHES: usize = 100;
    for cycle in 1..=SWITCHES {
        editor
            .replace_document(&ctx, Document::from_markdown(&source))
            .unwrap();
        frame(&mut editor, vec![]);
        editor.replace_document(&ctx, Document::default()).unwrap();
        frame(&mut editor, vec![]);
        if cycle == 5 {
            warm = footprint();
        }
    }
    let blank = footprint();
    editor
        .replace_document(&ctx, Document::from_markdown(&source))
        .unwrap();
    editor.tab.md_mut().split = false;
    // An open search rebuilds its UTF-16 index after every edit on macOS.
    editor.tab.md_mut().find.open = true;
    editor.tab.md_mut().find.query = "missing".into();
    ctx.memory_mut(|m| m.request_focus(Editor::text_id()));
    frame(&mut editor, vec![]);
    let mut typing = 0;
    for i in 1..=15 {
        frame(&mut editor, vec![egui::Event::Text("x".into())]);
        assert_eq!(editor.tab.md().document.text.len(), source.len() + i);
        if i == 5 {
            typing = footprint();
        }
    }
    let edited = footprint();
    println!(
        "footprint bytes: blank after 5 and {SWITCHES} switches {warm} -> {blank}, typing after 5 and 15 edits {typing} -> {edited}"
    );
    // Allow allocator and rendering fluctuations. Previously ten additional
    // edits alone grew the footprint by about 640 MiB.
    const MARGIN: u64 = 128 * 1024 * 1024;
    assert!(blank <= warm + MARGIN);
    assert!(edited <= typing + MARGIN);
}

#[test]
fn save_as_checks_the_selected_revision_and_keeps_a_recoverable_editor_on_failure() {
    use std::fs;
    let root = std::env::temp_dir().join(format!("Linje Writer lagring ø {}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let original = root.join("Første utkast.md");
    let other = root.join("Årsrapport ø.md");
    fs::write(&original, "original").unwrap();
    fs::write(&other, "before").unwrap();
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.tab.md_mut().autosave = Autosave::open(Some(&root), Recovery::restore).0;
    app.preferences.auto_save = false;
    app.open(&ctx, original.clone()).unwrap();
    accessible_frame(&mut app, &ctx, vec![]);
    accessible_frame(&mut app, &ctx, vec![egui::Event::Text("Æ".into())]);
    let edits = app.tab.md().document.text.clone();
    assert!(app.tab.md().document.dirty());
    app.finish_dialog(&ctx, Reply::Save(Ok(None)), Some(Replacement::Close))
        .unwrap();
    assert!(!app.window.closing && app.tab.md().document.dirty());

    let target = SaveTarget::inspect(other.clone()).unwrap();
    fs::write(&other, "edited").unwrap();
    let error = app
        .finish_dialog(
            &ctx,
            Reply::Save(Ok(Some(target))),
            Some(Replacement::Close),
        )
        .unwrap_err();
    assert!(error.contains("local recovery draft"), "{error}");
    assert!(!app.window.closing && app.tab.md().document.dirty());
    assert!(app.tab.md().document.is_original(&original));
    assert_eq!(fs::read_to_string(&other).unwrap(), "edited");
    assert_eq!(fs::read_to_string(&original).unwrap(), "original");
    drop(app);
    let (autosave, restored) = Autosave::open(Some(&root), Recovery::restore);
    let mut app = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.tab.md_mut().autosave = autosave;
    app.tab.md_mut().document = restored.unwrap().unwrap();
    assert_eq!(app.tab.md().document.text, edits);
    assert!(!app.tab.md().autosave.eligible(&app.tab.md().document));

    let target = SaveTarget::inspect(other.clone()).unwrap();
    app.finish_dialog(&ctx, Reply::Save(Ok(Some(target))), None)
        .unwrap();
    assert!(app.tab.md().document.is_original(&other));
    assert!(
        !app.tab.md().document.dirty() && app.tab.md().autosave.eligible(&app.tab.md().document)
    );
    assert_eq!(Document::load(other.clone()).unwrap().text, edits);

    // After replacing another file, Save must keep editing that file.
    app.tab.md_mut().document.text.push_str(" – ny versjon");
    assert!(app.save(&ctx).unwrap());
    assert_eq!(
        Document::load(other).unwrap().text,
        app.tab.md().document.text
    );
    assert_eq!(fs::read_to_string(&original).unwrap(), "original");
    assert!(!root.join("Recovery/draft.json").exists());
    drop(app);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn conflict_reply_can_only_finish_a_pending_switch_after_a_checked_save() {
    use std::fs;
    let root = std::env::temp_dir().join(format!("Linje Writer endret {}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let original = root.join("Original.md");
    fs::write(&original, "initial").unwrap();
    let ctx = egui::Context::default();
    let mut app = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.open(&ctx, original.clone()).unwrap();
    app.tab.md_mut().document.text = "local".into();
    fs::write(&original, "another edit").unwrap();
    let stale = file_io::revision(&original).unwrap();
    fs::write(&original, "latest").unwrap();
    let mut answer = |choice| {
        app.finish_dialog(
            &ctx,
            Reply::Conflict(Ok(choice)),
            Some(Replacement::Open(WriterWindow::New)),
        )
    };
    answer(ExternalChoice::Cancel).unwrap();
    let error = answer(ExternalChoice::Overwrite(stale)).unwrap_err();
    assert!(!error.contains("local recovery draft"));
    assert_eq!(fs::read_to_string(&original).unwrap(), "latest");
    assert_eq!(app.tab.md().document.text, "local");
    let current = file_io::revision(&original).unwrap();
    app.finish_dialog(
        &ctx,
        Reply::Conflict(Ok(ExternalChoice::Overwrite(current))),
        Some(Replacement::Open(WriterWindow::New)),
    )
    .unwrap();
    assert_eq!(fs::read_to_string(&original).unwrap(), "local");
    assert!(app.tab.md().document.path.is_none() && app.tab.md().document.text.is_empty());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn folio_insertion_reveals_preview_and_is_one_undo_step() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let mut doc = Document::from_markdown("<!-- linje:title 1 -->\n\n# Kapittel");
    doc.settings.title_mut(1).title = "Tidligere tittel".into();
    editor.replace_document(&ctx, doc).unwrap();
    editor.tab.md_mut().split = false;
    editor.page_layout_open = false;
    editor.tab.md_mut().scroll_sync.paused = true;
    accessible_frame(&mut editor, &ctx, vec![]);
    let path = std::env::temp_dir().join(format!("Linje Writer Åpen {}.pdf", std::process::id()));
    let source = Document::from_markdown("# Ny forside");
    let blocks = markdown::parse(&source.text, None);
    let bytes = Paper::compose(&source, &blocks, "Today", None, None)
        .pdf()
        .unwrap();
    file_io::write_checked(&path, &bytes, None).unwrap();
    let link =
        document::PdfCover::select(&path, None, &editor.tab.md().document.settings.layout).unwrap();
    let mut page = editor.tab.md().document.settings.title(1).clone();
    page.pdf = Some(link.clone());
    page.enabled = true;
    let mut change = element_editor::Editor::open(
        markdown::Element::TitlePage,
        None,
        &editor.tab.md().document,
        &editor.tab.md().blocks,
        0,
        editor.tab.md().editor_content.targets.first(),
    )
    .unwrap()
    .finish(&editor.tab.md().document.text)
    .unwrap();
    change.title = Some((1, page));
    editor.apply_element(&ctx, change);
    assert!(editor.tab.md().split && !editor.page_layout_open);
    assert!(matches!(
        editor.tab.md().scroll_sync.preview_movement,
        Some(PreviewMovement::TitlePage(1))
    ));
    assert_eq!(editor.tab.md().paper.page_count(), 2);
    editor.tab.md().paper.check_cover().unwrap();
    accessible_frame(&mut editor, &ctx, vec![]);
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(false)]);
    assert!(editor.tab.md().document.settings.title(1).pdf.is_none());
    assert_eq!(
        editor.tab.md().document.settings.title(1).title,
        "Tidligere tittel"
    );
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(true)]);
    assert_eq!(
        editor.tab.md().document.settings.title(1).pdf.as_ref(),
        Some(&link)
    );
    std::fs::remove_file(path).unwrap();
}

#[test]
fn warning_list_selects_the_requested_unicode_marker() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let source = "Blåbær 🫐 [^first]\n\nNeste [^second]";
    editor
        .replace_document(
            &ctx,
            Document::from_template(Default::default(), source.into()),
        )
        .unwrap();
    editor.tab.md_mut().layout_document(&editor.preferences);
    editor.tab.md_mut().preview_only = true;
    click_tool(&mut editor, &ctx, "2 warnings");
    assert!(editor.tab.md().warnings.open);
    click_tool(&mut editor, &ctx, "Missing footnote · [^second]");
    assert!(editor.tab.md().warnings.open);
    assert!(!editor.tab.md().preview_only);
    let selection = TextEditState::load(&ctx, Editor::text_id())
        .unwrap()
        .cursor
        .char_range()
        .unwrap();
    let start = selection.primary.index.0.min(selection.secondary.index.0);
    let len = selection
        .primary
        .index
        .0
        .abs_diff(selection.secondary.index.0);
    assert_eq!(
        source.chars().skip(start).take(len).collect::<String>(),
        "[^second]"
    );
    assert_eq!(editor.tab.md().document.text, source);
    click_tool(&mut editor, &ctx, "Line 1 · Missing footnote · [^first]");
    let selection = TextEditState::load(&ctx, Editor::text_id())
        .unwrap()
        .cursor
        .char_range()
        .unwrap();
    assert_eq!(
        selection.as_sorted_char_range().start.0,
        "Blåbær 🫐 ".chars().count()
    );
    assert!(editor.tab.md().warnings.open);
    editor.tab.md_mut().document.text = "Rettet".into();
    editor
        .tab
        .md_mut()
        .document_changed(true, editor.preferences.auto_save);
    assert!(
        !editor
            .tab
            .md()
            .warnings_current(editor.page_layout_open, editor.preferences.outline)
    );
    editor.tab.md_mut().layout_document(&editor.preferences);
    assert!(
        editor
            .tab
            .md()
            .warnings_current(editor.page_layout_open, editor.preferences.outline)
            && editor.tab.md().issues.is_empty()
    );
    click_tool(&mut editor, &ctx, "Close");
    assert!(!editor.tab.md().warnings.open);
}

#[test]
fn note_insertion_and_conversion_share_the_document_history() {
    use document::NotePlacement;
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let source = "Øvelse i noter.";
    editor
        .replace_document(
            &ctx,
            Document::from_template(Default::default(), source.into()),
        )
        .unwrap();
    let frame = |editor: &mut Editor, events| accessible_frame(editor, &ctx, events);
    editor.tab.md_mut().select_in_document(&ctx, 6..6, true);
    frame(&mut editor, vec![]);
    editor.insert_markdown(&ctx, toolbar::InsertAction::Note(NotePlacement::Document));
    frame(&mut editor, vec![]);
    editor.tab.md_mut().layout_document(&editor.preferences);
    assert!(
        editor.tab.md().note_at(Editor::caret(&ctx)).is_some(),
        "new empty note"
    );
    let inserted = editor.tab.md().document.text.clone();
    assert_eq!(inserted, "Øvelse[^n1] i noter.\n\n[^n1]: ");
    frame(
        &mut editor,
        vec![egui::Event::Text("Les også **å**.".into())],
    );
    editor.tab.md_mut().layout_document(&editor.preferences);
    let (note, at_definition) = editor.tab.md().note_at(7).unwrap();
    assert!(!at_definition);
    let key = note.id.clone();
    assert_eq!(note.preview, "Les også å.");
    assert_eq!(
        editor.tab.md().document.settings.notes.placement_for(&key),
        NotePlacement::Document
    );
    assert!(
        editor
            .tab
            .md()
            .note_at(editor.tab.md().document.text.chars().count())
            .unwrap()
            .1
    );
    let text = editor.tab.md().document.text.clone();
    editor
        .tab
        .md_mut()
        .document
        .settings
        .notes
        .set_placement(&key, NotePlacement::Page);
    editor
        .tab
        .md_mut()
        .document_changed(false, editor.preferences.auto_save);
    editor.tab.md_mut().layout_document(&editor.preferences);
    assert_eq!(editor.tab.md().document.text, text);
    frame(&mut editor, vec![history_shortcut(false)]);
    assert_eq!(
        editor.tab.md().document.settings.notes.placement_for(&key),
        NotePlacement::Document
    );
    frame(&mut editor, vec![history_shortcut(false)]);
    assert_eq!(editor.tab.md().document.text, inserted);
    frame(&mut editor, vec![history_shortcut(false)]);
    assert_eq!(editor.tab.md().document.text, source);
    assert!(editor.tab.md().document.settings.notes.overrides.is_empty());
    frame(&mut editor, vec![history_shortcut(true)]);
    assert_eq!(editor.tab.md().document.text, inserted);
    assert_eq!(
        editor.tab.md().document.settings.notes.placement_for(&key),
        NotePlacement::Document
    );
}

#[test]
fn replace_advances_past_inserted_unicode_then_wraps_and_can_delete() {
    let ctx = egui::Context::default();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    editor
        .replace_document(&ctx, Document::from_markdown("ø ø ø"))
        .unwrap();
    editor.tab.md_mut().find.query = "ø".into();
    editor.tab.md_mut().find.replacement = "🦀ø".into();
    let tab = editor.tab.md_mut();
    tab.find.refresh(&tab.document.text, tab.source_revision);
    editor.tab.md_mut().find.current = Some(1);
    editor
        .tab
        .md_mut()
        .replace_hit(&ctx, false, &editor.preferences);
    assert_eq!(editor.tab.md().find.current, Some(2));
    editor.tab.md_mut().find.replacement.clear();
    editor
        .tab
        .md_mut()
        .replace_hit(&ctx, false, &editor.preferences);
    assert_eq!(editor.tab.md().document.text, "ø 🦀ø ");
    assert_eq!(editor.tab.md().find.current, Some(0));
    editor
        .tab
        .md_mut()
        .replace_hit(&ctx, true, &editor.preferences);
    assert!(editor.tab.md().find.matches.is_empty());
}

#[test]
fn typing_heading_markers_does_not_move_the_editor() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    editor.tab.md_mut().select_in_document(&ctx, 0..0, true);
    let top = || ctx.read_response(Editor::text_id()).unwrap().rect.top();
    accessible_frame(&mut editor, &ctx, vec![]);
    accessible_frame(&mut editor, &ctx, vec![]);
    let initial = top();
    for input in ["#", "#", " Test"] {
        accessible_frame(&mut editor, &ctx, vec![egui::Event::Text(input.into())]);
        accessible_frame(&mut editor, &ctx, vec![]);
        assert_eq!(top(), initial);
    }
    accessible_frame(
        &mut editor,
        &ctx,
        vec![egui::Event::Key {
            key: Key::F2,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
    );
    assert_eq!(top(), initial);
    assert_eq!(editor.tab.md().document.text, "## Test");
}

#[test]
fn tabs_restore_each_documents_cursor_history_and_zoom() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let frame = |app: &mut Editor, events| accessible_frame(app, &ctx, events);
    frame(&mut app, vec![]);
    assert!(!app.tab_menu().visible);
    app.preferences.open_in_tabs = true;
    frame(&mut app, vec![egui::Event::Paste("A ø".into())]);
    app.tab.md_mut().view.zoom = toolbar::Zoom::Fixed(1.25);
    app.tab.md_mut().navigator.mode = navigator::Mode::Notes;
    app.perform(&ctx, Action::NewTab).unwrap();
    assert_eq!(app.tab.md().navigator.mode, navigator::Mode::Headings);
    assert!(app.tab_menu().visible && app.preferences.open_in_tabs);
    frame(&mut app, vec![]);
    frame(&mut app, vec![egui::Event::Paste("B".into())]);
    app.perform(&ctx, Action::PreviousTab).unwrap();
    frame(&mut app, vec![]);
    assert_eq!(Editor::caret(&ctx), 3);
    assert_eq!(app.tab.md().navigator.mode, navigator::Mode::Notes);
    assert_eq!(app.tab.md().view.zoom, toolbar::Zoom::Fixed(1.25));
    frame(&mut app, vec![history_shortcut(false)]);
    assert_eq!(app.tab.md().document.text, "");
    app.perform(&ctx, Action::TabBar).unwrap();
    assert!(!app.tab_menu().visible);
    app.perform(&ctx, Action::NextTab).unwrap();
    assert_eq!(app.tab.md().document.text, "B");
    app.apply_choice(&ctx, Replacement::CloseTab, UnsavedChoice::Cancel)
        .unwrap();
    assert_eq!(app.tabs.others.len(), 1);
    app.apply_choice(&ctx, Replacement::CloseTab, UnsavedChoice::Discard)
        .unwrap();
    frame(&mut app, vec![history_shortcut(true)]);
    assert_eq!(app.tab.md().document.text, "A ø");
    assert!(app.tabs.others.is_empty() && !app.window.closing);
}

#[test]
fn tabs_open_external_documents_once_and_protect_background_edits() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let root = std::env::temp_dir().join(format!("Linje Writer faner ø {}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let a = root.join("Å én.md");
    let b = root.join("B.md");
    std::fs::write(&a, "A").unwrap();
    std::fs::write(&b, "B").unwrap();
    let mut app = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.preferences_path = Some(root.join("Settings.json"));
    app.tab.md_mut().autosave = Autosave::open(Some(&root), Recovery::restore).0;
    let old = app.preferences.clone();
    app.preferences.auto_save = false;
    app.preferences.open_in_tabs = true;
    app.apply_preferences(&ctx, old);
    assert!(app.tab_menu().visible);
    assert!(
        preferences::load::<Preferences>(&root)
            .unwrap()
            .open_in_tabs
    );
    app.open_window = |_| panic!("Unexpected window");
    app.open(&ctx, a.clone()).unwrap();
    assert!(app.tabs.others.is_empty());
    app.tab.md_mut().document.text.push('1');
    app.tab
        .md_mut()
        .document_changed(true, app.preferences.auto_save);
    app.perform(&ctx, Action::TabBar).unwrap();
    assert!(!app.tab_menu().visible);
    app.open(&ctx, b.clone()).unwrap();
    assert!(!app.tab_menu().visible);
    app.tab.md_mut().document.text.push('2');
    app.tab
        .md_mut()
        .document_changed(true, app.preferences.auto_save);
    assert!(
        app.save_to(a.clone(), file_io::destination(&a).unwrap())
            .is_err()
    );
    app.open(&ctx, a.clone()).unwrap();
    assert_eq!(app.tab.md().document.text, "A1");
    assert_eq!(app.tabs.others.len(), 1);
    assert!(app.open(&ctx, root.join("Missing.md")).is_err());
    assert_eq!(app.tab.md().document.text, "A1");
    assert_eq!(std::fs::read_to_string(&a).unwrap(), "A");
    assert_eq!(std::fs::read_to_string(&b).unwrap(), "B");
    drop(app);
    let (first, doc) = Autosave::open(Some(&root), Recovery::restore);
    let mut tabs = Tabs::default();
    tabs.restore_remaining(Some(&root), &Preferences::default());
    let mut drafts = vec![doc.unwrap().unwrap().text];
    drafts.extend(tabs.others.iter().map(|t| t.md().document.text.clone()));
    drafts.sort();
    assert_eq!(drafts, ["A1", "B2"]);
    drop((first, tabs));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn tabs_off_external_open_reuses_blank_then_requests_a_separate_window() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let root = std::env::temp_dir().join(format!("Linje Writer vindu ø {}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let a = root.join("Første.md");
    let b = root.join("Andre.md");
    std::fs::write(&a, "Først").unwrap();
    std::fs::write(&b, "Andre").unwrap();
    let mut app = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.open_window = |_| panic!("Unexpected window");
    app.open(&ctx, a.clone()).unwrap();
    app.tab.md_mut().document.text.push('!');
    app.tab
        .md_mut()
        .document_changed(true, app.preferences.auto_save);
    app.open(&ctx, a.clone()).unwrap();
    app.open_window = |request| {
        let WriterWindow::File(p) = request else {
            panic!()
        };
        assert_eq!(p.file_name().unwrap(), "Andre.md");
        Err(std::io::Error::other("Launch failed"))
    };
    app.perform(&ctx, Action::TabBar).unwrap();
    app.perform(&ctx, Action::NewTab).unwrap();
    assert!(!app.tab_menu().visible && app.tabs.others.is_empty());
    let err = app.open(&ctx, b.clone()).unwrap_err();
    assert_eq!(err, "Launch failed");
    assert_eq!(
        app.finish_dialog(&ctx, Reply::Open(Some(b)), None)
            .unwrap_err(),
        err
    );
    assert!(app.tabs.others.is_empty() && !app.window.pending());
    assert_eq!(app.tab.md().document.text, "Først!");
    app.preferences.open_in_tabs = true;
    app.perform(&ctx, Action::NewTab).unwrap();
    app.tab.md_mut().document.text = "Hold meg åpen".into();
    app.tab
        .md_mut()
        .document_changed(true, app.preferences.auto_save);
    assert!(
        app.finish_dialog(
            &ctx,
            Reply::Save(SaveTarget::inspect(root.join("missing/test.md")).map(Some)),
            Some(Replacement::CloseTab)
        )
        .is_err()
    );
    assert_eq!(app.tabs.others.len(), 1);
    assert!(app.tab.md().document.dirty());
    app.apply_choice(&ctx, Replacement::Close, UnsavedChoice::Cancel)
        .unwrap();
    assert!(!app.window.closing);
    std::thread::sleep(Duration::from_millis(1550));
    accessible_frame(&mut app, &ctx, vec![]);
    assert_eq!(std::fs::read_to_string(a).unwrap(), "Først!");
    assert_eq!(app.tab.md().document.text, "Hold meg åpen");
    assert!(!app.tabs.others[0].md().document.dirty());
    drop(app);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn tabs_keep_display_order_when_switching_across_multiple_documents() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.preferences.open_in_tabs = true;
    for _ in 0..5 {
        app.perform(&ctx, Action::NewTab).unwrap();
    }
    for i in [0, 4, 1, 5, 2, 3] {
        app.select_tab(&ctx, i);
        assert_eq!(app.tab.serial(), i as u64);
        accessible_frame(&mut app, &ctx, vec![]);
    }
    app.perform(&ctx, Action::CloseTab).unwrap();
    assert_eq!(app.tab.serial(), 4);
    app.perform(&ctx, Action::PreviousTab).unwrap();
    assert_eq!(app.tab.serial(), 2);
    app.click_tab(&ctx, 0, true);
    app.click_tab(&ctx, 3, true);
    assert_eq!(app.tab.serial(), 2);
    assert_eq!(app.tabs.others.len(), 2);
    app.perform(&ctx, Action::PreviousTab).unwrap();
    assert_eq!(app.tab.serial(), 1);
}

#[test]
fn docx_dialog_preserves_draft_and_refuses_changed_destination() {
    use std::fs;
    let root = std::env::temp_dir().join(format!("Linje Writer Word ø {}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let ctx = egui::Context::default();
    let mut app = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.tab.md_mut().document.text = "Unsaved changes".into();
    let file = root.join("Første utkast.docx");
    let package = docx::export(&app.tab.md().document, None, &Default::default()).unwrap();
    app.finish_dialog(&ctx, Reply::Word(Ok(None), package.clone()), None)
        .unwrap();
    assert!(!file.exists());
    let target = SaveTarget::inspect(file.clone()).unwrap();
    fs::write(&file, "Someone else").unwrap();
    assert!(
        app.finish_dialog(&ctx, Reply::Word(Ok(Some(target)), package.clone()), None)
            .is_err()
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), "Someone else");
    let target = SaveTarget::inspect(file.clone()).unwrap();
    app.finish_dialog(&ctx, Reply::Word(Ok(Some(target)), package.clone()), None)
        .unwrap();
    assert_eq!(fs::read(&file).unwrap(), package.bytes);
    assert!(app.tab.md().document.dirty() && app.tab.md().document.path.is_none());
    assert_eq!(app.tab.md().document.text, "Unsaved changes");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn docx_protects_image_aliases_and_discovers_images_in_table_cells() {
    use std::fs;
    let source = "| Navn | Foto |\n| --- | --- |\n| Sjø | ![Øy](https://example.org/island.png) |";
    let parsed = ParsedDocument::new(markdown::parse_shared(source, None), source);
    assert_eq!(parsed.remote_urls, ["https://example.org/island.png"]);
    let root = std::env::temp_dir().join(format!("Linje Writer Word alias {}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let ctx = egui::Context::default();
    let mut app = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let photo = root.join("photo.png");
    fs::write(&photo, APP_ICON).unwrap();
    let alias = root.join("Other.docx");
    fs::hard_link(&photo, &alias).unwrap();
    let source = root.join("Doc.md");
    fs::write(&source, "![Test](photo.png)").unwrap();
    app.tab.md_mut().document = Document::load(source).unwrap();
    let package = docx::export(&app.tab.md().document, None, &Default::default()).unwrap();
    let target = SaveTarget::inspect(alias.clone()).unwrap();
    assert!(
        app.finish_dialog(&ctx, Reply::Word(Ok(Some(target)), package), None)
            .is_err()
    );
    assert_eq!(fs::read(&alias).unwrap(), APP_ICON);
    fs::remove_dir_all(root).unwrap();
}

#[test]
#[ignore = "measure main-thread layout after parsing and continuous zoom in release mode"]
fn preview_performance() {
    use std::fmt::Write;
    let mut text = String::new();
    for i in 0..1000 {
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
    accessible_frame(&mut editor, &ctx, vec![]);
    let mut layout = Vec::new();
    let mut paint = Vec::new();
    let mut zoom = Vec::new();
    for _ in 0..7 {
        editor.tab.md_mut().document.text.insert(0, 'ø');
        editor
            .tab
            .md_mut()
            .document_changed(true, editor.preferences.auto_save);
        editor.tab.md_mut().parse_document(true);
        let start = Instant::now();
        editor.tab.md_mut().apply_layout(&editor.preferences);
        layout.push(start.elapsed());
        let start = Instant::now();
        accessible_frame(&mut editor, &ctx, vec![]);
        paint.push(start.elapsed());
    }
    for i in 0..14 {
        editor.tab.md_mut().view.zoom = toolbar::Zoom::Fixed(0.8 + i as f32 * 0.12);
        let start = Instant::now();
        accessible_frame(&mut editor, &ctx, vec![]);
        zoom.push(start.elapsed());
    }
    for (step, mut samples) in [("layout", layout), ("first paint", paint), ("zoom", zoom)] {
        samples.sort();
        println!(
            "{step}, {} pages, median {:?}, max {:?}",
            editor.tab.md().paper.page_count(),
            samples[samples.len() / 2],
            samples.last().unwrap()
        );
    }
}

#[test]
fn note_pencil_renames_references_and_placement_in_one_undo() {
    use document::NotePlacement;
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let source = r"Å[^n1] og [^n2].

# Øy[^N1]

| A | B |
|---|---|
| Ø[^n1] | 2 |

`[^n1]` og \[^n1] og \\[^n1] og \\\[^n1]

```
[^n1]
```

[^N1]: Første **note**.

[^n2]: Andre.";
    let mut doc = Document::from_markdown(source);
    doc.settings
        .notes
        .set_placement("n1", NotePlacement::Document);
    doc.settings
        .notes
        .set_placement("n2", NotePlacement::Chapter);
    editor.replace_document(&ctx, doc).unwrap();
    editor.show_page_layout(&ctx, false);
    let click = |editor: &mut Editor, name| click_tool(editor, &ctx, name);
    editor.tab.md_mut().select_in_document(&ctx, 3..3, true);
    click(&mut editor, "Edit Note");
    accessible_frame(&mut editor, &ctx, vec![]);
    accessible_frame(&mut editor, &ctx, vec![egui::Event::Text("N2".into())]);
    click(&mut editor, "Update");
    assert!(editor.tool_editor.is_some(), "reserved label");
    click(&mut editor, "Use default for all notes");
    click(&mut editor, "Cancel");
    assert_eq!(editor.tab.md().document.text, source);
    assert_eq!(editor.tab.md().document.settings.notes.overrides.len(), 2);
    let at = source[..source.find("Første").unwrap()].chars().count() + 2;
    editor.tab.md_mut().select_in_document(&ctx, at..at, true);
    click(&mut editor, "Edit Note");
    accessible_frame(&mut editor, &ctx, vec![]);
    accessible_frame(&mut editor, &ctx, vec![egui::Event::Text("Kilde-Ø".into())]);
    click(&mut editor, "Update");
    assert!(editor.tool_editor.is_none() && !editor.page_layout_open);
    let expected = source
        .replace("[^N1]", "[^Kilde-Ø]")
        .replace(r"og \\[^n1]", r"og \\[^Kilde-Ø]")
        .replacen("[^n1]", "[^Kilde-Ø]", 2);
    assert_eq!(editor.tab.md().document.text, expected);
    editor.tab.md_mut().layout_document(&editor.preferences);
    let (note, definition) = editor.tab.md().note_at(Editor::caret(&ctx)).unwrap();
    assert!(definition);
    assert_eq!(note.id, "kilde-ø");
    assert_eq!(note.references.len(), 4);
    let saved = Document::from_markdown(&editor.tab.md().document.current_source().unwrap());
    assert_eq!(saved.text, expected);
    assert_eq!(
        saved.settings.notes.placement_for("kilde-ø"),
        NotePlacement::Document
    );
    assert_eq!(
        saved.settings.notes.placement_for("n2"),
        NotePlacement::Chapter
    );
    assert!(!saved.settings.notes.overrides.contains_key("n1"));
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(false)]);
    assert_eq!(editor.tab.md().document.text, source);
    assert_eq!(
        editor.tab.md().document.settings.notes.placement_for("n1"),
        NotePlacement::Document
    );
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(true)]);
    assert_eq!(editor.tab.md().document.text, expected);
    assert_eq!(
        editor.tab.md().document.settings.notes,
        saved.settings.notes
    );
}

#[test]
fn math_button_inserts_reopens_cancels_and_updates_in_one_undo() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let source = "Året er ";
    editor
        .replace_document(&ctx, Document::from_markdown(source))
        .unwrap();
    let at = source.chars().count();
    editor.tab.md_mut().select_in_document(&ctx, at..at, true);
    let click = |editor: &mut Editor, label: &str| click_tool(editor, &ctx, label);
    click(&mut editor, "Insert a formula");
    click(&mut editor, "Root");
    accessible_frame(&mut editor, &ctx, vec![egui::Event::Text("25".into())]);
    assert_eq!(editor.tab.md().document.text, source);
    click(&mut editor, "Insert Formula");
    let inserted = r"Året er $\sqrt{25}$";
    assert_eq!(editor.tab.md().document.text, inserted);
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(false)]);
    assert_eq!(editor.tab.md().document.text, source);
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(true)]);
    assert_eq!(editor.tab.md().document.text, inserted);
    editor.tab.md_mut().layout_document(&editor.preferences);
    for apply in [false, true] {
        editor
            .tab
            .md_mut()
            .select_in_document(&ctx, at + 3..at + 3, true);
        click(&mut editor, "Edit Formula");
        accessible_frame(&mut editor, &ctx, vec![]);
        accessible_frame(&mut editor, &ctx, vec![egui::Event::Text("1".into())]);
        click(&mut editor, if apply { "Update Formula" } else { "Cancel" });
        assert_eq!(
            editor.tab.md().document.text,
            if apply {
                r"Året er $\sqrt{125}$"
            } else {
                inserted
            }
        );
    }
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(false)]);
    assert_eq!(editor.tab.md().document.text, inserted);
}

#[test]
fn math_placement_can_be_changed_again_immediately_and_undone() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let source = r"Før $\frac{x}{3}$ etter.";
    editor
        .replace_document(&ctx, Document::from_markdown(source))
        .unwrap();
    editor.tab.md_mut().select_in_document(&ctx, 7..7, true);
    let click = |editor: &mut Editor, label: &str| click_tool(editor, &ctx, label);
    click(&mut editor, "Edit Formula");
    click(&mut editor, "Own line");
    click(&mut editor, "Cancel");
    assert_eq!(editor.tab.md().document.text, source);
    click(&mut editor, "Edit Formula");
    click(&mut editor, "Own line");
    click(&mut editor, "Update Formula");
    let display = "Før \n$$\n\\frac{x}{3}\n$$\n etter.";
    assert_eq!(editor.tab.md().document.text, display);
    editor.tab.md_mut().layout_document(&editor.preferences);
    click(&mut editor, "Edit Formula");
    click(&mut editor, "Source");
    click(&mut editor, "Inline");
    click(&mut editor, "Update Formula");
    assert_eq!(editor.tab.md().document.text, source);
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(false)]);
    assert_eq!(editor.tab.md().document.text, display);
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(false)]);
    assert_eq!(editor.tab.md().document.text, source);
}

#[test]
fn create_chart_from_table_keeps_the_editor_draft_and_document_undo_separate() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let source = "Måned | Besøk\n--- | ---\nJan | 3\nFeb | 4";
    editor
        .replace_document(&ctx, Document::from_markdown(source))
        .unwrap();
    editor.tab.md_mut().select_in_document(&ctx, 3..3, true);
    let click = |editor: &mut Editor, label: &str| click_tool(editor, &ctx, label);
    click(&mut editor, "Create chart from table");
    click(&mut editor, "Line");
    click(&mut editor, "Insert Diagram");
    assert!(editor.tab.md().document.text.starts_with(source));
    assert!(
        editor
            .tab
            .md()
            .document
            .text
            .contains("line \"Besøk\" [3, 4]")
    );
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(false)]);
    assert_eq!(editor.tab.md().document.text, source);

    editor.tab.md_mut().layout_document(&editor.preferences);
    editor.tab.md_mut().select_in_document(&ctx, 3..3, true);
    click(&mut editor, "Edit Table");
    accessible_frame(
        &mut editor,
        &ctx,
        vec![egui::Event::Paste("Måned\tSalg\nMar\t6\nApr\t8".into())],
    );
    click(&mut editor, "Create chart from table");
    click(&mut editor, "Cancel");
    assert!(matches!(
        editor.tool_editor,
        Some(element_editor::Editor::Table(_, None))
    ));
    assert_eq!(editor.tab.md().document.text, source);
    click(&mut editor, "Create chart from table");
    click(&mut editor, "Insert Diagram");
    let inserted = editor.tab.md().document.text.clone();
    assert!(inserted.contains("bar \"Salg\" [6, 8]"), "{inserted}");
    assert!(!inserted.contains("Besøk"));
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(false)]);
    assert_eq!(editor.tab.md().document.text, source);
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(true)]);
    assert_eq!(editor.tab.md().document.text, inserted);
}

#[test]
fn diagram_button_keeps_cancel_and_both_document_undo_boundaries() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let source = "Økonomi\n\n";
    editor
        .replace_document(&ctx, Document::from_markdown(source))
        .unwrap();
    let at = source.chars().count();
    editor.tab.md_mut().select_in_document(&ctx, at..at, true);
    let click = |editor: &mut Editor, label: &str| click_tool(editor, &ctx, label);
    click(&mut editor, "Insert a diagram");
    click(&mut editor, "Pie chart");
    click(&mut editor, "+ Slice");
    accessible_frame(&mut editor, &ctx, vec![egui::Event::Text("Salg".into())]);
    assert_eq!(editor.tab.md().document.text, source);
    click(&mut editor, "Insert Diagram");
    let inserted = editor.tab.md().document.text.clone();
    assert!(
        inserted.contains("pie showData") && inserted.contains("\"Salg\": 1"),
        "{inserted}"
    );
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(false)]);
    assert_eq!(editor.tab.md().document.text, source);
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(true)]);
    editor.tab.md_mut().layout_document(&editor.preferences);
    for update in [false, true] {
        editor
            .tab
            .md_mut()
            .select_in_document(&ctx, at + 14..at + 14, true);
        click(&mut editor, "Edit Diagram");
        click(&mut editor, "Show values");
        click(
            &mut editor,
            if update { "Update Diagram" } else { "Cancel" },
        );
        assert_eq!(
            editor.tab.md().document.text,
            if update {
                inserted.replace("pie showData", "pie")
            } else {
                inserted.clone()
            }
        );
    }
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(false)]);
    assert_eq!(editor.tab.md().document.text, inserted);
}

#[test]
fn portable_markdown_exports_the_unsaved_copy_and_protects_sources() {
    use std::fs;
    let root = std::env::temp_dir().join(format!("Linje Markdown ø {}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let ctx = egui::Context::default();
    let mut app = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let source = root.join("Original.md");
    let alias = root.join("Alias.md");
    let image = root.join("Photo.png");
    let image_alias = root.join("Image.md");
    let file = root.join("Utkast å.md");
    fs::write(&source, "Saved").unwrap();
    fs::hard_link(&source, &alias).unwrap();
    fs::write(&image, APP_ICON).unwrap();
    fs::hard_link(&image, &image_alias).unwrap();
    app.tab.md_mut().document = Document::load(source.clone()).unwrap();
    app.tab.md_mut().document.text =
        "# Ændring {-}\n\n| A | B |\n| --- | --- |\n| 5 | =A1*2 |".into();
    assert_eq!(
        app.tab.md().markdown_export_suggestion(&app.preferences),
        ("Original - export.md".into(), Some(root.clone()))
    );
    app.perform(&ctx, Action::CopyMarkdown).unwrap();
    let Some(egui::OutputCommand::CopyText(text)) = ctx.output_mut(|o| o.commands.pop()) else {
        panic!()
    };
    assert_eq!(text, "# Ændring\n\n| A | B |\n| --- | --- |\n| 5 | 10 |");
    app.tab
        .md_mut()
        .document
        .text
        .push_str("\n\n![Image](Photo.png)");
    for action in [Action::CopyMarkdown, Action::ExportMarkdown] {
        app.share_markdown(&ctx, action, |_, message| {
            assert!(!message.is_empty());
            false
        })
        .unwrap();
        assert!(app.pending.is_none());
        assert!(ctx.output(|o| {
            !o.commands
                .iter()
                .any(|cmd| matches!(cmd, egui::OutputCommand::CopyText(_)))
        }));
    }
    app.share_markdown(&ctx, Action::CopyMarkdown, |_, _| true)
        .unwrap();
    let Some(egui::OutputCommand::CopyText(text)) = ctx.output_mut(|o| o.commands.pop()) else {
        panic!()
    };
    let mut finish = |target| {
        let copy = portable::export(&app.tab.md().document).unwrap();
        app.finish_dialog(&ctx, Reply::Markdown(Ok(target), copy), None)
    };
    finish(None).unwrap();
    assert!(!file.exists());
    for path in [source.clone(), alias, image_alias, root.join("Wrong.pdf")] {
        assert!(finish(Some(SaveTarget::inspect(path).unwrap())).is_err());
    }
    let target = SaveTarget::inspect(file.clone()).unwrap();
    fs::write(&file, "External change").unwrap();
    assert!(finish(Some(target)).is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), "External change");
    finish(Some(SaveTarget::inspect(file.clone()).unwrap())).unwrap();
    assert_eq!(fs::read_to_string(file).unwrap(), text);
    assert_eq!(fs::read_to_string(&source).unwrap(), "Saved");
    assert_eq!(fs::read(&image).unwrap(), APP_ICON);
    assert!(app.tab.md().document.dirty() && app.tab.md().document.is_original(&source));
    assert!(app.tab.md().document.text.contains("=A1*2"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn image_tool_opens_directly_cancels_and_restores_an_edit_with_undo() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let source = "Åpning\n\n![Øy](https://example.org/a.png \"Kyst\")";
    editor
        .replace_document(&ctx, Document::from_markdown(source))
        .unwrap();
    editor.tab.md_mut().select_in_document(&ctx, 0..0, true);
    click_tool(&mut editor, &ctx, "Insert an image");
    assert!(matches!(
        editor.tool_editor,
        Some(element_editor::Editor::Image(_))
    ));
    click_tool(&mut editor, &ctx, "Cancel");
    assert!(editor.tool_editor.is_none());
    assert_eq!(editor.tab.md().document.text, source);
    editor.tab.md_mut().select_in_document(&ctx, 12..12, true);
    click_tool(&mut editor, &ctx, "Edit Image");
    click_tool(&mut editor, &ctx, "Custom");
    click_tool(&mut editor, &ctx, "Update Image");
    assert!(editor.tab.md().document.text.contains("Øy {width="));
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(false)]);
    assert_eq!(editor.tab.md().document.text, source);
}

#[test]
fn source_reflow_keeps_selection_and_page_positions_in_split_view() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let paragraph = "Blåbær 🍎 og lange linjer med **uthevet tekst**. ".repeat(4) + "\n\n";
    let text = paragraph.repeat(60);
    let start = paragraph.chars().count() * 48;
    let selected = start..start + "Blåbær 🍎".chars().count();
    editor
        .replace_document(&ctx, Document::from_markdown(&text))
        .unwrap();
    let draw = |editor: &mut Editor| {
        accessible_frame_at_width(editor, &ctx, vec![], 900.);
    };
    draw(&mut editor);
    editor
        .tab
        .md_mut()
        .select_in_document(&ctx, selected.clone(), true);
    draw(&mut editor);
    let positions = |editor: &Editor| {
        let paper = &editor.tab.md().paper;
        let p = paper.position_for_source(start).unwrap();
        (paper.page_count(), p.page, p.y)
    };
    let original = positions(&editor);
    assert!(original.1 > 0 && editor.tab.split());
    editor.show_page_layout(&ctx, true);
    for (size, numbers, theme) in [
        (22, true, chrome::Theme::Office),
        (11, false, chrome::Theme::Light),
    ] {
        editor.perform(&ctx, Action::Preferences).unwrap();
        draw(&mut editor);
        assert!(editor.page_layout_open && editor.preferences_open);
        let before = editor.preferences.clone();
        editor.preferences.editor_size = size;
        editor.preferences.line_numbers = numbers;
        editor.preferences.theme = theme;
        editor.apply_preferences(&ctx, before);
        draw(&mut editor);
        assert_eq!(positions(&editor), original);
        click_tool(&mut editor, &ctx, "Done");
        draw(&mut editor);
        draw(&mut editor);
        assert!(editor.page_layout_open && !editor.preferences_open);
        assert!(ctx.memory(|m| m.has_focus(Editor::text_id())));
        let range = TextEditState::load(&ctx, Editor::text_id())
            .unwrap()
            .cursor
            .char_range()
            .unwrap();
        let range = range.as_sorted_char_range();
        assert_eq!(range.start.0..range.end.0, selected);
        assert_eq!(positions(&editor), original);
        assert_eq!(editor.tab.md().document.text, text);
        assert!(!editor.tab.md().document.dirty());
    }
}

#[test]
fn settings_explain_sharing_and_keep_word_count_in_the_status_bar() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.preferences = serde_json::from_str(r#"{"word_count":false}"#).unwrap();
    let tree = accessible_frame(&mut app, &ctx, vec![]);
    assert!(
        tree.nodes
            .iter()
            .any(|(_, node)| node.value() == Some("0 words"))
    );
    app.preferences_open = true;
    for saved in [false, true] {
        if saved {
            app.tab.md_mut().document.path = Some("Åpen fil.md".into());
        }
        accessible_frame(&mut app, &ctx, vec![]);
        let tree = accessible_frame(&mut app, &ctx, vec![]);
        let has_text = |text: &str| {
            tree.nodes
                .iter()
                .any(|(_, n)| n.value().is_some_and(|v| v.contains(text)))
        };
        let checkbox = |label: &str| tree.nodes.iter().find(|(_, n)| n.label() == Some(label));
        assert!(checkbox("Show word count").is_none());
        assert_eq!(
            checkbox("Share open text and selection via MCP")
                .unwrap()
                .1
                .is_disabled(),
            !saved
        );
        assert_eq!(has_text("Save first."), !saved);
        assert!(has_text("ask your MCP client"));
    }
}

#[test]
fn tabs_off_preserves_existing_documents_and_routes_new_work_to_windows() {
    let ctx = egui::Context::default();
    let mut app = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.preferences.open_in_tabs = true;
    app.tab.md_mut().document.text = "Ulagret".into();
    app.perform(&ctx, Action::New).unwrap();
    app.perform(&ctx, Action::TabBar).unwrap();
    let old = app.preferences.clone();
    app.preferences.open_in_tabs = false;
    app.apply_preferences(&ctx, old);
    assert!(app.tab_menu().visible && !app.can_reuse_blank());
    app.open_window = |request| match request {
        WriterWindow::New => Err(std::io::Error::other("new window")),
        WriterWindow::Template(_) => Err(std::io::Error::other("template window")),
        WriterWindow::File(_) => panic!(),
    };
    for action in [Action::TabBar, Action::NewTab] {
        app.perform(&ctx, action).unwrap();
        assert!(app.tab_menu().visible && !app.tab_menu().allows(action));
    }
    assert_eq!(app.perform(&ctx, Action::New).unwrap_err(), "new window");
    assert_eq!(
        app.open_document(&ctx, WriterWindow::Template("0".into()))
            .unwrap_err(),
        "template window"
    );
    assert_eq!(app.tabs.others.len(), 1);
    app.perform(&ctx, Action::CloseTab).unwrap();
    assert!(!app.tab_menu().visible && app.tabs.others.is_empty());
    assert_eq!(app.tab.md().document.text, "Ulagret");
    assert!(app.tab.md().document.dirty());
}

#[test]
fn tabs_sync_across_windows_and_open_templates_as_untitled_copies() {
    let ctx = egui::Context::default();
    let root = std::env::temp_dir().join(format!("Writer mal ø {}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let path = root.join("Årsplan 1.md");
    std::fs::write(&path, "Min mal").unwrap();
    let mut first = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let mut second = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    for editor in [&mut first, &mut second] {
        editor.open_window = |_| panic!("Unexpected window");
        editor.preferences_path = Some(root.join("Settings.json"));
    }
    second
        .open_document(&ctx, WriterWindow::Template(path.clone().into_os_string()))
        .unwrap();
    assert!(second.tab.md().document.path.is_none());
    assert_eq!(second.tab.md().document.text, "Min mal");
    first.preferences.open_in_tabs = true;
    first.save_preferences();
    second.open(&ctx, path).unwrap();
    assert!(second.tab_menu().visible && second.tab_menu().multiple);
    second
        .open_document(&ctx, WriterWindow::Template("0".into()))
        .unwrap();
    assert!(second.tab.md().document.path.is_none());
    assert_eq!(
        second.tab.md().document.text,
        templates::Template::Brief.document().text
    );
    second.preferences.open_in_tabs = false;
    second.save_preferences();
    assert!(second.preferences_error.is_none());
    first.refresh_tab_mode();
    assert!(!first.tab_menu().enabled);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn linked_chart_and_table_edits_share_one_document_undo_step() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut editor = Editor::new(&ctx, Some("unused.png".into()), VecDeque::new());
    let source = "Måned | Besøk\n--- | ---\nJan | 3\nFeb | 4";
    editor
        .replace_document(&ctx, Document::from_markdown(source))
        .unwrap();
    editor.tab.md_mut().select_in_document(&ctx, 3..3, true);
    let click = |editor: &mut Editor, label: &str| click_tool(editor, &ctx, label);
    click(&mut editor, "Create chart from table");
    click(&mut editor, "Insert Diagram");
    let linked = editor.tab.md().document.text.clone();
    assert!(linked.contains("%% linje:table A B *"), "{linked}");
    editor.tab.md_mut().layout_document(&editor.preferences);
    ctx.memory_mut(|m| m.request_focus(Editor::text_id()));
    accessible_frame(&mut editor, &ctx, vec![]);
    let at = linked[..linked.find('3').unwrap()].chars().count();
    editor
        .tab
        .md_mut()
        .select_in_document(&ctx, at..at + 1, true);
    accessible_frame(&mut editor, &ctx, vec![]);
    accessible_frame(&mut editor, &ctx, vec![egui::Event::Text("12".into())]);
    let typed = editor.tab.md().document.text.clone();
    assert!(typed.contains("bar \"Besøk\" [12, 4]"), "{typed}");
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(false)]);
    assert_eq!(editor.tab.md().document.text, linked);
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(true)]);
    assert_eq!(editor.tab.md().document.text, typed);
    editor.tab.md_mut().layout_document(&editor.preferences);
    editor.tab.md_mut().select_in_document(&ctx, 3..3, true);
    click(&mut editor, "Edit Table");
    accessible_frame(
        &mut editor,
        &ctx,
        vec![egui::Event::Paste(
            "Måned\tBesøk\nMar\t6\nApr\t8\nMai\t=B1+B2".into(),
        )],
    );
    click(&mut editor, "Update Table");
    let changed = editor.tab.md().document.text.clone();
    assert!(changed.contains("bar \"Besøk\" [6, 8, 14]"), "{changed}");
    assert!(changed.contains("[\"Mar\", \"Apr\", \"Mai\"]"));
    assert!(changed.contains("=B1+B2"));
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(false)]);
    assert_eq!(editor.tab.md().document.text, typed);
    accessible_frame(&mut editor, &ctx, vec![history_shortcut(true)]);
    assert_eq!(editor.tab.md().document.text, changed);
}
