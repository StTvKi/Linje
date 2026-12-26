//! Row regressions exercise the same parser, shaping and drawing as the editor.
use super::*;

fn layout(source: &str) -> Paper {
    let page = Paper::layout(source);
    assert!(page.issues.is_empty(), "{source}\n{:?}", page.issues);
    page
}
fn mm(actual: f64, expected: f64) {
    assert!(
        (actual / MM - expected).abs() < 0.0001,
        "got {} mm, expected {expected} mm",
        actual / MM
    );
}

#[test]
fn box_count_and_margin_determine_equal_shares() {
    for count in [1, 2, 3, 4, 7, 12] {
        for margin in [0, 16, 25] {
            let src = format!(
                "Defaults\n  margin: {margin}\n  gap: 3\n\nRow\n{}End Row",
                "Box\nA\n".repeat(count)
            );
            let p = layout(&src);
            assert_eq!(p.blocks.len(), count);
            let width = (210. - 2. * margin as f64 - 3. * (count - 1) as f64) / count as f64;
            for (i, b) in p.blocks.iter().enumerate() {
                let r = b.frame.rect;
                mm(r.x, margin as f64 + i as f64 * (width + 3.));
                mm(r.y, margin as f64);
                mm(r.w, width);
            }
        }
    }
}

#[test]
fn widths_reserve_lengths_and_percentages_before_distributing_shares() {
    for (spec, expected) in [
        ("2, 1, 1", [80., 40., 40.]),
        ("3,1,2", [80., 160. / 6., 160. / 3.]),
        ("40mm, auto, auto", [40., 60., 60.]),
        ("auto, 30mm, auto", [65., 30., 65.]),
        ("50%, auto, auto", [80., 40., 40.]),
        ("25%, 40mm, auto", [40., 40., 80.]),
        ("25%, 25%, 50%", [40., 40., 80.]),
        ("40.5mm, 2, auto", [40.5, 119.5 * 2. / 3., 119.5 / 3.]),
        ("20mm, 30mm, 40mm", [20., 30., 40.]),
    ] {
        let src = format!(
            "Row\n  margin: 20\n  gap: 5\n  widths: {spec}\nBox\nA\nBox\nB\nBox\nC\nEnd Row"
        );
        let p = layout(&src);
        let mut x = 20.;
        for (b, w) in p.blocks.iter().zip(expected) {
            mm(b.frame.rect.x, x);
            mm(b.frame.rect.w, w);
            x += w + 5.;
        }
    }
}

#[test]
fn local_width_replaces_the_matching_entry_and_follows_its_box() {
    let src = "Row\n  width: 160\n  gap: 5\n  widths: auto, 2, 1\nBox\n  weight: 3\nA\nBox\n  width: 30mm\nB\nBox\nC\nEnd Row";
    let p = layout(src);
    for (b, w) in p.blocks.iter().zip([90., 30., 30.]) {
        mm(b.frame.rect.w, w);
    }
    let reordered = layout(&src.replace(
        "  weight: 3\nA\nBox\n  width: 30mm\nB",
        "  width: 30\nB\nBox\n  weight: 3\nA",
    ));
    for (b, w) in reordered.blocks.iter().zip([30., 90., 30.]) {
        mm(b.frame.rect.w, w);
    }
    let percent = layout(
        &src.replace("weight: 3", "width: 50%")
            .replace("width: 30mm", "width: auto"),
    );
    for (b, w) in percent.blocks.iter().zip([75., 37.5, 37.5]) {
        mm(b.frame.rect.w, w);
    }
}

