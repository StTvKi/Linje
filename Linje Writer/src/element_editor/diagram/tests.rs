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
        "xychart-beta horizontal\ntitle \"Vår\"\nx-axis [\"Ås, NO\", \"Møre\"]\ny-axis \"kg\" -5 --> 10\nbar \"A\" [-2, 3]\nline \"B\" [7, 3.5]",
        "xychart\nline [0, 1, 2]",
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
fn all_starters_edit_and_export_with_the_document_renderer() {
    let mut md = String::new();
    for (i, button) in [
        "+ Step",
        "+ Message",
        "+ Slice",
        "+ Task",
        "Visits",
        "Visits",
    ]
    .into_iter()
    .enumerate()
    {
        let mut w = window(i.min(4), i % 2 == 1, 1200., 1120.);
        if i == 5 {
            w.click("Bar");
        }
        assert!(w.draft.diagram.as_ref().unwrap().sheet.visual);
        w.click(button);
        if i >= 4 {
            w.key(Key::A, Modifiers::COMMAND);
        }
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
    assert_eq!(markdown::editor_targets(&doc.text, &blocks).len(), 6);
    let paper = Paper::compose(&doc, &blocks, "Today", None, None);
    assert!(paper.pdf().unwrap().starts_with(b"%PDF-"));
    let word = crate::docx::export(&doc, None, &Default::default()).unwrap();
    assert!(
        String::from_utf8_lossy(&word.bytes)
            .matches("<w:drawing>")
            .count()
            >= 6
    );
    let xml = String::from_utf8_lossy(&word.bytes);
    assert_eq!(xml.matches("descr=\"XY chart").count(), 2);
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
        let actor = w.draft.render(&Settings::default()).unwrap();
        w.click("Actor");
        w.frame(vec![]);
        w.click_n("Participant", 1);
        assert_eq!(w.draft.body, original.replace("actor A", "participant A"));
        let boxes = w.draft.render(&Settings::default()).unwrap();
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
    let normal = w.draft.render(&Settings::default()).unwrap();
    w.click("Arrow");
    w.frame(vec![]);
    w.click("Thick");
    assert!(w.draft.body.contains("A ==> B"));
    let thick = w.draft.render(&Settings::default()).unwrap();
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
    let straight = w.draft.render(&Settings::default()).unwrap();
    w.click("Rounded");
    let rounded = w.draft.render(&Settings::default()).unwrap();
    assert!(straight.pixels() != rounded.pixels());
    w.click("Curved");
    let curved = w.draft.render(&Settings::default()).unwrap();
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

#[test]
fn chart_grid_pastes_replaces_and_undoes_one_operation_at_a_time() {
    for dark in [false, true] {
        let mut w = window(4, dark, 1200., 910.);
        w.click("Bar");
        let initial = w.draft.body.clone();
        w.frame(vec![egui::Event::Paste(
            "Month\tVisits\tBudget\nJan\t12,5\t17\nFeb\t-6\t21".into(),
        )]);
        let pasted = w.draft.body.clone();
        assert!(pasted.contains("bar \"Visits\" [12.5, -6]"), "{pasted}");
        assert!(pasted.contains("bar \"Budget\" [17, 21]"));
        assert!(!pasted.contains("Mar"));
        w.key(Key::Z, Modifiers::COMMAND);
        assert_eq!(w.draft.body, initial);
        w.key(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT);
        assert_eq!(w.draft.body, pasted);
        w.click("Horizontal");
        w.click_n("Line", 0);
        w.click_n("Line", 1);
        let lines = w.draft.body.clone();
        assert!(lines.starts_with("xychart horizontal"));
        assert_eq!(lines.matches("line \"").count(), 2);
        w.click("Pie chart");
        w.click("Line & bar chart");
        assert!(w.draft.body.contains("line \"Budget\" [17, 21]"));
        assert_eq!(w.draft.body, lines);
        let preview = preview_id(&w);
        w.click("+ Row");
        check_frozen_preview(&mut w, preview);
        assert_eq!(w.click("Insert Diagram"), None);
        w.key(Key::Z, Modifiers::COMMAND);
        assert_eq!(w.draft.body, lines);
        w.click("Source");
        w.click("Visual");
        assert_eq!(w.click("Insert Diagram"), Some(true));
        assert_eq!(w.draft.body, lines);
    }
}

const TABLE: &str = "Årsplan\n\nMåned | Antall | Pris | Sum\n--- | ---: | ---: | ---:\nJan | 3 | 2,5 | =B1*C1\nFeb | 1 | 6 | =B2*C2\n\nSlutt";
fn open_table_chart() -> super::super::Editor {
    let doc = Document::from_markdown(TABLE);
    let blocks = markdown::parse(&doc.text, None);
    let targets = markdown::editor_targets(&doc.text, &blocks);
    super::super::Editor::open(
        Element::Diagram,
        None,
        &doc,
        &blocks,
        targets[0].start(),
        targets.first(),
    )
    .unwrap()
}

#[test]
fn table_chart_preserves_original_source_and_guards_formula_replacement() {
    use super::super::Editor;
    let mut text = TABLE.to_owned();
    let ed = open_table_chart();
    let change = ed.finish(&text).unwrap();
    change.apply(&mut text, crate::writing::cursors(0..0));
    assert!(text.starts_with(TABLE.trim_end_matches("Slutt")));
    assert!(text.contains("%% linje:table"));
    assert!(text.contains("bar \"Sum\" [7.5, 6]"), "{text}");
    assert!(text.ends_with("\n\nSlutt"));
    assert!(
        open_table_chart()
            .finish(&TABLE.replace("2,5", "3,5"))
            .is_none()
    );

    let mut ed = open_table_chart();
    let Editor::Table(_, Some(draft)) = &mut ed else {
        panic!()
    };
    let mut w = window(4, false, 1200., 930.);
    std::mem::swap(&mut w.draft, draft);
    w.click("Omit");
    assert!(!w.draft.body.contains("Antall"));
    assert!(w.draft.body.contains("bar \"Sum\" [7.5, 6]"));
    w.click("Bar");
    assert!(w.draft.body.contains("bar \"Antall\" [3, 1]"));
    w.click("Fixed copy");
    w.click("Replace table");
    assert_eq!(w.draft.diagram.as_ref().unwrap().replace_table(), None);
    assert_eq!(w.click("Replace Table"), None);
    w.click("I understand that the table formulas will be lost.");
    assert_eq!(w.click("Replace Table"), Some(true));
    std::mem::swap(&mut w.draft, draft);
    let mut text = TABLE.to_owned();
    ed.finish(&text)
        .unwrap()
        .apply(&mut text, crate::writing::cursors(0..0));
    assert!(!text.contains("=B1"));
    assert!(!text.contains("%% linje:table"));
    assert!(text.contains("bar \"Sum\" [7.5, 6]"));
}

#[test]
fn chart_uses_only_selected_results_and_keeps_external_references() {
    let super::super::Editor::Table(table, _) = open_table_chart() else {
        panic!()
    };
    let mut table = *table;
    let ctx = egui::Context::default();
    crate::chrome::install(&ctx, false);
    crate::fonts::install_fonts(&ctx);
    let events = [
        Key::ArrowRight,
        Key::ArrowRight,
        Key::ArrowRight,
        Key::ArrowDown,
        Key::ArrowDown,
    ]
    .into_iter()
    .enumerate()
    .map(|(i, key)| egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: if i == 4 {
            Modifiers::SHIFT
        } else {
            Modifiers::NONE
        },
    })
    .collect();
    let _ = crate::desktop::test_frame(
        &ctx,
        egui::RawInput {
            events,
            ..Default::default()
        },
        |ui| {
            table.show(ui.ctx());
        },
    );
    let draft = from_table(&table, true).unwrap();
    assert!(draft.body.contains("x-axis \"Måned\" [\"Jan\", \"Feb\"]"));
    assert!(
        draft.body.contains("bar \"Sum\" [7.5, 6]"),
        "{}",
        draft.body
    );
    assert_eq!(draft.body.matches("bar ").count(), 1);
    let body = draft.diagram.as_ref().unwrap().linked_source().unwrap();
    let (link, _) = TableLink::read(&body).unwrap().unwrap();
    assert_eq!(link.category, Some(0));
    assert_eq!(link.columns, [3]);
    let mut tools = draft.diagram.unwrap();
    assert!(tools.return_to_table());
    tools.output.as_mut().unwrap().replace = true;
    assert_eq!(tools.replace_table(), None);
}

fn edit_chart(source: &str, dark: bool) -> Window {
    let doc = Document::from_markdown(source);
    let blocks = markdown::parse(&doc.text, None);
    let targets = markdown::editor_targets(&doc.text, &blocks);
    let target = targets.iter().find(|t| t.kind == Element::Diagram).unwrap();
    let super::super::Editor::Graphic(draft) = super::super::Editor::open(
        Element::Diagram,
        None,
        &doc,
        &blocks,
        target.start(),
        Some(target),
    )
    .unwrap() else {
        panic!()
    };
    let mut w = window(4, dark, 1100., 840.);
    w.draft = draft;
    w.frame(vec![]);
    w
}

#[test]
fn linked_table_preserves_selected_columns_and_refreshes_formulas_when_opened() {
    let super::super::Editor::Table(_, Some(draft)) = open_table_chart() else {
        panic!()
    };
    let mut w = window(4, false, 1120., 880.);
    w.draft = *draft;
    w.click_n("Omit", 1);
    w.click_n("Line", 2);
    w.click("Horizontal");
    let body = w.draft.diagram.as_ref().unwrap().linked_source().unwrap();
    let (link, chart) = TableLink::read(&body).unwrap().unwrap();
    assert_eq!(link.columns, [1, 3]);
    assert_eq!(link.rows, None);
    assert!(chart.horizontal);
    assert_eq!(w.click("Insert Diagram"), Some(true));
    let text = TABLE
        .replace("Slutt", &w.draft.markdown())
        .replace("2,5", "5");
    let mut edited = edit_chart(&text, true);
    assert!(
        edited.draft.body.contains("line \"Sum\" [15, 6]"),
        "{}",
        edited.draft.body
    );
    assert!(!edited.draft.body.contains("Pris"));
    edited.click("Line");
    let current = edited
        .draft
        .diagram
        .as_ref()
        .unwrap()
        .linked_source()
        .unwrap();
    let (updated, chart) = TableLink::read(&current).unwrap().unwrap();
    assert_eq!(updated, link);
    assert!(chart.series.iter().all(|s| !s.bars));
    assert_eq!(edited.click("Update Diagram"), Some(true));
}

#[test]
fn linked_chart_keeps_units_after_reopening_and_editing_the_axis_title() {
    let source = "Month | Sales\n--- | ---\nJan | 4 kr\nFeb | 8 kr";
    let table = crate::table_editor::TableEditor::new(Some((
        0..source.len(),
        crate::sheet::Sheet::parse(source).unwrap(),
    )));
    let chart = from_table(&table, false).unwrap().markdown();
    let mut w = edit_chart(&format!("{source}\n\n{chart}"), true);
    w.click("kr");
    w.key(Key::A, Modifiers::COMMAND);
    w.type_in("Income");
    let updated = w.draft.markdown();
    assert!(updated.contains("y-axis \"Income (kr)\""), "{updated}");
    let mut reopened = edit_chart(&format!("{source}\n\n{updated}"), true);
    assert_eq!(reopened.click("Update Diagram"), Some(true));
}

#[test]
fn linked_grid_and_source_are_read_only_and_detachment_is_undoable() {
    let super::super::Editor::Table(_, Some(draft)) = open_table_chart() else {
        panic!()
    };
    let text = TABLE.replace("Slutt", &draft.markdown());
    let mut w = edit_chart(&text, false);
    let start = w.draft.markdown();
    for label in ["3", "Source"] {
        w.click(label);
        w.frame(vec![egui::Event::Paste("42".into())]);
        w.key(Key::Delete, Modifiers::NONE);
        w.type_in("9");
        assert_eq!(w.draft.markdown(), start);
    }
    w.click("Visual");
    w.click("Fixed copy");
    assert!(!w.draft.markdown().contains("%% linje:table"));
    w.click("3");
    w.frame(vec![egui::Event::Paste("42".into())]);
    assert!(w.draft.body.contains("bar \"Antall\" [42, 1]"));
    // A click cannot silently replace local edits with the table contents.
    w.click("Link to table");
    assert!(w.draft.body.contains("bar \"Antall\" [42, 1]"));
    w.key(Key::Z, Modifiers::COMMAND);
    assert!(!w.draft.markdown().contains("%% linje:table"));
    w.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(w.draft.markdown(), start);
}

#[test]
fn compact_charts_keep_the_link_and_fixed_copy_choices_reachable() {
    for dark in [false, true] {
        let super::super::Editor::Table(_, Some(draft)) = open_table_chart() else {
            panic!()
        };
        let mut w = window(4, dark, 640., 430.);
        w.draft = *draft;
        w.click("Fixed copy");
        w.click("Replace table");
        assert_eq!(w.click("Replace Table"), None);
        w.click("Link to table");
        assert_eq!(
            w.draft.diagram.as_ref().unwrap().replace_table(),
            Some(false)
        );
        assert_eq!(w.click("Insert Diagram"), Some(true));
    }
}

#[test]
fn matching_older_charts_require_an_explicit_link() {
    let super::super::Editor::Table(_, Some(draft)) = open_table_chart() else {
        panic!()
    };
    let raw = format!("```mermaid\n{}\n```", draft.body);
    let mut w = edit_chart(&TABLE.replace("Slutt", &raw), false);
    assert_eq!(w.draft.markdown(), raw);
    w.click("Link to table");
    assert!(w.draft.markdown().contains("%% linje:table"));
    w.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(w.draft.markdown(), raw);
    let unrelated = edit_chart(&TABLE.replace("Slutt", &raw).replace("2,5", "5"), false);
    assert!(
        unrelated
            .draft
            .diagram
            .as_ref()
            .unwrap()
            .sheet
            .binding
            .is_none()
    );
    assert_eq!(unrelated.draft.markdown(), raw);
}

#[test]
fn broken_link_keeps_the_original_source_until_a_fixed_copy_is_confirmed() {
    let super::super::Editor::Table(_, Some(draft)) = open_table_chart() else {
        panic!()
    };
    let raw = draft.markdown();
    let mut w = edit_chart(&raw, true);
    assert!(w.frame(vec![]).0.shapes.iter().any(|s| matches!(&s.shape,
        egui::Shape::Text(t) if t.galley.text() == "Saved values – may be out of date"
    )));
    assert!(matches!(w.draft.preview, Some(Err(_))));
    assert_eq!(w.draft.markdown(), raw);
    assert_eq!(w.click("Update Diagram"), None);
    w.click("Use as fixed copy");
    assert!(!w.draft.markdown().contains("%% linje:table"));
    assert!(w.draft.body.contains("bar \"Sum\" [7.5, 6]"));
    w.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(w.draft.markdown(), raw);
    assert_eq!(w.click("Update Diagram"), None);
    w.click("Use as fixed copy");
    assert_eq!(w.click("Update Diagram"), Some(true));
}

#[test]
fn chart_grid_refuses_blank_values_formula_errors_and_incompatible_units() {
    for (column, error) in [
        ("1 kr\n2 kr", None),
        ("10%\n-3%", None),
        ("1\n", Some("Row 2 · Series 1 · Enter a number.")),
        ("=1/0\n1", Some("Row 1 · Series 1 · Cannot divide by zero.")),
        (
            "1,250\n1",
            Some("Row 1 · Series 1 · Ambiguous number. Use spaces for thousands."),
        ),
        (
            "1 kr\n1%",
            Some("Row 2 · Series 1 · Use the same unit for all series."),
        ),
    ] {
        let (a, b) = column.split_once('\n').unwrap();
        let raw = format!("Place|Value\n---|---\nOslo|{a}\nÅs|{b}");
        let table = crate::table_editor::TableEditor::new(Some((
            0..raw.len(),
            crate::sheet::Sheet::parse(&raw).unwrap(),
        )));
        let draft = from_table(&table, true).unwrap();
        assert_eq!(
            draft.diagram.unwrap().sheet.error.as_deref(),
            error,
            "{raw}"
        );
    }
}

#[test]
fn compact_chart_has_room_for_the_series_controls_and_a_separate_preview() {
    for dark in [false, true] {
        let mut w = window(4, dark, 740., 535.);
        let out = w.frame(vec![]).0;
        let label = |name: &str| {
            out.shapes
                .iter()
                .find_map(|item| {
                    let egui::Shape::Text(text) = &item.shape else {
                        return None;
                    };
                    let rect = text.visual_bounding_rect();
                    (text.galley.text() == name && item.clip_rect.contains_rect(rect))
                        .then_some(rect)
                })
                .unwrap_or_else(|| panic!("missing {name}"))
        };
        let preview = label("Preview");
        assert!(label("Delete series").right() < preview.left());
        assert!(label("Details").y_range().intersects(preview.y_range()));
        w.click("Bar");
        assert!(w.draft.body.contains("bar "));
        w.frame(vec![
            egui::Event::PointerMoved(label("Chart title").center()),
            egui::Event::MouseWheel {
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0., -500.),
                modifiers: Modifiers::NONE,
            },
        ]);
        for _ in 0..12 {
            w.frame(vec![]);
        }
        w.click("52");
        assert_eq!(w.click("Insert Diagram"), Some(true));
    }
}

