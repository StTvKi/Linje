use super::super::{Element, test_window::Window};
use super::*;
use crate::{document::Document, markdown, mermaid, paper::Paper};

fn window(index: usize, dark: bool, w: f32, h: f32) -> Window {
    Window::open(
        dark,
        w,
        h,
        Element::Diagram,
        Some(toolbar::diagrams()[index].1),
    )
}

#[test]
fn supported_sources_reopen_without_rewriting_the_markdown() {
    for source in [
        "graph LR\nA(Start) --> B{Ready?}\nB -->|Yes| C[Done]\nB -.->|No| A",
        "flowchart BT\nA[Å] ==> B --- C; C --> D",
        "sequenceDiagram\nautonumber\nactor A as Åse\nparticipant B as Bjørn\nA->>B: Test\nB-->>A: Ja\nA-->A: End\nB->A: Hei",
        "pie showData\ntitle Time\n\"Tekst\": 2.5\n\"Foto\": 4",
        "gantt\ntitle Paper\ndateFormat DD.MM.YYYY\naxisFormat %d.%m\nsection A\nPrint :done, a, 01.02.2026, 3d\nSend :active, b, after a, 1w\nsection B\nCheck :crit, milestone, after a b, 0d",
        "gantt\nTask :2026-02-27, 2026-03-01\nNext :2w",
    ] {
        let model = Model::read(source).unwrap_or_else(|| panic!("{source}"));
        let body = model.write();
        assert_eq!(model.error(&body), None, "{body}");
        assert_eq!(Model::read(&body).unwrap(), model, "{body}");
        let raw = format!("~~~mermaid\n  {source}  \n~~~");
        let mut w = window(0, false, 1150., 800.);
        w.draft = Draft::new(Element::Diagram, &raw, Some(0..raw.len()), None).unwrap();
        w.frame(vec![]);
        w.click("Source");
        w.click("Visual");
        assert_eq!(w.draft.markdown(), raw);
        assert_eq!(w.click("Update Diagram"), Some(true));
    }
}

#[test]
fn all_four_starters_edit_and_export_with_the_document_renderer() {
    let mut md = String::new();
    for (i, button) in ["+ Step", "+ Message", "+ Slice", "+ Task"]
        .into_iter()
        .enumerate()
    {
        let mut w = window(i, i % 2 == 1, 1200., 1120.);
        assert!(w.draft.diagram.as_ref().unwrap().sheet.visual);
        w.click(button);
        w.frame(vec![]);
        w.type_in("Åpen");
        if i == 0 {
            w.click("+ Connection");
            w.frame(vec![]);
            w.type_in("Ja");
            assert!(w.draft.body.contains("-->|Ja|"));
        }
        assert!(w.draft.body.contains("Åpen"), "{}", w.draft.body);
        assert_eq!(
            w.click("Insert Diagram"),
            Some(true),
            "{} {:?}",
            w.draft.body,
            w.draft.diagram.as_ref().unwrap().sheet.error
        );
        md.push_str(&w.draft.markdown());
        md.push_str("\n\n");
    }
    let doc = Document::from_markdown(&md);
    let blocks = markdown::parse(&doc.text, None);
    assert_eq!(markdown::editor_targets(&doc.text, &blocks).len(), 4);
    let paper = Paper::compose(&doc, &blocks, "Today", None, None);
    assert!(paper.pdf().unwrap().starts_with(b"%PDF-"));
    let word = crate::docx::export(&doc, None, &Default::default()).unwrap();
    assert!(
        String::from_utf8_lossy(&word.bytes)
            .matches("<w:drawing>")
            .count()
            >= 4
    );
}

#[test]
fn switching_starters_keeps_separate_drafts_and_local_history() {
    let mut w = window(0, false, 1150., 840.);
    let original = w.draft.body.clone();
    w.click("+ Step");
    let step = w.draft.body.clone();
    assert_ne!(step, original);
    w.click("Sequence diagram");
    w.click("Number messages");
    let sequence = w.draft.body.clone();
    assert!(sequence.contains("autonumber"));
    w.click("Pie chart");
    w.click("Show values");
    let pie = w.draft.body.clone();
    assert!(!pie.contains("showData"));
    w.click("Gantt chart");
    assert!(w.draft.body.starts_with("gantt"));
    w.click("Flowchart");
    assert_eq!(w.draft.body, step);
    w.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(w.draft.body, original);
    w.key(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT);
    assert_eq!(w.draft.body, step);
    w.click("Sequence diagram");
    assert_eq!(w.draft.body, sequence);
    w.click("Pie chart");
    assert_eq!(w.draft.body, pie);
    assert_eq!(w.click("Insert Diagram"), Some(true));
}