#[test]
fn row_and_box_styles_are_scoped_and_column_gaps_are_independent() {
    let p = layout(
        "Defaults\n  margin: 14\n  gap: 4\n  space: 8\n  fill: sand\n  font: 10\n  width: 170\n\nRow\n  gap: 10\n  fill: navy\n  font: 12\n  margin: 12\nBox\n  columns: 2\n  font: 9\n  fill: mist\nFirst story with enough words to run across two columns.\nBox\nSecond\nEnd Row\n\nNext",
    );
    let [a, b, c] = p.blocks.as_slice() else {
        panic!()
    };
    mm(a.frame.rect.x, 12.);
    mm(a.frame.rect.w, 80.);
    mm(b.frame.rect.x, 102.);
    mm(a.frame.gap, 4.);
    mm(a.frame.column_width(), 38.);
    assert_eq!((a.frame.columns, b.frame.columns), (2, 1));
    assert_eq!(
        (a.frame.sizes.body, b.frame.sizes.body, c.frame.sizes.body),
        (9., 12., 10.)
    );
    assert_eq!(b.frame.fill, Some(NAVY));
    assert_ne!(a.frame.fill, b.frame.fill);
    assert_ne!(b.frame.fill, c.frame.fill);
    mm(c.frame.rect.w, 170.);
    mm(c.frame.rect.x, 14.);
    mm(c.frame.rect.y - a.frame.rect.y - a.frame.rect.h, 8.);
}

#[test]
fn automatic_height_uses_tallest_and_realigns_without_rewrapping() {
    let src = "Row\nBox\n  valign: top\nA\nBox\n  valign: middle\nA\nBox\n  valign: bottom\nA\nBox\nA story that wraps into several lines and gives this row its height.\nEnd Row\nBox\nAfter";
    let p = layout(src);
    let [a, b, c, d, after] = p.blocks.as_slice() else {
        panic!()
    };
    assert!(d.lines.len() > 2);
    for block in [a, b, c] {
        assert_eq!(block.frame.rect.h, d.frame.rect.h);
    }
    let ys = [a, b, c].map(|block| block.lines[0].y);
    assert!(ys[2] > ys[1] && (ys[2] + ys[0] - 2. * ys[1]).abs() < 0.001);
    mm(after.frame.rect.y - d.frame.rect.y - d.frame.rect.h, 6.);
    let larger = layout(&src.replace("A story", &"A story ".repeat(15)));
    assert!(larger.blocks[4].frame.rect.y > after.frame.rect.y);
}

#[test]
fn fixed_heights_and_absolute_placement_reserve_the_whole_row() {
    let src = "Row\n  at: 10, 30\n  size: 150, 45\n  gap: 0\nBox\n  height: 32\nA\nBox\n  height: 15\nB\nEnd Row\nBox\nC";
    let p = layout(src);
    let [a, b, c] = p.blocks.as_slice() else {
        panic!()
    };
    mm(a.frame.rect.x, 10.);
    mm(b.frame.rect.x, 85.);
    mm(a.frame.rect.y, 30.);
    mm(b.frame.rect.y, 30.);
    mm(a.frame.rect.h, 32.);
    mm(b.frame.rect.h, 15.);
    mm(c.frame.rect.y, 81.);
    let p = layout(&src.replace("size: 150, 45", "width: 150"));
    mm(p.blocks[2].frame.rect.y, 68.);
    let p = layout(
        &src.replace("  height: 15\n", "")
            .replace("size: 150, 45", "width: 150"),
    );
    mm(p.blocks[1].frame.rect.h, 32.);
    let collision = Paper::layout(&src.replace("Box\nC", "Box\n  at: 20, 68\nC"));
    assert!(collision.issues[0].message.contains("Overlaps"));
}

