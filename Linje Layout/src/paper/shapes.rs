use super::*;
use crate::native::pdfkit;

#[test]
fn silhouettes_leave_white_corners_and_keep_searchable_labels_in_a_safe_area() {
    for name in ["circle", "ellipse", "diamond", "triangle"] {
        let p = Paper::layout(&format!(
            "Box\n  shape: {name}\n  fill: navy\n  at: 10, 10\n  size: 80, 60\n  border: teal\n  border width: 1\n\nLabel"
        ));
        assert!(p.issues.is_empty(), "{:?}", p.issues);
        let b = &p.blocks[0];
        let f = &b.frame;
        let inset = f.insets();
        let label = &b.lines[0];
        assert!((label.x + label.width / 2. - 50. * MM).abs() < 0.001);
        assert!(label.y - label.baseline >= f.rect.y + inset.top);
        if name == "triangle" {
            assert!(inset.top > 30. * MM && inset.left > 20. * MM);
        }
        if name == "circle" {
            assert_eq!(f.shape_rect().w, f.shape_rect().h);
        }
        let pixels = p.preview(840);
        let rgb = |x: usize, y: usize| pixels[(4 * x, 4 * y)].to_array()[..3].to_vec();
        assert_eq!(rgb(11, 11), WHITE);
        assert_eq!(
            rgb(11, 69),
            if name == "triangle" {
                [12, 103, 103]
            } else {
                WHITE
            }
        );
        assert_eq!(rgb(50, 30), NAVY);
        assert_eq!(
            rgb(14, 40),
            if name == "circle" || name == "triangle" {
                WHITE
            } else {
                NAVY
            }
        );
        assert!(pdfkit::pdf_page_text(&p.pdf("Label").unwrap(), 0).contains("Label"));
    }
}

#[test]
fn styled_shapes_move_with_a_row_and_keep_their_proportions() {
    let src = "Defaults\n  mode: flow\n  paper: A5\nStyle Badge\n  shape: circle\n  fill: mint\nBox\n  height: 145\nFirst\nRow\nBox Badge\nOne\nBox Badge\n  shape: ellipse\nTwo\nBox Badge\n  shape: triangle\nThree\nEnd Row\nAfter";
    let p = Paper::layout(src);
    assert!(p.issues.is_empty(), "{:?}", p.issues);
    let [_, a, b, c, after] = p.blocks.as_slice() else {
        panic!()
    };
    assert_eq!((a.page, b.page, c.page), (1, 1, 1));
    assert_eq!(a.frame.shape, Shape::Circle);
    assert_eq!(a.frame.rect.w, a.frame.rect.h);
    assert!(b.frame.rect.h < c.frame.rect.h && c.frame.rect.h < a.frame.rect.h);
    let center = |block: &Block| block.frame.rect.y + block.frame.rect.h / 2.;
    assert!((center(a) - center(b)).abs() < 0.001);
    assert!((center(a) - center(c)).abs() < 0.001);
    assert!(
        (b.lines[0].y - b.lines[0].baseline + b.lines[0].height / 2. - center(b)).abs() < 0.001
    );
    assert!(after.frame.rect.y > a.frame.rect.y + a.frame.rect.h);
    assert_eq!(after.frame.shape, Shape::Rectangle);
    let pdf = p.pdf("Shapes").unwrap();
    assert_eq!(pdfkit::page_count(&pdf), 2);
    assert!(pdfkit::pdf_page_text(&pdf, 1).contains("Three"));
}

#[test]
fn invalid_or_overfull_shapes_do_not_export_or_split() {
    for body in [
        "  shape: hexagon\nLabel".to_owned(),
        "  shape: diamond\n  width: 20\n  pad: 10\nLabel".to_owned(),
        format!(
            "  shape: triangle\n  width: 45\n{}",
            "long story ".repeat(80)
        ),
    ] {
        let p = Paper::layout(&format!("Defaults\n  mode: flow\nBox\n{body}"));
        assert_eq!(p.pages, 1);
        assert!(p.pdf("Bad shape").is_err());
    }
}

#[test]
fn tour_fits_portrait_and_reflows_in_landscape() {
    let portrait = Paper::layout(crate::EXAMPLE);
    assert_eq!(portrait.pages, 1);
    let wide =
        Paper::layout(&crate::EXAMPLE.replace("orientation: portrait", "orientation: landscape"));
    assert!(wide.issues.is_empty(), "{:?}", wide.issues);
    assert!(wide.sheet.width > wide.sheet.height);
    assert_eq!(wide.boxes, portrait.boxes);
    assert!(wide.pdf("Tour").is_ok());
}

