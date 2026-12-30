use super::super::test_window::Window;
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
fn visual_scripts_and_source_fallback_keep_original_bytes() {
    let mut w = Window::new(false, 980., 680.);
    for (text, visual) in [
        (r"$2x^2+y_i$", true),
        (r"$\frac{x^{2}}{3}$", true),
        ("$$\n  \\dfrac{\\alpha}{\\sqrt{3}}  \n$$", false),
        (r"$\mathbf{F}=\mathrm{ma}$", false),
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
        assert_eq!(w.draft.formula.as_ref().unwrap().visual, visual, "{text}");
        if visual {
            w.click("Source");
            w.click("Visual");
        }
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