#[test]
fn errors_are_local_and_never_export_partial_content() {
    for (src, line, expected) in [
        ("Row\nEnd Row", 1, "at least one"),
        ("End Row", 1, "no matching"),
        ("Row\nBox\nHello", 1, "Missing End Row"),
        ("Row\nRow\nBox\nEnd Row\nBox\nEnd Row", 2, "Nested"),
        ("Row\nOops\nBox\nEnd Row", 2, "Start a Box"),
        ("Row\n  widths: 1\nBox\nBox\nEnd Row", 2, "width entries"),
        (
            "Row\n  widths: 1, 2, 3\nBox\nBox\nEnd Row",
            2,
            "width entries",
        ),
        (
            "Row\n  widths: 100%, auto\nBox\nBox\nEnd Row",
            2,
            "No width",
        ),
        ("Row\n  widths: 90%, 30mm\nBox\nBox\nEnd Row", 2, "exceed"),
        ("Row\n  widths: 60%, 60%\nBox\nBox\nEnd Row", 2, "exceed"),
        ("Row\n  widths: 110%, auto\nBox\nBox\nEnd Row", 2, "100%"),
        ("Row\n  gap: 180\nBox\nBox\nEnd Row", 1, "gaps"),
        (
            "Row\n  height: 20\nBox\n  height: 30\nEnd Row",
            3,
            "height exceeds",
        ),
        ("Row\nBox\n  x: 20\nEnd Row", 3, "on the Row"),
        (
            "Row\nBox\n  width: auto\n  weight: 2\nEnd Row",
            4,
            "already set",
        ),
        ("Row\n  height: 3\nBox\nText\nEnd Row", 3, "Overflow"),
        (
            "Row\n  at: 16, 296\n  height: 20\nBox\nEnd Row",
            1,
            "outside",
        ),
    ] {
        let p = Paper::layout(src);
        assert!(
            p.issues
                .iter()
                .any(|e| e.line == line && e.message.contains(expected)),
            "{src}\n{:?}",
            p.issues
        );
        assert!(p.pdf("invalid").is_err());
    }
    for value in [
        "", "0", "-1", "-2mm", "NaN", "inf", "5pt", "0%", "?", "40 mm mm",
    ] {
        let p = Paper::layout(&format!("Row\n  widths: {value}, auto\nBox\nBox\nEnd Row"));
        assert_eq!(p.issues[0].line, 2, "{value}");
        assert!(p.pdf("invalid").is_err());
    }
}

#[test]
fn row_preview_matches_explicit_boxes_and_pdf_contains_only_stories() {
    let p = layout(
        "Defaults\n  margin: 16\n  gap: 5\nRow\n  height: 37\nBox\n  fill: mist\nWest\nBox\n  fill: mint\nEast\nBox\n  fill: sand\nSouth\nEnd Row",
    );
    let explicit = layout(
        "Box at 16 16 size 56 37 fill mist\nWest\nBox at 77 16 size 56 37 fill mint\nEast\nBox at 138 16 size 56 37 fill sand\nSouth",
    );
    assert_eq!(p.preview(840).pixels(), explicit.preview(840).pixels());
    let text = crate::native::pdfkit::pdf_page_text(&p.pdf("Example").unwrap(), 0);
    for name in ["West", "East", "South"] {
        assert_eq!(text.matches(name).count(), 1);
    }
    for token in ["Row", "Box", "height:", "fill:"] {
        assert!(!text.contains(token));
    }
    let example = layout(include_str!("../../tests/fixtures/Rows.md"));
    assert!(example.pdf("Print room").is_ok());
}

#[test]
fn combined_and_individual_dimensions_cannot_conflict_in_one_header() {
    for header in [
        "size: 140, 25\n  width: 90",
        "at: 20, 25\n  y: 90",
        "height: 5\n  size: 80, 15",
    ] {
        let page = Paper::layout(&format!("Row\n  {header}\nBox\nA\nEnd Row"));
        assert!(
            page.issues
                .iter()
                .any(|e| e.line == 3 && e.message.contains("already set"))
        );
    }
}

#[test]
fn resetting_dimensions_only_affects_the_current_row() {
    let p = layout(
        "Defaults\n  margin: 15\n  size: 150, 40\n  gap: 10\n\nRow\nBox\nA\nBox\nB\nEnd Row\n\nRow\n  height: auto\n  width: auto\nBox\nC\nBox\nD\nEnd Row\n\nBox\nE",
    );
    let [a, b, c, d, e] = p.blocks.as_slice() else {
        panic!()
    };
    for block in [a, b] {
        mm(block.frame.rect.w, 70.);
        mm(block.frame.rect.h, 40.);
    }
    for block in [c, d] {
        mm(block.frame.rect.w, 85.);
        assert!(block.frame.rect.h < 40. * MM);
    }
    mm(e.frame.rect.w, 150.);
    mm(e.frame.rect.h, 40.);
    mm(e.frame.rect.y - d.frame.rect.y - d.frame.rect.h, 6.);
}