#[test]
fn compact_charts_keep_actions_visible_and_special_sources_intact() {
    let mut w = window(4, true, 640., 430.);
    assert_eq!(w.click("Insert Diagram"), Some(true));
    for body in [
        "xychart\n%% notes kept\nbar [1,2]",
        "xychart-beta\nx-axis 0 --> 10\nline [0,2,4]",
    ] {
        let raw = format!("~~~mermaid\n{body}\n~~~");
        w.draft = Draft::new(Element::Diagram, &raw, Some(0..raw.len()), None).unwrap();
        w.frame(vec![]);
        assert!(!w.draft.diagram.as_ref().unwrap().sheet.visual);
        assert_eq!(w.click("Update Diagram"), Some(true));
        assert_eq!(w.draft.markdown(), raw);
    }
}

#[test]
fn chart_named_series_mix_and_protect_the_last_visible_series() {
    let mut w = window(4, false, 1160., 870.);
    let initial = w.draft.body.clone();
    // A header selection must never delete the first data row by accident.
    w.click("Delete row");
    w.click("Delete series");
    assert_eq!(w.draft.body, initial);
    w.frame(vec![egui::Event::Paste(
        "Month\tIncome\tTarget\nJan\t98\t100\nFeb\t105\t110".into(),
    )]);
    w.click("Bar");
    let mixed = w.draft.body.clone();
    assert!(mixed.contains("bar \"Income\" [98, 105]"));
    assert!(mixed.contains("line \"Target\" [100, 110]"));
    w.click("Omit");
    let only_target = w.draft.body.clone();
    assert!(!only_target.contains("Income"));
    assert!(only_target.contains("Target"));
    assert!(w.frame(vec![]).0.shapes.iter().any(|s| matches!(&s.shape,
        egui::Shape::Text(t) if t.galley.text() == "Only visible series are saved in the chart and its source."
    )));
    w.click_n("Omit", 1);
    assert_eq!(w.draft.body, only_target);
    w.click("110");
    w.click("Delete series");
    assert_eq!(w.draft.body, only_target);
    assert!(w.draft.diagram.as_ref().unwrap().sheet.error.is_none());
    w.click("Source");
    w.click("Visual");
    w.click("Bar");
    assert_eq!(w.draft.body, mixed);
    w.click("110");
    w.click("Delete row");
    assert!(w.draft.body.contains("bar \"Income\" [98]"));
    assert!(w.draft.body.contains("line \"Target\" [100]"));
    assert!(!w.draft.body.contains("Feb"));
    w.click("Delete series");
    assert!(!w.draft.body.contains("Target"));
    w.key(Key::Z, Modifiers::COMMAND);
    w.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(w.draft.body, mixed);
    assert_eq!(w.click("Insert Diagram"), Some(true));
}

