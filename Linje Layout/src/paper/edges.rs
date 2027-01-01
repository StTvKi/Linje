use super::*;

fn layout(source: &str) -> Paper {
    let page = Paper::layout(source);
    assert!(page.issues.is_empty(), "{:?}", page.issues);
    page
}

fn mm(points: f64, expected: f64) {
    assert!(
        (points / MM - expected).abs() < 1e-6,
        "{} != {expected}",
        points / MM
    );
}

#[test]
fn edges_inherit_per_property_and_can_be_removed_locally() {
    let page = layout(
        "Defaults\n  border: navy\n  border width: 0,8\n  accent: 006BE8\nRow\n  border style: dotted\n  accent side: top\nBox\n  border: none\n  accent: none\nOne\nBox\nTwo\nEnd Row\nBox\nThree",
    );
    let [a, b, c] = page.blocks.as_slice() else {
        panic!()
    };
    assert_eq!(a.frame.decoration.border, None);
    assert_eq!(a.frame.decoration.accent, None);
    mm(a.frame.pad, 0.);
    mm(b.frame.pad, 0.);
    mm(a.frame.insets().left, 0.8);
    assert_eq!(b.frame.decoration.accent, Some([0, 107, 232]));
    assert_eq!(b.frame.decoration.border_style, BorderStyle::Dotted);
    mm(b.frame.insets().top, 0.8);
    mm(b.frame.insets().left, 0.8);
    assert_eq!(c.frame.decoration.border_style, BorderStyle::Solid);
    assert_eq!(c.frame.decoration.border, Some(NAVY));
    mm(c.frame.insets().left, 0.8);
    mm(c.frame.insets().top, 0.8);
    assert_eq!(a.frame.rect.h, b.frame.rect.h);
}

#[test]
fn accents_reserve_space_on_their_own_side_in_columns_and_flow() {
    let src = "Box\n  at: 10, 10\n  width: 140\n  border: navy\n  border width: 1\n  pad: 3\n  columns: 2\n  gap: 6\n  accent: gold\n  accent width: 6\n  accent side: left\nOne\nBox\nNext";
    let left = layout(src);
    for side in ["left", "right", "top", "bottom"] {
        let page = layout(&src.replace("left", side));
        let [a, b] = page.blocks.as_slice() else {
            panic!()
        };
        let vertical = matches!(side, "left" | "right");
        mm(a.frame.column_width(), if vertical { 60. } else { 63. });
        mm(a.lines[0].x, if side == "left" { 20. } else { 14. });
        mm(
            a.lines[0].y - left.blocks[0].lines[0].y,
            if side == "top" { 6. } else { 0. },
        );
        mm(
            a.frame.rect.h - left.blocks[0].frame.rect.h,
            if vertical { 0. } else { 6. },
        );
        mm(b.frame.rect.y - a.frame.rect.y - a.frame.rect.h, 6.);
    }
}

#[test]
fn paint_follows_the_rounded_outline_on_all_four_edges() {
    let src = "Box\n  at: 10, 10\n  size: 80, 40\n  radius: 8\n  fill: mist\n  border: navy\n  border width: 2\n  accent: gold\n  accent side: left\n";
    for (side, point) in [
        ("left", (14, 30)),
        ("right", (86, 30)),
        ("top", (50, 14)),
        ("bottom", (50, 46)),
    ] {
        let page = layout(&src.replace("left", side));
        let image = page.preview(840);
        let rgb = |(x, y): (usize, usize)| image[(4 * x, 4 * y)].to_array()[..3].to_vec();
        assert_eq!(rgb((11, 11)), WHITE);
        assert_eq!(rgb((50, 11)), NAVY);
        assert_eq!(rgb((50, 30)), [229, 237, 244]);
        assert_eq!(rgb(point), [243, 186, 76], "{side}");
        assert_eq!(rgb((91, 30)), WHITE);
    }
}

#[test]
fn dashed_and_dotted_borders_leave_gaps_and_export_searchable_text() {
    let mut counts = Vec::new();
    for style in ["solid", "dashed", "dotted"] {
        let page = layout(&format!(
            "Box\n  at: 10, 10\n  size: 120, 40\n  border: black\n  border width: 1\n  border style: {style}\nSample"
        ));
        let image = page.preview(840);
        counts.push((50..510).filter(|x| image[(*x, 42)].r() < 128).count());
    }
    assert_eq!(counts[0], 460);
    assert!(
        counts[0] > counts[1] && counts[1] > counts[2] && counts[2] > 0,
        "{counts:?}"
    );
    let page = layout(include_str!("../../tests/fixtures/Edges.layout"));
    let text = crate::native::pdfkit::pdf_page_text(&page.pdf("Edges").unwrap(), 0);
    assert!(text.contains("design walk") && text.contains("STUDIO PASS"));
    assert!(!text.contains("accent side"));
}