#[test]
fn bad_values_block_insert_and_do_not_disable_visual_fields() {
    let mut w = window(2, false, 1100., 790.);
    w.click("One");
    w.key(Key::A, Modifiers::COMMAND);
    w.type_in("x\"y");
    assert!(w.draft.diagram.as_ref().unwrap().sheet.error.is_some());
    assert_eq!(w.click("Insert Diagram"), None);
    w.key(Key::Z, Modifiers::COMMAND);
    assert!(w.draft.body.contains("One"));
    w.click("3");
    w.key(Key::A, Modifiers::COMMAND);
    w.type_in("-1");
    assert_eq!(w.click("Insert Diagram"), None);
    w.click("-1");
    w.key(Key::A, Modifiers::COMMAND);
    w.type_in("2,5");
    assert!(w.draft.body.contains(": 2.5"));
    assert_eq!(w.click("Insert Diagram"), Some(true));
}

#[test]
fn compact_source_and_comment_fallback_preserve_content() {
    for dark in [true, false] {
        let mut w = window(0, dark, 640., 430.);
        w.click("Pie chart");
        w.click("Source");
        w.key(Key::A, Modifiers::COMMAND);
        let source = "pie\n%% preserve me\n\"Lønn\": 4";
        w.frame(vec![egui::Event::Paste(source.into())]);
        assert_eq!(w.draft.body, source);
        assert!(w.draft.diagram.as_ref().unwrap().sheet.model.is_none());
        assert!(mermaid::cached(&w.draft.body).is_ok());
        assert_eq!(w.click("Insert Diagram"), Some(true));
        assert_eq!(w.draft.markdown(), format!("```mermaid\n{source}\n```"));
    }
}

#[test]
fn gantt_dependencies_stay_attached_after_edits_and_bad_order_is_reversible() {
    let src = "gantt\nsection Bygg\nRåbygg :2027-01-01, 5d\nTak :3d\nKontroll :N1, 2027-01-10, 1d";
    let mut model = Model::read(src).unwrap();
    let Model::Gantt(p) = &mut model else {
        panic!()
    };
    assert_eq!(p.tasks[1].after, [p.tasks[0].id.clone()]);
    assert_ne!(p.tasks[0].id, "N1");
    p.tasks[0].name = "Vegger".into();
    p.tasks.swap(0, 1);
    assert!(model.error(&model.write()).is_some());
    let mut w = window(3, false, 1200., 800.);
    let original = w.draft.body.clone();
    w.click_n("↓", 0);
    assert!(w.draft.diagram.as_ref().unwrap().sheet.error.is_some());
    assert_eq!(w.click("Insert Diagram"), None);
    w.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(w.draft.body, original);
    w.click("Critical");
    assert!(
        w.draft.body.contains("done, crit, draft"),
        "{}",
        w.draft.body
    );
    assert_eq!(w.click("Insert Diagram"), Some(true));
}

#[test]
fn visual_source_visual_keeps_edges_and_edits_the_target_not_its_name() {
    let mut w = window(0, false, 1100., 800.);
    w.click("Source");
    w.key(Key::A, Modifiers::COMMAND);
    let text = "flowchart LR\nA(Start) --> B{Go?}\nB -->|Yes| C[Finish]\nB -->|No| A";
    w.frame(vec![egui::Event::Paste(text.into())]);
    w.click("Visual");
    w.click("Go?");
    w.key(Key::A, Modifiers::COMMAND);
    w.type_in("Klar?");
    assert!(w.draft.body.contains("B{Klar?}"));
    assert!(w.draft.body.contains("B -->|No| A"));
    assert!(w.draft.body.contains("B -->|Yes| C"));
    assert_eq!(w.click("Insert Diagram"), Some(true));
}

#[test]
fn dropdowns_change_direction_and_shapes_without_mermaid() {
    let mut w = window(0, false, 1150., 840.);
    w.click("Top to bottom");
    w.frame(vec![]);
    w.click("Left to right");
    assert!(w.draft.body.starts_with("flowchart LR"));
    w.click("Start / End");
    w.frame(vec![]);
    w.click_n("Rounded", 1); // Shape menu, below the routing controls.
    assert!(w.draft.body.contains("A(Start)"));
    w.click("Arrow");
    w.frame(vec![]);
    w.click("Dashed");
    assert!(w.draft.body.contains("A -.-> B"));
    assert_eq!(w.click("Insert Diagram"), Some(true));
}

