use super::*;
use crate::native::pdfkit;

const SAMPLE: &str = include_str!("../../tests/fixtures/Layers.layout");

fn mm(actual: f64, expected: f64) {
    assert!((actual / MM - expected).abs() < 0.0001, "{}", actual / MM);
}

#[test]
fn anchors_overhang_source_order_and_opacity_share_one_page() {
    let p = Paper::layout(SAMPLE);
    assert!(p.issues.is_empty(), "{:?}", p.issues);
    let [base, front, badge, after] = p.blocks.as_slice() else {
        panic!()
    };
    mm(base.frame.rect.y, 15.);
    mm(front.frame.rect.x, 100.);
    mm(front.frame.rect.w, 90.);
    mm(front.frame.rect.y, 50.);
    mm(badge.frame.rect.y, 50.);
    mm(after.frame.rect.y, 86.);
    let image = p.preview(840);
    let rgb = |x: usize, y: usize| image[(x * 4, y * 4)].to_array()[..3].to_vec();
    assert_eq!(rgb(90, 60), [0; 3]);
    assert!(rgb(140, 60).iter().all(|&c| (126..=129).contains(&c)));
    assert_eq!(rgb(170, 60), [243, 186, 76]);
    assert_eq!(rgb(140, 78), WHITE);
    let pdf = p.pdf("Layers").unwrap();
    let text = pdfkit::pdf_page_text(&pdf, 0);
    for word in ["Background", "Foreground", "Below"] {
        assert!(text.contains(word), "{text}");
    }
}

#[test]
fn layers_keep_together_and_reanchor_after_a_type_change() {
    let src = "Defaults\n  mode: flow\nBox\n  height: 240\nFirst\nLayers\n  font: 11\n  Box\n    width: 50%\n    pad: 12\n\n    One longer sentence to wrap when the font changes.\n  Box\n    anchor: bottom right\n    offset: -3, 2\n    size: 30, 12\n\n    Top\nEnd Layers\nAfter";
    let first = Paper::layout(src);
    let changed = src.replace("font: 11", "font: 16");
    let next = Paper::layout_at(&changed, None, Some(&first));
    assert!(next.issues.is_empty(), "{:?}", next.issues);
    assert_eq!(next.pages, 2);
    let [_, base, label, after] = next.blocks.as_slice() else {
        panic!()
    };
    assert_eq!((base.page, label.page, after.page), (1, 1, 1));
    mm(base.frame.rect.y, 18.);
    mm(
        label.frame.rect.y - base.frame.rect.y - base.frame.rect.h,
        -10.,
    );
    mm(after.frame.rect.y - label.frame.rect.y, 18.);
    assert!(after.frame.rect.y > first.blocks[3].frame.rect.y);
    let fresh = Paper::layout(&changed);
    assert_eq!(
        next.preview_page(1, 600).pixels(),
        fresh.preview_page(1, 600).pixels()
    );
    assert_eq!(pdfkit::page_count(&next.pdf("Together").unwrap()), 2);
}

#[test]
fn styles_opacity_and_offsets_are_local() {
    let src = "Defaults\n  opacity: 90%\nStyle Soft\n  opacity: 45%\nLayers\n  opacity: 70%\nBox Soft\n  height: 20\n  offset: 0, -3,5\nA\nBox Soft\n  opacity: 0%\nB\nBox\nC\nEnd Layers\nD";
    let p = Paper::layout(src);
    assert!(p.issues.is_empty(), "{:?}", p.issues);
    assert_eq!(
        p.blocks.iter().map(|b| b.frame.opacity).collect::<Vec<_>>(),
        [0.45, 0., 0.7, 0.9]
    );
    mm(p.blocks[0].frame.rect.y, 18.);
    mm(p.blocks[2].frame.rect.y, 21.5);
    mm(p.blocks[3].frame.rect.y, 47.5);
    let formatted = structure::format_document(src);
    assert_eq!(formatted, structure::format_document(&formatted));
    assert_eq!(
        p.preview(420).pixels(),
        Paper::layout(&formatted).preview(420).pixels()
    );
}

#[test]
fn invalid_layers_never_export_or_relax_external_collisions() {
    for (src, line) in [
        ("Layers\nBox\nHello", 1),
        ("Layers\nEnd Layers", 1),
        ("Layers\nBox\nEnd Row", 3),
        ("Layers\nRow\nBox\nEnd Row\nBox\nEnd Layers", 2),
        ("Layers\nBox\n  weight: 2\nEnd Layers", 3),
        ("Layers\nBox\n  anchor: west\nEnd Layers", 3),
        ("Layers\nBox\n  offset: 1\nEnd Layers", 3),
        ("Layers\nBox\n  offset: -1, 0\nEnd Layers", 2),
        (
            "Layers\n  height: 10\nBox\n  height: 10\n  offset: 0, 1\nEnd Layers",
            3,
        ),
        ("Layers\nBox\n  height: 1\nOverflow\nEnd Layers", 2),
        (
            "Layers\nBox\n  height: 25\nEnd Layers\nBox\n  at: 20, 22\nCollision",
            5,
        ),
        ("Box\n  anchor: center", 2),
        ("Row\nBox\n  offset: 1, 2\nEnd Row", 3),
        ("Defaults\n  opacity: 101%\nA", 2),
        ("Box\n  opacity: 70", 2),
        ("Box\n  opacity: -1%", 2),
    ] {
        let p = Paper::layout(src);
        assert!(
            p.issues.iter().any(|i| i.line == line),
            "{src} {:?}",
            p.issues
        );
        assert!(p.pdf("Invalid").is_err());
    }
}

#[test]
fn line_layer_uses_the_group_width_and_composites_over_the_background() {
    let src = "Layers\n  width: 120\nBox\n  height: 40\n  fill: black\nTitle\nBox\n  line style: solid\n  anchor: center\n  width: 50%\n  fill: white\n  opacity: 50%\nEnd Layers\nBelow";
    let p = Paper::layout(src);
    assert!(p.issues.is_empty(), "{:?}", p.issues);
    let line = &p.blocks[1].frame;
    mm(line.rect.h, 0.5);
    mm(line.rect.w, 60.);
    mm(line.rect.x, 48.);
    mm(line.rect.y, 37.75);
    let bitmap = p.preview(1680);
    assert!((126..=129).contains(&bitmap[(600, 304)].r()));
    assert_eq!(bitmap[(600, 312)].r(), 0);
    assert!(p.pdf("Line layer").is_ok());
}
