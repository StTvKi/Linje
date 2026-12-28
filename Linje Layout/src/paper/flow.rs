use super::*;

/// Consume measured lines once, even for a many-page paragraph. Every pass
/// consumes at least one line, advances from a partial page, or reports failure.
pub(super) fn fragments(
    mut frame: Frame,
    lines: Vec<Line>,
    mut y: f64,
    mut page: usize,
    sheet: Page,
    issues: &mut Vec<Issue>,
) -> Vec<Block> {
    let margin = frame.rect.y;
    let inset = frame.insets();
    let mut story = Some(std::mem::take(&mut frame.text));
    let mut remaining = lines.into_iter();
    let mut result = Vec::new();
    while remaining.len() > 0 {
        let available = sheet.height - margin - y - inset.top - inset.bottom;
        let fit = |keep| {
            pack(remaining.as_slice(), available, frame.columns, keep)
                .last()
                .map_or(0, |c| c.0)
        };
        let mut count = fit(true);
        if count == 0 && y > margin {
            page += 1;
            y = margin;
            continue;
        }
        if count == 0 {
            count = fit(false);
        }
        if count == 0 {
            issues.push(Issue {
                line: frame.line,
                message:
                    ark_desktop::locale::pick("A line cannot fit on an empty page. Reduce padding or widen the text area.", "En linje får ikke plass på en tom side. Reduser innvendig marg eller utvid tekstområdet.")
                        .into(),
            });
            break;
        }
        let mut part = frame.clone();
        part.text = story.take().unwrap_or_default();
        part.rect.y = y;
        part.rect.h = sheet.height - margin - y;
        let mut lines: Vec<_> = remaining.by_ref().take(count).collect();
        if let Err(message) = place(&mut part, &mut lines, sheet) {
            issues.push(Issue {
                line: part.line,
                message,
            });
        }
        result.push(Block {
            photo: None,
            page,
            group_line: part.line,
            group_rect: part.rect,
            hidden_lines: 0,
            frame: part,
            lines,
        });
        y = margin;
        page += 1;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    const FLOW: &str = "Defaults\n  mode: flow\n";
    #[test]
    fn bookmarks_follow_wrapped_titles_and_cached_page_breaks() {
        let title = "På **brygga** ved den gamle stasjonen på den andre siden av elva";
        let intro = "Box\n  height: 15\n\nIntro";
        let src = format!(
            "{FLOW}{intro}\n\nBox\n  columns: 2\n\n## {title}\n\n{}\n\n##### Siste del\n\nSlutt\n\n##### Siste del\n\nTekst\n\n# Ny del",
            "Tekst i to spalter. ".repeat(700)
        );
        let original = Paper::layout(&src);
        let edited = src.replace("height: 15", "height: 250");
        let cached = Paper::layout_at(&edited, None, Some(&original));
        let fresh = Paper::layout(&edited);
        assert!(cached.issues.is_empty(), "{:?}", cached.issues);
        assert!(cached.pages > 1);
        assert_eq!(original.bookmarks()[0].page, 0);
        assert!(cached.blocks.iter().flat_map(|b| &b.lines).any(|l| {
            l.tag.continued && matches!(l.tag.role, ark_desktop::pdf::TextRole::Heading(2))
        }));
        let marks = cached.bookmarks();
        assert_eq!(marks[0].page, 1);
        assert_eq!(
            marks
                .iter()
                .map(|m| (m.title.as_str(), m.level))
                .collect::<Vec<_>>(),
            [
                (
                    "På brygga ved den gamle stasjonen på den andre siden av elva",
                    2
                ),
                ("Siste del", 5),
                ("Siste del", 5),
                ("Ny del", 1)
            ]
        );
        assert!(marks[1].page > marks[0].page);
        for (a, b) in marks.iter().zip(fresh.bookmarks()) {
            assert_eq!((a.page, a.x, a.y), (b.page, b.x, b.y));
        }
        let bytes = cached.pdf("Tittel").unwrap();
        let info = ark_desktop::pdf::inspect(&bytes).unwrap();
        assert_eq!(info["bookmarks"], true);
        assert_eq!(
            info["headings"]["by_level"],
            serde_json::json!([2, 2, 0, 0, 0, 0])
        );
        let doc = lopdf::Document::load_mem(&bytes).unwrap();
        let root = doc
            .catalog()
            .unwrap()
            .get_deref(b"Outlines", &doc)
            .unwrap()
            .as_dict()
            .unwrap();
        let first = root.get_deref(b"First", &doc).unwrap().as_dict().unwrap();
        assert_eq!(
            lopdf::decode_text_string(first.get(b"Title").unwrap()).unwrap(),
            marks[0].title
        );
        let child = first.get_deref(b"First", &doc).unwrap().as_dict().unwrap();
        assert!(child.has(b"Next"));
        let target = child
            .get_deref(b"Dest", &doc)
            .or_else(|_| {
                child
                    .get_deref(b"A", &doc)?
                    .as_dict()?
                    .get_deref(b"D", &doc)
            })
            .unwrap()
            .as_array()
            .unwrap();
        assert_eq!(
            target[0].as_reference().unwrap(),
            doc.get_pages()[&(marks[1].page as u32 + 1)]
        );
        assert_eq!(target[1].as_name().unwrap(), b"XYZ");
        assert!(
            (target[3].as_float_f64().unwrap() - (cached.sheet.height - marks[1].y)).abs() < 0.1
        );
        assert!(target[4] == lopdf::Object::Null || target[4].as_float_f64().ok() == Some(0.));
    }

    #[test]
    fn bookmarks_only_use_explicit_headings_and_keep_rotated_labels_together() {
        let plain = Paper::layout("Box\n\n**Large text**\n\n~~~\n# Example\n~~~");
        assert!(plain.bookmarks().is_empty());
        assert_eq!(
            ark_desktop::pdf::inspect(&plain.pdf("Empty").unwrap()).unwrap()["bookmarks"],
            false
        );
        let rotated =
            Paper::layout("Box\n  size: 75, 75\n  rotation: 90\n  opacity: 80%\n\n### Øst");
        let marks = rotated.bookmarks();
        let area = rotated.blocks[0].frame.rect;
        assert_eq!(marks.len(), 1);
        assert_eq!((marks[0].x, marks[0].y), (area.x, area.y));
        assert!(rotated.pdf("Rotated").is_ok());
    }

    #[test]
    fn flowing_story_is_searchable_once_in_reading_order() {
        let story = (0..340)
            .map(|i| format!("Token{i:04} is here.\n\n"))
            .collect::<String>();
        let src = format!(
            "{FLOW}Box\n  fill: mint\n  border: blue\n  accent: coral\n  pad: 7\n  columns: 2\n\n{story}"
        );
        let paper = Paper::layout(&src);
        assert!(paper.issues.is_empty(), "{:?}", paper.issues);
        assert!(paper.pages > 3);
        assert_eq!(paper.words, 340 * 3);
        assert_eq!(
            Paper::layout_at(&src, None, Some(&paper)).words,
            paper.words
        );
        let bytes = paper.pdf("Report").unwrap();
        assert_eq!(crate::native::pdfkit::page_count(&bytes), paper.pages);
        let mut all = String::new();
        for page in 0..paper.pages {
            let b = &paper.blocks[page];
            assert_eq!(b.page, page);
            assert!(b.frame.rect.y + b.frame.rect.h <= Page::default().height - 18. * MM + 0.001);
            assert!(
                paper
                    .preview_page(page, 200)
                    .pixels()
                    .iter()
                    .any(|p| *p != eframe::egui::Color32::WHITE)
            );
            all.push_str(&crate::native::pdfkit::pdf_page_text(&bytes, page));
        }
        assert_eq!(all.matches("Token").count(), 340);
        for i in 0..340 {
            assert!(all.contains(&format!("Token{i:04}")));
        }
        assert!(
            Paper::layout(&src.replace("flow", "single"))
                .pdf("Single")
                .is_err()
        );
        assert_eq!(Paper::layout(&src.replace(&story, "Short")).pages, 1);
    }
    #[test]
    fn whole_rows_fixed_boxes_and_heading_pairs_move_together() {
        let src = format!(
            "{FLOW}Box\n  height: 245\nA\nBox\n# Hello\nNext\nRow\n  height: 230\nBox\nLeft\nBox\nRight\nEnd Row\nBox\n  height: 100\nEnd"
        );
        let paper = Paper::layout(&src);
        assert!(paper.issues.is_empty(), "{:?}", paper.issues);
        assert_eq!(
            paper.blocks.iter().map(|b| b.page).collect::<Vec<_>>(),
            [0, 1, 1, 1, 2]
        );
        assert_eq!(paper.blocks[1].lines.len(), 2);
    }
    #[test]
    fn oversized_rows_and_invalid_modes_fail_closed() {
        for src in [
            format!("{FLOW}Row\nBox\n{}\nEnd Row", "words ".repeat(5000)),
            format!("{FLOW}Box\n  height: 270\nA"),
            "Defaults\n  mode: next".into(),
            "Box\n  mode: flow".into(),
        ] {
            assert!(Paper::layout(&src).pdf("Invalid").is_err());
        }
    }
    #[test]
    fn long_paragraph_reflows_when_type_changes() {
        let src = format!(
            "{FLOW}Box\n  font: 10\n{}",
            "Some words about water. ".repeat(850)
        );
        let a = Paper::layout(&src);
        let b = Paper::layout(&src.replace("font: 10", "font: 16\n  body: Georgia"));
        assert!(a.pages > 1 && b.pages > a.pages && b.issues.is_empty() && a.issues.is_empty());
    }
}

// Check pagination independently of the platform rasterizer. A pixel
// difference alone cannot tell us whether a line moved to another page.
#[cfg(test)]
fn assert_same_flow(cached: &Paper, fresh: &Paper) {
    use crate::native::pdfkit;
    for paper in [cached, fresh] {
        assert!(paper.issues.is_empty(), "{:?}", paper.issues);
    }
    assert_eq!(cached.pages, fresh.pages);
    assert_eq!(cached.blocks.len(), fresh.blocks.len());
    for (index, (a, b)) in cached.blocks.iter().zip(&fresh.blocks).enumerate() {
        assert_eq!(
            (a.page, a.frame.line, a.frame.rect, a.lines.len()),
            (b.page, b.frame.line, b.frame.rect, b.lines.len()),
            "block {index}"
        );
        for (i, (left, right)) in a.lines.iter().zip(&b.lines).enumerate() {
            let metrics = |l: &Line| (l.x, l.y, l.width, l.height, l.baseline, l.gap, l.keep_next);
            assert_eq!(metrics(left), metrics(right), "block {index}, line {i}");
            #[cfg(windows)]
            assert_eq!(
                left.native.logical_text(),
                right.native.logical_text(),
                "block {index}, line {i}"
            );
        }
    }
    let reused = cached.pdf("Reflow").unwrap();
    let clean = fresh.pdf("Reflow").unwrap();
    assert_eq!(pdfkit::page_count(&reused), cached.pages);
    assert_eq!(pdfkit::page_count(&clean), fresh.pages);
    for page in 0..fresh.pages {
        let expected = pdfkit::pdf_page_text(&clean, page);
        assert!(!expected.trim().is_empty(), "empty PDF page {}", page + 1);
        assert_eq!(
            pdfkit::pdf_page_text(&reused, page),
            expected,
            "PDF text on page {}",
            page + 1
        );
    }
}

#[cfg(test)]
fn assert_same_previews(cached: &Paper, fresh: &Paper) {
    for page in 0..fresh.pages {
        let expected = fresh.preview_page(page, 250);
        let actual = cached.preview_page(page, 250);
        assert_eq!(expected.resolution(), actual.resolution());
        // A blank page or the solid error placeholder must never pass by matching itself.
        for image in [&expected, &actual] {
            assert!(
                image.pixels().iter().any(|p| *p != image.pixels()[0]),
                "uniform preview on page {} ({:?})",
                page + 1,
                image.pixels()[0]
            );
        }
        if expected.pixels() != actual.pixels() {
            let different = expected
                .pixels()
                .iter()
                .zip(actual.pixels())
                .filter(|(a, b)| a != b)
                .count();
            // Repeat only to diagnose unstable rendering. A mismatch always fails.
            let stable_fresh = fresh.preview_page(page, 250).pixels() == expected.pixels();
            let stable_cached = cached.preview_page(page, 250).pixels() == actual.pixels();
            panic!(
                "Preview page {} differs at {different}/{} pixels despite equal layout and PDF text. Repeat matches fresh={stable_fresh}, cached={stable_cached}",
                page + 1,
                expected.pixels().len()
            );
        }
    }
}

#[test]
fn reused_story_rebreaks_after_earlier_text_grows() {
    let src = format!(
        "Defaults\n  mode: flow\nBox\nFirst\nBox\n  fill: mint\n{}",
        "A long sentence about the harbour. ".repeat(440)
    );
    let first = Paper::layout(&src);
    let changed = src.replace("First", &"First ".repeat(120));
    let cached = Paper::layout_at(&changed, None, Some(&first));
    let fresh = Paper::layout(&changed);
    assert!(cached.pages > 1);
    assert_ne!(first.blocks[1].lines.len(), cached.blocks[1].lines.len());
    assert!(std::rc::Rc::ptr_eq(
        &first.blocks[1].lines[0].native,
        &cached.blocks[1].lines[0].native
    ));
    assert_same_flow(&cached, &fresh);
    assert_same_previews(&cached, &fresh);
    // Shrinking the first box must pull text back from the continuation pages.
    let restored = Paper::layout_at(&src, None, Some(&cached));
    assert_same_flow(&restored, &first);
    assert_same_previews(&restored, &first);
    let changed = changed.replace("fill: mint", "fill: mint\n  body: Georgia\n  font: 14");
    let new = Paper::layout_at(&changed, None, Some(&cached));
    assert!(!std::rc::Rc::ptr_eq(
        &cached.blocks[1].lines[0].native,
        &new.blocks[1].lines[0].native
    ));
    assert_same_flow(&new, &Paper::layout(&changed));
}