#[test]
fn invalid_or_oversized_edges_block_export() {
    for prop in [
        "border: unknown",
        "accent: nope",
        "border width: -1",
        "accent width: 0",
        "accent side: middle",
        "border style: broken",
    ] {
        let p = Paper::layout(&format!("Box\n  {prop}\nHello"));
        assert_eq!(p.issues[0].line, 2);
        assert!(p.pdf("Invalid").is_err());
    }
    for props in [
        "border: navy\n  border width: 10",
        "accent: blue\n  accent width: 45",
        "accent: teal\n  accent side: top\n  accent width: 9\n  pad: 5",
    ] {
        let p = Paper::layout(&format!("Box\n  size: 40, 20\n  {props}\nHello"));
        assert!(
            p.issues[0].message.contains("No room") || p.issues[0].message.contains("Overflow")
        );
        assert!(p.pdf("Too small").is_err());
    }
}

fn same_geometry(before: &Paper, after: &Paper) {
    assert!(after.issues.is_empty(), "{:?}", after.issues);
    assert_eq!(before.pages, after.pages);
    assert_eq!(before.blocks.len(), after.blocks.len());
    for (a, b) in before.blocks.iter().zip(&after.blocks) {
        assert_eq!(a.page, b.page);
        assert_eq!(a.frame.rect, b.frame.rect);
        assert_eq!(a.frame.column_width(), b.frame.column_width());
        assert_eq!(a.lines.len(), b.lines.len());
        for (x, y) in a.lines.iter().zip(&b.lines) {
            assert_eq!((x.x, x.y, x.width, x.height), (y.x, y.y, y.width, y.height));
        }
    }
}

#[test]
fn removing_the_first_fill_preserves_row_baselines_and_following_text() {
    let src = include_str!("../../tests/fixtures/Colors.layout");
    for (header, pad) in [
        ("\nRow", 0.),
        ("\nRow\n  pad: 5", 5.),
        ("  pad: 7\n\nRow\n  pad: auto", 0.),
    ] {
        let src = src.replacen("\nRow", header, 1);
        let before = layout(&src.replacen("  Box\n", "  Box\n    fill: mist\n", 1));
        let after = layout(&src);
        same_geometry(&before, &after);
        let first = &after.blocks[0].lines[0];
        mm(first.x - after.blocks[0].frame.rect.x, pad);
        for b in &after.blocks[1..3] {
            assert_eq!(first.y, b.lines[0].y);
            mm(b.lines[0].x - b.frame.rect.x, pad);
        }
        assert!(before.preview(420).pixels() != after.preview(420).pixels());
    }
}

#[test]
fn paint_changes_leave_cached_and_fresh_columns_and_page_breaks_identical() {
    let src = format!(
        "Defaults\n  mode: flow\n  paper: A5\n  fill: none\n  ink: auto\n  border: none\n  accent: none\nBox\n  columns: 2\n\n# Crossing\n{}\n\nBox\nNext",
        "A short walk from the old pier. ".repeat(240)
    );
    let before = layout(&src);
    assert!(before.pages > 1);
    for (key, color) in [
        ("fill: none", "fill: navy"),
        ("ink: auto", "ink: blue"),
        ("border: none", "border: teal"),
        ("accent: none", "accent: gold"),
    ] {
        let changed = src.replace(key, color);
        let cached = Paper::layout_at(&changed, None, Some(&before));
        let fresh = layout(&changed);
        same_geometry(&before, &cached);
        same_geometry(&before, &fresh);
        assert!(std::rc::Rc::ptr_eq(
            &before.blocks[0].lines[0].native,
            &cached.blocks[0].lines[0].native
        ));
        assert!(
            before.preview(320).pixels() != cached.preview(320).pixels(),
            "{key}"
        );
        for page in 0..fresh.pages {
            assert_eq!(
                cached.preview_page(page, 320).pixels(),
                fresh.preview_page(page, 320).pixels()
            );
        }
    }
}

#[test]
fn shape_outline_and_legacy_fill_are_paint_only() {
    for &(shape, _) in SHAPES {
        let plain = format!("Box at 18 18 size 80 60 shape {shape} align left valign top\nLabel");
        let painted = plain.replace("top", "top fill mint");
        let before = layout(&plain);
        let after = layout(&painted);
        same_geometry(&before, &after);
        assert!(before.preview(420).pixels() != after.preview(420).pixels());
    }
}

