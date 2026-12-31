use super::super::test_window::{Window, position};
use super::*;
use crate::{element_editor::Editor, markdown};
use fields::Kind::*;

#[test]
fn every_template_round_trips_through_the_document_and_preview() {
    for kind in [
        Fraction,
        Root,
        NthRoot,
        Power,
        Index,
        Sum,
        Integral,
        Limit,
        Matrix(2, 3),
        Vector,
        Bar,
        Hat,
        Tilde,
        Dot,
        DoubleDot,
    ] {
        let (mut body, at) = kind.wrap("");
        let view = Fields::read(&body).unwrap_or_else(|| panic!("{body}"));
        assert!(view.incomplete(&body));
        assert!(view.slots[view.at(at)].required);
        for slot in view.slots.iter().rev().filter(|s| s.required) {
            body.replace_range(slot.bytes.clone(), "x");
        }
        assert!(!Fields::read(&body).unwrap().incomplete(&body));
        for delimiter in ["$", "$$"] {
            let text = format!("{delimiter}{body}{delimiter}");
            let blocks = markdown::parse(&text, None);
            let targets = markdown::editor_targets(&text, &blocks);
            assert_eq!(targets.len(), 1, "{text}");
            let doc = crate::document::Document::from_markdown(&text);
            let editor =
                Editor::open(targets[0].kind, None, &doc, &blocks, 1, targets.first()).unwrap();
            let Editor::Graphic(d) = &editor else {
                panic!()
            };
            assert!(d.formula.as_ref().unwrap().visual);
            d.render(&doc.settings).unwrap();
            assert!(editor.finish(&text).is_none());
        }
    }
}

#[test]
fn fractional_fields_and_modes_work_in_compact_windows() {
    for dark in [false, true] {
        let mut w = Window::new(dark, 640., 430.);
        w.click("Own line");
        w.click("Fraction");
        assert_eq!(w.draft.body, r"\frac{}{}");
        w.type_in("x+2");
        assert_eq!(w.draft.body, r"\frac{x+2}{}");
        assert!(w.draft.preview.is_none());
        w.tab();
        w.type_in("3");
        assert_eq!(w.draft.body, r"\frac{x+2}{3}");
        w.click("Source");
        assert!(!w.draft.formula.as_ref().unwrap().visual);
        w.click("Visual");
        assert_eq!(w.click("Insert Formula"), Some(true));
        assert_eq!(w.draft.markdown(), "$$\n\\frac{x+2}{3}\n$$");
    }
}

#[test]
fn continue_is_visible_before_hover_and_appends_outside_the_fraction() {
    for dark in [false, true] {
        let mut w = Window::new(dark, 640., 430.);
        w.click("Fraction");
        w.type_in("x+2");
        w.tab();
        w.type_in("3");
        let idle = w.frame(vec![egui::Event::PointerGone]).0;
        let end = position(&idle, "Continue").unwrap();
        assert!(end.x > position(&idle, "3").unwrap().x);
        w.click("Continue");
        assert_eq!(position(&w.frame(vec![]).0, "Continue"), Some(end));
        w.type_in("+1");
        assert_eq!(w.draft.body, r"\frac{x+2}{3}+1");
        w.key(Key::Z, Modifiers::COMMAND);
        assert_eq!(w.draft.body, r"\frac{x+2}{3}");
        w.click("Source");
        w.click("Visual");
        assert!(position(&w.frame(vec![]).0, "Continue").is_some());
    }
}

#[test]
fn before_and_continue_frame_a_root_even_after_typing_and_deleting() {
    for dark in [false, true] {
        let mut w = Window::new(dark, 640., 430.);
        w.click("Root");
        let edges = |w: &mut Window| {
            let frame = w.frame(vec![egui::Event::PointerGone]).0;
            let left = position(&frame, "Before").unwrap();
            let right = position(&frame, "Continue").unwrap();
            let root = position(&frame, "Radicand").unwrap();
            assert!(left.x < root.x && root.x < right.x);
            assert_eq!(left.y, right.y);
            (left, right)
        };
        let initial = edges(&mut w);
        w.click("Before");
        w.type_in("4");
        assert_eq!(w.draft.body, r"4\sqrt{}");
        edges(&mut w);
        w.key(Key::Backspace, Modifiers::NONE);
        assert_eq!(edges(&mut w), initial);
        w.click("Radicand");
        assert_eq!(edges(&mut w), initial);
        w.type_in("9");
        w.click("Continue");
        w.type_in("+1");
        w.click("Before");
        w.type_in("2");
        w.click("Before");
        w.type_in("a=");
        assert_eq!(w.draft.body, r"a=2\sqrt{9}+1");
    }
}