#[test]
fn steps_split_the_chosen_connection_and_undo_restores_the_whole_path() {
    let mut w = window(0, false, 1180., 880.);
    let start = w.draft.body.clone();
    assert!(start.contains("A([Start]) --> B([Done])"));
    w.click("+ Step");
    w.type_in("Check");
    assert_eq!(
        w.draft.body,
        "flowchart TD\n%% linje:routing rounded\nA([Start])\nN1[Check]\nB([Done])\nA --> N1\nN1 --> B"
    );
    w.click("Rectangle");
    w.frame(vec![]);
    w.click("Decision");
    let before = w.draft.body.clone();
    assert!(before.contains("N1{Check}"));
    w.click("Start");
    w.click("+ Step");
    assert!(
        w.draft.body.contains("A --> N2\nN2 --> N1\nN1 --> B"),
        "{}",
        w.draft.body
    );
    w.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(w.draft.body, before);
    w.click("Source");
    w.key(Key::A, Modifiers::COMMAND);
    w.frame(vec![egui::Event::Paste(
        "flowchart TD\nA{Ready?} ==>|Yes| B([Finish])\nA -->|No| C((A))".into(),
    )]);
    w.click("Visual");
    w.click("Yes");
    w.click("+ Step");
    w.type_in("Send");
    assert!(
        w.draft
            .body
            .contains("A{Ready?}\nN1[Send]\nB([Finish])\nC((A))"),
        "{}",
        w.draft.body
    );
    assert!(
        w.draft
            .body
            .contains("A ==>|Yes| N1\nN1 ==> B\nA -->|No| C")
    );
    assert_eq!(w.click("Insert Diagram"), Some(true));
}

#[test]
fn new_connection_follows_the_selected_row_without_replacing_either_branch() {
    let mut w = window(0, true, 1200., 860.);
    w.click("Source");
    w.key(Key::A, Modifiers::COMMAND);
    w.frame(vec![egui::Event::Paste(
        "flowchart TD\nA{Ready?} -->|Yes| B[Go]\nA -->|No| C[Wait]".into(),
    )]);
    w.click("Visual");
    w.click("Yes");
    w.click("+ Connection");
    w.type_in("Maybe");
    assert!(
        w.draft
            .body
            .contains("A -->|Yes| B\nA -->|Maybe| C\nA -->|No| C"),
        "{}",
        w.draft.body
    );
    w.click("Ready?");
    w.click("+ Step");
    w.type_in("Inspect");
    assert!(w.draft.body.contains("A{Ready?}\nN1[Inspect]\nB[Go]"));
    assert!(
        w.draft
            .body
            .ends_with("A -->|Yes| B\nA -->|Maybe| C\nA -->|No| C")
    );
}

#[test]
fn sequence_role_changes_the_preview_and_survives_reopening() {
    for dark in [false, true] {
        let mut w = window(1, dark, 1100., 800.);
        let original = w.draft.body.clone();
        assert!(original.contains("actor A as Customer\nparticipant B as Store"));
        let actor = w.draft.render(&Settings::default(), dark).unwrap();
        w.click("Actor");
        w.frame(vec![]);
        w.click_n("Participant", 1);
        assert_eq!(w.draft.body, original.replace("actor A", "participant A"));
        let boxes = w.draft.render(&Settings::default(), dark).unwrap();
        assert!(actor.pixels() != boxes.pixels());
        w.key(Key::Z, Modifiers::COMMAND);
        assert_eq!(w.draft.body, original);
        w.click("Source");
        w.click("Visual");
        let raw = w.draft.markdown();
        assert_eq!(w.click("Insert Diagram"), Some(true));
        let reopened = Draft::new(Element::Diagram, &raw, Some(0..raw.len()), None).unwrap();
        assert_eq!(reopened.body, original);
        assert_eq!(Model::read(&reopened.body).unwrap().write(), original);
    }
}

