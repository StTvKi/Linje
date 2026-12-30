use super::*;
use crate::{
    document::{DocumentStyle, Settings},
    math::editor_expression,
};

fn render(source: &str, display: bool) -> Graphic {
    let expr = editor_expression(&format!("${source}$")).unwrap();
    let mut typesetter = Typesetter::default();
    Graphic::prepare(
        &expr,
        typesetter.style.body.regular(),
        12.,
        &mut typesetter,
        display,
    )
}

fn glyphs(g: &Graphic) -> Vec<(u16, f64, f64, f64)> {
    g.marks
        .iter()
        .filter_map(|mark| match mark {
            Mark::Glyph { id, x, y, size, .. } => Some((*id, *x, *y, *size)),
            _ => None,
        })
        .collect()
}

#[test]
fn variables_functions_text_and_explicit_alphabets_are_distinct() {
    let id = |s| glyphs(&render(s, false))[0].0;
    assert_ne!(id("x"), id(r"\mathrm{x}"));
    assert_ne!(id("x"), id(r"\mathbf{x}"));
    assert_ne!(id("h"), id(r"\mathrm{h}"));
    assert_ne!(id("α"), id(r"\mathrm{α}"));
    assert_eq!(id("2"), id(r"\mathrm{2}"));
    assert_eq!(id(r"\sin"), id(r"\mathrm{s}"));
    assert_eq!(id(r"\operatorname{rank}"), id(r"\mathrm{r}"));
    assert_eq!(
        render(r"\text{tid i sekunder - nå}", true).actual_text,
        "tid i sekunder - nå"
    );
}

#[test]
fn operator_spacing_depends_on_context_and_honours_explicit_glue() {
    let width = |s| render(s, true).width;
    assert_eq!(width("x+y=z"), width("x + y = z"));
    assert_eq!(width("x-y"), width("x -y"));
    assert!(width("x=y") > width("x+y"));
    assert!(width("x-y") > width("x") + width("-y"));
    assert!(width(r"a\!b") < width("ab"));
    assert!(width(r"a\,b") < width(r"a\;b"));
    assert!(width(r"a\;b") < width(r"a\quad b"));
}

#[test]
fn fractions_change_style_and_nested_scripts_stop_shrinking() {
    let size = |s, display| glyphs(&render(s, display))[0].3;
    assert!(size(r"\frac{x}{2}", true) > size(r"\tfrac{x}{2}", true));
    assert!(size(r"\dfrac{x}{2}", false) > size(r"\frac{x}{2}", false));
    let letters = glyphs(&render("x^{x^{x^x}}", true));
    assert!(letters[0].3 > letters[1].3 && letters[1].3 > letters[2].3);
    assert_ne!(letters[0].0, letters[1].0);
    assert_ne!(letters[1].0, letters[2].0);
    assert_eq!(letters[2].3, letters[3].3);
    assert_eq!(letters[2].0, letters[3].0);
}

#[test]
fn limits_and_integrals_use_the_correct_sides_of_the_nucleus() {
    for command in [r"\lim", r"\sum", r"\prod"] {
        let source = format!("{command}_0");
        let inline = glyphs(&render(&source, false));
        let block = glyphs(&render(&source, true));
        let width = render(command, true).width;
        let (_, x, y, _) = *block.last().unwrap();
        assert!(inline.last().unwrap().1 >= render(command, false).width);
        assert!(x > 0. && x < width / 2. && y < 0., "{command}");
        assert_eq!(render(&source, true).width, width);
    }
    let integral = glyphs(&render(r"\int_0^1", true));
    assert!(integral[1].1 > integral[2].1);
    assert!(integral[1].2 > 0. && integral[2].2 < 0.);
}

#[test]
fn delimiters_grow_with_the_body_and_group_scripts() {
    let small = render(r"\left(x\right)", true);
    let large = render(r"\left(\frac{x}{y}\right)", true);
    assert_ne!(glyphs(&small)[0].0, glyphs(&large)[0].0);
    assert!(large.ascent > small.ascent && large.descent > small.descent);
    let nested = render(r"\left[\left(x\rightarrow y\right)\right]^2", true);
    assert_eq!(nested.actual_text, "[(x→ y)]^(2)");
    assert!(editor_expression(r"$\left(x$").is_none());
    let tall = render(
        r"\left\{\begin{matrix}a\\b\\c\\d\\e\end{matrix}\right.",
        true,
    );
    assert!(glyphs(&tall).len() > 7);
}

#[test]
fn all_styles_keep_the_complete_equation_set_and_embed_the_math_font() {
    let source = include_str!("../../../tests/fixtures/math.md");
    let blocks = crate::markdown::parse(source, None);
    assert_eq!(
        blocks
            .iter()
            .flat_map(|b| &b.spans)
            .filter(|s| s.math.is_some())
            .count(),
        60
    );
    for style in DocumentStyle::ALL {
        let mut doc = crate::document::Document::from_markdown(source);
        doc.settings = Settings {
            document_style: Some(style),
            ..Default::default()
        };
        let paper = crate::paper::Paper::compose(&doc, &blocks, "", None, None);
        let mut count = 0;
        for page in &paper.pages {
            for mark in &page.0 {
                if let crate::paper::Mark::Text { line, .. } = mark {
                    for f in &line.formulas {
                        count += 1;
                        let g = &f.graphic;
                        assert!(g.width > 0. && g.width.is_finite() && g.ascent + g.descent > 0.);
                        assert!(!g.actual_text.is_empty());
                        assert!(
                            g.marks
                                .iter()
                                .all(|mark| !matches!(mark, Mark::Glyph { id: 0, .. }))
                        );
                    }
                }
            }
        }
        assert_eq!(count, 60, "{style:?}");
        let pdf = paper.pdf().unwrap();
        let report = crate::pdf::inspect(&pdf).unwrap();
        assert_eq!(report["missing_embedded_fonts"], serde_json::json!([]));
        assert!(
            report["fonts"]
                .as_array()
                .unwrap()
                .iter()
                .any(|name| name.as_str().unwrap().contains("LatinModernMath"))
        );
        for dark in [false, true] {
            let preview = paper.preview(0, dark, 640);
            let background = preview.pixels()[0];
            assert!(preview.pixels().iter().any(|p| *p != background));
        }
    }
}