#[test]
fn end_box_resumes_normal_markdown_in_preview_and_pdf() {
    let source = include_str!("../../tests/fixtures/Between.layout");
    let p = layout(source);
    let [before, card, after] = p.blocks.as_slice() else {
        panic!()
    };
    assert!(before.frame.fill.is_none());
    assert!(card.frame.fill.is_some());
    assert!(after.frame.fill.is_none());
    assert_eq!(after.frame.sizes.body, before.frame.sizes.body);
    assert_eq!(after.frame.pad, 0.);
    assert_eq!(after.frame.rect.x, before.frame.rect.x);
    mm(
        after.frame.rect.y - card.frame.rect.y - card.frame.rect.h,
        10.,
    );
    assert_eq!(
        after.frame.line,
        source
            .lines()
            .position(|l| l == "# Along the quay")
            .unwrap()
            + 1
    );
    let explicit = layout(&source.replace("End Box", "Box"));
    assert_eq!(p.preview(840).pixels(), explicit.preview(840).pixels());
    let text = crate::native::pdfkit::pdf_page_text(&p.pdf("Between").unwrap(), 0);
    assert!(text.contains("Ferry update") && text.contains("Along the quay"));
    assert!(!text.contains("End Box"));
    let old = layout(&source.replace("End Box", ""));
    assert_eq!(old.blocks.len(), 2);
    assert!(old.blocks[1].frame.text.contains("Along the quay"));
}

#[test]
fn end_box_in_a_row_still_requires_end_row() {
    let doc = "Row\nBox\nFirst\nEnd Box\nBox\nSecond\nEnd Box\nEnd Row\nBelow";
    let p = layout(doc);
    assert_eq!(p.blocks.len(), 3);
    assert_eq!(p.blocks[0].frame.rect.y, p.blocks[1].frame.rect.y);
    let bad = Paper::layout(&doc.replace("End Row", "Outside\nEnd Row"));
    assert_eq!(bad.issues[0].line, 8);
    assert!(bad.issues[0].message.contains("End Row"));
    assert!(bad.pdf("Row").is_err());
}

#[test]
fn size_components_reset_defaults_independently_and_keep_decimal_commas() {
    for pair in ["auto, 50", ", 50", ",50", ",50,0", "AUTO, 50,0"] {
        let page = layout(&format!(
            "Defaults\n  margin: 18\n  size: 80, 24\nBox\n  size: {pair}\nBox\nNext"
        ));
        let a = &page.blocks[0].frame;
        mm(a.rect.x, 18.);
        mm(a.rect.w, 174.);
        mm(a.rect.h, 50.);
        mm(page.blocks[1].frame.rect.w, 80.);
        mm(page.blocks[1].frame.rect.h, 24.);
    }
    for pair in ["80.5, auto", "80,5, auto", "80,5,", "80.5,"] {
        let page = layout(&format!(
            "Defaults\n  height: 50\nBox\n  size: {pair}\nText"
        ));
        let a = &page.blocks[0].frame;
        mm(a.rect.w, 80.5);
        assert!(a.auto_height && a.rect.h < 50. * MM);
    }
    let page = layout(
        "Defaults\n  margin: 15\n  size: 120, 70\nRow\n  size: auto, auto\n  gap: 5\n  widths: 4, 2, 1\n  Box\n    size: auto, 20\n  Box\n    size: 40, auto\n  Box\n    size: , 10\nEnd Row",
    );
    for (block, height) in page.blocks.iter().zip([20., 20., 10.]) {
        mm(block.frame.rect.h, height);
    }
    mm(page.blocks[0].frame.rect.w, 65.);
    mm(page.blocks[1].frame.rect.w, 40.);
    mm(page.blocks[2].frame.rect.w, 65.);
    for prop in [
        "size: ,",
        "size: auto",
        "size: auto, 0",
        "size: -2, auto",
        "size: 30, , 40",
        "at: auto, 20",
        "at: , 30",
    ] {
        let p = Paper::layout(&format!("Box\n  {prop}\nTest"));
        assert_eq!(p.issues[0].line, 2);
        assert!(p.pdf("Invalid").is_err());
    }
    let overflow = Paper::layout("Box\n  size: auto, 1\nText");
    assert!(overflow.pdf("Too small").is_err());
}
