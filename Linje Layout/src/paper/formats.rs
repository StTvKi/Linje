use super::*;
use crate::native::pdfkit;

#[test]
fn paper_dimensions_drive_rows_preview_and_pdf_even_without_content() {
    for (header, width, height) in [
        ("", 210., 297.),
        ("  orientation: landscape\n  paper: a5", 210., 148.),
        ("  paper: A3\n  orientation: landscape", 420., 297.),
        ("  paper: Letter", 215.9, 279.4),
        ("  paper: 150, 150", 150., 150.),
        ("  paper: 190, 90", 190., 90.),
        ("  paper: 190, 90\n  orientation: portrait", 90., 190.),
    ] {
        for body in ["", "\nRow\nBox\nLeft\nBox\nRight\nEnd Row"] {
            let src = format!("Defaults\n  margin: 10\n{header}{body}");
            let p = Paper::layout(&src);
            assert!(p.issues.is_empty(), "{:?}", p.issues);
            if !body.is_empty() {
                assert!((p.blocks[0].frame.rect.w / MM - (width - 26.) / 2.).abs() < 0.001);
            }
            let image = p.preview(300);
            assert!((image.height() as f64 - 300. * height / width).abs() <= 1.);
            let (w, h) = pdfkit::media_size(&p.pdf("Paper").unwrap(), 0);
            assert!(
                (w - width * MM).abs() < 0.01 && (h - height * MM).abs() < 0.01,
                "{src}: {w} × {h}"
            );
        }
    }
}

#[test]
fn reorienting_reflows_cached_stories_and_every_pdf_page() {
    let src = format!(
        "Defaults\n  mode: flow\n  paper: A6\n  margin: 10\n\nBox\n\n{}",
        "A trip to the islands. ".repeat(200)
    );
    let portrait = Paper::layout(&src);
    let wide = src.replace("paper: A6", "paper: A6\n  orientation: landscape");
    let p = Paper::layout_at(&wide, None, Some(&portrait));
    let fresh = Paper::layout(&wide);
    assert!(p.pages > 1 && p.issues.is_empty());
    assert_ne!(p.blocks[0].frame.rect.w, portrait.blocks[0].frame.rect.w);
    let pdf = p.pdf("Wide").unwrap();
    assert_eq!(p.pages, pdfkit::page_count(&pdf));
    assert_eq!(p.pages, fresh.pages);
    for i in 0..p.pages {
        let (w, h) = pdfkit::media_size(&pdf, i);
        assert!((w - 148. * MM).abs() < 0.01 && (h - 105. * MM).abs() < 0.01);
        assert_eq!(
            p.preview_page(i, 250).pixels(),
            fresh.preview_page(i, 250).pixels()
        );
    }
}

#[test]
fn invalid_paper_or_margins_block_export_with_a_source_line() {
    for src in [
        "Defaults\n  paper: A8",
        "Box\n  orientation: landscape",
        "Row\n  paper: A5\nBox\nText\nEnd Row",
        "Defaults\n  orientation: east",
        "Defaults\n  paper: 40, 800",
        "Defaults\n  paper: 0, 0",
        "Defaults\n  margin: 55\n  paper: A6",
        "Defaults\n  paper: A3\n  paper: A5",
        "Defaults\n  orientation: portrait\n  orientation: landscape",
    ] {
        let p = Paper::layout(src);
        assert!(p.pdf("Invalid").is_err(), "{src}");
        assert!(p.issues[0].line >= 2);
    }
    assert!(
        Paper::layout("Defaults\n  margin: 110\n  paper: A3\n\nHello")
            .issues
            .is_empty()
    );
}