#[test]
fn updating_a_chart_requires_explicit_deletion_to_remove_values() {
    let mut w = window(4, false, 1120., 820.);
    let raw = "```mermaid\nxychart\nbar \"Visits\" [44, 82]\nline \"Target\" [50, 65]\n```";
    w.draft = Draft::new(Element::Diagram, raw, Some(0..raw.len()), None).unwrap();
    let frame = w.frame(vec![]).0;
    assert!(!frame.shapes.iter().any(|s| matches!(&s.shape,
        egui::Shape::Text(t) if t.galley.text() == "Omit"
    )));
    assert_eq!(w.draft.markdown(), raw);
    w.click("82");
    w.click("Delete series");
    assert!(!w.draft.body.contains("Visits"));
    assert!(w.draft.body.contains("line \"Target\" [50, 65]"));
    w.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(w.draft.markdown(), raw);
    assert_eq!(w.click("Update Diagram"), Some(true));
}

#[test]
fn chart_invalid_series_shows_the_exact_cell_and_corrects_without_losing_other_values() {
    let mut w = window(4, true, 1140., 800.);
    let previous = preview_id(&w);
    w.click("+ Series");
    check_frozen_preview(&mut w, previous);
    let reason = "Row 1 · Series 2 · Enter a number.";
    let frame = w.frame(vec![]).0;
    assert!(frame.shapes.iter().any(|s| matches!(&s.shape,
        egui::Shape::Text(t) if t.galley.text() == reason && s.clip_rect.contains_rect(t.visual_bounding_rect())
    )));
    assert_eq!(w.click("Insert Diagram"), None);
    w.frame(vec![egui::Event::Paste("Target\n25\n30\n35\n40".into())]);
    assert!(
        w.draft.body.contains("line \"Target\" [25, 30, 35, 40]"),
        "{}",
        w.draft.body
    );
    assert!(w.draft.body.contains("line \"Visits\" [25, 39, 32, 52]"));
    assert_eq!(w.click("Insert Diagram"), Some(true));
}