#[test]
fn continue_can_append_text_symbols_and_more_templates_repeatedly() {
    let mut w = Window::new(true, 980., 680.);
    w.click("Root");
    w.type_in("9");
    w.click("Continue");
    w.type_in("+1");
    w.key(Key::A, Modifiers::COMMAND);
    w.click("Continue");
    w.type_in("+2");
    assert_eq!(w.draft.body, r"\sqrt{9}+1+2");
    w.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(w.draft.body, r"\sqrt{9}+1");
    w.click("Continue");
    w.click("Symbols");
    w.click("±");
    w.click("Continue");
    w.click("Fraction");
    w.type_in("3");
    w.tab();
    w.type_in("4");
    w.click("Continue");
    w.click("Root");
    w.type_in("5");
    w.click("Continue");
    w.type_in("+6");
    let expected = r"\sqrt{9}+1±\frac{3}{4}\sqrt{5}+6";
    assert_eq!(w.draft.body, expected);
    w.click("Source");
    w.click("Visual");
    w.click("Continue");
    w.type_in("+7");
    assert_eq!(w.draft.body, format!("{expected}+7"));
    assert_eq!(w.click("Insert Formula"), Some(true));
}

#[test]
fn continue_stays_in_reach_when_a_chain_grows_past_the_window() {
    let mut w = Window::new(false, 640., 430.);
    w.ctx
        .global_style_mut(|s| s.scroll_animation = egui::style::ScrollAnimation::none());
    for n in 1..=6 {
        w.click("Root");
        for value in [n.to_string(), "+".into()] {
            w.type_in(&value);
            // Lay out the new content, then apply the scroll target.
            w.frame(vec![]);
            w.frame(vec![]);
            w.click("Continue");
        }
    }
    w.type_in("7");
    assert_eq!(
        w.draft.body,
        r"\sqrt{1}+\sqrt{2}+\sqrt{3}+\sqrt{4}+\sqrt{5}+\sqrt{6}+7"
    );
}

#[test]
fn edge_actions_preserve_command_spelling_and_only_move_the_caret() {
    let mut w = Window::new(false, 980., 680.);
    let source = r"$\alpha$";
    w.draft = Draft::new(Element::InlineMath, source, Some(0..source.len()), None).unwrap();
    w.frame(vec![]);
    w.click("Before");
    w.click("Continue");
    assert_eq!(w.draft.markdown(), source);
    w.type_in("b");
    w.click("Before");
    w.type_in("a=");
    assert_eq!(w.draft.body, r"a=\alpha b");
}

#[test]
fn nested_insertion_points_can_be_clicked_or_reached_with_tab() {
    let mut w = Window::new(false, 980., 680.);
    w.click("Fraction");
    w.click("Root");
    w.type_in("ab");
    let idle = w.frame(vec![egui::Event::PointerGone]).0;
    let root = position(&idle, "ab").unwrap();
    // The small slot immediately after the square root is still in the numerator.
    w.click_at(root + vec2(44., 0.));
    w.type_in("+2");
    assert_eq!(w.draft.body, r"\frac{\sqrt{ab}+2}{}");
    w.tab();
    w.type_in("3");
    w.tab();
    w.type_in("+4");
    assert_eq!(w.draft.body, r"\frac{\sqrt{ab}+2}{3}+4");
}