#[test]
fn row_color_shows_through_shape_cells_at_the_final_row_height() {
    let src = include_str!("../../tests/fixtures/ShapeBackground.layout");
    let p = Paper::layout(src);
    assert!(p.issues.is_empty(), "{:?}", p.issues);
    let image = p.preview(840);
    let rgb = |x: usize, y: usize| image[(x * 4, y * 4)].to_array()[..3].to_vec();
    let night = [20, 40, 63];
    assert_eq!(rgb(147, 16), night); // outside the circle
    assert_eq!(rgb(170, 24), [243, 186, 76]);
    assert_eq!(rgb(170, 85), night); // below the shorter fixed box
    assert_eq!(rgb(170, 91), WHITE);
    assert_eq!(rgb(16, 97), NAVY);
    assert_eq!(rgb(105, 98), NAVY); // above the centered ellipse
    assert_eq!(rgb(105, 118), NAVY); // transparent interior
    assert_eq!(rgb(194, 155), NAVY);
    assert_eq!(rgb(16, 163), WHITE); // standalone circle
    assert_eq!(p.blocks[3].frame.text_color(false), WHITE);
    // The join at 146 mm falls inside a pixel at this scale.
    let scaled = p.preview(595);
    assert!((410..420).all(|x| scaled[(x, 226)].to_array()[..3] == night));
    let pdf = p.pdf("Night").unwrap();
    let text = pdfkit::pdf_page_text(&pdf, 0);
    for label in ["Moon", "East", "West", "South", "North"] {
        assert_eq!(text.matches(label).count(), 1);
    }
}

#[test]
fn shape_background_follows_flow_without_painting_gaps_or_inherited_shapes() {
    let src = "Defaults\n  mode: flow\n  margin: 10\n  gap: 10\n  fill: gold\nBox\n  height: 240\nFirst\nRow\n  fill: navy\nBox\n  shape: circle\n  fill: none\nText\nBox\n  shape: diamond\nLabel\nEnd Row";
    let before = Paper::layout(src);
    assert_eq!(before.pages, 2);
    let edit = src
        .replace("navy", "teal")
        .replace("Text", "Text in a circle");
    let changed = edit.replace("  gap: 10", "  font: 13\n  gap: 10");
    let p = Paper::layout_at(&changed, None, Some(&before));
    assert!(p.issues.is_empty(), "{:?}", p.issues);
    let fresh = Paper::layout(&changed);
    let image = p.preview_page(1, 840);
    assert_eq!(image.pixels(), fresh.preview_page(1, 840).pixels());
    let rgb = |x: usize, y: usize| image[(x * 4, y * 4)].to_array()[..3].to_vec();
    assert_eq!(rgb(11, 11), [12, 103, 103]);
    assert_eq!(rgb(105, 11), WHITE);
    assert_eq!(rgb(111, 11), WHITE);
    assert_eq!(rgb(155, 35), [12, 103, 103]);
    let defaults = Paper::layout(&src.replace("  fill: navy\n", ""));
    assert!(defaults.blocks[1].frame.cell_background.is_none());
}

#[test]
fn rotated_shapes_and_labels_share_page_geometry_and_selectable_text() {
    let p = Paper::layout(include_str!("../../tests/fixtures/Rotation.layout"));
    assert!(p.issues.is_empty(), "{:?}", p.issues);
    let image = p.preview(840);
    let rgb = |x: usize, y: usize| image[(4 * x, 4 * y)].to_array()[..3].to_vec();
    let gold = [243, 186, 76];
    let mint = [211, 238, 228];
    // The wide ends of the arrowheads occupy opposite corners.
    assert_eq!(rgb(21, 55), gold);
    assert_eq!(rgb(21, 35), NAVY);
    assert_eq!(rgb(141, 55), NAVY);
    assert_eq!(rgb(141, 35), gold);
    assert_eq!(rgb(105, 70), mint);
    assert_eq!(rgb(105, 20), NAVY);
    // The rotated rectangle leaves the row visible around its corners.
    assert_eq!(rgb(139, 87), [229, 237, 244]);
    assert_eq!(rgb(165, 90), [12, 103, 103]);
    let text = pdfkit::pdf_page_text(&p.pdf("Rotation").unwrap(), 0);
    let words = text.split_whitespace().collect::<String>();
    for label in ["Next", "Win", "Up"] {
        assert_eq!(words.matches(label).count(), 1, "{text}");
    }
    assert_eq!(words.matches("Linje").count(), 3, "{text}");
}

#[test]
fn angles_resolve_per_box_and_automatic_arrows_reserve_the_whole_turn() {
    let src = "Defaults\n  mode: flow\n  rotation: 5\nStyle Sign\n  shape: arrow\n  rotation: -90\n  text rotation: upright\nBox\n  rotation: 0\n  height: 210\nBefore\nRow\n  rotation: 180\n  text direction: vertical\nBox Sign\n  text direction: horizontal\nUp\nBox Sign\n  rotation: -12,5\n  text rotation: 0\nA\nBox\n  shape: star\nB\nEnd Row\nBox\n  width: 25\nAfter";
    let p = Paper::layout(src);
    assert!(p.issues.is_empty(), "{:?}", p.issues);
    let [_, a, b, c, after] = p.blocks.as_slice() else {
        panic!()
    };
    assert_eq!((a.page, b.page, c.page, after.page), (1, 1, 1, 1));
    let f = &a.frame;
    assert_eq!(
        (f.rotation, f.text_rotation, f.vertical),
        (-90., 90., false)
    );
    assert!((f.rect.h * 0.55 - f.rect.w).abs() < 0.001);
    assert!(after.frame.rect.y > f.rect.y + f.rect.h);
    assert_eq!((b.frame.rotation, b.frame.text_rotation), (-12.5, 0.));
    assert!(b.frame.vertical && c.frame.vertical);
    assert_eq!(c.frame.rotation, 180.);
    assert_eq!(after.frame.rotation, 5.);
    assert!(!after.frame.vertical);
    assert_eq!(after.frame.text_rotation, 0.);
}