#[test]
fn circle_and_thick_arrow_are_distinct_in_the_actual_preview() {
    let mut w = window(0, true, 1100., 800.);
    w.click("Start / End");
    w.frame(vec![]);
    w.click("Circle");
    assert!(w.draft.body.contains("A((Start))"), "{}", w.draft.body);
    let normal = w.draft.render(&Settings::default(), false).unwrap();
    w.click("Arrow");
    w.frame(vec![]);
    w.click("Thick");
    assert!(w.draft.body.contains("A ==> B"));
    let thick = w.draft.render(&Settings::default(), false).unwrap();
    assert_eq!(normal.resolution(), thick.resolution());
    assert!(
        normal
            .pixels()
            .iter()
            .zip(thick.pixels())
            .filter(|(a, b)| a != b)
            .count()
            > 30
    );
    let text = w.draft.markdown();
    let doc = Document::from_markdown(&text);
    let blocks = markdown::parse(&doc.text, None);
    assert!(
        Paper::compose(&doc, &blocks, "Today", None, None)
            .pdf()
            .unwrap()
            .starts_with(b"%PDF-")
    );
    assert!(crate::docx::export(&doc, None, &Default::default()).is_ok());
    assert_eq!(Model::read(&w.draft.body).unwrap().write(), w.draft.body);
}

#[test]
fn routing_is_a_diagram_choice_and_preserves_individual_arrows() {
    use mermaid::Routing;
    for (dark, width, height) in [
        (false, 1180., 820.),
        (true, 640., 430.),
        (true, 1050., 360.),
    ] {
        let mut w = window(0, dark, width, height);
        let start = w.draft.body.clone();
        assert!(start.contains("%% linje:routing rounded"));
        w.click("Curved");
        assert!(w.draft.body.contains("%% linje:routing curved"));
        w.key(Key::Z, Modifiers::COMMAND);
        assert_eq!(w.draft.body, start);
        w.click("Orthogonal");
        assert!(!w.draft.body.contains("%%"));
        w.click("Rounded");
        assert!(w.draft.body.contains("%% linje:routing rounded"));
        assert_eq!(w.click("Insert Diagram"), Some(true));
    }
    let mut w = window(0, false, 1180., 840.);
    let original =
        "graph LR\nA([Start]) --> B{Ready?}\nB ==>|Yes| C([Finish])\nB -.->|No| D[Check]\nD --- B";
    let raw = format!("~~~mermaid\n{original}\n~~~");
    w.draft = Draft::new(Element::Diagram, &raw, Some(0..raw.len()), None).unwrap();
    w.frame(vec![]);
    let Model::Flow(initial) = Model::read(original).unwrap() else {
        panic!()
    };
    assert_eq!(initial.routing, Routing::Orthogonal);
    assert_eq!(w.draft.markdown(), raw);
    let straight = w.draft.render(&Settings::default(), false).unwrap();
    w.click("Rounded");
    let rounded = w.draft.render(&Settings::default(), false).unwrap();
    assert!(straight.pixels() != rounded.pixels());
    w.click("Curved");
    let curved = w.draft.render(&Settings::default(), false).unwrap();
    assert!(rounded.pixels() != curved.pixels());
    w.click("Source");
    w.click("Visual");
    let changed = w.draft.markdown();
    assert_eq!(w.click("Update Diagram"), Some(true));
    let reopened = Draft::new(Element::Diagram, &changed, Some(0..changed.len()), None).unwrap();
    let Model::Flow(g) = Model::read(&reopened.body).unwrap() else {
        panic!()
    };
    assert_eq!(g.routing, Routing::Curved);
    assert_eq!(g.nodes, initial.nodes);
    assert_eq!(g.links, initial.links);
    assert_eq!(reopened.markdown(), changed);
    let doc = Document::from_markdown(&changed);
    let blocks = markdown::parse(&doc.text, None);
    assert!(
        Paper::compose(&doc, &blocks, "Today", None, None)
            .pdf()
            .unwrap()
            .starts_with(b"%PDF-")
    );
    assert!(crate::docx::export(&doc, None, &Default::default()).is_ok());
}

#[test]
fn routing_does_not_consume_user_comments_or_unknown_settings() {
    for comment in [
        "%% another note",
        "%% linje:routing unknown",
        "%% linje:routing curved\n%% Original",
        "%% linje:routing rounded\n%% linje:routing curved",
    ] {
        let body = format!("flowchart LR\n{comment}\nA --> B");
        assert!(mermaid::cached(&body).is_ok());
        assert!(Model::read(&body).is_none());
    }
    assert!(Model::read("sequenceDiagram\n%% linje:routing curved\nA->>B: Hi").is_none());
}

fn clear_field(w: &mut Window, label: &str) {
    w.click(label);
    w.key(Key::A, Modifiers::COMMAND);
    w.key(Key::Backspace, Modifiers::NONE);
}

fn preview_id(w: &Window) -> egui::TextureId {
    w.draft.preview.as_ref().unwrap().as_ref().unwrap().id()
}