#[test]
fn menus_stay_together_and_open_without_moving_the_formula() {
    for (width, height) in [(640., 430.), (1160., 820.)] {
        let mut w = Window::new(false, width, height);
        w.ctx
            .set_missing_glyph_policy(egui::MissingGlyphPolicy::Panic);
        w.click("Root");
        w.type_in("x");
        let idle = w.frame(vec![]).0;
        let end = position(&idle, "Continue").unwrap();
        let menus = position(&idle, "Symbols").unwrap().y;
        for template in [
            "Fraction", "Root", "Nth root", "Power", "Index", "Vector", "Sum", "Integral", "Limit",
        ] {
            assert!(position(&idle, template).unwrap().y < menus);
        }
        for (menu, choice) in [
            ("Matrix", "4×4"),
            ("Accents", "ä  Double dot"),
            ("Greek", "Ω"),
            ("Relations", "∉"),
            ("Symbols", "∇"),
        ] {
            assert_eq!(position(&idle, menu).unwrap().y, menus);
            w.click(menu);
            let shown = w.frame(vec![]).0;
            assert!(position(&shown, choice).is_some(), "{menu}");
            assert_eq!(position(&shown, "Continue"), Some(end));
            assert_eq!(w.key(Key::Escape, Modifiers::NONE), None);
            assert!(position(&w.frame(vec![]).0, choice).is_none());
            assert_eq!(w.draft.body, r"\sqrt{x}");
        }
        w.type_in("+1");
        assert_eq!(w.draft.body, r"\sqrt{x+1}");
        assert_eq!(w.key(Key::Escape, Modifiers::NONE), Some(false));
    }
}

#[test]
fn symbol_menus_replace_the_selection_and_return_to_typing_in_both_modes() {
    let mut w = Window::new(true, 640., 430.);
    w.ctx
        .set_missing_glyph_policy(egui::MissingGlyphPolicy::Panic);
    for mode in ["Visual", "Source"] {
        w.click(mode);
        w.type_in("abc");
        w.key(Key::A, Modifiers::COMMAND);
        w.click("Symbols");
        w.click("∇");
        w.type_in("x");
        assert_eq!(w.draft.body, "∇x");
        assert!(position(&w.frame(vec![]).0, "∓").is_none());
    }
}

#[test]
fn visual_keyboard_builds_a_nested_formula_without_source_commands() {
    let mut w = Window::new(false, 1000., 720.);
    w.type_in("x=");
    w.click("Fraction");
    w.type_in("-b");
    w.click("Symbols");
    w.click("±");
    w.click("Root");
    w.click("Power");
    w.type_in("b");
    w.tab();
    w.type_in("2");
    w.tab();
    w.type_in("-4ac");
    w.tab();
    w.tab();
    w.type_in("2a");
    assert_eq!(w.draft.body, r"x=\frac{-b±\sqrt{{b}^{2}-4ac}}{2a}");
    assert!(w.draft.formula.as_ref().unwrap().visual);
    assert_eq!(w.click("Insert Formula"), Some(true));
    let source = w.draft.markdown();
    let doc = crate::document::Document::from_markdown(&source);
    let blocks = markdown::parse(&doc.text, None);
    let paper = crate::paper::Paper::compose(&doc, &blocks, "Today", None, None);
    assert!(paper.pdf().unwrap().starts_with(b"%PDF-"));
    let word = crate::docx::export(&doc, None, &Default::default()).unwrap();
    let xml = String::from_utf8_lossy(&word.bytes);
    for structure in ["<m:oMath>", "<m:f>", "<m:rad>", "<m:sSup>"] {
        assert!(xml.contains(structure), "{structure}");
    }
    assert_eq!(doc.text, source);
}

#[test]
fn selections_symbols_matrix_and_undo_stay_in_the_draft() {
    let mut w = Window::new(true, 1000., 720.);
    w.type_in("β+4");
    w.key(Key::A, Modifiers::COMMAND);
    w.click("Fraction");
    assert_eq!(w.draft.body, r"\frac{β+4}{}");
    w.click("Greek");
    w.click("π");
    assert_eq!(w.draft.body, r"\frac{β+4}{π}");
    w.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(w.draft.body, r"\frac{β+4}{}");
    w.key(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT);
    assert_eq!(w.draft.body, r"\frac{β+4}{π}");
    assert_eq!(w.key(Key::Escape, Modifiers::NONE), Some(false));
    let mut w = Window::new(false, 1000., 720.);
    w.click("Matrix");
    w.click("2×2");
    for n in ["a", "b", "c", "d"] {
        w.type_in(n);
        w.tab();
    }
    assert_eq!(w.draft.body, r"\begin{pmatrix}a&b\\c&d\end{pmatrix}");
    assert_eq!(w.click("Insert Formula"), Some(true));
}

