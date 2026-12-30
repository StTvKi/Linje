pub use ark_desktop::calculations::Preview;
#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::notebook::Layout;
    use crate::editor::notebook::calculate;
    use crate::{document::PaperSize, editor::notebook::STYLES};

    #[test]
    #[ignore = "measure notebook evaluation and page layout in release mode"]
    fn notebook_performance() {
        use std::time::Instant;

        let layout = Layout::default();
        println!("rows,pages,calculate_ms,compose_ms");
        for count in [100, 500, 1000] {
            let source = (1..=count)
                .map(|i| format!("Post {i} = {i} * 25 kr"))
                .collect::<Vec<_>>()
                .join("\n");
            let mut calculation = [0.0; 7];
            let mut composition = [0.0; 7];
            let mut pages = 0;
            for run in 0..=7 {
                let start = Instant::now();
                let rows = calculate(&source, layout.digits);
                let elapsed = start.elapsed();
                assert_eq!(rows.len(), count);
                assert!(rows.iter().all(|r| r.calculation() && r.problem.is_empty()));
                let start = Instant::now();
                let preview = Preview::compose(&rows, &layout, "Budsjett.solve");
                let composed = start.elapsed();
                pages = preview.paper.page_count();
                if run > 0 {
                    calculation[run - 1] = elapsed.as_secs_f64() * 1000.;
                    composition[run - 1] = composed.as_secs_f64() * 1000.;
                }
            }
            calculation.sort_by(f64::total_cmp);
            composition.sort_by(f64::total_cmp);
            println!(
                "{count},{pages},{:.2},{:.2}",
                calculation[3], composition[3]
            );
        }
    }

    #[test]
    fn error_rows_leave_the_other_pages_navigable() {
        let source = format!(
            "Price=5+\nNext=Price*2\n\n// - Travel\n{}End=3*21",
            "2*4\n".repeat(150)
        );
        let rows = calculate(&source, None);
        let preview = Preview::compose(&rows, &Layout::default(), "Notes.solve");
        let page = |row: usize| {
            preview
                .paper
                .position_for_source(rows[row].source_start)
                .unwrap()
                .page
        };
        assert_eq!(page(0), 0);
        assert!(page(rows.len() - 1) > 1);
        assert_eq!(page(rows.len() - 1) + 1, preview.paper.page_count());
        assert!(preview.paper.pdf().unwrap().starts_with(b"%PDF"));
    }
    #[test]
    fn keep_notebook_tables_and_lists_with_their_introductions() {
        for style in STYLES {
            for letter in [false, true] {
                for formulas in [false, true] {
                    let mut layout = Layout {
                        formulas,
                        ..Layout::default()
                    };
                    layout.page.document_style = Some(style);
                    layout.page.layout.paper = if letter {
                        PaperSize::Letter
                    } else {
                        PaperSize::A4
                    };
                    for body in [
                        "// - Example\n".repeat(12),
                        "// • Example\n\n".repeat(9) + "// • Final\n",
                        "10\n".repeat(17) + "! Total = sum()\n",
                    ] {
                        let source = format!(
                            "{}## Overview\n\n// Details:\n\n{body}",
                            "// Filler.\n".repeat(21)
                        );
                        let rows = calculate(&source, None);
                        let preview = Preview::compose(&rows, &layout, "Test.solve");
                        let page = |row: usize| {
                            preview
                                .paper
                                .position_for_source(rows[row].source_start)
                                .unwrap()
                                .page
                        };
                        assert_eq!(
                            page(21),
                            page(rows.len() - 2),
                            "{style:?} {letter} {formulas} {body}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_partial_page_can_hold_the_start_of_a_large_notebook_group() {
        for formulas in [true, false] {
            for list in [true, false] {
                let layout = Layout {
                    formulas,
                    ..Layout::default()
                };
                let body = if list {
                    "// - Timber\n".repeat(32)
                } else {
                    "Timber price = 1\n".to_owned() + &"Timber price + 2\n".repeat(27)
                };
                let source = format!("## Budget\nPlanned purchases.\nUse these figures.\n{body}");
                let compose = |text: &str| {
                    Preview::compose(&calculate(text, layout.digits), &layout, "Budget.solve")
                };
                assert_eq!(compose(&source).paper.page_count(), 1);
                let rows = calculate(
                    &format!("{}{source}", "// Filler.\n".repeat(16)),
                    layout.digits,
                );
                let preview = Preview::compose(&rows, &layout, "Budget.solve");
                let page = |row: usize| {
                    preview
                        .paper
                        .position_for_source(rows[row].source_start)
                        .unwrap()
                        .page
                };
                assert_eq!(page(16), 0);
                assert_eq!(page(21), 0);
                assert_eq!(page(16 + body.lines().count()), 1);
                let pdf = preview.paper.pdf().unwrap();
                for index in 0..2 {
                    let text = crate::native::pdf_page_text(&pdf, index);
                    assert_eq!(text.contains("Budget"), index == 0);
                    assert_eq!(text.contains("Result"), !list);
                    assert_eq!(text.contains("Calculation"), !list && formulas);
                }
            }
        }
    }

    #[test]
    fn styles_render_with_and_without_formulas() {
        let (text, mut layout) =
            Layout::decode(include_str!("../../examples/Measurements.solve")).unwrap();
        let rows = calculate(&text, layout.digits);
        for style in STYLES {
            layout.page.document_style = Some(style);
            for paper in [PaperSize::A4, PaperSize::Letter] {
                layout.page.layout.paper = paper;
                for shown in [true, false] {
                    layout.formulas = shown;
                    let p = Preview::compose(&rows, &layout, "Test.solve");
                    assert_eq!(p.paper.dimensions(), paper.dimensions());
                    let pdf = p.paper.pdf().unwrap();
                    let mut text = String::new();
                    for page in 0..p.paper.page_count() {
                        assert!(p.paper.preview(page, false, 512).width() > 0);
                        text.push_str(&crate::native::pdf_page_text(&pdf, page));
                    }
                    assert_eq!(text.contains("Calculation"), shown);
                    assert!(text.contains("30,00") && text.contains("ceiling"), "{text}");
                    if let Some(dir) = std::env::var_os("ARK_TALL_SAMPLES") {
                        let dir = std::path::PathBuf::from(dir);
                        std::fs::create_dir_all(&dir).unwrap();
                        let name = format!(
                            "Linje Solve-{}-{paper:?}-{}.pdf",
                            style.label(),
                            if shown { "full" } else { "results" }
                        );
                        std::fs::write(dir.join(name), pdf).unwrap();
                    }
                }
            }
        }
    }

    #[test]
    fn printed_rows_point_back_to_the_original_characters() {
        let text = format!(
            "# Målinger\n\n// Øst\n\n{}Siste = 2 + 3",
            "Høyde = 2 * 4\n".repeat(65)
        );
        let rows = calculate(&text, None);
        for formulas in [false, true] {
            let mut layout = Layout {
                formulas,
                ..Layout::default()
            };
            layout.page.contents = true;
            layout.page.title_page.enabled = true;
            let preview = Preview::compose(&rows, &layout, "Øst.solve");
            let paper = &preview.paper;
            let mut start = 0;
            for (row, line) in rows.iter().zip(text.lines()) {
                assert_eq!(row.source_start, start);
                if !line.is_empty() {
                    let at = paper.position_for_source(start).unwrap();
                    assert!(at.page >= 2);
                    assert_eq!(
                        paper.source_at(at.page, 50., at.y + 1.),
                        Some(start),
                        "{line}"
                    );
                }
                start += line.chars().count() + 1;
            }
        }
    }

    #[test]
    fn docx_keeps_notebook_tables_notes_and_distinct_charts() {
        use std::io::Write;
        let text = "# Kurs ø\nNord = 2 kr[^1]\nSør = Nord * 3\n\n// @chart Nord, Sør\n// @line Nord, Sør\n// @grouped Sør, Nord\n\n[^1]: Anslag";
        let mut layout = Layout {
            digits: Some(1),
            columns: Some(["Post", "Regnestykke", "Beløp"].map(String::from)),
            ..Layout::default()
        };
        layout.page.header.left = "{pdf.author} · {filename}".into();
        layout.page.pdf_metadata.author = "Bjørn".into();
        let rows = calculate(text, layout.digits);
        assert!(rows.iter().all(|r| r.problem.is_empty()));
        for (formulas, language, tag) in [(true, "nb", "nb-NO"), (false, "en", "en-US")] {
            layout.formulas = formulas;
            layout.page.pdf_metadata.language = language.into();
            let bytes = crate::calculations::word(&rows, &layout, "Kurs ø.solve").unwrap();
            let xml = String::from_utf8_lossy(&bytes);
            assert!(xml.contains(&format!(r#"<w:lang w:val="{tag}"/>"#)));
            for expected in [
                "Kurs ø.solve",
                "Linje Solve Table Header",
                "Bjørn",
                "Beløp",
                "6,0 kr",
                "Anslag",
                "<w:footnoteReference ",
                "<w:tbl>",
                "word/media/image3.png",
            ] {
                assert!(xml.contains(expected), "Missing {expected}");
            }
            assert_eq!(xml.matches("<w:drawing>").count(), 3);
            assert_eq!(xml.contains("Regnestykke"), formulas);
            assert_eq!(xml.contains("Nord × 3"), formulas);
            assert!(!xml.contains("@grouped") && !xml.contains("// tall-layout"));
            if formulas && let Some(folder) = std::env::var_os("ARK_DOCX_SAMPLES") {
                let path = std::path::PathBuf::from(folder).join("Solve kurs ø.docx");
                std::fs::File::create_new(path)
                    .unwrap()
                    .write_all(&bytes)
                    .unwrap();
            }
        }
    }

    #[test]
    fn structure_and_measurements_round_trip_into_pdf() {
        let mut layout = Layout::default();
        layout.page.layout.landscape = true;
        layout.page.layout.paper = PaperSize::A5;
        layout.page.title_page.enabled = true;
        layout.page.title_page.title = "Estimate".into();
        layout.page.contents = true;
        layout.page.contents_title = "Oversikt".into();
        layout.page.numbered_headings = true;
        layout.page.layout.left = Some(70.);
        layout.page.layout.body_size = Some(12.);
        layout.page.header.left = "{pdf.number} · {pdf.author}".into();
        layout.page.pdf_metadata.number = "B-42".into();
        layout.page.pdf_metadata.language = "nb".into();
        layout.page.pdf_metadata.author = "Bjørn".into();
        layout.page.footer.center = "{page} of {pages}".into();
        layout.digits = None;
        let body = "# First\nCost = 5(5+6)\n## Second\n10 km = convert(10; km; mi)";
        let (text, opened) = Layout::decode(&layout.encode(body)).unwrap();
        assert_eq!(layout, opened);
        let preview = Preview::compose(&calculate(&text, opened.digits), &opened, "Test.solve");
        let paper = &preview.paper;
        assert!(paper.dimensions().0 > paper.dimensions().1);
        assert_eq!(paper.page_count(), 3);
        let pdf = paper.pdf().unwrap();
        assert!(crate::native::pdf_page_text(&pdf, 0).contains("Estimate"));
        assert!(crate::native::pdf_page_text(&pdf, 1).contains("Oversikt"));
        let last = crate::native::pdf_page_text(&pdf, 2);
        assert!(
            last.contains("B-42") && last.contains("Bjørn") && !last.contains("{pdf."),
            "{last}"
        );
        assert!(
            last.contains("55") && last.contains("3 of 3") && last.contains("1.1"),
            "{last}"
        );
    }
}