fn check_frozen_preview(w: &mut Window, expected: egui::TextureId) {
    let frame = w.frame(vec![]).0;
    assert!(matches!(w.draft.preview, Some(Err(_))));
    assert!(
        frame
            .shapes
            .iter()
            .any(|s| s.shape.texture_id() == expected)
    );
    assert!(frame.shapes.iter().any(|s| matches!(&s.shape,
        egui::Shape::Text(t) if t.galley.text() == "Preview · last valid version")));
}

#[test]
fn incomplete_visual_fields_keep_the_last_render_and_block_insertion() {
    for (index, label, replacement) in [
        (0, "Start", "Begin"),
        (1, "Customer", "Åse"),
        (2, "One", "Design"),
        (2, "3", "2,5"),
        (3, "First task", "Research"),
        (3, "3", "4"),
    ] {
        let mut w = window(index, index % 2 == 1, 1160., 860.);
        let original = preview_id(&w);
        clear_field(&mut w, label);
        check_frozen_preview(&mut w, original);
        w.type_in(replacement);
        assert_ne!(preview_id(&w), original);
        let updated = preview_id(&w);
        w.key(Key::A, Modifiers::COMMAND);
        w.key(Key::Backspace, Modifiers::NONE);
        check_frozen_preview(&mut w, updated);
        assert_eq!(w.click("Insert Diagram"), None);
        w.key(Key::Z, Modifiers::COMMAND);
        assert_eq!(w.click("Insert Diagram"), Some(true));
    }
}

#[test]
fn gantt_section_can_be_renamed_or_removed_without_changing_tasks() {
    let mut w = window(3, false, 1180., 860.);
    let raw = "~~~mermaid\ngantt\nsection Plan\nDraft :a, 2026-01-01, 3d\nsection Delivery\nSend :b, after a, 1d\n~~~";
    w.draft = Draft::new(Element::Diagram, raw, Some(0..raw.len()), None).unwrap();
    w.frame(vec![]);
    let initial = preview_id(&w);
    clear_field(&mut w, "Plan");
    w.type_in("  ");
    check_frozen_preview(&mut w, initial);
    assert_eq!(w.click("Update Diagram"), None);
    w.click("Source");
    let source = w.frame(vec![]).0;
    assert!(
        !source
            .shapes
            .iter()
            .any(|s| s.shape.texture_id() == initial)
    );
    assert_eq!(w.click("Update Diagram"), None);
    w.click("Visual");
    check_frozen_preview(&mut w, initial);
    w.click_n("×", 0);
    assert_eq!(w.draft.markdown(), raw.replace("section Plan\n", ""));
    assert_eq!(w.click("Update Diagram"), Some(true));
    w.click("+ Section");
    w.frame(vec![]);
    w.type_in("Planning");
    assert_eq!(
        w.draft.markdown(),
        raw.replace("section Plan", "section Planning")
    );
    assert_eq!(w.click("Update Diagram"), Some(true));
}

#[test]
fn pending_visual_edits_stay_with_their_own_diagram() {
    let mut w = window(2, true, 640., 530.);
    let pie = preview_id(&w);
    clear_field(&mut w, "One");
    check_frozen_preview(&mut w, pie);
    w.click("Gantt chart");
    assert_ne!(preview_id(&w), pie);
    w.click("Pie chart");
    check_frozen_preview(&mut w, pie);
    assert_eq!(w.click("Insert Diagram"), None);
    assert_eq!(w.click("Cancel"), Some(false));
}

#[test]
fn optional_text_stays_optional_and_gantt_dates_use_the_document_pattern() {
    for (index, label) in [(1, "Hello"), (2, "Resources")] {
        let mut w = window(index, false, 1100., 800.);
        clear_field(&mut w, label);
        assert_eq!(w.click("Insert Diagram"), Some(true));
    }
    let mut w = window(3, true, 1100., 800.);
    let raw = "~~~mermaid\ngantt\ndateFormat DD.MM.YYYY\nTest :a, 01.02.2026, 20.02.2026\n~~~";
    w.draft = Draft::new(Element::Diagram, raw, Some(0..raw.len()), None).unwrap();
    w.frame(vec![]);
    for (label, valid) in [("01.02.2026", "02.02.2026"), ("20.02.2026", "28.02.2026")] {
        let previous = preview_id(&w);
        clear_field(&mut w, label);
        w.type_in("31.02.2026");
        check_frozen_preview(&mut w, previous);
        w.key(Key::A, Modifiers::COMMAND);
        w.type_in(valid);
        assert_eq!(w.click("Update Diagram"), Some(true));
    }
}