#[test]
fn visual_scripts_and_commands_keep_original_bytes() {
    let mut w = Window::new(false, 980., 680.);
    for text in [
        r"$2x^2+y_i$",
        r"$\frac{x^{2}}{3}$",
        "$$\n  \\dfrac{\\alpha}{\\sqrt{3}}  \n$$",
        r"$\mathbf{F}=\mathrm{ma}$",
    ] {
        let doc = crate::document::Document::from_markdown(text);
        let blocks = markdown::parse(text, None);
        let targets = markdown::editor_targets(text, &blocks);
        let Editor::Graphic(draft) =
            Editor::open(targets[0].kind, None, &doc, &blocks, 1, targets.first()).unwrap()
        else {
            panic!()
        };
        w.draft = draft;
        w.frame(vec![]);
        w.frame(vec![]);
        assert!(w.draft.formula.as_ref().unwrap().visual, "{text}");
        w.click("Source");
        w.click("Visual");
        assert!(w.draft.formula.as_ref().unwrap().visual, "{text}");
        assert_eq!(w.draft.markdown(), text);
        assert_eq!(w.click("Update Formula"), Some(true));
    }
}

#[test]
fn deleting_a_nested_root_and_editing_a_script_are_reversible() {
    let mut w = Window::new(false, 980., 680.);
    w.click("Fraction");
    w.click("Root");
    w.type_in("5");
    w.click("Remove root");
    assert_eq!(w.draft.body, r"\frac{}{}");
    w.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(w.draft.body, r"\frac{\sqrt{5}}{}");
    let text = "$x^2$";
    w.draft = Draft::new(Element::InlineMath, text, Some(0..text.len()), None).unwrap();
    w.frame(vec![]);
    w.tab();
    w.type_in("3");
    assert_eq!(w.draft.markdown(), "$x^{23}$");
    w.key(Key::Tab, Modifiers::SHIFT);
    w.key(Key::A, Modifiers::COMMAND);
    w.type_in("ab");
    assert_eq!(w.draft.markdown(), "${ab}^{23}$");
}

#[test]
fn unfinished_source_does_not_interrupt_typing_or_enable_insertion() {
    use super::super::test_window::position;
    let mut w = Window::new(false, 1050., 780.);
    w.click("Source");
    w.type_in(r"\unsupported");
    let editing = w.frame(vec![]).0;
    let problem = w
        .draft
        .preview
        .as_ref()
        .unwrap()
        .as_ref()
        .err()
        .unwrap()
        .clone();
    assert!(position(&editing, &problem).is_none());
    w.click("Preview");
    let after = w.frame(vec![]).0;
    let warning = position(&after, &problem).unwrap();
    let apply = position(&after, "Insert Formula").unwrap();
    assert!((warning.y - apply.y).abs() < 3.);
    assert_eq!(position(&editing, "Preview"), position(&after, "Preview"));
    assert_eq!(w.click("Insert Formula"), None);
    assert_eq!(w.draft.body, r"\unsupported");
}

#[test]
fn all_fixture_formulas_reopen_as_fields_and_switch_without_rewriting() {
    let text = include_str!("../../../../Shared/tests/fixtures/math.md");
    let doc = crate::document::Document::from_markdown(text);
    let blocks = markdown::parse(text, None);
    let targets = markdown::editor_targets(text, &blocks);
    assert_eq!(targets.len(), 60);
    let mut w = Window::new(false, 1000., 720.);
    for target in targets {
        let source = &text[target.bytes.clone()];
        let Editor::Graphic(draft) = Editor::open(
            target.kind,
            None,
            &doc,
            &blocks,
            target.start(),
            Some(&target),
        )
        .unwrap() else {
            panic!("{source}")
        };
        w.draft = draft;
        let tools = w.draft.formula.as_ref().unwrap();
        assert!(tools.visual, "{source}");
        for slot in &tools.fields.as_ref().unwrap().slots {
            assert_eq!(
                slot.input.source(&w.draft.body, 0).0,
                w.draft.body[slot.bytes.clone()],
                "{source}"
            );
        }
        w.frame(vec![]);
        w.click("Source");
        assert!(!w.draft.formula.as_ref().unwrap().visual, "{source}");
        w.click("Visual");
        assert!(w.draft.formula.as_ref().unwrap().visual, "{source}");
        assert_eq!(w.draft.markdown(), source);
        assert_eq!(w.click("Update Formula"), Some(true), "{source}");
    }
}