#[test]
fn vertical_text_keeps_graphemes_spacing_and_cached_edits() {
    let src =
        "Box\n  width: 32\n  text direction: horizontal\n\n**A**\u{30a} 👩‍💻Ø\n\nEnd Box\nAfter";
    let original = Paper::layout(src);
    let vertical = src.replace("horizontal", "vertical");
    let p = Paper::layout_at(&vertical, None, Some(&original));
    assert!(p.issues.is_empty(), "{:?}", p.issues);
    let b = &p.blocks[0];
    assert_eq!(b.lines.len(), 4);
    assert_eq!(b.lines[1].width, 0.);
    assert!(b.lines.windows(2).all(|pair| pair[0].y < pair[1].y));
    assert!(
        b.lines
            .iter()
            .all(|l| { (l.x + l.width / 2. - b.frame.rect.x - b.frame.rect.w / 2.).abs() < 0.001 })
    );
    assert!(p.blocks[1].frame.rect.y > original.blocks[1].frame.rect.y);
    assert_eq!(
        p.preview(600).pixels(),
        Paper::layout(&vertical).preview(600).pixels()
    );
    for edit in [
        vertical.replace("width:", "font: 16\n  width:"),
        vertical.replace("width:", "body: Georgia\n  width:"),
        src.to_owned(),
    ] {
        let cached = Paper::layout_at(&edit, None, Some(&p));
        assert!(cached.issues.is_empty(), "{:?}", cached.issues);
        assert_eq!(
            cached.preview(600).pixels(),
            Paper::layout(&edit).preview(600).pixels()
        );
    }
}

#[test]
fn rotation_and_vertical_errors_block_export_without_changing_fixed_sizes() {
    for setting in [
        "rotation: NaN",
        "rotation: inf",
        "text rotation: left",
        "text direction: up",
    ] {
        let p = Paper::layout(&format!("Box\n  {setting}\nHello"));
        assert_eq!(p.issues[0].line, 2);
        assert!(p.pdf("Invalid").is_err());
    }
    for setting in [
        "text direction: vertical",
        "shape: star\n  rotation: -15",
        "shape: arrow\n  text rotation: 90",
    ] {
        let p = Paper::layout(&format!(
            "Defaults\n  mode: flow\nBox\n  size: 55, 32\n  {setting}\n\n{}",
            "A long label that cannot fit. ".repeat(4)
        ));
        assert_eq!(p.pages, 1);
        assert_eq!(p.blocks[0].frame.rect.h, 32. * MM);
        assert!(
            p.issues
                .iter()
                .any(|i| i.line == 3 && i.message.contains("Overflow")),
            "{setting} {:?}",
            p.issues
        );
        assert!(p.pdf("Overflow").is_err());
    }
}

#[test]
fn oblique_shapes_and_independently_turned_labels_stay_in_their_cells() {
    let check_corners = |outer: Rect, inner: Rect, angle: f64| {
        let (sin, cos) = angle.to_radians().sin_cos();
        let cx = inner.x + inner.w / 2.;
        let cy = inner.y + inner.h / 2.;
        for x in [-inner.w / 2., inner.w / 2.] {
            for y in [-inner.h / 2., inner.h / 2.] {
                let px = cx + x * cos - y * sin;
                let py = cy + x * sin + y * cos;
                assert!((outer.x - 0.001..=outer.x + outer.w + 0.001).contains(&px));
                assert!((outer.y - 0.001..=outer.y + outer.h + 0.001).contains(&py));
            }
        }
    };
    for &(shape, _) in SHAPES {
        for size in ["width: 85", "size: 85, 55"] {
            let p = Paper::layout(&format!(
                "Box\n  shape: {shape}\n  {size}\n  rotation: 32.5\n  text rotation: -67\n  accent width: 1\n\nX"
            ));
            assert!(p.issues.is_empty(), "{shape} {size} {:?}", p.issues);
            let f = &p.blocks[0].frame;
            if f.shape != Shape::Circle {
                check_corners(f.rect, f.shape_rect(), f.rotation);
            }
            check_corners(
                f.rect.inset(&f.safe_insets()),
                f.rect.inset(&f.insets()),
                f.text_rotation,
            );
        }
    }
}