#[test]
fn explicit_widths_reserve_space_until_reset_independently_of_paint() {
    let src = "Defaults\n  border width: 1\n  accent width: 4\nStyle Note\n  accent: teal\nRow\n  border: navy\n  pad: 3\nBox Note\n  accent: none\n  border: none\nFirst\nBox Note\nSecond\nEnd Row";
    let p = layout(src);
    for b in &p.blocks {
        mm(b.frame.insets().left, 8.);
        mm(b.frame.insets().right, 4.);
    }
    same_geometry(&p, &layout(&src.replace("none", "blue")));
    let reset = layout(&src.replace(
        "  accent: none",
        "  accent width: auto\n  border width: auto",
    ));
    mm(reset.blocks[0].frame.insets().left, 3.);
    mm(reset.blocks[1].frame.insets().left, 8.);
}

#[test]
fn square_backgrounds_and_strokes_keep_pdfkit_row_reading_order() {
    let src = include_str!("../../tests/fixtures/Colors.layout");
    for paint in [
        "fill: none",
        "fill: navy",
        "border: navy",
        "border: navy\n    border style: dotted",
        "accent: teal",
    ] {
        let page = layout(&src.replacen("  Box\n", &format!("  Box\n    {paint}\n"), 1));
        let text = crate::native::pdfkit::pdf_page_text(&page.pdf("Colors").unwrap(), 0);
        assert_eq!(
            text.split_whitespace().collect::<Vec<_>>(),
            ["First", "Second", "Third", "Below"],
            "{paint}"
        );
    }
}

#[test]
fn dividers_respect_margins_flow_and_thickness_in_preview_and_pdf() {
    let src = "Defaults\n  margin: 18\n  mode: flow\n  pad: 4\n  border: navy\n  border width: 2\n  radius: 6\nBox\n  fill: black\n  line style: solid\nEnd Box\nBox\nAfter";
    let initial = layout(src);
    let mut counts = Vec::new();
    for style in ["solid", "dashed", "dotted"] {
        let text = src.replace("solid", style);
        let page = layout(&text);
        let line = &page.blocks[0].frame;
        mm(line.rect.w, 174.);
        mm(line.rect.h, 0.5);
        mm(line.rect.x, 18.);
        mm(page.blocks[1].frame.rect.y, 24.5);
        mm(page.blocks[1].frame.pad, 4.);
        let bitmap = page.preview(1680);
        let cached = Paper::layout_at(&text, None, Some(&initial));
        assert_eq!(bitmap.pixels(), cached.preview(1680).pixels());
        counts.push((144..1536).filter(|x| bitmap[(*x, 146)].r() < 128).count());
        assert!(
            crate::native::pdfkit::pdf_page_text(&page.pdf("Lines").unwrap(), 0).contains("After")
        );
    }
    assert!(
        counts[0] == 1392 && counts[0] > counts[1] && counts[1] > counts[2] && counts[2] > 0,
        "{counts:?}"
    );
    let page = layout(
        "Defaults\n  mode: flow\nBox\n  height: 258\nBox\n  size: auto, 1\n  line style: dotted\n  fill: teal\nEnd Box",
    );
    assert_eq!(page.pages, 2);
    mm(page.blocks[1].frame.rect.y, 18.);
    mm(page.blocks[1].frame.rect.h, 1.);
    for src in [
        "Box\n  line style: wavy",
        "Defaults\n  line style: solid",
        "Row\n  Box\n    line style: solid\nEnd Row",
        "Box\n  line style: dashed\n\nKeep this text",
        "Box\n  line style: solid\n  image: x.png",
    ] {
        assert!(Paper::layout(src).pdf("Invalid").is_err(), "{src}");
    }
}

#[test]
fn divider_image_settings_are_validated_before_resetting_appearance() {
    for property in [
        "image alt: Museum",
        "image decorative: yes",
        "image height: auto",
        "fit: contain",
    ] {
        for (src, line) in [
            (
                format!("Box\n  line style: solid\n  {property}\nEnd Box"),
                3,
            ),
            (
                format!("Layers\n  Box\n    {property}\n    line style: dotted\nEnd Layers"),
                3,
            ),
        ] {
            let paper = Paper::layout(&src);
            assert!(
                paper.issues.iter().any(|issue| issue.line == line),
                "{src} {:?}",
                paper.issues
            );
            assert!(paper.pdf("Invalid").is_err(), "{src}");
        }
    }
}