#[test]
fn edit_source_then_fields_and_reopen_from_disk_at_the_denominator() {
    use crate::document::Document;
    let mut w = Window::new(true, 1000., 720.);
    w.click("Own line");
    w.click("Source");
    w.type_in(r"\left(\dfrac{\alpha+2}{\sqrt[3]{9}}\right)^2");
    for _ in 0..r"}}\right)^2".len() {
        w.key(Key::ArrowLeft, Modifiers::NONE);
    }
    w.click("Visual");
    assert!(w.draft.formula.as_ref().unwrap().visual);
    w.key(Key::A, Modifiers::COMMAND);
    w.type_in("27");
    assert_eq!(
        w.draft.body,
        r"\left(\dfrac{\alpha+2}{\sqrt[3]{27}}\right)^2"
    );
    w.click("Source");
    w.type_in("0");
    assert_eq!(
        w.draft.body,
        r"\left(\dfrac{\alpha+2}{\sqrt[3]{270}}\right)^2"
    );
    w.key(Key::Z, Modifiers::COMMAND);
    assert!(w.draft.body.contains("{27}"));
    w.click("Visual");
    assert_eq!(w.click("Insert Formula"), Some(true));

    let original = format!(
        "\u{feff}Øvelse 📝\r\n\r\n{}\r\n",
        w.draft.markdown().replace('\n', "\r\n")
    );
    let path = std::env::temp_dir().join(format!("Writer formel ø {}.md", std::process::id()));
    Document::from_markdown(&original)
        .save(path.clone())
        .unwrap();
    let mut doc = Document::load(path.clone()).unwrap();
    let blocks = markdown::parse(&doc.text, None);
    let targets = markdown::editor_targets(&doc.text, &blocks);
    let caret = doc.text[..doc.text.find("27").unwrap()].chars().count();
    let Editor::Graphic(draft) = Editor::open(
        Element::InlineMath,
        None,
        &doc,
        &blocks,
        caret,
        targets.first(),
    )
    .unwrap() else {
        panic!()
    };
    w.draft = draft;
    w.frame(vec![]);
    assert!(w.draft.formula.as_ref().unwrap().visual);
    w.key(Key::A, Modifiers::COMMAND);
    w.type_in("64");
    assert_eq!(w.click("Update Formula"), Some(true));
    Editor::Graphic(w.draft)
        .finish(&doc.text)
        .unwrap()
        .apply(&mut doc.text, writing::cursors(0..0));
    doc.save(path.clone()).unwrap();
    let result = std::fs::read_to_string(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(result, original.replace("27", "64"));
    let word = crate::docx::export(&doc, None, &Default::default()).unwrap();
    let xml = String::from_utf8_lossy(&word.bytes);
    for structure in ["<m:d>", "<m:f>", "<m:rad>", "<m:sSup>", ">64<"] {
        assert!(xml.contains(structure), "{structure}");
    }
}

#[test]
fn selection_wraps_original_symbol_spelling_and_preserves_adjacent_text() {
    let mut w = Window::new(false, 980., 680.);
    let text = r"$\frac{\alphaα\alpha}{\beta}$";
    w.draft = Draft::new(Element::InlineMath, text, Some(0..text.len()), None).unwrap();
    w.frame(vec![]);
    w.key(Key::ArrowRight, Modifiers::NONE);
    w.key(Key::Delete, Modifiers::NONE);
    assert_eq!(w.draft.body, r"\frac{\alpha\alpha}{\beta}");
    w.key(Key::ArrowLeft, Modifiers::SHIFT);
    w.click("Source");
    w.click("Visual");
    w.click("Root");
    assert_eq!(w.draft.body, r"\frac{\sqrt{\alpha}\alpha}{\beta}");
    w.key(Key::Z, Modifiers::COMMAND);
    w.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(w.draft.markdown(), text);
    assert_eq!(w.key(Key::Escape, Modifiers::NONE), Some(false));
}

#[test]
fn source_order_keeps_both_scripts_and_each_matrix_cell_editable() {
    for (body, expected) in [
        (r"x_i^2", r"x_{j}^2"),
        (r"x^2_i", r"x^{j}_i"),
        (r"\sqrt[3]{9}", r"\sqrt[3]{j}"),
        (r"\tfrac {1}  {\mathrm{m}}", r"\tfrac {1}  {\mathrm{j}}"),
        (
            r"\begin{bmatrix}1&2\\3&4\end{bmatrix}",
            r"\begin{bmatrix}1&j\\3&4\end{bmatrix}",
        ),
        (
            r"\frac{1}{2}+\begin{matrix}1&2\\3\end{matrix}",
            r"\frac{1}{j}+\begin{matrix}1&2\\3\end{matrix}",
        ),
    ] {
        let mut w = Window::new(false, 980., 680.);
        let text = format!("$${body}$$");
        w.draft = Draft::new(Element::DisplayMath, &text, Some(0..text.len()), None).unwrap();
        w.frame(vec![]);
        w.tab();
        w.key(Key::A, Modifiers::COMMAND);
        w.type_in("j");
        assert_eq!(w.draft.body, expected, "{body}");
        assert_eq!(w.click("Update Formula"), Some(true));
    }
}

#[test]
fn invalid_source_can_be_corrected_before_returning_to_fields() {
    let mut w = Window::new(false, 980., 680.);
    w.click("Source");
    w.type_in(r"\frac{\alpha}{");
    w.click("Visual");
    assert!(!w.draft.formula.as_ref().unwrap().visual);
    assert_eq!(w.click("Insert Formula"), None);
    w.click(r"\frac{\alpha}{");
    w.key(Key::End, Modifiers::NONE);
    w.type_in("3}");
    w.click("Visual");
    assert!(w.draft.formula.as_ref().unwrap().visual);
    assert_eq!(w.draft.body, r"\frac{\alpha}{3}");
}

#[test]
fn paste_and_continue_across_commands_without_losing_the_caret() {
    let mut w = Window::new(false, 980., 680.);
    w.frame(vec![egui::Event::Paste(r"\sqrt{\alpha}".into())]);
    w.type_in("+");
    assert_eq!(w.draft.body, r"\sqrt{\alpha}+");
    w.frame(vec![egui::Event::Paste(r"\alpha".into())]);
    w.type_in("a");
    w.type_in("b");
    w.key(Key::Delete, Modifiers::NONE);
    assert_eq!(w.draft.body, r"\sqrt{\alpha}+\alpha ab");
    w.click("Source");
    w.type_in("c");
    assert_eq!(w.draft.body, r"\sqrt{\alpha}+\alpha abc");
}

#[test]
fn line_breaks_and_escaped_characters_survive_a_visual_edit() {
    let mut w = Window::new(false, 980., 680.);
    let text = "$$\n  \\frac{\\alpha\n + \\%}{\\sqrt{3}}\n$$";
    w.draft = Draft::new(Element::DisplayMath, text, Some(0..text.len()), None).unwrap();
    w.frame(vec![]);
    w.key(Key::End, Modifiers::NONE);
    w.type_in("+1");
    w.click("Source");
    w.click("Visual");
    assert_eq!(w.draft.markdown(), text.replace(r"\%", r"\%+1"));
    assert_eq!(w.click("Update Formula"), Some(true));
}

#[test]
fn removing_an_unbraced_argument_keeps_the_outer_structure_editable() {
    let mut w = Window::new(false, 980., 680.);
    let text = r"$x^\sqrt{3}+y$";
    w.draft = Draft::new(Element::InlineMath, text, Some(0..text.len()), None).unwrap();
    w.frame(vec![]);
    w.tab();
    w.click("Remove root");
    assert_eq!(w.draft.body, "x^{}+y");
    assert!(w.draft.preview.is_none());
    w.type_in("2");
    assert_eq!(w.draft.body, "x^{2}+y");
    w.click("Source");
    w.key(Key::A, Modifiers::COMMAND);
    w.click("Visual");
    w.click("Source");
    w.type_in("z");
    assert_eq!(w.draft.body, "z");
}