#[test]
fn pasting_fewer_columns_reactivates_a_visible_series() {
    let mut w = window(4, false, 1060., 810.);
    w.frame(vec![egui::Event::Paste(
        "Year\tPlan\tResult\n2024\t5\t8".into(),
    )]);
    w.click("Omit");
    w.click_n("Bar", 1);
    w.frame(vec![egui::Event::Paste("Year\tNew\n2026\t11".into())]);
    assert!(
        w.draft.body.contains("bar \"New\" [11]"),
        "{}",
        w.draft.body
    );
    assert_eq!(w.click("Insert Diagram"), Some(true));
}

#[test]
fn visual_chart_preview_uses_the_document_style() {
    use crate::document::DocumentStyle;
    let w = window(4, false, 980., 780.);
    let render = |style| {
        w.draft
            .render(&Settings {
                document_style: Some(style),
                ..Default::default()
            })
            .unwrap()
    };
    let contemporary = render(DocumentStyle::Contemporary);
    let literary = render(DocumentStyle::Literary);
    assert!(contemporary.pixels() != literary.pixels());
}

#[test]
fn chart_buttons_and_descriptive_grid_labels_fit_the_two_column_layout() {
    for width in [880., 1120.] {
        let mut w = window(4, false, width, 870.);
        w.frame(vec![egui::Event::Paste(
            "Quarter\tSales\tExpected revenue for this quarter\nQ1\t15\t20\nQ2\t30\t40".into(),
        )]);
        let frame = w.frame(vec![]).0;
        for caption in ["Line", "Bar", "Omit"] {
            let positions: Vec<_> = frame
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == caption => Some(t.pos.x),
                    _ => None,
                })
                .collect();
            assert_eq!(positions.len(), 2, "{caption}");
            assert_eq!(positions[0], positions[1], "{caption}");
        }
        for label in [
            "Line & bar chart",
            "Chart title",
            "Y-axis title",
            "Line",
            "Bar",
            "Omit",
            "+ Row",
            "Delete row",
            "+ Series",
            "Delete series",
            "Categories",
            "Series 1",
            "Series 2",
            "Name",
            "X-axis title",
            "Insert Diagram",
        ] {
            assert!(frame.shapes.iter().any(|s| matches!(&s.shape,
                egui::Shape::Text(t) if t.galley.text() == label && s.clip_rect.contains_rect(t.visual_bounding_rect())
            )), "{label} at {width}");
        }
    }
}

