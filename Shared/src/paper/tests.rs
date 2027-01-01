use super::*;
use crate::document::{DocumentStyle, MarginFields, TitlePage};
use FieldPosition::{Center, Left, Right};
use eframe::egui::Color32;

const WIDTH: f64 = 595.276;
const HEIGHT: f64 = 841.89;
const LEFT: f64 = 77.0;
const CONTENT: f64 = WIDTH - LEFT * 2.0;

const DATE: &str = "6. des. 2026";
const HEADER: f64 = 42.0;
const FOOTER: f64 = HEIGHT - 37.0;

#[test]
fn local_image_snapshot_ends_with_the_composition() {
    let path = std::env::temp_dir().join(format!("Linje layout ø {}.png", std::process::id()));
    image::RgbaImage::new(8, 8).save(&path).unwrap();
    let settings = Settings::default();
    let composer = Composer::new(&settings, None, None);
    let span = Span {
        image: Some(ImageSource::Local(path.clone())),
        ..Default::default()
    };
    assert!(composer.image(&span).is_some());
    std::fs::remove_file(&path).unwrap();
    assert!(composer.image(&span).is_some());
    assert!(Composer::new(&settings, None, None).image(&span).is_none());
    let doc = Document::from_markdown("![a](missing.png)\n\n![b](missing.png)");
    let blocks = crate::markdown::parse(&doc.text, Some(&path));
    let warnings = crate::export::located(&doc, &blocks, None);
    assert_eq!(warnings.len(), 2);
    assert_ne!(warnings[0].source, warnings[1].source);
}