#[test]
fn enabling_manual_limits_starts_at_the_visible_scale() {
    let raw = "~~~mermaid\nxychart\n    x-axis [\"A\", \"B\"]\n    line [-18, 165]\n~~~";
    let mut w = edit_chart(raw, false);
    w.click("Y-axis range");
    assert!(
        w.draft.markdown().contains("y-axis -50 --> 200"),
        "{}",
        w.draft.markdown()
    );
    assert!(matches!(w.draft.preview, Some(Ok(_))));
}

#[test]
fn y_range_allows_intermediate_values_without_moving_fields_or_losing_focus() {
    let raw = "Column 1 | Column 2\n--- | ---\n12 | 12\n6 | 4\n\n~~~mermaid\nxychart\n    %% linje:table A B *\n    x-axis \"Column 1\" [\"12\", \"6\"]\n    y-axis 0 --> 100\n    line \"Column 2\" [12, 4]\n~~~";
    let positions = |out: &egui::FullOutput, word: &str| {
        out.shapes
            .iter()
            .filter_map(|item| match &item.shape {
                egui::Shape::Text(t) if t.galley.text().contains(word) => Some(t.pos),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    for dark in [false, true] {
        let mut w = edit_chart(raw, dark);
        let start = w.frame(vec![]).0;
        let max = positions(&start, "Max");
        assert_eq!(max.len(), 1);
        let apply = positions(&start, "Update Diagram");
        let previous = preview_id(&w);
        w.click("100");
        w.key(Key::A, Modifiers::COMMAND);
        w.type_in("5");
        check_frozen_preview(&mut w, previous);
        let partial = w.frame(vec![]).0;
        assert_eq!(positions(&partial, "Max"), max);
        assert!(positions(&partial, "Set the Y-axis maximum to 12").is_empty());
        assert_eq!(positions(&partial, "Update Diagram"), apply);
        w.type_in("0");
        assert!(
            w.draft.markdown().contains("y-axis 0 --> 50"),
            "{}",
            w.draft.markdown()
        );
        let new_preview = preview_id(&w);
        assert_ne!(new_preview, previous);
        w.key(Key::Backspace, Modifiers::NONE);
        check_frozen_preview(&mut w, new_preview);
        w.key(if dark { Key::Tab } else { Key::Enter }, Modifiers::NONE);
        let invalid = w.frame(vec![]).0;
        let warning = positions(&invalid, "Set the Y-axis maximum to 12");
        assert_eq!(warning.len(), 1);
        assert!((warning[0].y - apply[0].y).abs() < 5.);
        assert_eq!(positions(&invalid, "Max"), max);
        assert_eq!(positions(&invalid, "Update Diagram"), apply);
        assert_eq!(w.click("Update Diagram"), None);
        w.click("5");
        w.key(Key::A, Modifiers::COMMAND);
        w.type_in("75");
        assert_eq!(w.click("Update Diagram"), Some(true));
        assert!(w.draft.markdown().contains("y-axis 0 --> 75"));
    }
}