#[test]
fn text_surrounding_missing_and_available_images_stays_in_reading_order() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/sample.md");
    let text = "Start ![MissingA](missing.png) middle ![PhotoA {width=40}](Writer.png) between ![PhotoB {width=40}](Writer.png) tail ![MissingB](missing.png) End";
    let blocks = crate::markdown::parse(text, Some(&path));
    assert_eq!(blocks.len(), 1);
    let paper = Paper::compose(&Document::default(), &blocks, DATE, None, Some("en"));
    let pdf = paper.pdf().unwrap();
    let body = (0..paper.page_count())
        .map(|p| crate::native::pdf_page_text(&pdf, p))
        .collect::<String>();
    let mut rest = body.as_str();
    for token in [
        "Start", "MissingA", "middle", "between", "tail", "MissingB", "End",
    ] {
        assert_eq!(body.matches(token).count(), 1, "{body}");
        rest = rest
            .split_once(token)
            .unwrap_or_else(|| panic!("Expected {token} in {rest}"))
            .1;
    }
    let images: Vec<_> = paper
        .pages
        .iter()
        .flat_map(|page| &page.0)
        .filter_map(|mark| match mark {
            Mark::Image { alt, .. } => Some(alt.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(images, ["PhotoA", "PhotoB"]);
}

fn compose(text: &str, settings: Settings) -> Paper {
    let mut document = Document::default();
    document.text = text.into();
    document.settings = settings;
    let blocks = crate::platform::pool(|| crate::markdown::parse(&document.text, None));
    Paper::compose(&document, &blocks, DATE, None, Some("en"))
}

fn margin_marks(page: &Page, at: f64) -> Vec<(f64, &Line)> {
    page.0
        .iter()
        .filter_map(|mark| match mark {
            Mark::Text {
                x, baseline, line, ..
            } if *baseline == at => Some((*x, line)),
            _ => None,
        })
        .collect()
}

fn near(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-6, "{actual} != {expected}");
}

#[test]
fn contemporary_hierarchy_and_table_bands_survive_page_breaks() {
    let mut text = String::from("# Results\n\n## Samples\n\n| Item | Value |\n| --- | ---: |\n");
    for n in 1..=80 {
        text.push_str(&format!("| Row {n} | {n} |\n"));
    }
    let paper = compose(&text, Settings::default());
    assert!(paper.page_count() >= 3);
    near(paper.geometry.left, 71.);
    near(paper.geometry.top, 71.);
    let mut headings = paper.pages[0].0.iter().filter_map(|mark| match mark {
        Mark::Text { line, ink, .. } => Some((line.base_size, *ink)),
        _ => None,
    });
    assert!(matches!(headings.next(), Some((19., Ink::Accent))));
    assert!(matches!(headings.next(), Some((14., Ink::Body))));
    let palette = Palette { style: paper.style };
    let gray = |ink| {
        let [r, g, b] = palette.rgb(ink).map(f64::from);
        0.299 * r + 0.587 * g + 0.114 * b
    };
    let background = gray(Ink::Paper);
    let band = gray(Ink::TableBand);
    let header = gray(Ink::TableHeader);
    assert!((background - band).abs() > 8.);
    assert!((header - band).abs() > 12.);
    assert!((gray(Ink::Body) - header).abs() > 100.);
    for ink in [Ink::TableHeader, Ink::TableBand] {
        let [r, g, b] = palette.rgb(ink);
        assert!(g > r && g > b);
    }
    let mut rows = 0;
    for page in &paper.pages {
        let mut header = false;
        let mut labels = 0;
        let mut tinted = false;
        for mark in &page.0 {
            match mark {
                Mark::Rect {
                    ink: Ink::TableHeader,
                    ..
                } => header = true,
                Mark::Rect {
                    ink: Ink::TableBand,
                    ..
                } => tinted = true,
                Mark::Text { ink, line, x, .. } if line.base_size == 10. => {
                    assert!(matches!(ink, Ink::Body));
                    assert!(header);
                    if matches!(line.base_face, Face::Text { bold: true, .. }) {
                        labels += 1;
                    } else if *x < paper.geometry.width / 2. {
                        rows += 1;
                        assert_eq!(tinted, rows % 2 == 0, "row {rows}");
                        tinted = false;
                    }
                }
                _ => {}
            }
        }
        assert_eq!(labels, 2);
    }
    assert_eq!(rows, 80);
}

#[test]
fn corporate_distinguishes_titles_and_table_headers_from_body_text() {
    let settings = Settings {
        document_style: Some(DocumentStyle::Corporate),
        title_page: TitlePage {
            enabled: true,
            title: "Report".into(),
            ..Default::default()
        },
        ..Settings::default()
    };
    let paper = compose(
        "# Results\n\n## Sales\n\n| Item | Qty |\n| --- | --- |\n| A | 4 |",
        settings,
    );
    assert_eq!(paper.page_count(), 2);
    near(paper.geometry.left, 64.0);
    near(paper.geometry.top, 64.0);
    assert!(paper.style.headings[..2].iter().all(|h| !h.bold));
    assert!(!paper.pages[1].0.iter().any(|mark| matches!(
        mark,
        Mark::Rect { h, ink: Ink::Rule, .. } if *h == paper.style.section_rule
    )));
    let inks: Vec<_> = paper
        .pages
        .iter()
        .flat_map(|page| &page.0)
        .filter_map(|mark| match mark {
            Mark::Text { ink, .. } => Some(*ink),
            _ => None,
        })
        .collect();
    // Cover title, two headings and both column labels precede the data row.
    assert!(inks[..5].iter().all(|ink| matches!(ink, Ink::Accent)));
    assert!(inks[5..7].iter().all(|ink| matches!(ink, Ink::Body)));
}

#[test]
fn reference_document_keeps_short_units_together() {
    let mut document = Document::pagination_sample();
    for style in [
        DocumentStyle::Contemporary,
        DocumentStyle::Signature,
        DocumentStyle::Journal,
    ] {
        document.settings.document_style = Some(style);
        let blocks = crate::markdown::parse(&document.text, None);
        let paper = Paper::compose(&document, &blocks, "7 Dec 2026", None, Some("en"));
        let contents = paper.pages[1]
            .0
            .iter()
            .filter(|mark| matches!(mark, Mark::Jump { .. }))
            .count();
        assert_eq!(contents, paper.outline.len());
        assert_eq!(paper.outline[0].page, 2);
        let page_of = |text: &str| {
            let byte = document.text.find(text).unwrap();
            paper
                .position_for_source(document.text[..byte].chars().count())
                .unwrap()
                .page
        };
        assert_eq!(page_of("Functional design"), page_of("Reliability"));
        assert_eq!(page_of("Affordance"), page_of("A property that suggests"));
        assert_eq!(
            page_of("These characters should remain literal:"),
            page_of("\\*asterisks")
        );
        assert_eq!(page_of("| May |"), page_of("| June |"));
        let pdf = paper.pdf().unwrap();
        let project_overview = crate::native::pdf_page_text(&pdf, page_of("| 001 |"));
        for date in [
            "Jan 01", "Mar 15", "Feb 01", "Apr 30", "Mar 01", "May 15", "Apr 01", "Jun 30",
        ] {
            assert!(project_overview.contains(date), "{style:?} wraps {date}");
        }
        let last_code = page_of("println!(\"Words:");
        let code = crate::native::pdf_page_text(&pdf, last_code);
        assert!(code.contains("Less, but better."));
    }
}

#[test]
fn example_keeps_wide_table_and_summary_with_their_lead_ins() {
    let mut document = Document::pagination_sample();
    let blocks = crate::markdown::parse(&document.text, None);
    for style in DocumentStyle::ALL {
        document.settings.document_style = Some(style);
        let paper = Paper::compose(&document, &blocks, DATE, None, Some("en"));
        let page = |text: &str| {
            let byte = document.text.find(text).unwrap();
            paper
                .position_for_source(document.text[..byte].chars().count())
                .unwrap()
                .page
        };
        assert_eq!(
            page("Performance indicators"),
            page("| January |"),
            "{style:?}"
        );
        assert_eq!(
            page("Additional considerations"),
            page("Preserve the original content."),
            "{style:?}"
        );
    }
}

#[test]
fn editorial_and_literary_use_the_available_width_for_the_example() {
    let mut document = Document::pagination_sample();
    let blocks = crate::markdown::parse(&document.text, None);
    for style in [DocumentStyle::Editorial, DocumentStyle::Literary] {
        document.settings.document_style = Some(style);
        let paper = Paper::compose(&document, &blocks, DATE, None, Some("en"));
        assert_eq!(paper.generated_pages.contents.len(), 1);
        let page_of = |needle| {
            let byte = document.text.find(needle).unwrap();
            paper
                .position_for_source(document.text[..byte].chars().count())
                .unwrap()
                .page
        };
        let pdf = paper.pdf().unwrap();
        let overview = crate::native::pdf_page_text(&pdf, page_of("| 001 |"));
        assert!(
            overview.contains("Budget")
                && overview.contains("Status")
                && overview.contains("Complete")
        );
        assert_eq!(overview.matches("Atlas").count(), 1);
        let table = crate::native::pdf_page_text(&pdf, page_of("| Principle |"));
        for word in ["Minimal", "Considered", "Manageable"] {
            assert!(table.contains(word), "{style:?} broke {word}");
        }
        assert_eq!(page_of("Clear purpose"), page_of("Continued refinement"));
        assert_eq!(
            page_of("End of document."),
            page_of("Continued refinement") + 1
        );
        if style == DocumentStyle::Editorial {
            let width = (paper.geometry.content() - COLUMN_GAP) / 2.0;
            for source in ["sequenceDiagram", "pie showData", "dateFormat YYYY-MM-DD"] {
                assert!(
                    paper.pages[page_of(source)].0.iter().any(|mark| matches!(
                        mark,
                        Mark::Diagram { diagram, scale, .. } if diagram.width * scale > width
                    )),
                    "{source} should span the columns"
                );
            }
            let code = crate::native::pdf_page_text(&pdf, page_of("fn word_count"));
            assert!(code.contains("split_whitespace"));
        }
    }
}

#[test]
fn wide_band_keeps_column_navigation_and_footnotes_separate() {
    let settings = Settings {
        document_style: Some(DocumentStyle::Editorial),
        ..Settings::default()
    };
    let text = "# Opening\n\nFirst column.[^one]\n\n## Wider table\n\n| Project | Description | Owner | Start | End | Status |\n| --- | --- | --- | --- | --- | --- |\n| Atlas | Architecture | Stylist | February | December | Completed[^two] |\n\nAfter the table.[^three]\n\n```rust\nlet marker = render_document_with_a_deliberately_long_identifier(argument);\n```\n\n<!-- linje:pagebreak -->\n\n## Closing\n\n[^one]: A column note.\n[^two]: A table note.\n[^three]: A final note.";
    let paper = compose(text, settings);
    let table = paper
        .position_for_source(text.find("| Project").unwrap())
        .unwrap();
    let after = paper
        .position_for_source(text.find("After the table").unwrap())
        .unwrap();
    let code = paper
        .position_for_source(text.find("let marker").unwrap())
        .unwrap();
    let close = paper
        .position_for_source(text.find("## Closing").unwrap())
        .unwrap();
    assert_eq!(table.page, 0);
    assert!(paper.destinations["linje-footnote-1"].y < paper.destinations["linje-footnote-2"].y);
    assert!(paper.destinations["linje-footnote-2"].y < paper.destinations["linje-footnote-3"].y);
    assert_eq!(table.page, after.page);
    assert_eq!(close.page, code.page + 1);
    let right_x = paper.geometry.right - 2.0;
    assert_eq!(
        paper.source_at(table.page, right_x, table.y),
        text.find("| Project")
    );
    assert_eq!(
        paper.source_at(after.page, right_x, after.y),
        text.find("After the table")
    );
    let pdf = paper.pdf().unwrap();
    assert!(crate::native::pdf_page_text(&pdf, table.page).contains("A table note"));
    assert!(
        (0..paper.page_count())
            .any(|page| crate::native::pdf_page_text(&pdf, page).contains("A column note"))
    );
}

#[test]
fn editorial_balances_prose_before_wide_code() {
    let settings = Settings {
        document_style: Some(DocumentStyle::Editorial),
        ..Settings::default()
    };
    let prose = (1..=22)
        .map(|i| format!("Paragraph {i}.\n\n"))
        .collect::<String>();
    let code = "let result = process_the_complete_document(input);\n".repeat(14);
    let text = format!("{prose}## Listing\n\n```rust\n{code}```\n\nClosing text.");
    let paper = compose(&text, settings);
    assert_eq!(paper.page_count(), 1);
    let right = paper
        .source_positions
        .iter()
        .find(|a| a.right_column)
        .unwrap();
    assert!(right.offset < prose.len());
    let listing = paper.position_for_source(prose.len()).unwrap();
    for anchor in paper
        .source_positions
        .iter()
        .take_while(|a| a.offset < prose.len())
    {
        assert!(anchor.position.y + paper.style.measures.size < listing.y);
    }
    let pdf = paper.pdf().unwrap();
    let exported = crate::native::pdf_page_text(&pdf, 0);
    assert_eq!(exported.matches("Paragraph").count(), 22);
    assert_eq!(
        exported.matches("process_the_complete_document").count(),
        14
    );
    assert!(exported.contains("Closing text."));
}

#[test]
fn editorial_balances_both_sides_of_a_spanning_block() {
    let before = "Brief paragraph.\n\n".repeat(12);
    let after = "Another paragraph.\n\n".repeat(12);
    let source = format!("{before}\n```\n{}\n```\n\n{after}", "identifier_".repeat(6));
    let paper = compose(
        &source,
        Settings {
            document_style: Some(DocumentStyle::Editorial),
            ..Default::default()
        },
    );
    let right = |start, end| {
        paper
            .source_positions
            .iter()
            .any(|a| a.right_column && (start..end).contains(&a.offset))
    };
    assert!(right(0, before.len()));
    assert!(right(source.len() - after.len(), source.len()));
}

#[test]
fn wide_notes_never_continue_as_column_text() {
    let settings = Settings {
        document_style: Some(DocumentStyle::Editorial),
        ..Settings::default()
    };
    let text = format!(
        "| Project | Description | Owner | Start | End | Status |\n| --- | --- | --- | --- | --- | --- |\n| Atlas | Design | Team | May | July | Result[^1] |\n\n{}\n\n[^1]: {}Endnote.",
        "Following prose. ".repeat(300),
        "Detailed explanation of the result. ".repeat(120)
    );
    let paper = compose(&text, settings);
    let mid = (paper.geometry.left + paper.geometry.right) / 2.0;
    let mut continuations = 0;
    for (i, page) in paper.pages.iter().enumerate() {
        for mark in &page.0 {
            if let Mark::Text {
                x,
                baseline,
                line,
                ink: Ink::Muted,
            } = mark
                && *baseline < paper.geometry.bottom
            {
                continuations += usize::from(i > 0);
                assert!(*x + line.width <= paper.geometry.right + 0.75);
                if *x < mid && *x + line.width > mid {
                    assert!(!page.0.iter().any(|m| matches!(m,
                            Mark::Text { x, baseline: y, ink: Ink::Body, .. }
                                if *x > mid && *y >= *baseline - line.ascent)));
                }
            }
        }
    }
    assert!(continuations > 0);
    let pdf = paper.pdf().unwrap();
    let all = (0..paper.page_count())
        .map(|i| crate::native::pdf_page_text(&pdf, i))
        .collect::<String>();
    assert_eq!(all.matches("Endnote").count(), 1);
}

#[test]
fn heading_and_callout_reserve_the_same_wrapped_note() {
    for style in DocumentStyle::ALL {
        let mut settings = Settings {
            document_style: Some(style),
            ..Settings::default()
        };
        settings.layout.paper = crate::document::PaperSize::A5;
        for n in 6..28 {
            let prefix = "Filler.\n\n".repeat(n);
            let text = format!(
                "{prefix}## Advice\n\n> [!NOTE]\n> Check this.[^1]\n\n[^1]: {}",
                "Reference details. ".repeat(9)
            );
            let paper = compose(&text, settings.clone());
            let heading = paper.outline[0].page;
            assert!(
                paper.pages[heading].0.iter().any(|mark| matches!(
                    mark,
                    Mark::Rect {
                        ink: Ink::AlertRail(_),
                        ..
                    }
                )),
                "{style:?} {n}"
            );
            assert!(
                paper.pages[heading]
                    .0
                    .iter()
                    .any(|mark| matches!(mark, Mark::NoteDestination { .. })),
                "{style:?} {n}"
            );
        }
    }
}

#[test]
fn note_lookahead_and_continuation_agree_on_the_last_pair() {
    for style in DocumentStyle::ALL {
        let settings = Settings {
            document_style: Some(style),
            ..Settings::default()
        };
        let mut c = Composer::new(&settings, None, None);
        let definition = [plain("First\nSecond\nThird\nFourth\nFifth")];
        c.footnotes.definitions.insert(1, &definition);
        let lines = c.layout_note(1, &definition);
        assert_eq!(lines.len(), 5);
        let notes = c.style.notes;
        let four = notes.gap
            + lines[..4]
                .iter()
                .map(|l| line_height(notes.line, l))
                .sum::<f64>();
        c.geometry.bottom = c.geometry.top + (four + 0.5) / 0.34;
        let measured = c.new_notes_height(&[1], 0.0);
        c.reserve_notes([1], c.body_line);
        c.fill_notes(c.body_line);
        near(c.footnotes.height, measured);
        assert_eq!(c.footnotes.lines.len(), 3, "{style:?}");
        c.start_page();
        assert_eq!(c.footnotes.lines.len(), 2, "{style:?}");
        assert!(!c.footnotes.has_pending());
    }
}

#[test]
fn an_additional_note_near_the_bottom_moves_with_its_reference() {
    for style in DocumentStyle::ALL {
        let settings = Settings {
            document_style: Some(style),
            ..Default::default()
        };
        let mut c = Composer::new(&settings, None, None);
        let first = [plain("First note.")];
        let second = [plain("Another\nshort\nnote.")];
        c.footnotes.definitions.insert(1, &first);
        c.footnotes.definitions.insert(2, &second);
        c.reserve_notes([1], c.body_line);
        c.y = c.body_bottom() - c.body_line - 1.0;
        let mut reference = plain("2");
        reference.footnote = Some(2);
        reference.link = Some("#linje-footnote-2".into());
        reference.script = 1;
        c.text_block(
            &[plain("See this"), reference],
            c.body_face,
            c.body_size,
            c.body_line,
            0.,
            0.,
            c.geometry.left,
            c.flow_width(),
            Ink::Body,
            None,
            0.,
            Prose::default(),
        );
        assert_eq!(c.pages.len(), 2, "{style:?}");
        assert!(!c.footnotes.has_pending());
        assert_eq!(c.footnotes.lines[0].number, Some(2));
        assert!(
            c.pages[0]
                .0
                .iter()
                .all(|m| !matches!(m, Mark::Text { ink: Ink::Body, .. }))
        );
    }
}

#[test]
fn wrapped_note_cannot_displace_the_second_line_of_a_paragraph() {
    for style in DocumentStyle::ALL {
        let settings = Settings {
            document_style: Some(style),
            ..Settings::default()
        };
        let mut c = Composer::new(&settings, None, None);
        let definition = [plain("Detailed explanation. ".repeat(25))];
        c.footnotes.definitions.insert(1, &definition);
        let mut reference = plain("1");
        reference.footnote = Some(1);
        reference.link = Some("#linje-footnote-1".into());
        reference.script = 1;
        let spans = [
            plain("First"),
            reference,
            plain("\nSecond\nThird\nFourth\nFifth"),
        ];
        c.y = c.geometry.bottom - 2.5 * c.body_line - c.style.notes.gap - c.style.notes.line;
        c.text_block(
            &spans,
            c.body_face,
            c.body_size,
            c.body_line,
            0.0,
            0.0,
            c.geometry.left,
            c.flow_width(),
            Ink::Body,
            None,
            0.0,
            Prose::default(),
        );
        let first = c.pages[0]
            .0
            .iter()
            .filter(|m| matches!(m, Mark::Text { ink: Ink::Body, .. }))
            .count();
        assert_ne!(first, 1, "{style:?}");
    }
}

#[test]
fn callout_titles_use_saved_language_before_preferences_and_preserve_markdown() {
    use crate::preferences::ProofingLanguage::{Automatic, English, Norwegian};
    let text = "> [!NOTE]\n> A\n\n> [!TIP]\n> B\n\n> [!IMPORTANT]\n> C\n\n> [!WARNING]\n> D\n\n> [!CAUTION]\n> E";
    let blocks = crate::markdown::parse(text, None);
    let english = ["Note", "Tip", "Important", "Warning", "Caution"];
    let norwegian = ["Merknad", "Tips", "Viktig", "Advarsel", "Forsiktig"];
    for style in [DocumentStyle::Contemporary, DocumentStyle::Signature] {
        for (saved, default, titles) in [
            (Some(Norwegian), Some("en"), norwegian),
            (Some(English), Some("nb"), english),
            (None, Some("nb"), norwegian),
            (Some(Automatic), Some("nb"), english),
        ] {
            let mut document = Document::from_markdown(text);
            document.settings.document_style = Some(style);
            document.proofing_language = saved;
            let restored = Document::from_markdown(&document.current_source().unwrap());
            assert_eq!(restored.proofing_language, saved);
            assert_eq!(restored.text, text);
            let paper = Paper::compose(&restored, &blocks, DATE, None, default);
            let output = crate::native::pdf_page_text(&paper.pdf().unwrap(), 0);
            for title in titles {
                assert!(output.contains(title), "{title} missing in {output}");
            }
            assert!(!output.contains("[!"));
        }
    }
}

#[test]
fn callout_corners_follow_the_style_and_only_round_the_outer_ends() {
    for (style, radius) in [
        (DocumentStyle::Contemporary, 4.),
        (DocumentStyle::Corporate, 2.),
        (DocumentStyle::Technical, 0.),
        (DocumentStyle::Signature, 0.),
    ] {
        let text = format!("> [!NOTE]\n{}", "> Paragraph.\n>\n".repeat(120));
        let paper = compose(
            &text,
            Settings {
                document_style: Some(style),
                ..Settings::default()
            },
        );
        let mut rails = vec![];
        let mut fills = vec![];
        for mark in paper.pages.iter().flat_map(|page| &page.0) {
            if let Mark::Rect {
                x,
                y,
                w,
                h,
                ink,
                radii,
            } = mark
            {
                match ink {
                    Ink::AlertRail(_) => rails.push(*radii),
                    Ink::AlertFill(_) => fills.push(*radii),
                    _ => continue,
                }
                if *radii != [0.; 2] {
                    let points = alert_outline(*x, *y, *w, *h, *radii, *ink);
                    let width = w.max(radii[0]).max(radii[1]);
                    for (px, py) in points {
                        assert!((*x - 1e-6..=x + width + 1e-6).contains(&px));
                        assert!((*y - 1e-6..=y + h + 1e-6).contains(&py));
                    }
                }
            }
        }
        assert!(rails.len() >= 3);
        if style == DocumentStyle::Signature {
            assert!(fills.is_empty());
        } else {
            assert_eq!(rails, fills);
        }
        assert_eq!(rails[0], [radius, 0.]);
        assert_eq!(rails[rails.len() - 1], [0., radius]);
        assert!(rails[1..rails.len() - 1].iter().all(|r| *r == [0.; 2]));
        assert!(!paper.pdf().unwrap().is_empty());
    }
}

#[test]
fn a_short_callout_keeps_one_rail_and_background_with_its_paragraphs() {
    let text = format!(
        "{}> [!WARNING]\n> First warning line.\n>\n> Second warning paragraph.\n\nFollowing prose.",
        "Example preceding paragraph.\n\n".repeat(22)
    );
    let paper = compose(
        &text,
        Settings {
            document_style: Some(DocumentStyle::Corporate),
            ..Settings::default()
        },
    );
    let pdf = paper.pdf().unwrap();
    let page = paper
        .pages
        .iter()
        .position(|page| {
            page.0.iter().any(|mark| {
                matches!(
                    mark,
                    Mark::Text {
                        ink: Ink::Alert("Warning"),
                        ..
                    }
                )
            })
        })
        .unwrap();
    let extracted = crate::native::pdf_page_text(&pdf, page);
    assert!(
        extracted.contains("First warning line.")
            && extracted.contains("Second warning paragraph.")
    );
    let band = |rail| {
        paper.pages[page]
            .0
            .iter()
            .filter_map(|mark| match mark {
                Mark::Rect {
                    y,
                    h,
                    ink: Ink::AlertRail("Warning"),
                    ..
                } if rail => Some((*y, *h)),
                Mark::Rect {
                    y,
                    h,
                    ink: Ink::AlertFill("Warning"),
                    ..
                } if !rail => Some((*y, *h)),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(band(true).len(), 1);
    assert_eq!(band(true), band(false));
}

#[test]
fn a_long_contents_is_balanced_and_links_wrapped_entries() {
    let settings = Settings {
        contents: true,
        numbered_headings: true,
        ..Settings::default()
    };
    let mut text = String::new();
    for index in 0..42 {
        text.push_str(&format!("## Section {index}\n\nParagraph.\n\n"));
    }
    text.push_str(&format!(
        "## {}\n\nA paragraph.",
        "A long heading ".repeat(14)
    ));
    let paper = compose(&text, settings);
    let counts: Vec<_> = paper.pages[..2]
        .iter()
        .map(|page| {
            page.0
                .iter()
                .filter_map(|mark| match mark {
                    Mark::Jump { heading, .. } => Some(*heading),
                    _ => None,
                })
                .collect::<HashSet<_>>()
                .len()
        })
        .collect();
    assert_eq!(counts.iter().sum::<usize>(), 43);
    assert!(counts[0].abs_diff(counts[1]) <= 4);
    let rows: Vec<_> = paper.pages[1]
        .0
        .iter()
        .filter_map(|mark| match mark {
            Mark::Jump {
                heading: 42,
                y,
                height,
            } => Some(y + height / 2.0),
            _ => None,
        })
        .collect();
    assert!(rows.len() >= 2);
    for y in rows {
        assert!(matches!(
            paper.preview_link(1, paper.geometry.left + 1.0, y),
            Some(PreviewLink::Internal(position)) if position.page == paper.outline[42].page
        ));
    }
}

#[test]
fn editorial_only_spans_display_formulas_that_need_the_extra_width() {
    let settings = Settings {
        document_style: Some(DocumentStyle::Editorial),
        ..Default::default()
    };
    let mut c = Composer::new(&settings, None, None);
    c.begin_columns();
    let column = c.flow_width();
    let full = c.geometry.content();
    let long = format!("$$ S = {}x_9 $$", "x_1 + ".repeat(16));
    let small = crate::markdown::parse("$$ x = 1 $$", None);
    assert!(!c.would_span(&small));
    let wide = crate::markdown::parse(&long, None);
    assert!(c.would_span(&wide));
    let formula = c.math_lines(&wide[0], column);
    assert!(formula[0].formulas[0].scale < 0.8);

    let source = format!("Introduction.\n\nAn expression:\n\n{long}\n\nAfter the formula.");
    let paper = compose(&source, settings);
    let (x, line) = paper.pages[0]
        .0
        .iter()
        .find_map(|m| match m {
            Mark::Text { x, line, .. } if !line.formulas.is_empty() => Some((*x, line)),
            _ => None,
        })
        .unwrap();
    assert!(line.width > column && line.width <= full + 0.5);
    assert!(line.formulas[0].scale > formula[0].formulas[0].scale);
    near(x + line.width / 2., paper.geometry.left + full / 2.);
    assert!(paper.pdf().is_ok());
}

#[test]
fn cube_root_has_a_continuous_bar_and_a_separate_raised_degree_in_every_style() {
    use egui::{Rect, pos2};

    // Check the rendered ink. Overlapping line boxes do not guarantee that
    // the top of the radical actually touches the bar in the selected font.
    for style in DocumentStyle::ALL {
        let settings = Settings {
            document_style: Some(style),
            ..Default::default()
        };
        let image = editor_preview(
            &settings,
            crate::markdown::Element::InlineMath,
            r"$\sqrt[{3}]{9}$",
        )
        .unwrap();
        let mut ink = HashSet::new();
        for (i, pixel) in image.pixels().iter().enumerate() {
            if pixel.r() < 180 {
                ink.insert((i % image.width(), i / image.width()));
            }
        }
        let mut parts = Vec::new();
        while let Some(&start) = ink.iter().next() {
            ink.remove(&start);
            let mut stack = vec![start];
            let mut bounds = Rect::NOTHING;
            while let Some((x, y)) = stack.pop() {
                bounds.extend_with(pos2(x as f32, y as f32));
                for a in x.saturating_sub(1)..=x + 1 {
                    for b in y.saturating_sub(1)..=y + 1 {
                        if ink.remove(&(a, b)) {
                            stack.push((a, b));
                        }
                    }
                }
            }
            parts.push(bounds);
        }
        parts.sort_by(|a, b| a.center().x.total_cmp(&b.center().x));
        let [degree, root, nine] = parts.as_slice() else {
            panic!("{style:?}: {parts:?}");
        };
        assert!(
            root.right() >= nine.right() && root.top() < nine.top(),
            "{style:?}: {parts:?}"
        );
        assert!(
            degree.right() < nine.left() && degree.bottom() < root.center().y,
            "{style:?}: {parts:?}"
        );
    }
}

#[test]
fn accents_and_limits_compose_in_display_and_inline_math() {
    let text = r"$$ \bar{x} = \frac{1}{n}\sum_{i=1}^{n}x_i $$

Before $\bar{x}_i^2$ after.

$$ \unknown{x} $$

Unchanged.";
    let blocks = crate::markdown::parse(text, None);
    assert!(matches!(blocks[0].kind, BlockKind::Math));
    assert!(blocks[0].spans[0].math.is_some());
    assert!(blocks[1].spans.iter().any(|span| span.math.is_some()));
    assert!(blocks[2].spans[0].math.is_none());
    assert_eq!(blocks[3].spans[0].text, "Unchanged.");
    let paper = compose(text, Settings::default());
    let equations: Vec<_> = paper.pages[0]
        .0
        .iter()
        .filter_map(|mark| match mark {
            Mark::Text { line, .. } if !line.formulas.is_empty() => Some(line),
            _ => None,
        })
        .collect();
    assert_eq!(equations.len(), 2);
    assert_eq!(equations[0].tag.role, crate::pdf::TextRole::Formula);
    assert_eq!(equations[1].tag.role, crate::pdf::TextRole::Paragraph);
    #[cfg(target_os = "macos")]
    {
        let spoken = equations[1].logical_text.as_deref().unwrap();
        assert!(spoken.starts_with("Before ") && spoken.ends_with(" after."));
        assert!(spoken.contains(&equations[1].formulas[0].graphic.actual_text));
        assert!(!spoken.contains('\u{fffc}'));
    }
    assert!(equations[0].width > 35.0);
    assert!(equations[0].ascent > equations[1].ascent);
    let pdf = paper.pdf().unwrap();
    #[cfg(target_os = "macos")]
    {
        assert!(
            pdf.windows(b"/ActualText".len())
                .any(|value| value == b"/ActualText")
        );
    }
    #[cfg(windows)]
    {
        let parsed = lopdf::Document::load_mem(&pdf).unwrap();
        let stream = parsed
            .get_page_content_with_limit(parsed.get_pages()[&1], 64 * 1024 * 1024)
            .unwrap();
        assert!(stream.windows(11).any(|w| w == b"/ActualText"));
    }
    let extracted = crate::native::pdf_page_text(&pdf, 0);
    assert!(extracted.contains("Before") && extracted.contains("after."));
    assert!(!extracted.contains('\u{fffc}'));
}

#[test]
fn pdf_preserves_fallback_text_and_composed_characters() {
    let paper = compose(
        "A\u{30a} office — 少ないほど良い\n\nالأقل هو الأفضل\n\n🌿 🇳🇴",
        Settings::default(),
    );
    let extracted = crate::native::pdf_page_text(&paper.pdf().unwrap(), 0);
    for word in ["office", "少ないほど良い", "الأقل هو الأفضل", "🌿", "🇳🇴"]
    {
        assert!(extracted.contains(word));
    }
    assert!(extracted.contains('Å') || extracted.contains("A\u{30a}"));
}

#[cfg(target_os = "macos")]
#[test]
fn long_paragraph_windows_keep_source_ranges_and_inline_attachments() {
    // The first window ends inside a surrogate pair. The link and formula
    // below occur well after several changes of the native string origin.
    let mut text = "abc ".repeat(255);
    text.push_str("end🌿 ");
    text.push_str(&"A\u{30a}lesund and the islands. ".repeat(500));
    text.push_str("See [details](https://example.com) and $x^2$ here.");
    let paper = compose(&text, Settings::default());
    let mut link = false;
    let mut attachment = false;
    for page in &paper.pages {
        for mark in &page.0 {
            let Mark::Text { line, .. } = mark else {
                continue;
            };
            for decoration in &line.decorations {
                if decoration.link.as_deref() == Some("https://example.com") {
                    assert!(decoration.left >= 0.0 && decoration.right > decoration.left);
                    assert!(decoration.right <= line.width + 0.1);
                    link = true;
                }
            }
            for formula in &line.formulas {
                let runs = unsafe {
                    CFArray::<CFType>::wrap_under_get_rule(CTLineGetGlyphRuns(line.native.0))
                };
                assert!(runs.iter().any(|run| {
                    let range = unsafe { CTRunGetStringRange(run.as_CFTypeRef()) };
                    range.location == formula.position && range.length == 1
                }));
                assert!(formula.x > 0.0 && formula.x < line.width);
                attachment = true;
            }
        }
    }
    assert!(link && attachment);
    let last = paper.page_count() - 1;
    assert_eq!(
        paper
            .position_for_source(text.chars().count())
            .unwrap()
            .page,
        last
    );
    let pdf = paper.pdf().unwrap();
    let extracted = (0..=last)
        .map(|page| crate::native::pdf_page_text(&pdf, page))
        .collect::<String>();
    assert!(extracted.contains("🌿") && extracted.contains("details"));
    assert_eq!(extracted.matches("islands").count(), 500);
    assert!(
        pdf.windows(b"/ActualText".len())
            .any(|v| v == b"/ActualText")
    );
}

#[cfg(target_os = "macos")]
#[test]
fn very_long_words_keep_every_character_and_respect_the_real_line_width() {
    let mut typesetter = Typesetter::for_language(Some("en"));
    let n = 16384;
    let span = Span {
        source: Some(0..n),
        ..plain("a".repeat(n))
    };
    let face = Family::Baskerville.regular();
    for width in [310.0, 1_000_000.0] {
        let lines = typesetter.prose_lines(std::slice::from_ref(&span), face, 11.0, width, 0.0, 0);
        assert_eq!(lines.len() == 1, width > 310.0);
        let mut offset = 0;
        for line in &lines {
            assert_eq!(line.source, Some(offset));
            let runs = unsafe {
                CFArray::<CFType>::wrap_under_get_rule(CTLineGetGlyphRuns(line.native.0))
            };
            for run in runs.iter() {
                offset += unsafe { CTRunGetStringRange(run.as_CFTypeRef()).length } as usize;
            }
        }
        assert_eq!(offset, n);
    }
}

#[test]
fn a_long_paragraph_has_source_anchors_on_each_page() {
    let text = "Å skrive en lengre tekst med **utheving** og 🙂 underveis. ".repeat(200);
    let paper = compose(&text, Settings::default());
    let first = paper.position_for_source(0).unwrap();
    let last = paper.position_for_source(text.chars().count()).unwrap();
    assert_eq!(first.page, 0);
    assert_eq!(last.page, paper.page_count() - 1);
    assert!(last.page >= 2);
    for page in 0..paper.page_count() {
        let cursor = paper.source_at(page, 0.0, 0.0).unwrap();
        assert_eq!(paper.position_for_source(cursor).unwrap().page, page);
    }
}

#[test]
fn editorial_keeps_three_lines_on_both_sides_of_a_column_break() {
    let settings = Settings {
        document_style: Some(DocumentStyle::Editorial),
        ..Default::default()
    };
    for (lines, space, left) in [(5, 3, 0), (6, 4, 3), (9, 7, 6), (9, 2, 0)] {
        let mut blocks = crate::markdown::parse("Paragraph", None);
        blocks[0].spans[0].text = vec!["line"; lines].join("\n");
        let mut c = Composer::new(&settings, None, None);
        c.begin_columns();
        c.y = c.geometry.bottom - c.body_line * (space as f64 + 0.5);
        c.layout_block(&blocks, 0, &mut [], &mut blocks::BlockFlow::default());
        assert_eq!(c.pages.len(), 1);
        let mut counts = [0usize, 0];
        for mark in &c.pages[0].0 {
            if let Mark::Text { x, .. } = mark {
                counts[usize::from(*x > c.geometry.width / 2.)] += 1;
            }
        }
        assert_eq!(counts, [left, lines - left]);
    }
}

#[test]
fn editorial_rebalances_after_a_wide_heading_and_before_a_table() {
    let settings = Settings {
        document_style: Some(DocumentStyle::Editorial),
        ..Default::default()
    };
    let before = "Harbour.\n\n".repeat(10);
    let middle = "Island.\n\n".repeat(8);
    let after = "Ferry.\n\n".repeat(10);
    let title = "## The first morning on the island after the ferry made its final crossing to the old harbour";
    let table = "| Year | Passengers on foot | Cars and delivery vans | Trips per day |\n|---|---|---|---|\n| 1980 | 9540 | 12700 | 12 |";
    let text = format!("# Coast\n\n{before}{title}\n\n{middle}## Travel\n\n{table}\n\n{after}");
    let paper = compose(&text, settings);
    assert_eq!(paper.page_count(), 1);
    let column = (paper.geometry.content() - COLUMN_GAP) / 2.;
    assert!(
        paper.pages[0]
            .0
            .iter()
            .any(|mark| matches!(mark, Mark::Text{line,..}
        if line.tag.role == crate::pdf::TextRole::Heading(2) && line.width > column))
    );
    for word in ["Harbour.", "Island.", "Ferry."] {
        let mut counts = [0usize, 0];
        for (offset, _) in text.match_indices(word) {
            counts[usize::from(source_flow(&paper, offset).1)] += 1;
        }
        assert!(counts[0].abs_diff(counts[1]) <= 1, "{word}: {counts:?}");
    }
    let pdf = paper.pdf().unwrap();
    let page = crate::native::pdf_page_text(&pdf, 0);
    assert_eq!(page.matches("Island.").count(), 8);
    assert!(page.contains("9540"));
}

#[test]
fn editorial_opening_headline_spans_columns_after_front_matter() {
    let title = "<!-- linje:title 1 -->\n\n";
    let contents = "<!-- linje:contents | Innhold -->\n\n";
    let page = "<!-- linje:pagebreak -->\n\n";
    let headline = "# Overordnet metode for testing av programvare";
    let body = "Testing av programvare er en sentral del av utviklingsprosessen.\n\n".repeat(18);
    for (prefix, first_page) in [
        (String::new(), 0),
        (page.into(), 0),
        (title.into(), 1),
        (contents.into(), 0),
        (format!("{title}{contents}{page}"), 2),
    ] {
        let text =
            format!("{prefix}{headline}\n\n## Innledning\n\n{body}\n\n{page}{headline}\n\nSlutt.");
        let paper = compose(
            &text,
            Settings {
                document_style: Some(DocumentStyle::Editorial),
                ..Default::default()
            },
        );
        let column = (paper.geometry.content() - COLUMN_GAP) / 2.;
        let wide_heading =
            |page: usize| {
                paper.pages[page].0.iter().any(|mark| matches!(
            mark, Mark::Text { line, .. }
                if line.tag.role == crate::pdf::TextRole::Heading(1) && line.width > column
        ))
            };
        assert_eq!(paper.outline[0].page, first_page);
        assert_eq!(paper.outline[1].page, first_page);
        assert!(wide_heading(first_page), "{prefix:?}");
        assert!(
            paper
                .source_positions
                .iter()
                .any(|anchor| anchor.right_column && anchor.position.page == first_page),
            "{prefix:?}"
        );
        // Later long headlines can span both columns at a chapter boundary too.
        assert!(wide_heading(paper.outline[2].page));
    }
}

#[test]
fn editorial_numbered_opening_keeps_its_note_and_automatic_contents() {
    let paper = compose(
        "<!-- linje:title 1 -->\n\n# Overordnet metode for testing av programvare[^a]\n\n## Innledning\n\nTekst[^b].\n\n[^a]: Metodenote.\n\n[^b]: Tekstnote.",
        Settings {
            document_style: Some(DocumentStyle::Editorial),
            numbered_headings: true,
            contents: true,
            contents_own_page: true,
            ..Default::default()
        },
    );
    assert_eq!(paper.contents_page(), Some(1));
    assert_eq!(paper.page_count(), 3);
    assert_eq!(paper.outline[0].page, 2);
    assert_eq!(paper.outline[1].page, 2);
    let column = (paper.geometry.content() - COLUMN_GAP) / 2.;
    assert!(paper.pages[2].0.iter().any(|mark| matches!(
        mark, Mark::Text { line, .. }
            if line.tag.role == crate::pdf::TextRole::Heading(1) && line.width > column
    )));
    let text = crate::native::pdf_page_text(&paper.pdf().unwrap(), 2);
    for note in ["Metodenote", "Tekstnote"] {
        assert_eq!(text.matches(note).count(), 1);
    }
}

// Match the 144 dpi PDF comparison used for release checks. Compare ink
// both ways so either a missing or an extra line fails. Allow a one-pixel
// fringe for differences between the bitmap and vector rasterizers.
#[cfg(all(target_os = "macos", feature = "pdf-reader"))]
fn assert_preview_matches_pdf(paper: &Paper, bytes: &[u8]) {
    let pdf = crate::native::PdfSource::open(bytes).unwrap();
    assert_eq!(pdf.count(), paper.page_count());
    let width = (paper.dimensions().0 * 2.).ceil() as usize;
    for page in 0..pdf.count() {
        // Core Text previously shifted underlines at some zoom levels even
        // when the 144 dpi comparison passed.
        let underlined = paper.pages[page].0.iter().any(|mark| {
            matches!(mark, Mark::Text { line, .. } if line.decorations.iter().any(|d| d.underline))
        });
        let extra = if underlined {
            &[600, 960, 1200, 1600][..]
        } else {
            &[]
        };
        for width in std::iter::once(width).chain(extra.iter().copied()) {
            let preview = paper.preview(page, width);
            let [w, h] = preview.resolution();
            let printed = pdf.render(page, [w, h]).unwrap();
            for (a, b) in [(&preview, &printed), (&printed, &preview)] {
                for (i, color) in a.pixels().iter().enumerate() {
                    if color.g() >= 128 {
                        continue;
                    }
                    let (x, y) = (i % w, i / w);
                    let nearby = (y.saturating_sub(1)..=(y + 1).min(h - 1)).any(|row| {
                        (x.saturating_sub(1)..=(x + 1).min(w - 1))
                            .any(|col| b.pixels()[row * w + col].g() < 230)
                    });
                    assert!(
                        nearby,
                        "page {} at {w}px, unmatched ink at ({x}, {y})",
                        page + 1
                    );
                }
            }
        }
    }
}

#[test]
fn editorial_balances_used_columns_before_a_forced_page_turn() {
    use crate::document::Heading1Break;
    let mut settings = Settings {
        document_style: Some(DocumentStyle::Editorial),
        ..Default::default()
    };
    settings.layout.pagination_balance = -2;
    settings.layout.disable_fine_tuning = true;
    let opening = format!(
        "# First chapter\n\n{}## Tasks\n\n{}\n1. Last item\n2. After checking",
        "The year was 2026.\n\n".repeat(12),
        "- Register the measurement\n  - Use the same equipment\n  - Note the time\n".repeat(4),
    );
    for (separator, rule) in [
        ("<!-- linje:pagebreak -->\n\n", Heading1Break::Automatic),
        ("", Heading1Break::Always),
    ] {
        settings.layout.heading1_break = rule;
        let text = format!(
            "{opening}\n\n{separator}# Next chapter\n\n{}End of section.\n\n{separator}# Final chapter\n\nFinal text.",
            "Short paragraph.\n\n".repeat(8)
        );
        let paper = compose(&text, settings.clone());
        assert_eq!(paper.page_count(), 3);
        #[cfg(all(target_os = "macos", feature = "pdf-reader"))]
        assert_preview_matches_pdf(&paper, &paper.pdf().unwrap());
        assert_eq!(
            source_flow(&paper, text.find("# Next").unwrap()),
            (1, false)
        );
        // A short section intentionally ended on the left must stay there.
        assert_eq!(
            source_flow(&paper, text.find("End of section").unwrap()),
            (1, false)
        );
        assert_eq!(
            source_flow(&paper, text.find("# Final").unwrap()),
            (2, false)
        );
        assert_eq!(
            source_flow(&paper, text.find("After checking").unwrap()),
            (0, true)
        );
        let tasks = source_flow(&paper, text.find("## Tasks").unwrap());
        for (at, _) in text.match_indices("Register") {
            assert_eq!(source_flow(&paper, at), tasks);
            assert_eq!(
                source_flow(&paper, at + text[at..].find("Use the").unwrap()),
                tasks
            );
        }
        let bottom = |right| {
            paper
                .source_positions
                .iter()
                .filter(|a| a.position.page == 0 && a.right_column == right)
                .map(|a| a.position.y + f64::from(a.height))
                .fold(0., f64::max)
        };
        assert!(
            (bottom(false) - bottom(true)).abs() < 5. * settings.body_metrics().1,
            "{rule:?}, left={} right={}",
            bottom(false),
            bottom(true)
        );
    }
}

#[test]
fn editorial_balances_the_feature_and_tracks_source_positions_in_each_column() {
    let mut document = Document::from_template(
        Settings {
            document_style: Some(DocumentStyle::Editorial),
            ..Default::default()
        },
        include_str!("../../assets/feature.md").into(),
    );
    let text = document.text.clone();
    let blocks = crate::markdown::parse(&text, None);
    let paper = Paper::compose(&document, &blocks, DATE, None, Some("en"));
    assert_eq!(paper.page_count(), 1);
    let column_start = paper
        .source_positions
        .iter()
        .find(|anchor| anchor.right_column)
        .unwrap();
    assert!(column_start.offset > 0);
    assert_eq!(
        paper.source_at(0, WIDTH * 0.7, column_start.position.y),
        Some(column_start.offset)
    );
    assert!(
        paper
            .source_at(0, WIDTH * 0.3, column_start.position.y)
            .unwrap()
            < column_start.offset
    );
    let split = paper
        .source_positions
        .partition_point(|anchor| !anchor.right_column);
    let left_end = paper.source_positions[split - 1].position.y;
    let right_end = paper.source_positions.last().unwrap().position.y;
    assert!((left_end - right_end).abs() < 76.0);
    assert_eq!(paper.outline.len(), 3);
    assert!(paper.destinations.contains_key("linje-footnote-1"));
    let pdf = paper.pdf().unwrap();
    #[cfg(all(target_os = "macos", feature = "pdf-reader"))]
    assert_preview_matches_pdf(&paper, &pdf);
    let page = crate::native::pdf_page_text(&pdf, 0)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    for text in [
        "Small Things, Second Lives",
        "The repair table",
        "interview dates",
    ] {
        assert!(page.contains(text), "{page}");
    }
    let edited = text.replace(
        "Ten minutes",
        &format!(
            "{}\n\nTen minutes",
            "New writing with a little more detail. ".repeat(110)
        ),
    );
    document.text = edited.clone();
    let blocks = crate::markdown::parse(&edited, None);
    let longer = Paper::compose(&document, &blocks, DATE, None, Some("en"));
    let last = longer.position_for_source(edited.chars().count()).unwrap();
    assert!(last.page > 0);
    assert_eq!(last.page, longer.page_count() - 1);
    assert_ne!(
        longer.preview(0, 256).pixels(),
        paper.preview(0, 256).pixels()
    );
}

#[test]
fn outline_contents_and_anchors_follow_selective_numbering() {
    let text = "# Preface {-}\n\n[Read the references](#references)\n\n# Introduction\n\n## Background\n\n# References {-}\n\n## Sources";
    for numbered in [false, true] {
        let paper = compose(
            text,
            Settings {
                numbered_headings: numbered,
                contents: true,
                ..Settings::default()
            },
        );
        assert_eq!(paper.outline.len(), 5);
        assert_eq!(paper.outline[0].title, "Preface");
        assert_eq!(
            paper.outline[1].title,
            if numbered {
                "1  Introduction"
            } else {
                "Introduction"
            }
        );
        assert_eq!(
            paper.outline[2].title,
            if numbered {
                "1.1  Background"
            } else {
                "Background"
            }
        );
        assert_eq!(paper.outline[3].title, "References");
        assert_eq!(
            paper.outline[4].title,
            if numbered { "2  Sources" } else { "Sources" }
        );
        assert_eq!(paper.outline[4].level, 2);
        let pdf = paper.pdf().unwrap();
        let contents = crate::native::pdf_page_text(&pdf, 0);
        assert!(
            contents.contains("Preface")
                && contents.contains("References")
                && contents.contains("Sources")
        );
        assert_eq!(contents.contains("1.1"), numbered);
        let body = crate::native::pdf_page_text(&pdf, 1);
        assert!(!contents.contains("{-}") && !body.contains("{-}"));
        let name = paper.pdf_destination("#references", None).unwrap();
        assert_eq!(paper.destinations[&name].page, paper.outline[3].page);
    }
}

#[test]
fn a_table_that_fits_one_page_moves_with_its_caption_and_note() {
    let rows: String = (0..12)
        .map(|index| format!("| Data {index:02} | 30 |\n"))
        .collect();
    let before = "One line of preceding prose.\n\n".repeat(18);
    let text = format!(
        "{before}Table caption:\n\n| Column[^detail] | Value |\n| --- | ---: |\n{rows}\n[^detail]: Note associated with the table."
    );
    let paper = compose(&text, Settings::default());
    assert_eq!(paper.page_count(), 2);
    let pdf = paper.pdf().unwrap();
    let first = crate::native::pdf_page_text(&pdf, 0);
    let second = crate::native::pdf_page_text(&pdf, 1);
    assert!(!first.contains("Table caption") && !first.contains("Data 00"));
    for label in [
        "Table caption",
        "Column",
        "Data 00",
        "Data 11",
        "Note associated",
    ] {
        assert!(second.contains(label), "{label} missing from {second}");
    }
}

#[test]
fn xy_chart_and_table_move_with_their_heading_caption_and_note() {
    let data = "| Month | Visits[^n] |\n| --- | ---: |\n| Jan | 10 |\n| Feb | 20 |\n| Mar | 30 |\n| Apr | 40 |\n";
    let chart = "```mermaid\nxychart\ntitle Results\nx-axis Month [Jan, Feb, Mar, Apr]\nbar Visits [10, 20, 30, 40]\n```";
    for style in DocumentStyle::ALL {
        let settings = Settings {
            document_style: Some(style),
            ..Settings::default()
        };
        for n in [14, 17, 22, 32] {
            let prefix = "Filler.\n\n".repeat(n);
            let source = format!(
                "{prefix}## Report\n\n### Details\n\nMonthly totals:\n\n{data}\n{chart}\n\n[^n]: Sample note."
            );
            let paper = compose(&source, settings.clone());
            let first = source_flow(&paper, prefix.len() + 3);
            for label in ["Details", "Monthly", "Month", "Apr", "xychart"] {
                assert_eq!(
                    source_flow(&paper, source.find(label).unwrap()),
                    first,
                    "{style:?} {n} {label}"
                );
            }
            let page = &paper.pages[first.0];
            assert!(
                page.0
                    .iter()
                    .any(|m| matches!(m, Mark::Diagram { diagram, y, scale, .. }
                if y + scale * diagram.height <= paper.geometry.bottom + 0.01))
            );
            if style == DocumentStyle::Contemporary && n == 17 {
                assert_eq!(first.0, 1);
                let text = crate::native::pdf_page_text(&paper.pdf().unwrap(), first.0);
                for label in [
                    "Report",
                    "Monthly",
                    "Month",
                    "Apr",
                    "Results",
                    "Sample note",
                ] {
                    assert!(text.contains(label), "{label} missing from {text}");
                }
            }
        }
    }
}

#[test]
fn xy_chart_reserves_the_linked_table_and_current_data_without_fine_tuning() {
    let rows: String = (1..=8)
        .map(|n| format!("| Week{n} | {n} | =B{n}*2 |\n"))
        .collect();
    let source = format!(
        "{}| Period | Goals | Sales |\n| --- | ---: | ---: |\n{rows}\n\
         ```mermaid\nxychart horizontal\n    %% linje:table A B,C *\n    x-axis Period [Old]\n    line Goals [900]\n    bar Sales [800]\n```",
        "Previous paragraph.\n\n".repeat(15)
    );
    for balance in [-2, 0, 2] {
        let mut settings = Settings::default();
        settings.layout.disable_fine_tuning = true;
        settings.layout.pagination_balance = balance;
        let paper = compose(&source, settings);
        assert_eq!(paper.page_count(), 2);
        for key in ["Period", "Week8", "xychart"] {
            assert_eq!(source_flow(&paper, source.find(key).unwrap()).0, 1, "{key}");
        }
        let text = crate::native::pdf_page_text(&paper.pdf().unwrap(), 1);
        assert_eq!(text.matches("Week8").count(), 2, "{text}");
        assert!(!text.contains("Old"));
    }
}

#[test]
fn xy_chart_follows_a_split_table_and_respects_a_manual_break() {
    let header = "| Month | Visits |\n| --- | ---: |\n";
    let chart = "```mermaid\nxychart-beta horizontal\n%% linje:table A B *\nx-axis Month [Old]\nline Visits [100]\n```";
    for style in [DocumentStyle::Contemporary, DocumentStyle::Editorial] {
        let settings = Settings {
            document_style: Some(style),
            ..Settings::default()
        };
        let data = "| Jan | 10 |\n| Feb | 20 |\n";
        let source = format!("{header}{data}\n<!-- linje:pagebreak -->\n\n{chart}");
        let paper = compose(&source, settings.clone());
        assert_eq!(paper.page_count(), 2);
        assert_eq!(source_flow(&paper, source.find("Feb").unwrap()).0, 0);
        assert_eq!(source_flow(&paper, source.find("xychart").unwrap()).0, 1);
        let page = crate::native::pdf_page_text(&paper.pdf().unwrap(), 1);
        assert!(page.contains("Feb") && !page.contains("Old"));

        let rows: String = (1..=64)
            .map(|n| format!("| Item{n:02} | {n} |\n"))
            .collect();
        let values = (1..=64)
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        let source =
            format!("## Activity\n\n{header}{rows}\n```mermaid\nxychart\nline [{values}]\n```");
        let paper = compose(&source, settings);
        let flow = |label| source_flow(&paper, source.find(label).unwrap()).0;
        assert_eq!(flow("Item01"), 0);
        assert!(flow("Item64") > 0 && flow("Item64") <= flow("xychart"));
        let pdf = paper.pdf().unwrap();
        for page in 0..=flow("Item64") {
            let text = crate::native::pdf_page_text(&pdf, page);
            assert!(
                text.contains("Month") && text.contains("Item"),
                "{style:?} {page}"
            );
        }
        assert_eq!(
            paper
                .pages
                .iter()
                .flat_map(|p| &p.0)
                .filter(|m| matches!(m, Mark::Diagram { .. }))
                .count(),
            1
        );
    }
}

#[test]
fn wrapped_table_cells_stay_together_in_the_reading_order() {
    let text = format!(
        "| First | Second |\n| --- | --- |\n| {} | {} |",
        "Alpha ".repeat(20),
        "Beta ".repeat(20)
    );
    let paper = compose(&text, Settings::default());
    let cells: Vec<_> = paper.pages[0]
        .0
        .iter()
        .filter_map(|mark| match mark {
            Mark::Text { line, x, .. } if line.source.is_some() => Some((*x, line.tag.continued)),
            _ => None,
        })
        .collect();
    assert!(cells.len() > 5);
    let mut starts = 0;
    for (i, &(x, continued)) in cells.iter().enumerate() {
        if continued {
            near(cells[i - 1].0, x);
        } else {
            starts += 1;
        }
    }
    assert_eq!(starts, 4);
}

#[test]
fn a_tall_table_row_keeps_its_content_and_continuation_headers() {
    let inside = "Long cell content spelling out a process. ".repeat(220);
    let text = format!("| Column | Value |\n| --- | ---: |\n| Row starts {inside} Row ends | 40 |");
    let paper = compose(&text, Settings::default());
    assert!(paper.page_count() > 2 && paper.page_count() < 20);
    let pdf = paper.pdf().unwrap();
    let mut total = 0;
    for page in 0..paper.page_count() {
        let text = crate::native::pdf_page_text(&pdf, page);
        assert!(text.contains("Column"), "missing header on page {page}");
        total += text.matches("Long cell").count();
        if page == paper.page_count() - 1 {
            assert!(text.contains("Row ends"));
        }
    }
    assert!(total > 180, "extracted {total} of 220 repeated phrases");
}

#[test]
fn editorial_column_trials_require_room_for_two_columns_at_the_selected_type_size() {
    let mut settings = Settings {
        document_style: Some(DocumentStyle::Editorial),
        ..Settings::default()
    };
    settings.layout.body_size = Some(17.);
    let a4 = Geometry::new(&settings);
    near(
        a4.column_width(&settings).unwrap(),
        (a4.content() - COLUMN_GAP) / 2.,
    );
    settings.layout.paper = crate::document::PaperSize::A5;
    assert!(Geometry::new(&settings).column_width(&settings).is_none());
    let composer = Composer::new(&settings, None, None);
    assert!(!composer.columns.refine);
    assert!(composer.columns.width.is_none());
}

#[test]
fn editorial_repeats_table_headers_across_columns_and_keeps_full_page_breaks() {
    let settings = Settings {
        document_style: Some(DocumentStyle::Editorial),
        contents: true,
        ..Settings::default()
    };
    let rows: String = (0..28)
        .map(|index| {
            format!(
                "| Task {index:02} | Description with enough words to wrap onto several lines. |\n"
            )
        })
        .collect();
    let text = format!(
        "# Work log\n\n## Progress\n\n| Item | Details |\n| --- | --- |\n{rows}\n<!-- linje:pagebreak -->\n\n## Review\n\nFinal observation."
    );
    let paper = compose(&text, settings.clone());
    assert!(
        paper.pages[0]
            .0
            .iter()
            .any(|mark| matches!(mark, Mark::Jump { .. }))
    );
    let body_page = paper.position_for_source(0).unwrap().page;
    assert_eq!(body_page, 1);
    let next_page = paper
        .position_for_source(text.find("## Review").unwrap())
        .unwrap()
        .page;
    let previous_page = paper
        .position_for_source(text.find("Task 27").unwrap())
        .unwrap()
        .page;
    assert_eq!(next_page, previous_page + 1);
    let rules: Vec<_> = paper.pages[body_page]
        .0
        .iter()
        .filter_map(|mark| match mark {
            Mark::Rect {
                x,
                w,
                ink: Ink::Accent,
                ..
            } => Some((x, w)),
            _ => None,
        })
        .collect();
    let width = (paper.geometry.content() - COLUMN_GAP) / 2.0;
    assert_eq!(rules.len(), 2);
    near(*rules[0].0, paper.geometry.left);
    near(*rules[1].0, paper.geometry.left + width + COLUMN_GAP);
    for (_, actual) in rules {
        near(*actual, width);
    }
    let mut narrow = settings;
    narrow.layout.paper = crate::document::PaperSize::A5;
    narrow.layout.left = Some(130.0);
    narrow.layout.right = Some(130.0);
    let one_column = compose(&text, narrow);
    assert!(
        one_column
            .source_positions
            .iter()
            .all(|anchor| !anchor.right_column)
    );
}

#[test]
fn table_alignment_is_fixed_across_pages_and_editorial_columns() {
    let mut text = "| Key | Ref | Sum |\n| :--- | :---: | ---: |\n".to_owned();
    for i in 0..160 {
        let key = if i < 40 { "Alpha" } else { "B" };
        let code = if (40..100).contains(&i) { "WXYZ" } else { "C" };
        let value = if i >= 100 { "12500" } else { "9" };
        text.push_str(&format!("| {key} | {code} | {value} |\n"));
    }
    for style in DocumentStyle::ALL {
        let paper = compose(
            &text,
            Settings {
                document_style: Some(style),
                ..Settings::default()
            },
        );
        assert!(paper.page_count() >= 3, "{style:?}");
        let mut axes = None;
        let mut headers = 0;
        let mut rows = 0;
        for page in &paper.pages {
            let mut origin = None;
            let mut cells = Vec::new();
            for mark in &page.0 {
                match mark {
                    Mark::Rect {
                        x,
                        w,
                        ink: Ink::Accent,
                        ..
                    } => {
                        let left = paper.geometry.left;
                        if style == DocumentStyle::Editorial {
                            let column = (paper.geometry.content() - COLUMN_GAP) / 2.0;
                            near(*w, column);
                            near(
                                *x,
                                if origin.is_none() {
                                    left
                                } else {
                                    left + column + COLUMN_GAP
                                },
                            );
                        } else {
                            near(*x, left);
                            near(*w, paper.geometry.content());
                        }
                        origin = Some(*x);
                        headers += 1;
                    }
                    Mark::Text {
                        x, baseline, line, ..
                    } if *baseline <= paper.geometry.bottom => {
                        cells.push((*x - origin.unwrap(), line.width));
                    }
                    Mark::Rect { ink: Ink::Rule, .. } => {
                        assert_eq!(cells.len(), 3, "{style:?}");
                        let row = [
                            cells[0].0,
                            cells[1].0 + cells[1].1 / 2.0,
                            cells[2].0 + cells[2].1,
                        ];
                        let expected = *axes.get_or_insert(row);
                        for (actual, expected) in row.into_iter().zip(expected) {
                            near(actual, expected);
                        }
                        rows += 1;
                        cells.clear();
                    }
                    _ => {}
                }
            }
            assert!(origin.is_some() && cells.is_empty());
        }
        assert_eq!(rows - headers, 160);
        if style == DocumentStyle::Editorial {
            assert!(headers > paper.page_count());
        }
    }
}

#[test]
fn wide_measurements_keep_words_and_grouped_numbers_without_repeating_data() {
    let headings = [
        "Length",
        "Thickness",
        "Volume",
        "Diameter",
        "Density",
        "Velocity",
        "Area",
        "Pressure",
        "Energy",
        "Weight",
        "Power",
        "Current",
        "Resistance",
        "Amplitude",
        "Frequency",
    ];
    let cells = |items: &[&str]| format!("| {} |\n", items.join(" | "));
    let source = cells(&headings)
        + &cells(&["---"; 15])
        + &cells(&["123 456"; 15])
        + &cells(&["789 012"; 15]);
    for style in DocumentStyle::ALL {
        let doc = compose(
            &source,
            Settings {
                document_style: Some(style),
                ..Default::default()
            },
        );
        let pdf = doc.pdf().unwrap();
        let text = crate::native::pdf_page_text(&pdf, 0);
        for name in headings {
            assert_eq!(text.matches(name).count(), 1, "{style:?}: {text}");
        }
        for amount in ["123 456", "789 012"] {
            assert_eq!(
                text.matches(amount).count(),
                headings.len(),
                "{style:?}: {text}"
            );
        }
    }
}

#[test]
fn wide_tables_repeat_sparse_identifiers_but_not_duplicate_or_measured_values() {
    for (header, a, b, repeat) in [
        ("Customer ID", "924", "518", true),
        ("Varenr.", "37", "1042", true),
        ("SKU", "202-A", "518-B", true),
        ("Site", "North", "West", true),
        ("ID", "924", "924", false),
        ("Revenue", "924", "518", false),
        ("Distance", "21 km", "36 km", false),
    ] {
        let source = format!(
            "| {header} |{}\n| --- |{}\n| {a} |{}\n| {b} |{}\n",
            " Measurement |".repeat(12),
            " --- |".repeat(12),
            " 4 |".repeat(12),
            " 8 |".repeat(12)
        );
        let paper = compose(&source, Settings::default());
        let text = crate::native::pdf_page_text(&paper.pdf().unwrap(), 0);
        let bands = paper.pages[0]
            .0
            .iter()
            .filter(|m| {
                matches!(
                    m,
                    Mark::Rect {
                        ink: Ink::Accent,
                        ..
                    }
                )
            })
            .count();
        assert!(bands > 1);
        assert_eq!(
            text.matches(header.split_whitespace().next().unwrap())
                .count(),
            if repeat { bands } else { 1 },
            "{text}"
        );
        if a != b {
            assert_eq!(
                text.matches(a).count(),
                if repeat { bands } else { 1 },
                "{text}"
            );
        }
    }
}

#[test]
fn wide_table_reuses_the_key_column_in_the_last_partial_group() {
    let mut text = format!(
        "| Key |{}\n| ---: |{}\n",
        " Measurement |".repeat(12),
        " :--- |".repeat(12)
    );
    for i in 0..70 {
        text.push_str(&format!("| {i} |{}\n", " A |".repeat(12)));
    }
    for style in DocumentStyle::ALL {
        let paper = compose(
            &text,
            Settings {
                document_style: Some(style),
                ..Settings::default()
            },
        );
        let mut edges = None;
        let mut headers = 0;
        for page in &paper.pages {
            for (i, mark) in page.0.iter().enumerate() {
                if let Mark::Rect {
                    x,
                    ink: Ink::Accent,
                    ..
                } = mark
                {
                    let mut header = page.0[i + 1..].iter().filter_map(|m| match m {
                        Mark::Text { x, line, .. } => Some((*x, line.width)),
                        _ => None,
                    });
                    let (key, width) = header.next().unwrap();
                    let next = header.next().unwrap().0;
                    let (right, left) = *edges.get_or_insert((key + width - x, next - x));
                    near(key + width - x, right);
                    near(next - x, left);
                    headers += 1;
                }
            }
        }
        assert!(headers >= 4);
    }
}

fn second_column_positions(paper: &Paper) -> Vec<(usize, f64)> {
    let mut positions = Vec::new();
    for (page, marks) in paper.pages.iter().enumerate() {
        for (index, mark) in marks.0.iter().enumerate() {
            if matches!(
                mark,
                Mark::Rect {
                    ink: Ink::Accent,
                    ..
                }
            ) {
                let x = marks.0[index + 1..]
                    .iter()
                    .filter_map(|m| match m {
                        Mark::Text { x, .. } => Some(*x),
                        _ => None,
                    })
                    .nth(1)
                    .unwrap();
                positions.push((page, x));
            }
        }
    }
    positions
}

#[test]
fn calculation_grid_survives_page_breaks_and_isolates_an_oversized_table() {
    use crate::calculations::{chapter, notebook};
    let titles = "// @document-columns [\"Item\",\"Basis\",\"Total\"]\n";
    let wide = "W".repeat(48);
    let exceptional = format!("// @columns [\"{wide}\",\"Local{wide}\",\"{wide}\"]\nExtra = 2\n\n");
    for style in DocumentStyle::ALL {
        let mut layout = notebook::Layout::default();
        layout.page.document_style = Some(style);
        let render = |exception: &str, studio: bool| {
            let text = format!(
                "{titles}A = 2\n\nAnnual costs = A * 3\n\n{exception}{}\nNet = A + 4",
                "2 + 2\n".repeat(90)
            );
            let rows = notebook::calculate(&text, layout.digits);
            assert!(rows.iter().all(|r| r.problem.is_empty()));
            let part = chapter(&rows, &layout, "Costs.solve");
            if studio {
                let mut blocks = crate::markdown::parse(
                    "| Narrative | Other | Value |\n| --- | --- | --- |\n| Independent | Notes | 1 |\n\n",
                    None,
                );
                blocks.extend(part.blocks);
                Paper::compose_with_chapters(&part.document, &blocks, DATE, None, None, &[])
            } else {
                Paper::notebook(&part.document, &part.blocks, DATE)
            }
        };
        let control = render("", false);
        let reference = second_column_positions(&control);
        assert!(reference.len() > 4 && reference[0].0 == reference[1].0);
        assert!(reference.last().unwrap().0 > reference[0].0);
        let expected = reference[0].1;
        assert!(reference.iter().all(|&(_, x)| x == expected));
        for studio in [false, true] {
            let paper = render(&exceptional, studio);
            let mut regular = second_column_positions(&paper);
            if studio {
                regular.remove(0); // Markdown
            }
            let local = regular.remove(2);
            assert!(regular.len() > 4 && regular[0].0 == regular[1].0);
            assert!(regular.last().unwrap().0 > regular[0].0);
            assert!(
                regular.iter().all(|&(_, x)| x == expected),
                "{style:?} studio={studio} expected {expected}, found {regular:?}"
            );
            assert_ne!(local.1, expected);
        }
    }
}

#[test]
fn long_notebook_measures_every_row_and_ignores_other_table_shapes() {
    use crate::calculations::{chapter, notebook};
    let mut layout = notebook::Layout::default();
    layout.page.layout.paper = crate::document::PaperSize::Letter;
    let render = |start: &str, mixed: bool| {
        let source = format!("{start}\n{}\nA = 1", "2 + 2\n".repeat(130));
        let rows = notebook::calculate(&source, layout.digits);
        let mut part = chapter(&rows, &layout, "Details.solve");
        if mixed {
            let summary = notebook::Layout {
                formulas: false,
                ..layout.clone()
            };
            let rows =
                notebook::calculate("Administration and other expenses = 12", summary.digits);
            part.blocks
                .extend(chapter(&rows, &summary, "Summary.solve").blocks);
        }
        let paper = Paper::compose(&part.document, &part.blocks, DATE, None, None);
        let mut positions = second_column_positions(&paper);
        if mixed {
            positions.pop();
        }
        let first = positions[0].1;
        assert!(positions.len() > 3 && positions.iter().all(|&(_, x)| x == first));
        first
    };
    // The only wide label changes from an odd to an even row.
    let wide = "Electricity consumption = 2";
    let first = render(&format!("{wide}\n2 + 2"), false);
    assert_eq!(first, render(&format!("2 + 2\n{wide}"), true));
    assert_ne!(first, render("2 + 2\n2 + 2", false));
}

#[test]
fn notebook_columns_keep_the_same_edges_across_sections_and_pages() {
    for style in crate::document::NOTEBOOK_STYLES {
        for formulas in [false, true] {
            let mut doc = Document::default();
            doc.settings.document_style = Some(style);
            let mut source = String::new();
            for body in ["1", "Averylongunbrokenitemname".repeat(5).as_str(), "Z"] {
                if !source.is_empty() {
                    source.push_str("\n<!-- linje:pagebreak -->\n\n");
                }
                source.push_str(&if formulas {format!("| Item | Calculation | Result |\n| --- | --- | ---: |\n| {body} | 42 | 2 |\n")}else{format!("| Item | Result |\n| --- | ---: |\n| {body} | 2 |\n")});
            }
            doc.text = source;
            let blocks = crate::markdown::parse_shared(&doc.text, None);
            let paper = Paper::notebook(&doc, &blocks, DATE);
            assert_eq!(paper.page_count(), 3);
            let headers = paper
                .pages
                .iter()
                .map(|page| {
                    page.0
                        .iter()
                        .filter_map(|m| match m {
                            Mark::Text { x, .. } => Some(*x),
                            _ => None,
                        })
                        .take(if formulas { 3 } else { 2 })
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>();
            assert_eq!(headers[0].len(), if formulas { 3 } else { 2 });
            assert_eq!(headers[0], headers[1], "{style:?}");
            assert_eq!(headers[1], headers[2], "{style:?}");
            let pdf = paper.pdf().unwrap();
            for i in 0..3 {
                assert!(crate::native::pdf_page_text(&pdf, i).contains("Result"));
                assert!(paper.preview(i, 320).width() > 0);
            }
        }
    }
}

#[test]
fn landscape_tables_repeat_headers_and_stay_inside_the_text_area() {
    let mut settings = Settings::default();
    settings.layout.landscape = true;
    settings.layout.paper = crate::document::PaperSize::A5;
    settings.layout.left = Some(45.0);
    settings.layout.right = Some(60.0);
    let rows = (0..70).map(|i| format!("| {i} | 2026-12-06 | A substantial explanatory column with enough words to reveal narrow columns. | AC-{i} |"))
            .collect::<Vec<_>>().join("\n");
    let table =
        format!("| No. | Date | Description | Code |\n| ---: | :---: | --- | --- |\n{rows}");
    let paper = compose(&table, settings);
    assert!(paper.page_count() > 2);
    assert!(paper.geometry.width > paper.geometry.height);
    for page in &paper.pages {
        let header = page.0.iter().find(|mark| {
            matches!(
                mark,
                Mark::Rect {
                    ink: Ink::Accent,
                    ..
                }
            )
        });
        assert!(header.is_some(), "repeat the table header");
        for mark in &page.0 {
            if let Mark::Rect { x, y, w, h, .. } = mark {
                assert!(*x >= paper.geometry.left - 0.1);
                assert!(x + w <= paper.geometry.right + 0.1);
                assert!(y + h <= paper.geometry.bottom + 0.1);
            }
        }
    }
}

#[test]
fn continued_notes_leave_room_for_a_tall_diagram_and_its_heading() {
    let steps = (0..18)
        .map(|i| format!("S{i} --> S{}\n", i + 1))
        .collect::<String>();
    let text = format!(
        "Source.[^n]\n\n## Process\n\n```mermaid\nflowchart TD\n{steps}```\n\n[^n]: {}",
        "Note details. ".repeat(280)
    );
    for style in DocumentStyle::ALL {
        let paper = compose(
            &text,
            Settings {
                document_style: Some(style),
                ..Settings::default()
            },
        );
        let page = &paper.pages[paper.outline[0].page];
        let (left, right, bottom) = page
            .0
            .iter()
            .find_map(|mark| match mark {
                Mark::Diagram {
                    x,
                    y,
                    scale,
                    diagram,
                } => Some((*x, x + scale * diagram.width, y + scale * diagram.height)),
                _ => None,
            })
            .unwrap_or_else(|| panic!("stranded heading in {style:?}"));
        assert!(bottom <= paper.geometry.bottom);
        let mut shared = false;
        for mark in &page.0 {
            if let Mark::Text {
                x,
                baseline,
                line,
                ink: Ink::Muted,
            } = mark
                && *baseline < paper.geometry.bottom
                && *x < right
                && x + line.width > left
            {
                assert!(*baseline - line.ascent >= bottom, "overlap in {style:?}");
                shared = true;
            }
        }
        assert!(shared, "no room left for the note in {style:?}");
    }
}

#[test]
fn a_heading_moves_with_its_gantt_diagram() {
    let rows = (1..=12)
        .map(|day| format!("Task {day}: 2026-12-{day:02}, 2d\n"))
        .collect::<String>();
    let text = format!(
        "{}## Gantt\n\n```mermaid\ngantt\ntitle Plan\n{rows}```\n",
        "An ordinary line of text.\n\n".repeat(16)
    );
    let paper = compose(&text, Settings::default());
    let heading = paper.destinations["heading-0"].page;
    let diagram = paper
        .pages
        .iter()
        .position(|page| {
            page.0
                .iter()
                .any(|mark| matches!(mark, Mark::Diagram { .. }))
        })
        .unwrap();
    assert!(heading > 0);
    assert_eq!(heading, diagram);
}

#[test]
fn wide_tables_preserve_all_columns_and_leave_room_for_glyphs() {
    let headings = (0..26).map(|i| format!(" H{i} |")).collect::<String>();
    let separators = " --- |".repeat(26);
    let values = " 2026-12-06 |".repeat(26);
    let text = format!("|{headings}\n|{separators}\n|{values}");
    let paper = compose(&text, Settings::default());
    let mut words = 0;
    for mark in paper.pages.iter().flat_map(|page| &page.0) {
        if let Mark::Text {
            x,
            line,
            ink: Ink::Body | Ink::Accent,
            ..
        } = mark
        {
            assert!(
                x + line.width <= paper.geometry.right + 0.5,
                "{x} + {} > {}",
                line.width,
                paper.geometry.right
            );
            words += 1;
        }
    }
    assert!(words >= 52);
    let headers = paper
        .pages
        .iter()
        .flat_map(|page| &page.0)
        .filter(|mark| {
            matches!(
                mark,
                Mark::Rect {
                    ink: Ink::Accent,
                    ..
                }
            )
        })
        .count();
    assert!(headers >= 2);
}

#[test]
fn pdf_contains_links_outlines_and_vector_content() {
    let text = "# Start\n\n[Jump](#norsk-æøå-1) and [Web](https://example.com). A reference[^n]. $x^2$.\n\n[^n]: A note.\n\n<!-- linje:pagebreak -->\n\n## Norsk æøå\n\n## Norsk æøå\n\n```mermaid\nflowchart LR\nA[Before] --> B[After]\n```\n";
    let paper = compose(text, Settings::default());
    assert!(paper.anchors.contains_key("norsk-æøå-1"));
    assert_eq!(paper.destinations["linje-footnote-1"].page, 0);
    assert_eq!(paper.page_count(), 2);
    assert!(
        paper.pages[1]
            .0
            .iter()
            .any(|mark| matches!(mark, Mark::Diagram { .. }))
    );
    assert!(
        paper.pages[0]
            .0
            .iter()
            .any(|mark| matches!(mark, Mark::Text { line, .. } if !line.formulas.is_empty()))
    );
    let pdf = paper.pdf().unwrap();
    // Heading jump, note reference and return link.
    assert_eq!(crate::native::inspect_pdf(&pdf), (1, 2, 1, 3));
}

#[test]
fn contents_depth_filters_only_entries_and_preserves_jump_targets() {
    use crate::document::ContentsDepth;
    let text = "# First\n\n## Section\n\n### Detail\n\n#### Note\n\n##### More\n\n###### Last\n\n<!-- linje:pagebreak -->\n\n# Closing {-}\n\nEnd.";
    for (i, depth) in ContentsDepth::ALL.into_iter().enumerate() {
        let paper = compose(
            text,
            Settings {
                contents: true,
                contents_depth: depth,
                numbered_headings: true,
                ..Default::default()
            },
        );
        assert_eq!(paper.outline.len(), 7);
        assert_eq!(paper.outline[2].title, "1.1.1  Detail");
        let links: Vec<_> = paper.pages[0]
            .0
            .iter()
            .filter_map(|mark| match mark {
                Mark::Jump { heading, y, height } => Some((*heading, y + height / 2.)),
                _ => None,
            })
            .collect();
        assert_eq!(links.len(), i + 2);
        let &(index, y) = links.last().unwrap();
        assert_eq!(index, 6);
        assert!(matches!(paper.preview_link(0, paper.geometry.left + 1., y),
                Some(PreviewLink::Internal(dest)) if dest.page == paper.outline[6].page
                    && dest.source == text.find("# Closing")));
        let pdf = paper.pdf().unwrap();
        assert_eq!(crate::native::inspect_pdf(&pdf), (2, 1, 0, links.len()));
        let toc = crate::native::pdf_page_text(&pdf, 0);
        assert!(toc.contains("Closing"), "{toc}");
        assert!(
            toc.contains(&(paper.outline[6].page + 1).to_string()),
            "{toc}"
        );
        assert_eq!(toc.contains("Detail"), i >= 2, "{toc}");
        assert_eq!(toc.contains("Last"), i == 5, "{toc}");
    }
    let empty = compose(
        "## Only a subheading",
        Settings {
            contents: true,
            contents_depth: ContentsDepth::ALL[0],
            ..Default::default()
        },
    );
    assert_eq!(empty.contents_page(), None);
    assert_eq!(empty.page_count(), 1);
}

#[test]
fn contents_links_keep_exact_heading_offsets_with_or_without_a_cover() {
    let text = "## Første\n\nEn tekst med æøå.\n\n## Andre\n\nMer tekst.";
    let start = text[..text.find("## Andre").unwrap()].chars().count();
    for cover in [true, false] {
        for own in [false, true] {
            let mut settings = Settings::default();
            settings.title_page.enabled = cover;
            settings.contents = true;
            settings.contents_own_page = own;
            settings.contents_title = "Oversikt".into();
            let paper = compose(text, settings);
            let page = usize::from(cover);
            let pdf = paper.pdf().unwrap();
            let rendered = crate::native::pdf_page_text(&pdf, page);
            assert!(rendered.contains("Oversikt") && !rendered.contains("TABLE OF CONTENTS"));
            let y = paper.pages[page]
                .0
                .iter()
                .find_map(|mark| match mark {
                    Mark::Jump {
                        heading: 1,
                        y,
                        height,
                    } => Some(y + height / 2.),
                    _ => None,
                })
                .unwrap();
            let Some(PreviewLink::Internal(dest)) =
                paper.preview_link(page, paper.geometry.left + 1., y)
            else {
                panic!()
            };
            assert_eq!(dest.source, Some(start));
            assert_eq!(dest.page, paper.position_for_source(start).unwrap().page);
            assert_eq!(paper.source_at(page, 0., y), None);
        }
    }
}

#[test]
fn source_anchors_follow_generated_pages_and_include_markdown_prefixes() {
    let settings = Settings {
        title_page: TitlePage {
            enabled: true,
            ..TitlePage::default()
        },
        contents: true,
        contents_own_page: true,
        ..Settings::default()
    };
    let text = format!(
        "# Overskrift\n\n```text\n{}```\n",
        "Innrykket kode med å og ø\n".repeat(130)
    );
    let paper = compose(&text, settings);
    assert_eq!(paper.source_at(0, 0.0, HEIGHT), None);
    assert_eq!(paper.source_at(1, 0.0, HEIGHT), None);
    assert_eq!(paper.source_at(2, 0.0, 0.0), Some(0));
    assert_eq!(paper.position_for_source(0).unwrap().page, 2);

    let page = paper.page_count() - 1;
    assert!(page > 2);
    let cursor = paper.source_at(page, 0.0, 0.0).unwrap();
    let code = text.chars().skip(cursor).take(10).collect::<String>();
    assert_eq!(code, "Innrykket ");
    assert_eq!(paper.position_for_source(cursor).unwrap().page, page);
}

#[test]
fn scrolling_over_multi_page_contents_ignores_generated_regions_on_shared_pages() {
    let text = (0..48)
            .map(|index| format!("## Seksjon {index}: presentasjon, arbeidsflyt og detaljer\n\nEt kort avsnitt med vanlig tekst.\n\n"))
            .collect::<String>();
    for contents_own_page in [false, true] {
        let mut settings = Settings::default();
        settings.title_page.enabled = true;
        settings.contents = true;
        settings.contents_own_page = contents_own_page;
        settings.document_style = Some(DocumentStyle::Editorial);
        settings.layout.paper = crate::document::PaperSize::A5;
        let paper = compose(&text, settings);
        let contents = &paper.generated_pages.contents;
        assert!(contents.len() > 1);
        let first = paper.position_for_source(0).unwrap();
        assert!(first.page >= contents.end - 1);
        assert_eq!(paper.source_at(first.page, 0.0, first.y), Some(0));

        for page in 0..contents.end - usize::from(!contents_own_page) {
            assert_eq!(paper.source_at(page, 0.0, paper.geometry.height), None);
        }
        if let Some(end) = paper.generated_pages.shared_contents_end {
            for x in [0.0, paper.geometry.width * 0.75] {
                assert_eq!(paper.source_at(contents.end - 1, x, end - 1.0), None);
            }
        }

        let right = paper
            .source_positions
            .iter()
            .find(|anchor| anchor.right_column)
            .unwrap();
        let position = right.position;
        assert_eq!(
            paper.source_at(position.page, paper.geometry.width * 0.75, position.y),
            Some(right.offset)
        );
        assert!(paper.source_at(position.page, 0.0, position.y).unwrap() < right.offset);
    }
}

#[test]
fn heading1_break_follows_chapters_without_blank_pages_or_changes_to_subheadings() {
    use crate::document::Heading1Break;
    let source = "# One\n\nShort.\n\n## Details\n\nText.\n\n# Two {-} {-toc}\n\nEnd.";
    for style in DocumentStyle::ALL {
        let mut s = Settings {
            document_style: Some(style),
            ..Settings::default()
        };
        for mode in [
            Heading1Break::Automatic,
            Heading1Break::Prefer,
            Heading1Break::Always,
        ] {
            s.layout.heading1_break = mode;
            let doc = compose(source, s.clone());
            assert_eq!(
                doc.page_count(),
                if mode == Heading1Break::Always { 2 } else { 1 },
                "{style:?}"
            );
            assert_eq!(
                doc.position_for_source(source.find("##").unwrap())
                    .unwrap()
                    .page,
                0
            );
            let manual = compose(
                &source.replace(
                    "# Two",
                    "<!-- linje:pagebreak -->\n\n<!-- linje:pagebreak -->\n\n# Two",
                ),
                s.clone(),
            );
            assert_eq!(manual.page_count(), 2);
            assert_eq!(manual.position_for_source(0).unwrap().page, 0);
        }
        let nested = compose(
            "Intro.\n\n> # Quote\n\n- # List\n\n## Subheading",
            s.clone(),
        );
        assert_eq!(nested.page_count(), 1);
        let mut front = s.clone();
        front.contents = true;
        front.title_page.enabled = true;
        for own in [false, true] {
            front.contents_own_page = own;
            let doc = compose(source, front.clone());
            assert_eq!(doc.page_count(), 4);
            assert_eq!(doc.position_for_source(0).unwrap().page, 2);
            assert_eq!(
                doc.position_for_source(source.find("# Two").unwrap())
                    .unwrap()
                    .page,
                3
            );
        }
    }
}

#[test]
fn heading1_break_preference_tracks_edits_and_uses_both_columns() {
    use crate::document::Heading1Break;
    let mut s = Settings::default();
    let g = Geometry::new(&s);
    let (_, line, gap) = s.body_metrics();
    let height = g.bottom - g.top;
    let count = (0.76 * height / (line + gap)).ceil() as usize;
    let source = format!("{}# Next\n\nBody.", "One line.\n\n".repeat(count));
    assert_eq!(compose(&source, s.clone()).page_count(), 1);
    s.layout.heading1_break = Heading1Break::Prefer;
    assert_eq!(compose(&source, s.clone()).page_count(), 2);
    assert_eq!(
        compose(&source.replacen("One line.\n\n", "", 3), s.clone()).page_count(),
        1
    );
    s.document_style = Some(DocumentStyle::Editorial);
    let g = Geometry::new(&s);
    let (_, line, gap) = s.body_metrics();
    let n = ((g.bottom - g.top) / (line + gap)) as usize;
    for (count, expected) in [(n, 1), (n * 8 / 5, 2)] {
        let text = format!("{}# Next\n\nBody.", "One line.\n\n".repeat(count));
        assert_eq!(compose(&text, s.clone()).page_count(), expected);
    }
}

#[test]
fn title_and_contents_have_independent_page_breaks() {
    for (cover, contents_own_page, contents_page, body_page) in [
        (false, false, 1, 1),
        (true, false, 2, 2),
        (false, true, 1, 2),
        (true, true, 2, 3),
    ] {
        let settings = Settings {
            title_page: TitlePage {
                enabled: cover,
                ..TitlePage::default()
            },
            contents: true,
            contents_own_page,
            numbered_headings: true,
            ..Settings::default()
        };
        let paper = compose(
            "# Innledning\n\n## Bakgrunn\n\nBrødtekst.\n\n# Avslutning",
            settings,
        );
        let contents = &paper.pages[contents_page - 1].0;
        let body = &paper.pages[body_page - 1].0;
        assert_eq!(paper.page_count(), body_page);
        assert_eq!(
            contents
                .iter()
                .filter_map(|mark| match mark {
                    Mark::Jump { heading, .. } => Some(*heading),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            [0, 1, 2]
        );
        let mut body_numbers = Vec::new();
        for (index, mark) in body.iter().enumerate() {
            if let Mark::Destination { heading, .. } = mark {
                let Mark::Text { line, ink, .. } = &body[index + 1] else {
                    panic!("Missing body heading number");
                };
                assert!(matches!(
                    (heading, ink),
                    (1, Ink::Body) | (0 | 2, Ink::Accent)
                ));
                body_numbers.push((*heading, line.width));
            }
        }
        let mut typesetter = Typesetter {
            digits: Digits::Tabular,
            ..Default::default()
        };
        for (index, number) in ["1", "1.1", "2"].into_iter().enumerate() {
            assert_eq!(body_numbers[index].0, index);
            let metrics = paper.style.headings[usize::from(index == 1)];
            near(
                body_numbers[index].1,
                typesetter
                    .unwrapped(
                        number,
                        metrics
                            .family
                            .regular()
                            .with_emphasis(metrics.bold, metrics.italic),
                        metrics.size,
                    )
                    .unwrap()
                    .width,
            );
        }
    }
}

#[test]
fn heading_labels_follow_the_first_baseline_and_style() {
    for style in DocumentStyle::ALL {
        let paper = compose(
            "# Overordnet metode for testing av programvare med en lang overskrift som brytes over flere linjer\n\n## Innledning\n\n### Formål",
            Settings {
                document_style: Some(style),
                numbered_headings: true,
                ..Default::default()
            },
        );
        let mut count = 0;
        for page in &paper.pages {
            for marks in page.0.windows(3) {
                let [
                    Mark::Destination { heading, .. },
                    Mark::Text {
                        line: label,
                        baseline: label_y,
                        x: left,
                        ..
                    },
                    Mark::Text {
                        line, baseline, x, ..
                    },
                ] = marks
                else {
                    continue;
                };
                assert_eq!(*heading, count);
                count += 1;
                near(*label_y, *baseline);
                assert!(*left >= 0. && left + label.width < *x);
                assert!(label.base_face == line.base_face);
                assert!(
                    label.base_size >= line.base_size * 0.75 && label.base_size <= line.base_size
                );
                if *heading == 0 {
                    assert_eq!(
                        *left < paper.geometry.left,
                        paper.style.heading_numbers_in_margin
                    );
                }
            }
        }
        assert_eq!(count, 3, "{style:?}");
    }
}

#[test]
fn title_page_centers_its_own_fields_and_suppresses_margin_text() {
    let settings = Settings {
        title_page: TitlePage {
            enabled: true,
            title: "Rapport".into(),
            subtitle: "Vinteren 2026".into(),
            details: "Ada Lovelace\n\nLinje".into(),
            ..Default::default()
        },
        header: MarginFields {
            left: "Topp".into(),
            ..MarginFields::default()
        },
        document_style: Some(DocumentStyle::Signature),
        ..Settings::default()
    };
    let paper = compose("# Vanlig overskrift", settings.clone());
    assert_eq!(paper.page_count(), 2);
    assert_eq!(paper.title, "Rapport");
    let mut baselines = Vec::new();
    for mark in &paper.pages[0].0 {
        let Mark::Text {
            x, baseline, line, ..
        } = mark
        else {
            panic!("Unexpected title page mark");
        };
        let (offset, width) = line.horizontal_ink();
        near(x + offset + width / 2.0, WIDTH / 2.0);
        baselines.push(*baseline);
    }
    assert_eq!(baselines.len(), 4);
    assert!(baselines.windows(2).all(|rows| rows[0] < rows[1]));
    assert!(baselines[3] - baselines[2] > 35.0);
    assert!(baselines[0] > 180.0 && baselines[3] < 390.0);
    assert_eq!(margin_marks(&paper.pages[1], HEADER).len(), 1);
    assert_eq!(margin_marks(&paper.pages[1], FOOTER).len(), 1);
    assert!(paper.pdf().unwrap().starts_with(b"%PDF-"));
    let compact = paper.preview(0, 256);
    let large = paper.preview(0, 512);
    assert_eq!((compact.width(), large.width()), (256, 512));
    assert!(compact.pixels().len() < large.pixels().len() / 3);
    assert_eq!(compose("", settings).page_count(), 1);
}

fn source_flow(paper: &Paper, offset: usize) -> (usize, bool) {
    let i = paper
        .source_positions
        .partition_point(|a| a.offset <= offset);
    let anchor = &paper.source_positions[i - 1];
    (anchor.position.page, anchor.right_column)
}

#[test]
fn adjacent_lists_share_the_footnote_separator_only_on_the_same_page() {
    let text = "- First[^a]\n\n1. Second[^b]\n\n[^a]: One.\n[^b]: Two.";
    let blocks = crate::markdown::parse(text, None);
    assert_ne!(blocks[0].list_id, blocks[1].list_id);
    for style in DocumentStyle::ALL {
        let settings = Settings {
            document_style: Some(style),
            ..Settings::default()
        };
        for new_page in [false, true] {
            let mut c = Composer::new(&settings, None, None);
            c.front_matter(&blocks, "");
            let mut flow = blocks::BlockFlow::default();
            c.layout_block(&blocks, 0, &mut [], &mut flow);
            assert!(c.footnotes.height > 0.);
            let shared = c.list_opening(&blocks[1..], c.group_space(0., 0.));
            if new_page {
                c.start_page();
            }
            let opening = c.list_opening(&blocks[1..], c.group_space(0., 0.));
            let before = c.body_bottom() - c.y;
            c.layout_block(&blocks, 1, &mut [], &mut flow);
            let placed = before - (c.body_bottom() - c.y) - c.prose_gap(&blocks[1]);
            near(opening, placed);
            if new_page {
                near(opening - shared, c.style.notes.gap - c.style.notes.spacing);
            }
        }
    }
}

#[test]
fn adjacent_lists_reserve_independent_openings_including_nested_items() {
    let first = "- Parent\n  - Child A\n  - Child B\n- Last\n";
    let second = "1. New list\n2. Next\n3. End\n";
    let source = format!("{first}\n{second}");
    let blocks = crate::markdown::parse(&source, None);
    assert_eq!(blocks.len(), 7);
    assert_ne!(blocks[0].list_id, blocks[4].list_id);
    assert!(blocks[1].indent > blocks[0].indent);
    for step in -2..=2 {
        let mut settings = Settings::default();
        settings.layout.pagination_balance = step;
        let opening = |items: &[Block]| {
            let mut c = Composer::new(&settings, None, None);
            c.opening_height(items, c.group_space(0., 0.), 0.)
        };
        let first_height = opening(&blocks[..4]);
        assert!(first_height > opening(&blocks[..1]));
        assert_eq!(opening(&blocks), first_height, "fill {step}");

        let mut c = Composer::new(&settings, None, None);
        c.y = c.geometry.bottom - first_height - 1.;
        let mut flow = blocks::BlockFlow::default();
        for index in 0..blocks.len() {
            c.layout_block(&blocks, index, &mut [], &mut flow);
            assert_eq!(
                c.pages.len(),
                if index < 4 { 1 } else { 2 },
                "fill {step}, item {index}"
            );
        }
    }
}

#[test]
fn lists_and_tables_keep_their_opening_with_plain_captions_and_headings() {
    for style in DocumentStyle::ALL {
        let settings = Settings {
            document_style: Some(style),
            ..Settings::default()
        };
        for body in [
            "- First\n- Second\n- Third\n- Fourth\n- Fifth\n- Last\n".to_owned(),
            format!(
                "- First[^1]\n- Second\n- Third\n- Fourth\n- Fifth\n- Last\n\n[^1]: {}",
                "A wrapped note. ".repeat(12)
            ),
            (1..=8).map(|i| format!("{i}. Ordered {i}\n")).collect(),
            (1..=16).map(|i| format!("{i}. Ordered {i}\n")).collect(),
            "- [ ] Parent\n  - child one\n  - child two\n- [ ] Next\n- [ ] More\n- [ ] Last\n"
                .to_owned(),
            format!(
                "| Column | Value |\n| --- | --- |\n{}",
                "| Cost | 10 |\n".repeat(8)
            ),
            format!(
                "| Column | Value |\n| --- | --- |\n{}",
                "| Cost | 10 |\n".repeat(18)
            ),
        ] {
            for n in (12..=40).step_by(2) {
                let prefix = "Filler.\n\n".repeat(n);
                let text =
                    format!("{prefix}## Main\n\n### Details\n\nTa spesielt hensyn til:\n\n{body}");
                let paper = compose(&text, settings.clone());
                let flow = |offset| source_flow(&paper, offset);
                let first = flow(prefix.len() + 3);
                let last = flow(text.len() - 2);
                if body
                    .lines()
                    .skip(if body.starts_with('|') { 2 } else { 0 })
                    .count()
                    <= 8
                {
                    assert_eq!(first, last, "{style:?} {n} {body}");
                } else {
                    // A larger group may split. Never separate the lead-in
                    // from the opening rows or strand the final entries.
                    let entries: Vec<_> = text
                        .match_indices(if body.starts_with('|') {
                            "Cost"
                        } else {
                            "Ordered"
                        })
                        .map(|(i, _)| flow(i))
                        .collect();
                    assert_eq!(entries[..3], [first; 3], "{style:?} {n} {body}");
                    assert_eq!(
                        entries[entries.len() - 3..],
                        [last; 3],
                        "{style:?} {n} {body}"
                    );
                }
            }
        }
    }
}

#[test]
fn necessary_splits_have_substantial_openings_and_endings() {
    for style in DocumentStyle::ALL {
        for table in [false, true] {
            for count in [43, 57, 73, 91] {
                let mut settings = Settings {
                    document_style: Some(style),
                    ..Settings::default()
                };
                settings.layout.paper = crate::document::PaperSize::A5;
                let mut text = "Filler.\n\n".repeat(17);
                let start = text.len();
                text.push_str("## Details\n\nOverview:\n\n");
                if table {
                    text.push_str("| Name | Value |\n| --- | --- |\n");
                }
                let mut offsets = Vec::new();
                for i in 0..count {
                    offsets.push(text.len() + 2);
                    text.push_str(&if table {
                        format!("| Row {i} | 10 |\n")
                    } else {
                        format!("- Row {i}\n")
                    });
                }
                let paper = compose(&text, settings);
                let flow = |offset| source_flow(&paper, offset);
                assert_eq!(
                    flow(start + 3),
                    flow(offsets[0]),
                    "{style:?} {count} {table}"
                );
                let mut fragments = Vec::new();
                for offset in offsets {
                    let key = flow(offset);
                    if fragments.last().is_none_or(|&(last, _)| key != last) {
                        fragments.push((key, 0));
                    }
                    fragments.last_mut().unwrap().1 += 1;
                }
                assert!(
                    fragments.len() > 1 && fragments.iter().all(|&(_, n)| n >= 3),
                    "{style:?} {count} {table} {fragments:?}"
                );
            }
        }
    }
}

#[test]
fn ordinary_caption_and_six_items_stay_together_in_preview_and_pdf() {
    let body = "Ta spesielt hensyn til:\n\n- Referanser internt\n- Referanser mellom blokker\n- Tvetydige variabelnavn\n- Eksisterende funksjoner\n- Kompatibilitet\n- Risiko for duplisering\n";
    for style in DocumentStyle::ALL {
        let settings = Settings {
            document_style: Some(style),
            ..Settings::default()
        };
        let text = format!(
            "{}{body}\n<!-- linje:pagebreak -->\n\nNext page.",
            "Filler.\n\n".repeat(29)
        );
        let paper = compose(&text, settings);
        let page = |word| {
            paper
                .position_for_source(text.find(word).unwrap())
                .unwrap()
                .page
        };
        let caption = page("Ta spesielt");
        assert_eq!(page("Risiko"), caption);
        assert_eq!(page("Next page"), caption + 1);
        let pdf = paper.pdf().unwrap();
        let exported = crate::native::pdf_page_text(&pdf, caption);
        assert!(
            exported.contains("Ta spesielt") && exported.contains("Risiko"),
            "{style:?} {exported}"
        );
    }
}

#[test]
fn a_large_group_can_start_here_even_when_it_fits_on_a_fresh_page() {
    for table in [false, true] {
        let mut body = "## Details\n\nItems:\n\n".to_string();
        if table {
            body.push_str("| Material | Price |\n| --- | --- |\n");
            body.push_str(&"| Timber | 43 |\n".repeat(23));
        } else {
            body.push_str(&"- Timber\n".repeat(26));
        }
        let settings = Settings::default();
        assert_eq!(compose(&body, settings.clone()).page_count(), 1);
        let text = format!("{}{body}", "Filler.\n\n".repeat(14));
        let paper = compose(&text, settings);
        assert_eq!(paper.page_count(), 2);
        let pdf = paper.pdf().unwrap();
        for page in 0..2 {
            let content = crate::native::pdf_page_text(&pdf, page);
            assert!(content.matches("Timber").count() >= 3, "{content}");
            assert_eq!(content.contains("Details"), page == 0);
            assert_eq!(content.contains("Material"), table);
        }
    }
}

#[test]
fn short_section_endings_and_checklists_before_a_forced_break() {
    let doc = Document::pagination_sample();
    let ending = doc.text.split_once("## The value of restraint").unwrap().1;
    let text = format!("Link.\n\nContact.\n\nReturn.\n\n## The value of restraint{ending}");
    let paper = compose(&text, doc.settings.clone());
    let page = |needle| {
        paper
            .position_for_source(text[..text.find(needle).unwrap()].chars().count())
            .unwrap()
            .page
    };
    assert_eq!(
        page("## Final considerations"),
        page("Continued refinement")
    );
    assert_eq!(page("## Conclusion"), page("Continued refinement") + 1);

    // Vary the lead-in to reach the boundary independently of local fonts.
    for n in 10..45 {
        let text = format!(
            "{}Link.\n\nContact.\n\nReturn.\n\n## Next\n\nBody.",
            "Text.\n\n".repeat(n)
        );
        let paper = compose(&text, Settings::default());
        let page = |needle| {
            paper
                .position_for_source(text.find(needle).unwrap())
                .unwrap()
                .page
        };
        if page("Return.") == 1 {
            assert_eq!(page("Contact."), 1);
            return;
        }
    }
    panic!("Expected the end of the section to cross a page");
}

#[test]
fn tagged_pdf_keeps_images_and_chart_labels_in_order_and_skips_decoration() {
    use lopdf::{Object, decode_text_string};
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/sample.md");
    let text = "# Start\n\n![Blå øy {width=120}](Writer.png)\n\n*Figure 1. Coast.*\n\n![](Writer.png)\n\n---\n\n```mermaid\npie showData title Plan 11\n    \"Research\" : 15\n    \"Design\" : 85\n```\n\n## End";
    let blocks = crate::markdown::parse(text, Some(&path));
    let paper = Paper::compose(&Document::default(), &blocks, DATE, None, Some("en"));
    let bytes = paper.pdf().unwrap();
    let doc = lopdf::Document::load_mem(&bytes).unwrap();
    let mut images = Vec::new();
    for page in doc.get_pages().into_values() {
        let content = doc.get_and_decode_page_content(page).unwrap();
        let mut stack = vec![];
        for op in content.operations {
            match op.operator.as_str() {
                "BMC" | "BDC" => stack.push(op.operands[0].as_name().unwrap() == b"Artifact"),
                "EMC" => {
                    stack.pop().unwrap();
                }
                "Do" => images.push(stack.contains(&true)),
                "f" | "f*" | "S" | "B" | "B*" | "Tj" | "TJ" => {
                    assert!(!stack.is_empty(), "unmarked {}", op.operator);
                }
                _ => {}
            }
        }
        assert!(stack.is_empty());
    }

    let mut figures = vec![];
    for node in doc.objects.values().filter_map(|o| o.as_dict().ok()) {
        match node.get(b"S").and_then(Object::as_name).ok() {
            Some(b"Figure") => figures.push(decode_text_string(node.get(b"Alt").unwrap()).unwrap()),
            #[cfg(target_os = "macos")]
            Some(b"Span") => assert!(!node.has(b"ActualText")),
            _ => {}
        }
    }
    assert_eq!(figures, ["Blå øy"]);
    assert_eq!(images, [false, true]);
    let text = (0..paper.page_count())
        .map(|p| crate::native::pdf_page_text(&bytes, p))
        .collect::<String>();
    assert_eq!(text.matches("Plan 11").count(), 1, "{text}");
    assert!(text.find("Start").unwrap() < text.find("Plan 11").unwrap());
    assert!(text.find("Plan 11").unwrap() < text.find("End").unwrap());
}

#[test]
fn explicit_figure_text_replaces_the_visible_fallback_but_keeps_alt_text() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/sample.md");
    for (description, show_alt) in [
        ("\n\n**Figur 2:** Mot vest.", false),
        ("\n\nFigure 4. Outside.", false),
        ("\n\n*From the courtyard.*", false),
        ("\nFig. 3: West entrance.", false),
        ("\n\nThe next section begins here.", true),
        ("", true),
    ] {
        let text = format!("![Accessible description {{width=120}}](Writer.png){description}");
        let blocks = crate::markdown::parse(&text, Some(&path));
        let paper = Paper::compose(&Document::default(), &blocks, DATE, None, None);
        assert!(
            paper.pages[0]
                .0
                .iter()
                .any(|m| matches!(m, Mark::Image {alt,..} if alt=="Accessible description"))
        );
        if description.is_empty() {
            let marks = &paper.pages[0].0;
            let figure = marks
                .iter()
                .position(|m| matches!(m, Mark::Image { .. }))
                .unwrap();
            assert!(matches!(&marks[figure+1], Mark::Text {line, ..}
                if line.tag.role == crate::pdf::TextRole::Artifact));
        }
        let contents = crate::native::pdf_page_text(&paper.pdf().unwrap(), 0);
        assert_eq!(
            contents.contains("Accessible description"),
            show_alt,
            "{description} {contents}"
        );
        if let Some(last) = description.trim_end_matches('*').split_whitespace().last() {
            assert_eq!(contents.matches(last).count(), 1, "{contents}");
        }
    }
}

#[test]
fn horizontal_dividers_do_not_start_an_automatic_page_or_column() {
    for style in [
        DocumentStyle::Journal,
        DocumentStyle::Editorial,
        DocumentStyle::Technical,
    ] {
        let settings = Settings {
            document_style: Some(style),
            ..Default::default()
        };
        let source = "Above.\n\n---\n\n## Below\n\nMore details.";
        let has_rule = |paper: &Paper| {
            paper.pages.iter().flat_map(|p| &p.0)
                .any(|m| matches!(m, Mark::Rect {ink:Ink::Accent, h,..} if *h == paper.style.rule_weight))
        };
        let blocks = crate::markdown::parse(source, None);
        assert!(blocks.iter().any(|b| matches!(b.kind, BlockKind::Rule)));
        let unbalanced = Composer::new(&settings, None, None)
            .compose(&blocks, "", DATE)
            .0;
        assert!(has_rule(&unbalanced), "{style:?}");
        let mut c = Composer::new(&settings, None, None);
        c.y = c.body_bottom() - c.body_line - c.paragraph_gap - 2.;
        let paper = c.compose(&blocks, "", DATE).0;
        assert!(!has_rule(&paper), "{style:?}");
        assert_eq!(paper.destinations["heading-0"].page, 1);
    }
}

#[test]
fn a_short_description_between_pictures_stays_with_the_first() {
    let mut picture = plain("Sample");
    picture.image = Some(ImageSource::Local(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/Writer.png"),
    ));
    let first = Block {
        spans: vec![picture.clone()],
        ..Default::default()
    };
    let second = Block {
        spans: vec![picture],
        ..Default::default()
    };
    let description = Block {
        spans: vec![plain("Outside view.")],
        ..Default::default()
    };
    let blocks = [first, description, second];
    for style in [
        DocumentStyle::Technical,
        DocumentStyle::Signature,
        DocumentStyle::Literary,
    ] {
        let settings = Settings {
            document_style: Some(style),
            ..Default::default()
        };
        let paper = Composer::new(&settings, None, None)
            .compose(&blocks, "", DATE)
            .0;
        assert_eq!(paper.page_count(), 2);
        let pdf = paper.pdf().unwrap();
        assert!(
            crate::native::pdf_page_text(&pdf, 0).contains("Outside view."),
            "{style:?}"
        );
    }
}

#[test]
fn short_closing_sections_share_a_page_when_a_break_is_unavoidable() {
    let settings = Settings {
        document_style: Some(DocumentStyle::Technical),
        ..Default::default()
    };
    let text = "### Review\n\nReady.\n\n---\n\n## Approval\n\nAccepted.";
    let blocks = crate::markdown::parse(text, None);
    let mut c = Composer::new(&settings, None, None);
    let available = c.opening_height(&blocks[..2], c.group_space(0., 0.), 0.) + 10.;
    c.y = c.body_bottom() - available;
    let paper = c.compose(&blocks, "", DATE).0;
    assert_eq!(paper.page_count(), 2);
    assert_eq!(paper.destinations["heading-0"].page, 1);
    assert_eq!(paper.destinations["heading-1"].page, 1);
    assert_eq!(compose(text, settings).page_count(), 1);
}

#[test]
fn a_short_ending_shares_the_last_page_with_its_neighbors() {
    for n in 2..=50 {
        let text = "Paragraph.\n\n".repeat(n);
        let paper = compose(&text, Settings::default());
        if paper.page_count() > 1 {
            assert_eq!(
                paper
                    .position_for_source(text.len() - "Paragraph.\n\n".len() * 2)
                    .unwrap()
                    .page,
                1
            );
            return;
        }
    }
    panic!("Expected a page break");
}

#[test]
fn large_groups_keep_their_lead_in_and_both_edges_when_split() {
    for style in DocumentStyle::ALL {
        for table in [true, false] {
            for n in (16..=48).step_by(3) {
                let settings = Settings {
                    document_style: Some(style),
                    ..Settings::default()
                };
                let mut body = "## Heading\n\n### Section\n\nCosts:\n\n".to_owned();
                if table {
                    body.push_str("| Name | Price |\n| --- | --- |\n");
                    body.push_str(&"| Example | 4 |\n".repeat(n));
                } else {
                    body.push_str(&"- Example\n".repeat(n));
                }
                let standalone = compose(&body, settings.clone());
                let prefix = "Filler.\n\n".repeat(14);
                let text = format!("{prefix}{body}");
                let paper = compose(&text, settings);
                let flow = |offset| source_flow(&paper, offset);
                let heading = flow(prefix.len() + 3);
                let entries: Vec<_> = text
                    .match_indices("Example")
                    .map(|(i, _)| flow(i))
                    .collect();
                let last = entries[n - 1];
                let detail = format!("{style:?} table={table} n={n}");
                assert_eq!(entries[..3], [heading; 3], "{detail}");
                assert_eq!(entries[n - 3..], [last; 3], "{detail}");
                // When moved to a fresh page or column, a group that fits
                // there must remain intact. On a partly used page, either
                // choice is valid provided the opening and tail survive.
                if heading != (0, false)
                    && standalone.page_count() == 1
                    && !standalone.source_positions.last().unwrap().right_column
                {
                    assert_eq!(heading, last, "{detail}");
                }
            }
        }
    }
}

#[test]
fn introductions_follow_their_headings_across_page_boundaries() {
    for style in DocumentStyle::ALL {
        for (intro, opening) in [
            (
                "## Main\n\n### Sub\n\nA short introduction.",
                "- Alpha\n- Beta\n- Gamma",
            ),
            ("**Table options:**", "- Alpha\n- Beta\n- Gamma"),
            (
                "## Summary\n\nA short introduction.",
                "| Alpha | B |\n| --- | --- |\n| Entry | 2 |",
            ),
            (
                "## Details\n\nA short introduction.\n\nThe options follow.",
                "- Alpha\n- Beta\n- Gamma",
            ),
            ("## Single", "Alpha is the first sentence."),
        ] {
            for count in 9..25 {
                let prefix = "Filler.\n\n".repeat(count);
                let mut settings = Settings {
                    document_style: Some(style),
                    ..Settings::default()
                };
                settings.layout.paper = crate::document::PaperSize::A5;
                settings.layout.landscape = count % 2 == 0;
                settings.layout.bottom = Some(48.0 + f64::from((count % 4) as u8) * 4.);
                let text = format!("{prefix}{intro}\n\n{opening}\n\n");
                let paper = compose(&text, settings);
                let start = paper.position_for_source(prefix.len() + 3).unwrap();
                let first = paper
                    .position_for_source(text.find("Alpha").unwrap() + 2)
                    .unwrap();
                assert_eq!(start.page, first.page, "{style:?} {count} {intro}");
            }
        }
    }
}

#[test]
fn long_lists_and_nearly_full_tables_share_the_opening_page() {
    for prefix in [
        "## Heading\n\n### Subheading\n\nA short introduction.",
        "**Overview:**",
    ] {
        for count in 20..35 {
            let rows = "| Item | 2 |\n".repeat(count);
            let text = format!("{prefix}\n\n| Column | Value |\n| --- | --- |\n{rows}");
            let paper = compose(&text, Settings::default());
            let item = paper
                .position_for_source(text.find("Item").unwrap())
                .unwrap();
            assert_eq!(item.page, 0, "{prefix} {count}");
        }
        let list = "- A list item with text.\n".repeat(150);
        for n in 20..31 {
            let filler = "Filler.\n\n".repeat(n);
            let text = format!("{filler}{prefix}\n\n{list}");
            let paper = compose(&text, Settings::default());
            let page = |at| paper.position_for_source(at).unwrap().page;
            assert_eq!(
                page(filler.len() + 3),
                page(text.find("list item").unwrap())
            );
            assert!(page(text.len()) > page(filler.len() + 3));
        }
    }
}

#[test]
fn pdf_fields_follow_the_same_values_as_the_saved_pdf_without_rewriting_the_source() {
    let file = r#"<!-- linje:document
{"header":{"left":"{pdf.title} / {pdf.author}"},"footer":{"left":"{pdf.number} Rev {pdf.revision} · {page}/{pages}"},"pdf_metadata":{"title":"Local","author":"Anne","number":"N1","revision":"A"},"studio":{"document_control":true,"name":"Manual","author":"Åse","number":"P42","revision":"B","future":17}}
-->

# Start

<!-- linje:pagebreak -->

End"#;
    for (source, title, author, number, revision) in [
        (file.to_string(), "Manual", "Åse", "P42", "B"),
        (file.replace("true", "false"), "Local", "Anne", "N1", "A"),
    ] {
        let doc = Document::from_markdown(&source);
        let blocks = crate::markdown::parse(&doc.text, None);
        let paper = Paper::compose(&doc, &blocks, DATE, None, None);
        let pdf = paper.pdf().unwrap();
        let details = &crate::pdf::inspect(&pdf).unwrap()["metadata"];
        for (key, value) in [
            ("Title", title),
            ("Author", author),
            ("DocumentNumber", number),
            ("Revision", revision),
        ] {
            assert_eq!(details[key], value);
        }
        for page in 0..2 {
            let text = crate::native::pdf_page_text(&pdf, page);
            assert!(text.contains(&format!("{title} / {author}")), "{text}");
            assert!(
                text.contains(&format!("{number} Rev {revision} · {}/2", page + 1)),
                "{text}"
            );
        }
        assert_eq!(doc.settings.pdf_metadata.revision, "A");
        assert_eq!(doc.metadata_field("studio").unwrap()["future"], 17);
        assert!(!doc.dirty());
    }
}

#[test]
fn pdf_fields_support_automatic_titles_empty_values_and_literal_braces() {
    let mut settings = Settings::default();
    settings.pdf_metadata.author = " Anne {page} ".into();
    settings.pdf_metadata.organization = "Åsen".into();
    settings.pdf_metadata.subject = "Plan".into();
    settings.pdf_metadata.keywords = "one, two".into();
    settings.pdf_metadata.copyright = "©".into();
    settings.header.left = "{pdf.title} {pdf.author} {pdf.organization}".into();
    settings.header.center = "{pdf.subject} {pdf.keywords} {pdf.copyright}".into();
    settings.header.right = "{{pdf.author} {pdf.future} |{pdf.revision}| {page}".into();
    let metadata = settings.page_metadata("File.md");
    assert_eq!(
        settings
            .header
            .evaluate_with("", "4", "6", "File.md", Some(&metadata)),
        [
            "File.md Anne {page} Åsen",
            "Plan one, two ©",
            "{pdf.author} {pdf.future} || 4"
        ]
    );
    settings.title_page.enabled = true;
    settings.title_page.title = "Cover".into();
    assert_eq!(settings.page_metadata("File.md").title, "Cover");
    settings.pdf_metadata.title = "Override".into();
    assert_eq!(settings.page_metadata("File.md").title, "Override");
    assert_eq!(
        settings.header.evaluate("", "4", "6", "File.md")[0],
        settings.header.left
    );
}

#[test]
fn generated_pages_are_included_in_pdf_totals() {
    let mut settings = Settings::default();
    settings.title_page.enabled = true;
    settings.contents = true;
    settings.title_page.title = "Report".into();
    settings.footer.right = "Side {page} av {pages}".into();
    let paper = compose(
        "# Body\n\nOne\n\n<!-- linje:pagebreak -->\n\nTwo\n\n<!-- linje:pagebreak -->\n\nThree",
        settings,
    );
    assert_eq!(paper.page_count(), 5);
    let pdf = paper.pdf().unwrap();
    for page in 0..5 {
        let text = crate::native::pdf_page_text(&pdf, page);
        assert_eq!(
            text.contains(&format!("Side {} av 5", page + 1)),
            page >= 2,
            "{text}"
        );
    }
}

#[test]
fn placed_document_title_precedes_automatic_list_and_preserves_metadata() {
    let mut s = Settings {
        contents: true,
        ..Settings::default()
    };
    s.title_mut(1).title = "Primary".into();
    s.title_mut(2).title = "Other".into();
    s.pdf_metadata.title = "Primary".into();
    s.header.left = "{pdf.title}".into();
    let p = compose(
        "<!-- linje:title 1 -->\n\n# Start\n\nText[^n]\n\n<!-- linje:title 2 -->\n\n# Last\n\n[^n]: Reference.",
        s.clone(),
    );
    assert_eq!(p.page_count(), 5);
    assert_eq!(p.title_page_index(1), 0);
    assert_eq!(p.contents_page(), Some(1));
    assert_eq!(p.metadata.title, "Primary");
    assert_eq!(p.destinations["linje-footnote-1"].page, 2);
    assert!(crate::native::pdf_page_text(&p.pdf().unwrap(), 4).contains("Primary"));
    s.title_page.enabled = true;
    s.title_page.title = "Cover".into();
    let both = compose("<!-- linje:title 1 -->\n\n# Body", s.clone());
    assert_eq!(both.page_count(), 4);
    let bytes = both.pdf().unwrap();
    assert!(crate::native::pdf_page_text(&bytes, 0).contains("Cover"));
    assert_eq!(both.contents_page(), Some(1));
    assert_eq!(both.title_page_index(1), 2);
    assert!(crate::native::pdf_page_text(&bytes, 2).contains("Primary"));
    s.title_page.enabled = false;
    s.contents = false;
    s.pdf_metadata.title.clear();
    let p = compose("<!-- linje:title 2 -->\n\n# Last", s);
    assert_ne!(p.metadata.title, "Primary");
    assert_ne!(p.metadata.title, "Other");
}

#[test]
fn placed_pages_keep_real_numbers_and_independent_margins() {
    let mut settings = Settings::default();
    settings.title_mut(1).title = "Report".into();
    settings.title_mut(2).title = "Part two".into();
    settings.title_mut(2).subtitle = "Sub".into();
    settings.title_mut(2).details = "More".into();
    settings.contents = true;
    settings.header.left = "Head {page}/{pages}".into();
    settings.header.show_on_title_page = true;
    settings.header.show_on_contents = false;
    settings.footer.right = "Foot {page}/{pages}".into();
    settings.footer.show_on_contents = true;
    settings.footer.show_on_title_page = false;
    let source = "Foreword\n\n<!-- linje:title 1 -->\n\n<!-- linje:pagebreak -->\n\n<!-- linje:contents -->\n\n<!-- linje:pagebreak -->\n\n# One\n\n<!-- linje:contents local -->\n\n## Child\n\n<!-- linje:title 2 -->\n\n# Two\n\n<!-- linje:contents -->";
    for style in [DocumentStyle::Signature, DocumentStyle::Editorial] {
        settings.document_style = Some(style);
        let p = compose(source, settings.clone());
        assert_eq!(p.page_count(), 6);
        assert_eq!(p.title_page_index(1), 1);
        assert_eq!(p.contents_page(), Some(2));
        assert_eq!(
            p.position_for_source(source.find("<!-- linje:contents -->").unwrap())
                .unwrap()
                .page,
            2
        );
        assert_eq!(
            p.outline.iter().map(|h| h.page).collect::<Vec<_>>(),
            [3, 3, 5]
        );
        let jumps = |n: usize| {
            p.pages[n]
                .0
                .iter()
                .filter_map(|m| {
                    if let Mark::Jump { heading, .. } = m {
                        Some(*heading)
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(jumps(2), [0, 1, 2]);
        assert_eq!(jumps(3), [1]);
        assert_eq!(jumps(5), [0, 1, 2]);
        let pdf = p.pdf().unwrap();
        for (i, keyword) in ["Foreword", "Report", "", "Child", "Part two", "Two"]
            .iter()
            .enumerate()
        {
            let text = crate::native::pdf_page_text(&pdf, i);
            assert!(text.contains(keyword), "{i}: {text}");
            assert_eq!(
                text.contains(&format!("Head {}/6", i + 1)),
                i != 2,
                "{i}: {text}"
            );
            assert_eq!(
                text.contains(&format!("Foot {}/6", i + 1)),
                i != 1 && i != 4,
                "{i}: {text}"
            );
        }
    }
}

#[test]
fn heading_flags_are_local_across_page_breaks_and_contents_lists() {
    for flags in ["{-} {-toc}", "{-toc} {-}"] {
        let text = format!(
            "# Plan {{-toc}}\n\n<!-- linje:contents local 3 | Overview -->\n\n## Intro {{-}}\n\n### Purpose\n\n<!-- linje:pagebreak -->\n\n## Strategy\n\n# Notes {flags}\n\n## Scope\n\n# End"
        );
        let paper = compose(
            &text,
            Settings {
                numbered_headings: true,
                contents: true,
                contents_depth: crate::document::ContentsDepth::ALL[2],
                ..Default::default()
            },
        );
        let titles: Vec<_> = paper
            .outline
            .iter()
            .map(|h| (h.level, h.title.as_str()))
            .collect();
        assert_eq!(
            titles,
            [
                (1, "1  Plan"),
                (2, "Intro"),
                (3, "1.1  Purpose"),
                (2, "1.2  Strategy"),
                (1, "Notes"),
                (2, "2  Scope"),
                (1, "3  End")
            ]
        );
        let links = |page: usize| {
            paper.pages[page]
                .0
                .iter()
                .filter_map(|m| match m {
                    Mark::Jump { heading, .. } => Some(*heading),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(links(0), [1, 2, 3, 5, 6]);
        assert_eq!(links(1), [1, 2, 3]);
        let pdf = paper.pdf().unwrap();
        let toc = crate::native::pdf_page_text(&pdf, 0);
        assert!(
            toc.contains("Purpose")
                && toc.contains("Scope")
                && !toc.contains("Plan")
                && !toc.contains("Notes"),
            "{toc}"
        );
    }
}

#[test]
fn individual_contents_exclusions_preserve_outline_links_and_pages() {
    let source = "<!-- linje:title 1 -->\n\n<!-- linje:contents 1 | First -->\n\n<!-- linje:pagebreak -->\n\n# Main\n\n<!-- linje:contents local 3 | Second -->\n\n## Private {-toc}\n\n### Child\n\n## Both {-} {-toc}\n\n# Final {-toc} {-}";
    let mut settings = Settings::default();
    settings.title_mut(1).title = "Cover".into();
    let paper = compose(source, settings);
    assert_eq!(paper.page_count(), 3);
    assert_eq!(paper.outline.len(), 5);
    let links = |n: usize| {
        paper.pages[n]
            .0
            .iter()
            .filter_map(|m| match m {
                Mark::Jump { heading, .. } => Some(*heading),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(links(1), [0]);
    assert_eq!(links(2), [2]);
    let bytes = paper.pdf().unwrap();
    let list = crate::native::pdf_page_text(&bytes, 1);
    assert!(
        list.contains("First") && list.contains("Main") && !list.contains("Final"),
        "{list}"
    );
    let body = crate::native::pdf_page_text(&bytes, 2);
    assert!(
        body.contains("Second") && body.contains("Private") && !body.contains("{-"),
        "{body}"
    );
}

#[test]
fn placed_contents_handle_empty_lists_literal_examples_and_continuations() {
    let mut s = Settings::default();
    s.header.left = "Header".into();
    s.header.show_on_contents = false;
    let empty = compose(
        "No headings\n\n<!-- linje:pagebreak -->\n\n<!-- linje:contents -->\n\n<!-- linje:pagebreak -->",
        s.clone(),
    );
    assert_eq!(empty.page_count(), 1);
    assert_eq!(empty.contents_page(), None);
    let literal = compose(
        "# One\n\n```text\n<!-- linje:title 1 -->\n<!-- linje:contents -->\n```\n\n> <!-- linje:title 1 -->\n\nInline <!-- linje:contents --> example.",
        s.clone(),
    );
    assert_eq!(literal.page_count(), 1);
    assert_eq!(literal.contents_page(), None);
    let headings = (0..100)
        .map(|i| format!("## Item {i}\n\n"))
        .collect::<String>();
    let p = compose(
        &format!(
            "Start\n\n<!-- linje:pagebreak -->\n\n<!-- linje:contents -->\n\n<!-- linje:pagebreak -->\n\n{headings}"
        ),
        s,
    );
    assert!(p.generated_pages.placed_contents.len() >= 3);
    let pdf = p.pdf().unwrap();
    for i in 0..p.page_count() {
        assert_eq!(
            crate::native::pdf_page_text(&pdf, i).contains("Header"),
            !p.generated_pages.placed_contents.contains_key(&i)
        );
    }
}

#[test]
fn margin_visibility_is_independent_and_preserves_page_numbers() {
    let mut settings = Settings {
        document_style: Some(DocumentStyle::Signature),
        ..Settings::default()
    };
    settings.title_page.enabled = true;
    settings.contents = true;
    settings.contents_own_page = true;
    settings.header.left = "Header {page}/{pages}".into();
    let text = (1..=45)
        .map(|index| format!("# Heading {index}\n\n"))
        .collect::<String>();
    let mut typesetter = Typesetter::default();

    for (header_title, header_contents, footer_title, footer_contents) in [
        (false, false, false, false),
        (true, false, false, true),
        (false, true, true, false),
    ] {
        settings.header.show_on_title_page = header_title;
        settings.header.show_on_contents = header_contents;
        settings.footer.show_on_title_page = footer_title;
        settings.footer.show_on_contents = footer_contents;
        let paper = compose(&text, settings.clone());
        assert!(paper.page_count() > 3);

        for (index, page) in paper.pages.iter().enumerate() {
            let (header, footer) = match index {
                0 => (header_title, footer_title),
                1 | 2 => (header_contents, footer_contents),
                _ => (true, true),
            };
            for (baseline, visible, prefix) in [(HEADER, header, "Header "), (FOOTER, footer, "")] {
                let marks = margin_marks(page, baseline);
                assert_eq!(marks.len(), usize::from(visible), "Page {}", index + 1);
                if let Some((_, line)) = marks.first() {
                    let expected = if prefix.is_empty() {
                        (index + 1).to_string()
                    } else {
                        format!("{prefix}{}/{}", index + 1, paper.page_count())
                    };
                    near(
                        line.width,
                        typesetter
                            .unwrapped(&expected, Family::Baskerville.regular(), 9.0)
                            .unwrap()
                            .width,
                    );
                }
            }
        }
    }

    settings.contents_own_page = false;
    settings.header.show_on_contents = false;
    settings.footer.show_on_contents = false;
    let paper = compose("# Contents and body on one page", settings);
    assert_eq!(paper.page_count(), 2);
    assert!(
        paper.pages[1]
            .0
            .iter()
            .any(|mark| matches!(mark, Mark::Destination { .. }))
    );
    assert!(margin_marks(&paper.pages[1], HEADER).is_empty());
    assert!(margin_marks(&paper.pages[1], FOOTER).is_empty());
}

#[test]
fn h1_uses_the_same_layout_on_and_off_the_title_page() {
    let mut settings = Settings::default();
    let ordinary = compose("# Vanlig overskrift", settings.clone());
    settings.title_page.enabled = true;
    let with_cover = compose("# Vanlig overskrift", settings);

    assert_eq!(ordinary.page_count(), 1);
    assert_eq!(with_cover.page_count(), 2);
    assert_eq!(ordinary.title, "Untitled.md");
    assert!(with_cover.pages[0].0.is_empty());
    let heading = |page: &Page| {
        page.0
            .iter()
            .find_map(|mark| match mark {
                Mark::Text {
                    x,
                    baseline,
                    line,
                    ink: Ink::Accent,
                } => Some((*x, *baseline, line.width)),
                _ => None,
            })
            .unwrap()
    };
    assert_eq!(heading(&ordinary.pages[0]), heading(&with_cover.pages[1]));
}

#[test]
fn margin_fields_use_available_width_and_report_each_collision() {
    let mut settings = Settings {
        document_style: Some(DocumentStyle::Signature),
        ..Settings::default()
    };
    settings.header.left = "W".repeat(27);
    settings.header.right = "Arkiv".into();
    let paper = compose("", settings.clone());
    assert!(paper.warnings.header.is_empty());
    let marks = margin_marks(&paper.pages[0], HEADER);
    let (offset, width) = marks[0].1.horizontal_ink();
    near(marks[0].0 + offset, LEFT);
    assert!(width > CONTENT / 3.0);

    settings.header.center = "Midt".into();
    let paper = compose("", settings.clone());
    assert_eq!(
        paper.warnings.header,
        [MarginWarning {
            issue: MarginIssue::Overlap(Left, Center),
            page: 1
        }]
    );
    assert!(paper.warnings.footer.is_empty());
    let marks = margin_marks(&paper.pages[0], HEADER);
    near(marks[0].1.horizontal_ink().1, width);

    settings.header.center.clear();
    settings.header.right = "W".repeat(33);
    assert_eq!(
        compose("", settings.clone()).warnings.header,
        [MarginWarning {
            issue: MarginIssue::Overlap(Left, Right),
            page: 1
        }]
    );

    settings.header = MarginFields {
        left: "Sak".into(),
        center: "Arkiv".into(),
        right: "6. desember".into(),
        ..MarginFields::default()
    };
    settings.footer.center = "W".repeat(70);
    let paper = compose("", settings.clone());
    assert!(paper.warnings.header.is_empty());
    assert!(
        paper
            .warnings
            .footer
            .iter()
            .any(|warning| warning.issue == MarginIssue::OutsideMargins(Center))
    );
    let marks = margin_marks(&paper.pages[0], HEADER);
    assert_eq!(marks.len(), 3);
    let (offset, width) = marks[1].1.horizontal_ink();
    near(marks[1].0 + offset + width / 2.0, WIDTH / 2.0);
    let (offset, width) = marks[2].1.horizontal_ink();
    near(marks[2].0 + offset + width, WIDTH - LEFT);

    settings.footer.center.clear();
    assert!(compose("", settings).warnings.footer.is_empty());
}

#[test]
fn margin_warnings_include_pages_with_wider_page_numbers() {
    let mut typesetter = Typesetter::default();
    let mut measure = |text: &str| {
        typesetter
            .unwrapped(text, Family::Baskerville.regular(), 9.0)
            .unwrap()
            .horizontal_ink()
            .1
    };
    let one_digit = (1..=9)
        .map(|page| measure(&format!("Side {page}")))
        .fold(0.0, f64::max);
    let two_digits = measure("Side 10");
    assert!(two_digits > one_digit);
    let left = (40..56)
        .flat_map(|wide| {
            (0..10).map(move |narrow| format!("{}{}", "W".repeat(wide), "i".repeat(narrow)))
        })
        .find(|text| {
            let width = measure(text);
            width + one_digit < CONTENT && width + two_digits > CONTENT
        })
        .expect("Test text must only overlap a two-digit page number");
    let settings = Settings {
        footer: MarginFields {
            left,
            right: "Side {page}".into(),
            ..MarginFields::default()
        },
        document_style: Some(DocumentStyle::Signature),
        ..Settings::default()
    };
    let paper = compose(&"Et avsnitt med tekst.\n\n".repeat(310), settings);
    assert!(paper.page_count() >= 10);
    assert_eq!(
        paper.warnings.footer,
        [MarginWarning {
            issue: MarginIssue::Overlap(Left, Right),
            page: 10
        }]
    );
    near(
        margin_marks(&paper.pages[9], FOOTER)[1]
            .1
            .horizontal_ink()
            .1,
        two_digits,
    );
}

#[cfg(target_os = "macos")]
#[test]
fn underlines_skip_descenders_and_stop_at_visible_line_ends() {
    let mut typesetter = Typesetter::default();
    let rules = |line: &Line| {
        let runs =
            unsafe { CFArray::<CFType>::wrap_under_get_rule(CTLineGetGlyphRuns(line.native.0)) };
        let mut result = Vec::new();
        for run in runs.iter() {
            underline::segments(&run, line.width, |rect| result.push(rect));
        }
        result
    };
    for size in [9., 13., 21.] {
        let face = Family::Palatino.regular();
        let mut span = plain("Ape");
        span.underline = true;
        let lines = typesetter.lines(&[span], face, size, 300.);
        let parts = rules(&lines[0]);
        assert_eq!(parts.len(), 2);
        let end = |rect: CGRect| rect.origin.x + rect.size.width;
        assert!(parts[0].origin.y + parts[0].size.height < 0.);
        assert_eq!(parts[0].origin.y, parts[1].origin.y);
        assert!(end(parts[0]) < parts[1].origin.x);
        assert!((end(parts[1]) - lines[0].width).abs() < 0.01);

        let mut link = plain("Test Test Test Test Test Test");
        link.link = Some("https://example.org".into());
        let lines = typesetter.lines(&[link], face, size, size * 5.);
        assert!(lines.len() > 1);
        for line in &lines {
            let parts = rules(line);
            assert_eq!(parts.len(), 1);
            assert!((end(parts[0]) - line.width).abs() < 0.01);
        }
    }
}

#[test]
fn inline_font_attributes_end_with_their_source_spans() {
    let mut typesetter = Typesetter {
        style: Style::for_document(Some(DocumentStyle::Signature)),
        ..Typesetter::default()
    };
    let spans = [
        Span {
            link: Some("https://example.com".into()),
            ..plain("A link")
        },
        plain(" next "),
        Span {
            script: 1,
            ..plain("2")
        },
        plain(" end"),
    ];
    let lines = typesetter.lines(&spans, Family::Baskerville.regular(), 11.5, 400.0);
    #[cfg(target_os = "macos")]
    {
        let runs = unsafe {
            CFArray::<CFType>::wrap_under_get_rule(CTLineGetGlyphRuns(lines[0].native.0))
        };
        assert_eq!(runs.len(), 4);
        for (index, run) in runs.iter().enumerate() {
            let attributes = unsafe {
                CFDictionary::<CFString, CFType>::wrap_under_get_rule(CTRunGetAttributes(
                    run.as_CFTypeRef(),
                ))
            };
            let underline =
                unsafe { CFString::wrap_under_get_rule(kCTUnderlineStyleAttributeName) };
            let script = unsafe { CFString::wrap_under_get_rule(kCTBaselineOffsetAttributeName) };
            assert_eq!(attributes.contains_key(&underline), index == 0);
            assert_eq!(attributes.contains_key(&script), index == 2);
        }
    }
    #[cfg(windows)]
    {
        let runs = &lines[0].runs;
        assert_eq!(lines[0].decorations.len(), 1);
        assert!(lines[0].decorations[0].underline);
        assert!(runs.iter().any(|run| run.shift > 0.0 && run.text == "2"));
        assert!(runs.iter().all(|run| run.text == "2" || run.shift == 0.0));
    }
}

#[test]
fn all_styles_render_mixed_documents_on_a4_and_landscape_a5() {
    let text = r#"# Overview

First paragraph with **strong**, *emphasis*, ~~revised~~ text and [a link](https://example.com).
Second line of the first paragraph.

Another paragraph with a footnote[^detail], some inline `code` and $x^2$.

## Lists and quotations

1. Parent
   - Child
   - [x] Reviewed

> A quotation.
>
> > A nested quotation.

> [!NOTE]
> Verify the input first.

---

### Results

| Name | Explicit left | Automatic |
| :--- | :--- | --- |
| Alpha | 120.00 | 50.5 |
| Beta | 5.00 | 123.09 |

$$
\frac{a+b}{c} + \sqrt{x}
$$

#### Implementation

```rust
fn sum(a: i32, b: i32) -> i32 {
    return a + b;
}
```

##### Diagram

```mermaid
flowchart LR
   A[Input] --> B[Result]
```

<!-- linje:pagebreak -->

###### Terms

Term
: Definition with <mark>highlight</mark> and x<sup>2</sup>.

[^detail]: A footnote with explanatory text.
"#;
    for style in DocumentStyle::ALL {
        for landscape in [false, true] {
            let mut settings = Settings {
                document_style: Some(style),
                ..Settings::default()
            };
            settings.layout.paper = if landscape {
                crate::document::PaperSize::A5
            } else {
                crate::document::PaperSize::A4
            };
            settings.layout.landscape = landscape;
            settings.title_page = TitlePage {
                enabled: true,
                title: "An example document".into(),
                ..TitlePage::default()
            };
            settings.header.left = "Example".into();
            settings.contents = true;
            settings.numbered_headings = true;
            let paper = compose(text, settings);
            assert!(paper.page_count() >= 4, "{style:?}");
            assert!(
                paper.destinations.contains_key("linje-footnote-1"),
                "{style:?}"
            );
            assert_eq!(paper.outline.len(), 6, "{style:?}");
            let marks = paper.pages.iter().flat_map(|page| &page.0);
            let (mut diagram, mut formula, mut tokens) = (false, false, false);
            for mark in marks {
                match mark {
                    Mark::Text {
                        x,
                        line,
                        ink: Ink::Body,
                        ..
                    } => {
                        assert!(*x >= paper.geometry.left - 0.75, "{style:?}: x={x}");
                        assert!(
                            *x + line.width <= paper.geometry.right + 0.75,
                            "{style:?}: {x} + {} exceeds {}",
                            line.width,
                            paper.geometry.right
                        );
                        formula |= !line.formulas.is_empty();
                        #[cfg(target_os = "macos")]
                        {
                            let runs = unsafe {
                                CFArray::<CFType>::wrap_under_get_rule(CTLineGetGlyphRuns(
                                    line.native.0,
                                ))
                            };
                            tokens |= runs.iter().any(|run| unsafe {
                                CFDictionaryContainsKey(
                                    CTRunGetAttributes(run.as_CFTypeRef()),
                                    kCTForegroundColorAttributeName.cast(),
                                ) != 0
                            });
                        }
                        #[cfg(windows)]
                        {
                            tokens |= line.runs.iter().any(|run| run.token.is_some());
                        }
                    }
                    Mark::Diagram {
                        x,
                        scale,
                        diagram: art,
                        ..
                    } => {
                        assert!(*x + art.width * scale <= paper.geometry.right + 0.75);
                        diagram = true;
                    }
                    _ => {}
                }
            }
            assert!(diagram && formula && tokens, "{style:?}");
            assert!(paper.warnings.header.is_empty());
            let preview = paper.preview(0, 180);
            assert_eq!(preview.pixels()[0], Color32::WHITE);
            assert!(
                preview
                    .pixels()
                    .iter()
                    .any(|pixel| *pixel != Color32::WHITE)
            );
            let pdf = paper.pdf().unwrap();
            assert!(pdf.starts_with(b"%PDF-"));
            #[cfg(all(target_os = "macos", feature = "pdf-reader"))]
            assert_preview_matches_pdf(&paper, &pdf);
        }
    }
}

#[test]
fn profiles_repaginate_body_text_and_recheck_margin_collisions() {
    let mut typesetter = Typesetter::default();
    let mut overflows = |text: &str, id| {
        let style = Style::for_document(Some(id));
        let face = style.metadata.unwrap_or(style.secondary).regular();
        let line = typesetter.unwrapped(text, face, style.margin_size).unwrap();
        line.horizontal_ink().1 > WIDTH - 2. * style.measures.sides
    };
    let (margin, sans_overflows) = (40..80)
        .map(|count| "W".repeat(count))
        .find_map(|text| {
            let serif = overflows(&text, DocumentStyle::Signature);
            let sans = overflows(&text, DocumentStyle::Technical);
            (serif != sans).then_some((text, sans))
        })
        .expect("A header that fits in just one style");
    #[cfg(target_os = "macos")]
    let text = "Bærekraftig typografi gir ordene rom. ÆØÅ og café. ".repeat(300);
    #[cfg(windows)]
    let text = {
        // Make a paragraph that actually crosses a line boundary with the local fonts.
        let size = Style::for_document(Some(DocumentStyle::Signature))
            .measures
            .size;
        let probe = (10..100)
            .map(|n| "linje ".repeat(n))
            .find(|text| {
                let spans = [plain(text)];
                let mut rows = |family: Family| {
                    typesetter
                        .lines(&spans, family.regular(), size, CONTENT)
                        .len()
                };
                rows(Family::Baskerville) != rows(Family::Helvetica)
            })
            .expect("the two typefaces must yield distinct wrapping");
        format!("{probe}\n\n").repeat(80)
    };

    let pages = [DocumentStyle::Signature, DocumentStyle::Technical].map(|style| {
        let settings = Settings {
            document_style: Some(style),
            header: MarginFields {
                left: margin.clone(),
                ..MarginFields::default()
            },
            ..Settings::default()
        };
        let paper = compose(&text, settings);
        let sans_body = style == DocumentStyle::Technical;
        let expected = [MarginWarning {
            issue: MarginIssue::OutsideMargins(Left),
            page: 1,
        }];
        assert_eq!(
            paper.warnings.header,
            if sans_body == sans_overflows {
                &expected[..]
            } else {
                &[]
            }
        );
        paper.page_count()
    });
    assert_ne!(pages[0], pages[1]);
}

#[test]
fn quality_short_notes_keep_references_links_and_code() {
    for body in ["Anslag", "Foreløpig anslag.", "SSB.", "2026", "12,5%"] {
        let text = format!(
            "Mål[^ø] og [lenke][ref].\n\n```text\n[^k]: Kode\n```\n\n[^ø]: {body}\n\n[ref]: https://example.org/\n"
        );
        let blocks = crate::markdown::parse(&text, None);
        let spans = blocks.iter().flat_map(|b| &b.spans).collect::<Vec<_>>();
        assert!(
            spans
                .iter()
                .any(|s| s.link.as_deref() == Some("https://example.org/"))
        );
        assert!(
            spans
                .iter()
                .any(|s| s.code && s.text.contains("[^k]: Kode"))
        );
        let r = spans
            .iter()
            .find(|s| s.footnote == Some(1))
            .unwrap()
            .source
            .clone()
            .unwrap();
        assert_eq!(
            text.chars().skip(r.start).take(r.len()).collect::<String>(),
            "[^ø]"
        );
        let pdf = compose(&text, Settings::default()).pdf().unwrap();
        let page = crate::native::pdf_page_text(&pdf, 0);
        assert!(
            page.contains(body) && page.split_whitespace().collect::<String>().contains("Mål1"),
            "{page}"
        );
    }
}

#[test]
fn adjacent_definitions_keep_distinct_references() {
    let source = "Tekst[^a] og mer[^b].\n\n[^a]: Kort\n[^b]: SSB.";
    let blocks = crate::markdown::parse(source, None);
    let labels = blocks
        .iter()
        .flat_map(|b| &b.spans)
        .filter_map(|s| s.footnote)
        .collect::<Vec<_>>();
    assert_eq!(labels, [1, 2]);
    assert!(
        crate::export::issues(
            &crate::document::Document::from_markdown(source),
            &blocks,
            None
        )
        .is_empty()
    );
}

#[test]
fn volume_in_markdown_body_keeps_footnote_after_exponent() {
    for note in ["Anslag", "Foreløpig anslag.", "SSB.", "2026", "12,5%"] {
        let raw = format!("Volum = 3 m * 10 m²[^1]\n\n[^1]: {note}");
        let doc = crate::document::Document::from_markdown(&raw);
        let blocks = crate::markdown::parse(&doc.text, None);
        assert!(crate::export::issues(&doc, &blocks, None).is_empty());
        let pdf = compose(&raw, Settings::default()).pdf().unwrap();
        let text = crate::native::pdf_page_text(&pdf, 0);
        assert!(
            text.contains(note)
                && text
                    .split_whitespace()
                    .collect::<String>()
                    .contains("10m²1"),
            "{note} · {text}"
        );
    }
}

#[cfg(feature = "pdf-covers")]
#[test]
fn pdf_cover_is_one_full_page_and_checked_again_at_output() {
    use crate::document::{PaperSize, PdfCover};
    use std::fs;
    let folder = std::env::temp_dir().join(format!("Linje forside ø {}", std::process::id()));
    fs::create_dir_all(folder.join("Kopi")).unwrap();
    let folder = folder.canonicalize().unwrap();
    let path = folder.join("Mål og metode.PDF");
    let source = compose("# Original cover", Settings::default())
        .pdf()
        .unwrap();
    fs::write(&path, &source).unwrap();
    let mut doc = Document::default();
    doc.text = "# Introduction\n\nText".into();
    let layout = &mut doc.settings.layout;
    layout.landscape = true;
    assert!(PdfCover::select(&path, None, layout).is_err());
    layout.landscape = false;
    layout.paper = PaperSize::Letter;
    assert!(PdfCover::select(&path, None, layout).is_err());
    layout.paper = PaperSize::A4;
    let link = PdfCover::select(&path, None, layout).unwrap();
    doc.settings.title_page = TitlePage {
        enabled: true,
        pdf: Some(link),
        title: "Generated heading".into(),
        ..Default::default()
    };
    doc.settings.contents = true;
    doc.settings.header.left = "Extra header".into();
    doc.settings.header.show_on_title_page = true;
    doc.settings.footer.show_on_title_page = true;
    doc.settings.footer.right = "Page {page} of {pages}".into();
    {
        let recovery = crate::document::Recovery::for_window(&folder.join("Recovery")).unwrap();
        recovery.checkpoint(&doc).unwrap();
        let draft = recovery.restore().unwrap().unwrap();
        assert_eq!(draft.settings.title_page, doc.settings.title_page);
        recovery.clear().unwrap();
    }
    doc.save(folder.join("Bok.md")).unwrap();
    assert_eq!(
        doc.settings.title_page.imported().unwrap().path,
        "Mål og metode.PDF"
    );
    let mut doc = Document::load(folder.join("Bok.md")).unwrap();
    let build = |doc: &Document| {
        Paper::compose(
            doc,
            &crate::markdown::parse(&doc.text, doc.path.as_deref()),
            DATE,
            None,
            None,
        )
    };
    let paper = build(&doc);
    let pdf = paper.pdf().unwrap();
    assert_eq!(paper.page_count(), 3);
    assert_eq!(paper.generated_pages.cover_count, 1);
    assert_eq!(paper.generated_pages.contents, 1..2);
    assert!(paper.pages[0].0.is_empty());
    let cover_preview = paper.preview(0, 500);
    assert!(
        cover_preview
            .pixels()
            .iter()
            .any(|p| *p != cover_preview.pixels()[0])
    );
    let output = lopdf::Document::load_mem(&pdf).unwrap();
    let pages = output.get_pages();
    assert!(
        !output
            .get_dictionary(pages[&1])
            .unwrap()
            .has(b"StructParents")
    );
    for page in [2, 3] {
        assert!(
            output
                .get_dictionary(pages[&page])
                .unwrap()
                .has(b"StructParents")
        );
    }
    let first = crate::native::pdf_page_text(&pdf, 0);
    #[cfg(target_os = "macos")]
    assert!(first.contains("Original cover"), "{first}");
    assert!(!first.contains("Extra header") && !first.contains("Generated heading"));
    assert!(crate::native::pdf_page_text(&pdf, 2).contains("Page 3 of 3"));
    let mut placed = Document::load(folder.join("Bok.md")).unwrap();
    placed.settings.contents = false;
    *placed.settings.title_mut(1) = placed.settings.title_page.clone();
    placed.settings.title_page.enabled = false;
    placed.text = "Start\n\n<!-- linje:title 1 -->\n\n# Body\n\n<!-- linje:title 1 -->".into();
    let moved = build(&placed);
    assert_eq!(moved.page_count(), 4);
    let output = moved.pdf().unwrap();
    for page in [1, 3] {
        assert!(moved.pages[page].0.is_empty());
        assert_eq!(
            moved.preview(page, 500).pixels(),
            paper.preview(0, 500).pixels()
        );
        let text = crate::native::pdf_page_text(&output, page);
        assert!(!text.contains("Extra header") && !text.contains("Page "));
        #[cfg(target_os = "macos")]
        assert!(text.contains("Original cover"));
    }
    assert!(crate::native::pdf_page_text(&output, 2).contains("Page 3 of 4"));
    let mut numbered = Document::from_markdown(
        "<!-- linje:title 2 -->\n\n<!-- linje:title 1 -->\n\n# Body\n\n<!-- linje:title 2 -->",
    );
    numbered.settings.title_mut(1).title = "Øyene".into();
    numbered.settings.header.left = "Header {page}/{pages}".into();
    numbered.settings.header.show_on_title_page = true;
    let mut second = placed.settings.title(1).clone();
    second
        .pdf
        .as_mut()
        .unwrap()
        .rebase(placed.path.as_deref(), None)
        .unwrap();
    *numbered.settings.title_mut(2) = second;
    let saved = folder.join("Kopi/Titler ø.md");
    numbered.save(saved.clone()).unwrap();
    let numbered = Document::load(saved).unwrap();
    assert_eq!(
        numbered.settings.title(2).imported().unwrap().path,
        "../Mål og metode.PDF"
    );
    let repeated = build(&numbered);
    assert_eq!(repeated.page_count(), 4);
    assert_eq!(repeated.title_page_index(2), 0);
    assert_eq!(repeated.title_page_index(1), 1);
    let output = repeated.pdf().unwrap();
    let title = crate::native::pdf_page_text(&output, 1);
    assert!(
        title.contains("Øyene") && title.contains("Header 2/4"),
        "{title}"
    );
    for index in [0, 3] {
        assert_eq!(
            repeated.preview(index, 500).pixels(),
            paper.preview(0, 500).pixels()
        );
        assert!(!crate::native::pdf_page_text(&output, index).contains("Header"));
    }
    let alias = folder.join("alias.pdf");
    fs::hard_link(&path, &alias).unwrap();
    assert!(
        doc.save_checked(
            alias.clone(),
            Some(&crate::file_io::revision(&alias).unwrap())
        )
        .is_err()
    );
    assert_eq!(fs::read(&path).unwrap(), source);
    doc.save(folder.join("Kopi/Andre.md")).unwrap();
    doc = Document::load(folder.join("Kopi/Andre.md")).unwrap();
    assert_eq!(
        doc.settings.title_page.imported().unwrap().path,
        "../Mål og metode.PDF"
    );
    assert!(build(&doc).pdf().is_ok());
    doc.settings.layout.paper = PaperSize::A5;
    assert!(build(&doc).pdf().is_err());
    fs::write(&path, &pdf).unwrap();
    assert!(repeated.pdf().is_err());
    assert!(paper.pdf().is_err());
    assert!(PdfCover::select(&path, None, &Default::default()).is_err());
    fs::write(&path, b"%PDF-broken").unwrap();
    assert!(PdfCover::select(&path, None, &Default::default()).is_err());
    fs::remove_file(&path).unwrap();
    assert!(paper.pdf().is_err());
    doc.settings.title_page.pdf = None;
    assert!(
        crate::native::pdf_page_text(&build(&doc).pdf().unwrap(), 0).contains("Generated heading")
    );
    fs::remove_dir_all(folder).unwrap();
}

#[cfg(feature = "pdf-covers")]
#[test]
#[ignore = "set ARK_COVER_SAMPLE to a local single-page A4 PDF"]
fn export_external_pdf_cover_sample() {
    let path = std::path::PathBuf::from(std::env::var_os("ARK_COVER_SAMPLE").unwrap());
    let mut settings = Settings::default();
    settings.title_page.enabled = true;
    settings.title_page.pdf =
        Some(crate::document::PdfCover::select(&path, None, &settings.layout).unwrap());
    settings.contents = true;
    let paper = compose(
        "# Kapittel én\n\nLinje og Linje Layout.\n\n## Oversikt\n\nTekst.",
        settings,
    );
    let pdf = paper.pdf().unwrap();
    assert_eq!(paper.page_count(), 3);
    let target = std::path::PathBuf::from(std::env::var_os("ARK_COVER_OUTPUT").unwrap());
    crate::file_io::write_checked(&target, &pdf, None).unwrap();
}

#[test]
fn mixed_notes_keep_identity_and_two_way_links_when_reordered() {
    use crate::document::NotePlacement::*;
    let mut settings = Settings::default();
    settings.notes.set_placement("ø", Document);
    settings.notes.set_placement("ch", Chapter);
    let source = "# Først\n\nKilde[^Ø] og mer[^f] her[^ch].\n\n## Del\n\nIgjen[^ø].\n\n<!-- linje:pagebreak -->\n\n# Sist\n\nNeste[^g].\n\n[^g]: Sist på arket.\n\n[^ch]: Før kapittelskiftet.\n\n[^f]: Nederst på arket.\n\n[^Ø]: En **viktig** kilde.";
    for style in crate::document::DocumentStyle::ALL {
        settings.document_style = Some(style);
        let paper = compose(source, settings.clone());
        assert_eq!(paper.page_count(), 2);
        let label = |key| paper.notes.entries[&key].label.as_str();
        assert_eq!(
            [label(1), label(2), label(3), label(4)],
            ["i", "1", "ii", "2"]
        );
        let end = paper.destinations["linje-footnote-1"];
        assert_eq!(end.page, 1);
        let source_note = paper.position_for_source(end.source.unwrap() + 3).unwrap();
        assert_eq!(source_note.page, end.page);
        near(source_note.y, end.y);
        assert_eq!(paper.note_preview(&end), Some("En viktig kilde."));
        let foot = paper.destinations["linje-footnote-2"];
        let chapter = paper.destinations["linje-footnote-3"];
        assert_eq!((foot.page, chapter.page), (0, 0));
        assert!(foot.y > chapter.y);
        assert!(end.y < paper.destinations["linje-footnote-4"].y);
        let mut links = [0, 0];
        for (page, marks) in paper.pages.iter().enumerate() {
            for mark in &marks.0 {
                let Mark::Text {
                    x, baseline, line, ..
                } = mark
                else {
                    continue;
                };
                for d in &line.decorations {
                    let forward = d.footnote == Some(1);
                    if !forward && d.link.as_deref() != Some("#linje-reference-1") {
                        continue;
                    }
                    let Some(PreviewLink::Internal(target)) =
                        paper.preview_link(page, x + (d.left + d.right) / 2., *baseline)
                    else {
                        panic!("missing link {style:?}")
                    };
                    let expected = if forward { "[^Ø]:" } else { "[^Ø] og" };
                    assert_eq!(
                        target.source,
                        Some(source.split_once(expected).unwrap().0.chars().count())
                    );
                    assert_eq!(target.page, usize::from(forward));
                    links[usize::from(forward)] += 1;
                }
            }
        }
        assert_eq!(links, [1, 2]);
        let pdf = paper.pdf().unwrap();
        let first = crate::native::pdf_page_text(&pdf, 0);
        let last = crate::native::pdf_page_text(&pdf, 1);
        assert!(
            first.contains("kapittelskiftet") && !first.contains("viktig"),
            "{first}"
        );
        assert!(
            last.contains("viktig") && !last.contains("kapittelskiftet"),
            "{last}"
        );
    }
    let edited = source.replace("Kilde", "Tidlig[^g]. Kilde");
    let p = compose(&edited, settings.clone());
    assert_eq!(p.notes.entries[&1].id, "g");
    assert_eq!(p.notes.entries[&2].id, "ø");
    assert_eq!(p.notes.entries[&2].label, "i");
    assert_eq!(p.notes.entries[&3].label, "2");
    settings.notes.overrides.clear();
    let converted = compose(&edited, settings);
    assert_eq!(converted.notes.entries[&2].label, "2");
    assert_eq!(converted.notes.entries[&2].preview, "En viktig kilde.");
    assert_eq!(converted.destinations["linje-footnote-2"].page, 0);
}

#[test]
fn notes_restart_on_real_pages_or_only_at_top_level_headings() {
    use crate::document::{NoteNumbering, NotePlacement};
    let source = format!(
        "# First\n\nA[^a].\n\n## Nested\n\nB[^b].\n\n{}\n\nC[^c].\n\n# Last\n\n| Table |\n| --- |\n| D[^d] |\n\n[^d]: fourth note\n[^c]: third note\n[^b]: second note\n[^a]: first note",
        "Very long body. ".repeat(600)
    );
    for placement in NotePlacement::ALL {
        for (numbering, expected) in [
            (NoteNumbering::Page, [1, 2, 1, 2]),
            (NoteNumbering::Chapter, [1, 2, 3, 1]),
            (NoteNumbering::Continuous, [1, 2, 3, 4]),
        ] {
            let mut settings = Settings::default();
            settings.notes.placement = placement;
            settings.notes.numbering = numbering;
            settings.contents = true;
            let p = compose(&source, settings);
            assert!(
                p.destinations["linje-reference-1"].page < p.destinations["linje-reference-3"].page
            );
            let mut by_page = HashMap::new();
            for (index, n) in expected.into_iter().enumerate() {
                let key = index + 1;
                let n = if numbering == NoteNumbering::Page {
                    let page = p.destinations[&format!("linje-reference-{key}")].page;
                    let count = by_page.entry(page).or_insert(0);
                    *count += 1;
                    *count
                } else {
                    n
                };
                let label = if placement == NotePlacement::Page {
                    n.to_string()
                } else {
                    ["i", "ii", "iii", "iv"][n - 1].into()
                };
                assert_eq!(
                    p.notes.entries[&key].label, label,
                    "{numbering:?} {placement:?} {key}"
                );
                if placement == NotePlacement::Page {
                    assert_eq!(
                        p.destinations[&format!("linje-reference-{key}")].page,
                        p.destinations[&format!("linje-footnote-{key}")].page
                    );
                }
            }
        }
    }
}

#[test]
fn long_endnotes_flow_across_pages_once_in_all_styles() {
    let source = format!(
        "# Test\n\nHere[^a].\n\n[^a]: Beginning {} Ending.",
        "word ".repeat(2400)
    );
    for style in DocumentStyle::ALL {
        let mut settings = Settings {
            document_style: Some(style),
            ..Default::default()
        };
        settings.layout.paper = crate::document::PaperSize::A5;
        settings.notes.placement = crate::document::NotePlacement::Document;
        let p = compose(&source, settings);
        assert!(p.page_count() > 1);
        let bytes = p.pdf().unwrap();
        let text = (0..p.page_count())
            .map(|i| crate::native::pdf_page_text(&bytes, i))
            .collect::<String>();
        assert_eq!(text.matches("Beginning").count(), 1);
        assert_eq!(text.matches("Ending").count(), 1);
        assert_eq!(text.matches("word").count(), 2400);
    }
}

#[test]
fn a_long_note_does_not_push_another_notes_start_off_its_page() {
    let text = format!(
        "First[^long] and next[^short].\n\n[^long]: {}finish.\n\n[^short]: Second note.",
        "More text. ".repeat(450)
    );
    let paper = compose(&text, Settings::default());
    assert!(paper.page_count() > 1);
    for key in [1, 2] {
        assert_eq!(paper.destinations[&format!("linje-footnote-{key}")].page, 0);
        assert_eq!(
            paper.destinations[&format!("linje-reference-{key}")].page,
            0
        );
    }
    let pdf = paper.pdf().unwrap();
    assert!(crate::native::pdf_page_text(&pdf, 0).contains("Second note"));
    assert!(crate::native::pdf_page_text(&pdf, paper.page_count() - 1).contains("finish"));
}

#[test]
fn table_footnotes_start_beside_their_rows_across_page_breaks() {
    let mut text = "| Name | Value |\n| --- | --- |\n".to_owned();
    for i in 1..=90 {
        text.push_str(&format!("| A{i} | Item[^{i}] |\n"));
    }
    text.push('\n');
    for i in 1..=90 {
        text.push_str(&format!("[^{i}]: Source {i}.\n"));
    }
    let p = compose(&text, Settings::default());
    for i in 1..=90 {
        assert_eq!(
            p.destinations[&format!("linje-reference-{i}")].page,
            p.destinations[&format!("linje-footnote-{i}")].page,
            "row {i}"
        );
    }
}

// Line filling preserves every chosen break, the final line and the
// vertical layout, even when the reference has a local Markdown marker.
fn assert_filled_lines(original: &Paper, filled: &Paper) {
    assert_eq!(original.page_count(), filled.page_count());
    let body = |p: &Paper| {
        p.pages
            .iter()
            .flat_map(|page| &page.0)
            .filter_map(|m| match m {
                Mark::Text {
                    line,
                    baseline,
                    ink: Ink::Body,
                    ..
                } => Some((*baseline, line.width)),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let before = body(original);
    let after = body(filled);
    assert_eq!(before.len(), after.len());
    assert_eq!(before.last(), after.last());
    assert!(
        before
            .iter()
            .zip(&after)
            .all(|(a, b)| a.0 == b.0 && a.1 <= b.1)
    );
    assert!(before.iter().zip(&after).any(|(a, b)| b.1 > a.1));
}

#[test]
fn fine_tuning_fills_intermediate_lines_without_changing_words_or_indents() {
    let text = "Blåbær **og epler** 🍎. Langs veien står de gamle trærne. ".repeat(4);
    let mut settings = Settings::default();
    settings.layout.disable_fine_tuning = true;
    let original = compose(&text, settings.clone());
    settings.layout.disable_fine_tuning = false;
    let normal = compose(&text, settings.clone());
    assert_filled_lines(&original, &normal);
    assert_eq!(normal.adjusted_paragraphs, 1);
    assert_eq!(original.first_rewrapped_page(&normal), None);
    let fixed = compose(&format!("<!-- linje:tracking 0% -->\n\n{text}"), settings);
    assert_eq!(fixed.adjusted_paragraphs, 0);
    assert!(original.preview(0, 720).pixels() == fixed.preview(0, 720).pixels());
}

#[cfg(target_os = "macos")]
#[test]
fn fine_tuning_reconsiders_a_balanced_ending_before_accepting_an_extra_line() {
    // At -0.6% one word still spills. At -0.7% it fits. An earlier
    // three-to-four-word last line must not lock the paragraph at four lines.
    let paragraph = "På nordsiden av fjorden ligger det gamle naustet helt nede ved fjorden. Når vinden snur, trekker de små båtene inn mot land. Etter en lang dag på fjorden vender alle tilbake hit for å legge til ved brygga i kveldssola. Det er her vi møtes med de andre i stille bygda før soloppgang.";
    let mut doc = Document::from_markdown(paragraph);
    let mut cache = PreviewLayout::default();
    let blocks = crate::markdown::parse_shared(&doc.text, None);
    let manual = compose(
        &format!("<!-- linje:tracking -0.7% -->\n\n{paragraph}"),
        Settings::default(),
    );
    for fill in -2..=2 {
        doc.settings.layout.pagination_balance = fill;
        for step in [-2, 0, 1, 2, 0, -2] {
            doc.settings.layout.disable_fine_tuning = step == -2;
            doc.settings.layout.fine_tuning_strength = step.max(-1);
            let source = doc.current_source().unwrap();
            let paper = cache.compose(&doc, &blocks, DATE, None, Some("nb"));
            let fresh = Paper::compose(&doc, &blocks, DATE, None, Some("nb"));
            assert_eq!(
                fresh.inspect_layout(1).unwrap(),
                paper.inspect_layout(1).unwrap()
            );
            assert_eq!(paper.adjusted_paragraphs, fresh.adjusted_paragraphs);
            assert_eq!(doc.current_source().unwrap(), source);
            assert_eq!(paper.source_positions.len(), if step >= 1 { 3 } else { 4 });
            if step >= 1 {
                assert_eq!(paper.adjusted_paragraphs, 1);
                assert_filled_lines(&manual, &paper);
            } else if step == 0 {
                let tail = paragraph
                    .chars()
                    .skip(paper.source_positions.last().unwrap().offset)
                    .collect::<String>();
                assert!(tail.split_whitespace().count() > 1, "{tail}");
                assert_eq!(paper.adjusted_paragraphs, 1);
            } else {
                assert_eq!(paper.adjusted_paragraphs, 0);
            }
        }
    }
}

#[cfg(target_os = "macos")]
#[test]
fn fine_tuning_considers_all_paragraphs_and_counts_only_automatic_tracking() {
    let paragraph = "På nordsiden av fjorden ligger det gamle naustet helt nede ved sjøen. Når vinden snur, trekker de små båtene inn mot land. Det er her vi møtes med de andre i bygda før soloppgang.";
    let text = format!(
        "{}<!-- linje:tracking 0% -->\n\n{paragraph}",
        format!("{paragraph}\n\n").repeat(6)
    );
    let mut settings = Settings::default();
    for step in [-2, -1, 0, 1, 2] {
        settings.layout.disable_fine_tuning = step == -2;
        settings.layout.fine_tuning_strength = step.max(-1);
        let paper = compose(&text, settings.clone());
        assert_eq!(paper.adjusted_paragraphs, if step == -2 { 0 } else { 6 });
        assert_eq!(
            paper.source_positions.len(),
            if step == -2 { 21 } else { 15 }
        );
        assert_eq!(paper.page_count(), 1);
        let last = paper.source_positions.last().unwrap().offset;
        assert_eq!(text.chars().skip(last).collect::<String>(), "soloppgang.");
    }
}

#[cfg(target_os = "macos")]
#[test]
fn fine_tuning_compares_complete_multi_page_layouts() {
    let a = "På nordsiden av fjorden ligger det gamle naustet helt nede ved sjøen. Når vinden snur, trekker de små båtene inn mot land. Det er her vi møtes med de andre i bygda før soloppgang.";
    let b = a
        .replace("sjøen", "vannet")
        .replace("soloppgang", "vårjevndøgn");
    let text = format!("{a}\n\n{b}\n\n").repeat(30);
    let mut settings = Settings::default();
    for fill in -2..=2 {
        settings.layout.pagination_balance = fill;
        for (step, pages, lines) in [
            (-2, 5, 180),
            (-1, 5, 150),
            (0, 5, 150),
            (1, 4, 120),
            (2, 4, 120),
        ] {
            settings.layout.disable_fine_tuning = step == -2;
            settings.layout.fine_tuning_strength = step.max(-1);
            let paper = compose(&text, settings.clone());
            assert_eq!(
                (
                    paper.page_count(),
                    paper.source_positions.len(),
                    paper.adjusted_paragraphs
                ),
                (pages, lines, if step == -2 { 0 } else { 60 }),
                "fill={fill} tuning={step}"
            );
        }
    }
}

#[cfg(target_os = "macos")]
#[test]
fn fine_tuning_keeps_previous_fixes_when_another_paragraph_becomes_eligible() {
    let first = "På nordsiden av fjorden ligger det gamle naustet helt nede ved sjøen. Når vinden snur, trekker de små båtene inn mot land. Det er her vi møtes med de andre i bygda før soloppgang.";
    let second = first
        .replace("sjøen", "vannet")
        .replace("soloppgang", "vårjevndøgn");
    let ending = first.replace("før soloppgang", "i god tid før soloppgangen");
    let mut cache = PreviewLayout::default();
    let mut render = |text: &str, step: i16| {
        let mut doc = Document::from_markdown(text);
        doc.settings.layout.disable_fine_tuning = step == -2;
        doc.settings.layout.fine_tuning_strength = step.max(-1);
        let blocks = crate::markdown::parse_shared(&doc.text, None);
        let fresh = Paper::compose(&doc, &blocks, DATE, None, Some("nb"));
        let warm = cache.compose(&doc, &blocks, DATE, None, Some("nb"));
        assert_eq!(fresh.page_count(), warm.page_count());
        for page in 1..=fresh.page_count() {
            assert_eq!(
                fresh.inspect_layout(page).unwrap(),
                warm.inspect_layout(page).unwrap()
            );
        }
        warm
    };
    let pair = format!("{first}\n\n{second}");
    // The last paragraph used to take the only available adjustment on Strong.
    for (step, expected) in [
        (-2, [3, 3]),
        (0, [2, 3]),
        (2, [2, 2]),
        (0, [2, 3]),
        (-2, [3, 3]),
    ] {
        let paper = render(&pair, step);
        let at = paper
            .source_positions
            .partition_point(|a| a.offset < first.chars().count());
        assert_eq!([at, paper.source_positions.len() - at], expected);
    }
    let text = format!("Opening.\n\n<!-- linje:pagebreak -->\n\n{ending}");
    let original = render(&text, -2);
    let normal = render(&text, 0);
    let strong = render(&text, 2);
    // Standard can now repair this ending without changing the line count.
    assert_eq!(normal.first_rewrapped_page(&original), Some(2));
    assert_eq!(normal.first_rewrapped_page(&strong), None);
    assert_eq!(strong.changed_page_breaks(&original), 0);
    assert_eq!(strong.first_rewrapped_page(&original), Some(2));
    assert_eq!(
        original.source_positions.len(),
        strong.source_positions.len()
    );
    let tail = |paper: &Paper| {
        text.chars()
            .skip(paper.source_positions.last().unwrap().offset)
            .collect::<String>()
    };
    assert_eq!(tail(&original), "soloppgangen.");
    assert_eq!(tail(&strong), "bygda i god tid før soloppgangen.");
    let fixed = format!("<!-- linje:tracking 0% -->\n\n{ending}");
    assert_eq!(
        render(&fixed, 2).first_rewrapped_page(&render(&fixed, -2)),
        None
    );
}

#[cfg(target_os = "macos")]
#[test]
fn fine_tuning_reclaims_a_page_without_persisting_or_overriding_manual_choices() {
    let sentence = "På nordsiden av fjorden ligger det gamle naustet helt nede ved sjøen. Når vinden snur, trekker de små båtene inn mot land.";
    let prefix = format!(
        "{}{}",
        format!("{sentence}\n\n").repeat(15),
        "Veien følger elva hele veien ned til sjøen.\n\n".repeat(2)
    );
    let tail = format!("{sentence} Det er her vi møtes med de andre i bygda før soloppgang.");
    let source = format!("{prefix}{tail}");
    let mut doc = Document::from_markdown(&source);
    let mut cache = PreviewLayout::default();
    let render = |doc: &Document, cache: &mut PreviewLayout| {
        let blocks = crate::markdown::parse_shared(&doc.text, None);
        let fresh = Paper::compose(doc, &blocks, DATE, None, Some("nb"));
        let warm = cache.compose(doc, &blocks, DATE, None, Some("nb"));
        assert_eq!(fresh.page_count(), warm.page_count());
        for page in 1..=fresh.page_count() {
            assert_eq!(
                fresh.inspect_layout(page).unwrap(),
                warm.inspect_layout(page).unwrap()
            );
        }
        warm
    };
    let original = doc.current_source().unwrap();
    // Repeated prose in two independent chapters can save a page in each.
    let mut book =
        Document::from_markdown(&format!("{source}\n\n<!-- linje:pagebreak -->\n\n{source}"));
    assert_eq!(render(&book, &mut cache).page_count(), 2);
    book.settings.layout.disable_fine_tuning = true;
    assert_eq!(render(&book, &mut cache).page_count(), 4);
    let auto = render(&doc, &mut cache);
    assert_eq!(auto.page_count(), 1);
    assert_eq!(doc.current_source().unwrap(), original);
    assert!(!doc.dirty());
    assert!(crate::native::pdf_page_text(&auto.pdf().unwrap(), 0).contains("soloppgang"));
    doc.settings.layout.disable_fine_tuning = true;
    assert_eq!(render(&doc, &mut cache).page_count(), 2);
    doc.settings.layout.disable_fine_tuning = false;
    for choice in ["0", "-0.1", "-0.2"] {
        doc.text = format!("{prefix}<!-- linje:tracking {choice}% -->\n\n{tail}");
        let fixed = render(&doc, &mut cache);
        if choice == "-0.2" {
            assert_filled_lines(&fixed, &auto);
        } else {
            assert_eq!(fixed.page_count(), 2);
        }
    }
    doc.text = source.replace(" i bygda", "");
    let shorter = render(&doc, &mut cache);
    assert_eq!(shorter.page_count(), 1);
    doc.settings.layout.disable_fine_tuning = true;
    assert_filled_lines(&render(&doc, &mut cache), &shorter);
    doc.settings.layout.disable_fine_tuning = false;
    doc.text = source;
    assert_eq!(
        auto.inspect_layout(1).unwrap(),
        render(&doc, &mut cache).inspect_layout(1).unwrap()
    );
}

#[test]
fn fine_tuning_strength_changes_the_budget_without_touching_fixed_gaps() {
    let mut settings = Settings::default();
    let g = Geometry::new(&settings);
    let (_, line, gap) = settings.body_metrics();
    let text = "One line.\n\n".repeat(27);
    let bottom = g.height - g.top - (27. * (line + gap) - gap);
    for (extra, expected) in [
        (3., [2, 1, 1, 1]),
        (4.5, [2, 2, 1, 1]),
        (7.5, [2, 2, 1, 1]),
        (9., [2, 2, 2, 1]),
        (15., [2, 2, 2, 2]),
    ] {
        settings.layout.bottom = Some(bottom + extra);
        let pages = [-1, 0, 1, 2].map(|step| {
            settings.layout.fine_tuning_strength = step;
            compose(&text, settings.clone()).page_count()
        });
        assert_eq!(pages, expected, "overflow {extra}");
    }
    settings.layout.bottom = Some(bottom + 9.);
    settings.layout.paragraph_gap = Some(gap);
    assert_eq!(compose(&text, settings).page_count(), 2);
}

#[test]
fn fine_tuning_only_borrows_a_fraction_of_default_vertical_space() {
    // Place the last line a tenth of a point below the available area.
    let mut settings = Settings::default();
    let g = Geometry::new(&settings);
    let (_, line, gap) = settings.body_metrics();
    let n = 27;
    let source = "One line.\n\n".repeat(n);
    let needed = n as f64 * (line + gap) - gap;
    settings.layout.bottom = Some(g.height - g.top - needed + 0.1);
    let mut fixed = settings.clone();
    fixed.layout.disable_fine_tuning = true;
    assert_eq!(compose(&source, fixed).page_count(), 2);
    assert_eq!(compose(&source, settings.clone()).page_count(), 1);
    let mut custom = settings.clone();
    custom.layout.paragraph_gap = Some(gap);
    assert_eq!(compose(&source, custom).page_count(), 2);
    // Larger than one gap's budget, but only a fraction of a point per gap.
    settings.layout.bottom = Some(g.height - g.top - needed + 1.5);
    let recovered = compose(&source, settings.clone());
    assert_eq!(recovered.page_count(), 1);
    let rows: Vec<_> = recovered.pages[0]
        .0
        .iter()
        .filter_map(|m| match m {
            Mark::Text {
                baseline,
                ink: Ink::Body,
                ..
            } => Some(*baseline),
            _ => None,
        })
        .collect();
    assert_eq!(rows.len(), n);
    let adjusted = gap - 1.501 / (n - 1) as f64;
    assert!(adjusted >= gap * 0.97);
    assert!(
        rows.windows(2)
            .all(|w| (w[1] - w[0] - line - adjusted).abs() < 0.001)
    );
    // Only the last two paragraphs have no explicit local override.
    let protected = format!(
        "{}{}",
        "<!-- linje:tracking 0% -->\n\nOne line.\n\n".repeat(n - 2),
        "One line.\n\n".repeat(2)
    );
    settings.layout.bottom = Some(g.height - g.top - needed + gap * 0.04);
    assert_eq!(compose(&protected, settings.clone()).page_count(), 2);
    settings.layout.bottom = Some(g.height - g.top - needed + 4.1);
    assert_eq!(compose(&source, settings).page_count(), 2);
}

#[test]
fn fine_tuning_can_keep_the_closing_pair_without_borrowing_from_an_earlier_page() {
    let mut settings = Settings::default();
    let g = Geometry::new(&settings);
    let (_, line, gap) = settings.body_metrics();
    let tail = "Fjorden lå stille denne morgenen. ".repeat(12);
    let last = compose(&tail, settings.clone());
    let count = last.pages[0]
        .0
        .iter()
        .filter(|m| matches!(m, Mark::Text { ink: Ink::Body, .. }))
        .count();
    assert!(count >= 4);
    let n = 24;
    let text = format!("{}{tail}", "One line.\n\n".repeat(n));
    let required = n as f64 * (line + gap) + count as f64 * line;
    settings.layout.bottom = Some(g.height - g.top - required + 1.25);
    settings.layout.disable_fine_tuning = true;
    let fixed = compose(&text, settings.clone());
    assert_eq!(fixed.page_count(), 2);
    assert_eq!(
        fixed.pages[1]
            .0
            .iter()
            .filter(|m| matches!(m, Mark::Text { ink: Ink::Body, .. }))
            .count(),
        2
    );
    settings.layout.disable_fine_tuning = false;
    assert_eq!(compose(&text, settings.clone()).page_count(), 1);
    let protected = format!(
        "{}<!-- linje:pagebreak -->\n\n{text}",
        "Earlier.\n\n".repeat(9)
    );
    let result = compose(&protected, settings.clone());
    assert_eq!(result.page_count(), 2);
    settings.layout.disable_fine_tuning = true;
    let original = compose(&protected, settings);
    assert_eq!(original.page_count(), 3);
    // Compare body positions independently of page numbers and total fields.
    let body = |paper: &Paper| {
        paper.pages[0]
            .0
            .iter()
            .filter_map(|mark| match mark {
                Mark::Text {
                    ink: Ink::Body,
                    baseline,
                    ..
                } => Some(*baseline),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(body(&original), body(&result));
}

#[test]
fn fine_tuning_respects_explicit_breaks_and_manual_paragraphs() {
    let text = format!(
        "<!-- linje:tracking 0% -->\n\n{}\n\n<!-- linje:pagebreak -->\n\n# Second\n\nFinal.",
        "A short phrase. ".repeat(38)
    );
    let mut settings = Settings::default();
    settings.layout.body_tracking = 10;
    let normal = compose(&text, settings.clone());
    settings.layout.disable_fine_tuning = true;
    let fixed = compose(&text, settings);
    assert_eq!(normal.page_count(), 2);
    for i in 1..=2 {
        assert_eq!(
            normal.inspect_layout(i).unwrap(),
            fixed.inspect_layout(i).unwrap()
        );
    }
}

#[test]
fn local_tracking_affects_only_the_marked_paragraph_or_heading() {
    let text = "<!-- linje:tracking 10% -->\n\n# Heading\n\n# Heading\n\nSample text\n\n<!-- linje:tracking -1% -->\n\nSample text\n\n<!-- linje:tracking 0% -->\n\nSample text\n\nSample text";
    let mut settings = Settings::default();
    settings.layout.body_tracking = 20;
    let p = compose(text, settings);
    let widths: Vec<_> = p.pages[0]
        .0
        .iter()
        .filter_map(|m| match m {
            Mark::Text { line, .. } => Some(line.width),
            _ => None,
        })
        .collect();
    assert!(widths[0] > widths[1]);
    assert!(widths[3] < widths[4] && widths[4] < widths[2]);
    near(widths[2], widths[5]);
    let pdf = p.pdf().unwrap();
    assert!(!crate::native::pdf_page_text(&pdf, 0).contains("linje:tracking"));
}

#[test]
fn writer_adjustments_modify_only_requested_text_and_keep_style_weights() {
    for style in DocumentStyle::ALL {
        let mut settings = Settings {
            document_style: Some(style),
            ..Default::default()
        };
        let base = style.pagination(0);
        for (step, factor) in [(-2, 0.0625), (-1, 0.5), (0, 1.), (1, 4.), (2, 16.)] {
            settings.layout.pagination_balance = step;
            let c = Composer::new(&settings, None, None);
            let space = c.group_space(0., 0.);
            assert!((space.weights.gap / base.gap - factor).abs() < 1e-10);
            assert_eq!(space.weights.continuation, base.continuation);
            assert_eq!(space.weights.ending, base.ending);
        }
        let widths = |s| {
            let p = compose("# Plan\n\nSample text\n\n`fixed`\n\n> Quote", s);
            p.pages[0]
                .0
                .iter()
                .filter_map(|m| match m {
                    Mark::Text { line, .. } => Some(line.width),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let normal = widths(settings.clone());
        settings.layout.body_tracking = -10;
        settings.layout.heading_tracking = 100;
        let tracked = widths(settings);
        assert!(
            tracked[0] > normal[0] && tracked[1] < normal[1],
            "{style:?}: {tracked:?} {normal:?}"
        );
        assert_eq!(tracked[2..], normal[2..]);
    }
}

#[test]
fn writer_adjustments_move_short_prose_but_leave_lead_ins_attached() {
    let mut blocks = crate::markdown::parse("Short paragraph", None);
    blocks[0].spans[0].text = "one\ntwo\nthree\nfour\nfive".into();
    for (balance, lead, expected) in [(-1, 0., 0), (0, 0., 2), (-2, 20., 2), (2, 0., 2)] {
        let mut s = Settings::default();
        s.layout.pagination_balance = balance;
        let mut c = Composer::new(&s, None, None);
        c.y = c.geometry.bottom - c.body_line * 2.5;
        let mut flow = blocks::BlockFlow::default();
        flow.lead = lead;
        c.layout_block(&blocks, 0, &mut [], &mut flow);
        let first = c.pages[0]
            .0
            .iter()
            .filter(|m| matches!(m, Mark::Text { .. }))
            .count();
        assert_eq!(first, expected, "balance {balance}, lead {lead}");
        assert_eq!(c.pages.len(), 2);
    }
}

#[cfg(target_os = "macos")]
#[test]
fn page_fill_combines_tracking_and_local_spacing_to_fit_a_heading() {
    // This paragraph loses its third line at -0.2%. Another 1.1 points
    // are needed to fit the heading and its introduction, more than the
    // 4% heading allowance alone. Only three adjacent gaps can contribute.
    let paragraph = "På nordsiden av fjorden ligger det gamle naustet helt nede ved sjøen. Når vinden snur, trekker de små båtene inn mot land. Det er her vi møtes med de andre i bygda før soloppgang.";
    let text = format!(
        "{}<!-- linje:tracking 0% -->\n\nFixed.\n\n{}{paragraph}\n\n### Next\n\nOpening.\n\n{}",
        "Earlier.\n\n".repeat(16),
        "Short.\n\n".repeat(3),
        "Later.\n\n".repeat(12)
    );
    let mut doc = Document::from_markdown(&text);
    let layout = |d: &Document| {
        let blocks = crate::markdown::parse(&d.text, None);
        Paper::compose(d, &blocks, DATE, None, Some("nb"))
    };
    let g = Geometry::new(&doc.settings);
    let (_, line, gap) = doc.settings.body_metrics();
    let h = doc.settings.style().headings[2];
    let height = 20. * (line + gap) + 2. * line + h.before + h.line + h.after + line;
    doc.settings.layout.bottom = Some(g.height - g.top - height + 1.1);
    let original = layout(&doc);
    assert_eq!(original.outline[0].page, 1);
    doc.settings.layout.pagination_balance = 2;
    let source = doc.current_source().unwrap();
    let filled = layout(&doc);
    assert_eq!(filled.page_count(), original.page_count());
    assert_eq!(filled.outline[0].page, 0);
    assert_eq!(source_flow(&filled, text.find("Opening.").unwrap()).0, 0);
    assert_eq!(doc.current_source().unwrap(), source);
    let baselines = |p: &Paper| {
        p.pages[0]
            .0
            .iter()
            .filter_map(|mark| match mark {
                Mark::Text {
                    ink: Ink::Body,
                    baseline,
                    ..
                } => Some(*baseline),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let adjusted = baselines(&filled);
    assert_eq!(adjusted[..18], baselines(&original)[..18]);
    for pair in adjusted[17..21].windows(2) {
        let actual = pair[1] - pair[0] - line;
        assert!((gap * 0.97..gap).contains(&actual));
    }
    doc.settings.layout.disable_fine_tuning = true;
    assert_eq!(layout(&doc).outline[0].page, 1);
    doc.settings.layout.disable_fine_tuning = false;
    doc.settings.layout.paragraph_gap = Some(gap);
    assert_eq!(layout(&doc).outline[0].page, 1);
    doc.settings.layout.paragraph_gap = None;
    doc.text = text.replace(
        paragraph,
        &format!("<!-- linje:tracking 0% -->\n\n{paragraph}"),
    );
    assert_eq!(layout(&doc).outline[0].page, 1);
}

#[test]
fn page_fill_compares_complete_layouts_and_retains_a_better_intermediate_step() {
    // Isolate the selection rule from platform-dependent line wrapping.
    let render = |lines| {
        let source = format!("{}{}", "Text.\n\n".repeat(lines), "- Item\n".repeat(10));
        compose(&source, Settings::default())
    };
    let mut settings = Settings::default();
    settings.layout.pagination_balance = 2;
    for extra_page in [false, true] {
        let result = fine::select_fill(&settings, |s, _| match s.layout.balance() {
            0 => render(24),
            1 => render(25),
            _ if extra_page => render(70),
            _ => render(23),
        });
        assert_eq!(result.page_count(), 2);
        assert_eq!(
            result.inspect_layout(1).unwrap()["space_to_bottom"],
            render(25).inspect_layout(1).unwrap()["space_to_bottom"]
        );
    }
}

#[test]
fn page_fill_can_recover_a_final_section_by_tightening_earlier_headings() {
    let text = format!("Start.\n\n{}", "### Next\n\nOpening.\n\n".repeat(13));
    let mut settings = Settings {
        document_style: Some(DocumentStyle::Corporate),
        ..Default::default()
    };
    settings.layout.paragraph_gap = Some(8.);
    for (fill, strength, pages) in [(2, 1, 2), (1, 2, 2), (2, 2, 1)] {
        settings.layout.pagination_balance = fill;
        settings.layout.fine_tuning_strength = strength;
        let paper = compose(&text, settings.clone());
        assert_eq!(paper.outline.len(), 13);
        assert_eq!(paper.page_count(), pages);
    }
    let locked = text.replace("### Next", "<!-- linje:tracking 0% -->\n\n### Next");
    assert_eq!(compose(&locked, settings).page_count(), 2);
}

#[test]
fn page_fill_only_tries_tighter_default_gaps_within_the_selected_budget() {
    let source = "Paragraph.\n\n".repeat(48);
    let mut settings = Settings::default();
    let gap = settings.body_metrics().2;
    for (fill, tuning, fixed, reduction) in [
        (1, 2, false, 0.),
        (2, -2, false, 0.),
        (2, 2, true, 0.),
        (2, -1, false, 0.015),
        (2, 0, false, 0.03),
        (2, 1, false, 0.06),
        (2, 2, false, 0.09),
    ] {
        settings.layout.pagination_balance = fill;
        settings.layout.disable_fine_tuning = tuning == -2;
        settings.layout.fine_tuning_strength = tuning;
        settings.layout.paragraph_gap = fixed.then_some(gap);
        let smallest = std::cell::Cell::new(gap);
        let heading = std::cell::Cell::new(1_f64);
        fine::select_fill(&settings, |trial, scale| {
            heading.set(heading.get().min(scale.heading));
            assert_eq!(trial.layout.paragraph_gap, settings.layout.paragraph_gap);
            smallest.set(smallest.get().min(trial.body_metrics().2 * scale.paragraph));
            compose(&source, Settings::default())
        });
        near(smallest.get(), gap * (1. - reduction));
        near(
            heading.get(),
            if fill == 2 && tuning == 2 { 0.88 } else { 1. },
        );
        assert_eq!(settings.layout.paragraph_gap, fixed.then_some(gap));
    }
}

#[test]
fn global_compaction_respects_manual_gaps_and_local_zero_at_every_stop() {
    let mut settings = Settings::default();
    let g = Geometry::new(&settings);
    let (_, line, gap) = settings.body_metrics();
    settings.layout.bottom = Some(g.height - g.top - (27. * line + 26. * gap) + 1.5);
    let locked = "<!-- linje:tracking 0% -->\n\nOne line.\n\n";
    let body = "One line.\n\n";
    let all_locked = locked.repeat(27);
    let mixed = format!("{}{}", locked.repeat(25), body.repeat(2));
    for fill in -2..=2 {
        settings.layout.pagination_balance = fill;
        for step in -2..=2 {
            settings.layout.disable_fine_tuning = step == -2;
            settings.layout.fine_tuning_strength = step.max(-1);
            for text in [&all_locked, &mixed] {
                let p = compose(text, settings.clone());
                assert_eq!(p.page_count(), 2, "fill={fill} tune={step}");
                assert_eq!(p.source_positions.len(), 27);
                for pair in p.source_positions[..26].windows(2) {
                    let (a, b) = (pair[0].position, pair[1].position);
                    if a.page == b.page {
                        near(b.y - a.y, line + gap);
                    }
                }
            }
        }
    }
    assert_eq!(compose(&body.repeat(27), settings.clone()).page_count(), 1);
    settings.layout.paragraph_gap = Some(gap);
    assert_eq!(compose(&body.repeat(27), settings).page_count(), 2);
}

#[test]
fn column_feedback_tracks_right_column_starts_separately_from_line_changes() {
    let text = "One line.\n\n".repeat(24);
    let settings = Settings {
        document_style: Some(DocumentStyle::Editorial),
        ..Default::default()
    };
    let two = compose(&text, settings);
    let one = compose(&text, Settings::default());
    assert_eq!(one.changed_page_breaks(&two), 0);
    assert_eq!(one.first_rewrapped_page(&two), None);
    assert_eq!(one.first_changed_column_break(&two), Some(1));
    assert_eq!(two.first_changed_column_break(&one), Some(1));
    assert_eq!(two.first_changed_column_break(&two), None);
}

#[test]
fn page_fill_keeps_a_short_ending_when_only_the_trailing_gap_overflows() {
    let mut settings = Settings::default();
    settings.layout.pagination_balance = 2;
    settings.layout.disable_fine_tuning = true;
    let (_, line, gap) = settings.body_metrics();
    let g = Geometry::new(&settings);
    let height = 26. * (line + gap) - gap / 2.;
    settings.layout.bottom = Some(g.height - g.top - height);
    let blocks = crate::markdown::parse(&"One line.\n\n".repeat(30), None);
    let mut c = Composer::new(&settings, None, None);
    c.y = c.geometry.top + 25. * (line + gap);
    let space = c.group_space(0., 0.);
    assert!(space.available > line && space.available < line + gap);
    assert!(c.ending_height(&blocks, 25, space).is_some());
}

#[test]
fn page_fill_respects_lead_ins_and_both_edges_of_small_groups() {
    for table in [false, true] {
        let mut split = false;
        let body = if table {
            format!(
                "| Column | Value |\n| --- | --- |\n{}",
                "| Entry | 10 |\n".repeat(4)
            )
        } else {
            "- Entry\n".repeat(4)
        };
        for count in 18..=29 {
            let prefix = "Filler.\n\n".repeat(count);
            let text = format!("{prefix}## Section\n\nIntroduction:\n\n{body}");
            for step in -2..=2 {
                let mut settings = Settings::default();
                settings.layout.pagination_balance = step;
                let paper = compose(&text, settings);
                let page = |offset| source_flow(&paper, offset).0;
                let first = page(prefix.len() + 3);
                let last = page(text.len() - 2);
                let entries: Vec<_> = text.match_indices("Entry").map(|(i, _)| page(i)).collect();
                assert_eq!(
                    entries,
                    [first, first, last, last],
                    "{table} {count} {step}"
                );
                assert_eq!(page(text.find("Introduction").unwrap()), first);
                if first != last {
                    assert_eq!(step, 2);
                    if table && !split {
                        let pdf = paper.pdf().unwrap();
                        for index in [first, last] {
                            let content = crate::native::pdf_page_text(&pdf, index);
                            assert!(content.contains("Column"));
                            assert_eq!(content.matches("Entry").count(), 2);
                        }
                    }
                    split = true;
                }
            }
        }
        assert!(split, "table={table}");
    }
}

#[test]
fn page_fill_keeps_short_openings_with_their_heading_at_the_left_stop() {
    let mut blocks = crate::markdown::parse("## Heading\n\nOpening", None);
    blocks[1].spans[0].text = ["line"; 6].join("\n");
    for step in -2..=2 {
        let mut settings = Settings::default();
        settings.layout.pagination_balance = step;
        let mut c = Composer::new(&settings, None, None);
        let space = c.group_space(0., 0.);
        let height = c.opening_height(&blocks[1..], space, 0.);
        near(height, c.body_line * if step == -2 { 6. } else { 2. });
        let limited = space.after(space.page - 3. * c.body_line);
        near(
            c.opening_height(&blocks[1..], limited, 0.),
            2. * c.body_line,
        );
    }
}

#[test]
fn page_fill_can_use_more_of_the_penultimate_page_without_a_stray_line() {
    for step in [0, 1, 2] {
        let mut settings = Settings::default();
        settings.layout.pagination_balance = step;
        let c = Composer::new(&settings, None, None);
        let mut space = c.ending_space(c.group_space(0., 0.));
        space.available = 0.075 * space.page;
        // The first paragraph fits. At maximum fill the rest still has
        // enough text for a substantial paragraph on the final page.
        assert_eq!(
            space.move_ending(0.05 * space.page, 0.18 * space.page, true),
            step != 2
        );
        assert!(space.move_ending(0.05 * space.page, 0.08 * space.page, true));
    }
}

#[test]
fn page_fill_protects_longer_paragraph_fragments_only_when_requested() {
    let mut blocks = crate::markdown::parse("Paragraph", None);
    for (lines, step, expected) in [
        (14, -2, 0),
        (18, -2, 0),
        (22, -2, 18),
        (14, -1, 11),
        (14, 0, 12),
        (14, 1, 12),
        (14, 2, 12),
    ] {
        blocks[0].spans[0].text = vec!["line"; lines].join("\n");
        let mut settings = Settings::default();
        settings.layout.pagination_balance = step;
        let mut c = Composer::new(&settings, None, None);
        c.y = c.geometry.bottom - c.body_line * (lines as f64 - 1.5);
        c.layout_block(&blocks, 0, &mut [], &mut blocks::BlockFlow::default());
        assert_eq!(c.pages.len(), 2);
        let lengths: Vec<_> = c
            .pages
            .iter()
            .map(|page| {
                page.0
                    .iter()
                    .filter(|m| matches!(m, Mark::Text { .. }))
                    .count()
            })
            .collect();
        assert_eq!(lengths, [expected, lines - expected], "step {step}");
    }
}

#[test]
fn writer_adjustments_change_soft_breaks_without_moving_forced_breaks() {
    let source = format!(
        "{}{}\n<!-- linje:pagebreak -->\n\n# Last",
        "Filler.\n\n".repeat(17),
        "- Material\n".repeat(24)
    );
    let on_first_page = |level| {
        let mut settings = Settings::default();
        settings.layout.pagination_balance = level;
        let paper = compose(&source, settings);
        assert_eq!(paper.page_count(), 3);
        let pdf = paper.pdf().unwrap();
        assert!(crate::native::pdf_page_text(&pdf, 2).contains("Last"));
        assert!(
            crate::native::pdf_page_text(&pdf, 1)
                .matches("Material")
                .count()
                >= 3
        );
        crate::native::pdf_page_text(&pdf, 0)
            .matches("Material")
            .count()
    };
    assert_eq!(on_first_page(-2), 0);
    assert!(on_first_page(2) >= 3);
}

// Fixed Core Text example from sections 23 and 24 of the pagination review.
// Keep the first line close to the measure without stranding "brygga.".
#[cfg(target_os = "macos")]
#[test]
fn fine_tuning_brygga_keeps_a_full_first_line_and_a_readable_tail() {
    let paragraph = ["Når vinden snur, legger båtene til ved den andre brygga."; 5].join(" ");
    let mut doc = Document::from_markdown(&paragraph);
    doc.settings.document_style = Some(DocumentStyle::Contemporary);
    let blocks = crate::markdown::parse_shared(&doc.text, None);
    let mut cache = PreviewLayout::default();
    for step in [-2, 0, 2, 0] {
        doc.settings.layout.disable_fine_tuning = step == -2;
        doc.settings.layout.fine_tuning_strength = step.max(-1);
        let paper = cache.compose(&doc, &blocks, DATE, None, None);
        let fresh = Paper::compose(&doc, &blocks, DATE, None, None);
        assert_eq!(
            paper.inspect_layout(1).unwrap(),
            fresh.inspect_layout(1).unwrap()
        );
        let widths: Vec<_> = paper.pages[0]
            .0
            .iter()
            .filter_map(|mark| match mark {
                Mark::Text { line, .. } if line.source.is_some() => {
                    Some(line.width / paper.geometry.content())
                }
                _ => None,
            })
            .collect();
        assert_eq!(widths.len(), if step == 2 { 3 } else { 4 });
        assert!(widths[0] > 0.92, "{widths:?}");
        assert!(widths.iter().all(|&x| x <= 1.001));
        match step {
            -2 => assert!(widths[3] < 0.10),
            0 => assert!((0.30..0.40).contains(&widths[3])),
            _ => assert!(widths[2] > 0.95),
        }
    }

    let mut doc = Document::from_markdown(&vec![paragraph; 20].join("\n\n"));
    doc.settings.document_style = Some(DocumentStyle::Contemporary);
    let blocks = crate::markdown::parse_shared(&doc.text, None);
    for balance in -2..=2 {
        doc.settings.layout.pagination_balance = balance;
        for step in -2..=2 {
            doc.settings.layout.disable_fine_tuning = step == -2;
            doc.settings.layout.fine_tuning_strength = step.max(-1);
            let paper = cache.compose(&doc, &blocks, DATE, None, None);
            assert_eq!(paper.page_count(), if step == 2 { 2 } else { 3 });
            assert_eq!(
                paper.source_positions.len(),
                if step == 2 { 60 } else { 80 }
            );
            assert_eq!(
                paper
                    .source_positions
                    .iter()
                    .filter(|p| p.position.page == paper.source_positions[0].position.page)
                    .count(),
                if step == 2 || balance < 0 { 36 } else { 38 }
            );
        }
    }
}

#[cfg(target_os = "macos")]
#[test]
fn editorial_keeps_short_expressions_and_survives_an_edit_before_them() {
    let mut cache = PreviewLayout::default();
    for (prefix, phrase) in [
        ("Kontrolløren målte trykket i det siste", "10 kg"),
        ("Kontrolløren målte trykket i det siste", "25 %"),
        (
            "Kontrolløren målte trykket i det siste røret langs sjøveggen og noterte verdien i den",
            "§ 3",
        ),
        ("Kontrolløren målte trykket i det siste", "kl. 14.30"),
    ] {
        let text = format!(
            "{prefix} {phrase} som del av denne kontrollen. I forrige uke fikk vi et noe annet svar fra prøvene som lå i hyllen."
        );
        for first in ["", "Et nytt avsnitt 👩🏽‍🔬.\n\n", ""] {
            let mut doc = Document::from_markdown(&format!("{first}{text}"));
            doc.settings.document_style = Some(DocumentStyle::Editorial);
            let blocks = crate::markdown::parse_shared(&doc.text, None);
            let paper = cache.compose(&doc, &blocks, DATE, None, None);
            let fresh = Paper::compose(&doc, &blocks, DATE, None, None);
            assert_eq!(
                paper.inspect_layout(1).unwrap(),
                fresh.inspect_layout(1).unwrap()
            );
            let start = first.chars().count() + prefix.chars().count() + 1;
            assert!(
                paper
                    .source_positions
                    .iter()
                    .all(|p| p.offset <= start || p.offset >= start + phrase.chars().count()),
                "{phrase}"
            );
        }
    }
}

#[cfg(target_os = "macos")]
#[test]
fn stronger_filling_does_not_undo_a_saved_line_or_reverse_tighter_document_spacing() {
    let sentence = "På nordsiden av fjorden ligger det gamle naustet helt nede ved sjøen. Når vinden snur, trekker de små båtene inn mot land. Det er her vi møtes med de andre i bygda før soloppgang.";
    let text = [sentence; 6].join(" ");
    let mut settings = Settings::default();
    for spacing in [0, -20] {
        settings.layout.body_tracking = spacing;
        let mut previous = usize::MAX;
        for step in -2..=2 {
            settings.layout.disable_fine_tuning = step == -2;
            settings.layout.fine_tuning_strength = step.max(-1);
            let p = compose(&text, settings.clone());
            let lines = p.pages[0]
                .0
                .iter()
                .filter_map(|m| match m {
                    Mark::Text {
                        line,
                        ink: Ink::Body,
                        ..
                    } => Some(line.tracking),
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert!(lines.len() <= previous, "{spacing} {step} {lines:?}");
            if spacing == 0 && step >= 0 {
                assert_eq!(lines.len(), 12, "{step} {lines:?}");
            }
            previous = lines.len();
            assert!(
                lines.windows(2).all(|l| l[0].abs_diff(l[1]) <= 8),
                "{step} {lines:?}"
            );
            if spacing < 0 {
                assert!(lines.iter().all(|v| *v <= 0), "{step} {lines:?}");
            }
        }
    }
}

#[test]
fn editorial_question_and_answer_cross_the_boundary_together_without_source_edits() {
    let mut settings = Settings::default();
    let g = Geometry::new(&settings);
    let (_, line, gap) = settings.body_metrics();
    let count = 25;
    settings.layout.bottom = Some(g.height - g.top - count as f64 * (line + gap) + gap - 0.2);
    for step in -2..=2 {
        settings.layout.disable_fine_tuning = step == -2;
        settings.layout.fine_tuning_strength = step.max(-1);
        let prefix = "En setning.\n\n".repeat(count - 1);
        let tail = "Videre.\n\n".repeat(12);
        let source = format!("{prefix}Hvor er vi?\n\nVed sjøen.\n\n{tail}");
        let pair = compose(&source, settings.clone());
        assert_eq!(source_flow(&pair, prefix.len()).0, 1, "step={step}");
        assert_eq!(source_flow(&pair, source.find("Ved").unwrap()).0, 1);
        let manual = source.replace("Ved sjøen.", "<!-- linje:pagebreak -->\n\nVed sjøen.");
        let fixed = compose(&manual, settings.clone());
        assert_eq!(source_flow(&fixed, prefix.len()).0, 0);
        assert_eq!(source_flow(&fixed, manual.find("Ved").unwrap()).0, 1);
        let neutral = compose(&source.replace("vi?", "vi."), settings.clone());
        assert_eq!(source_flow(&neutral, prefix.len()).0, 0);
    }
}

#[test]
fn editorial_leading_can_recover_a_page_but_manual_measurements_are_fixed() {
    let mut settings = Settings::default();
    let g = Geometry::new(&settings);
    let (_, line, gap) = settings.body_metrics();
    let tail = "Havet ligger stille mellom holmene. ".repeat(16);
    let lines = compose(&tail, settings.clone()).source_positions.len();
    assert!((6..=16).contains(&lines), "{lines}");
    let count = ((g.bottom - g.top - line * lines as f64) / (line + gap)).floor() as usize;
    let text = format!("{}{tail}", "Tidligere.\n\n".repeat(count));
    settings.layout.paragraph_gap = Some(gap);
    settings.layout.bottom =
        Some(g.height - g.top - count as f64 * (line + gap) - lines as f64 * line + 0.3);
    let tight = compose(&text, settings.clone());
    assert_eq!(tight.page_count(), 1);
    let locked = text.replace(&tail, &format!("<!-- linje:tracking 0% -->\n\n{tail}"));
    assert_eq!(compose(&locked, settings.clone()).page_count(), 2);
    settings.layout.leading_percent = Some(settings.style().measures.leading);
    assert_eq!(compose(&text, settings.clone()).page_count(), 2);
    settings.layout.leading_percent = None;
    settings.layout.disable_fine_tuning = true;
    assert_eq!(compose(&text, settings).page_count(), 2);
}

#[test]
fn editorial_only_scales_automatic_images_and_keeps_the_aspect_ratio() {
    let mut settings = Settings::default();
    settings.layout.left = Some(145.);
    settings.layout.right = Some(145.);
    let g = Geometry::new(&settings);
    let (_, line, gap) = settings.body_metrics();
    settings.layout.paragraph_gap = Some(gap);
    let count = 12;
    let target = count as f64 * (line + gap) + g.content() + 5. - 1.2;
    settings.layout.bottom = Some(g.height - g.top - target);
    let render = |label: &str, settings: &Settings| {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/sample.md");
        let source = format!("{}![{label}](Writer.png)", "Før.\n\n".repeat(count));
        let blocks = crate::markdown::parse(&source, Some(&path));
        let mut doc = Document::from_markdown(&source);
        doc.settings = settings.clone();
        let paper = Paper::compose(&doc, &blocks, DATE, None, None);
        let (w, h) = paper
            .pages
            .iter()
            .flat_map(|p| &p.0)
            .find_map(|mark| match mark {
                Mark::Image { w, h, .. } => Some((*w, *h)),
                _ => None,
            })
            .unwrap();
        assert!((w - h).abs() < 0.001);
        (paper.page_count(), w)
    };
    let (pages, width) = render("", &settings);
    assert_eq!(pages, 1);
    assert!(
        (g.content() * 0.99..g.content()).contains(&width),
        "{width}"
    );
    let (pages, fixed) = render("{width=320}", &settings);
    assert_eq!(pages, 2);
    assert!((fixed - g.content()).abs() < 0.001);
    settings.layout.disable_fine_tuning = true;
    assert_eq!(render("", &settings).0, 2);
}

#[test]
fn editorial_cached_previews_match_fresh_composition_after_revisions() {
    let mut cache = PreviewLayout::default();
    let rest =
        "Hva skjer nå?\n\nVi åpner lokket.\n\n## Konklusjon\n\nForsøket lyktes.\n\n".repeat(36);
    for (extra, stop) in [(0, 0), (1, 0), (2, 2), (4, -2), (0, 0)] {
        let source = format!("{}{}", "Ny linje.\n\n".repeat(extra), rest);
        let mut doc = Document::from_markdown(&source);
        doc.settings.layout.pagination_balance = stop;
        let blocks = crate::markdown::parse_shared(&doc.text, None);
        let fresh = Paper::compose(&doc, &blocks, DATE, None, Some("nb"));
        let warm = cache.compose(&doc, &blocks, DATE, None, Some("nb"));
        assert!(fresh.page_count() >= 4);
        assert_eq!(fresh.page_count(), warm.page_count());
        for page in 1..=fresh.page_count() {
            assert_eq!(
                fresh.inspect_layout(page).unwrap(),
                warm.inspect_layout(page).unwrap()
            );
        }
    }
}
