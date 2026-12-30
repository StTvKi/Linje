use super::*;

#[test]
fn release_uses_linje_pages_and_skips_bad_or_unapproved_sources() {
    let root = Folder::new("release");
    let path=root.put("QA/Prøve 1.md","# Estimate\n\n| Units | Amount |\n| --- | --- |\n| 32 | =A1*30 |\n\nNote[^n]\n\n[^n]: Footnote text.\n\n<!-- linje:pagebreak -->\n\n# Page two\n");
    let source = root.first();
    let preview = Preview::load(&source, "14 May").unwrap();
    assert_eq!(preview.paper.page_count(), 2);
    let mut release = Release::start(&root.0, "14 May".into(), "2027-02-11", false).unwrap();
    assert!(release.add(&source, |_| false).is_err());
    let mut run = Release::start(&root.0, "14 May".into(), "2027-02-11", true).unwrap();
    assert_ne!(run.folder, release.folder);
    run.profile = ark_desktop::pdf::Profile::PdfA2b;
    let pdf = run.add(&source, |_| false).unwrap();
    let bytes = fs::read(&pdf).unwrap();
    assert!(
        bytes
            .windows(b"/GTS_PDFA1".len())
            .any(|s| s == b"/GTS_PDFA1")
    );
    assert!(native::pdf_page_text(&bytes, 0).contains("960"));
    assert!(native::pdf_page_text(&bytes, 0).contains("Footnote"));
    assert!(native::pdf_page_text(&bytes, 1).contains("Page two"));
    assert_ne!(run.add(&source, |_| false).unwrap(), pdf);
    run.finish(2, 2).unwrap();
    let index = fs::read_to_string(run.folder.join("Index.md")).unwrap();
    assert!(index.contains("QA/Pr%C3%B8ve%201.pdf"));
    assert_eq!(root.scan().entries.len(), 1);
    assert_eq!(file_io::revision(&path).unwrap(), source.stamp);
    for bad in [
        "| Units |\n| --- |\n| =1/0 |",
        "![Missing](missing.png)",
        "![Remote](https://example.com/image.png)",
        "\u{60}\u{60}\u{60}mermaid\nbroken\n\u{60}\u{60}\u{60}",
    ] {
        fs::write(&path, bad).unwrap();
        assert!(run.add(&root.first(), |_| false).is_err(), "{bad}");
    }
}

#[test]
fn linked_chart_uses_its_chapters_table_and_reports_a_broken_link() {
    use ark_desktop::markdown;

    let root = Folder::new("Linked charts");
    let fence =
        "~~~mermaid\nxychart\n%% linje:table A B *\nx-axis Place [Stale]\nbar Visits [999]\n~~~";
    let raw = format!("# Visits\n\n| Place | Visits |\n| --- | --- |\n| Oslo | 30 |\n\n{fence}");
    let path = root.put("Øvelse.md", &raw);
    let options = publish::Export::default();
    let previews = || {
        let source = root.first();
        [
            Preview::load(&source, "Today").unwrap(),
            options.book(&[source], "Today", |_| true).unwrap(),
        ]
    };
    for preview in previews() {
        assert!(preview.issues.is_empty(), "{}", preview.problems());
        let bytes = preview.paper.pdf().unwrap();
        let text = (0..preview.paper.page_count())
            .map(|page| native::pdf_page_text(&bytes, page))
            .collect::<String>();
        assert_eq!(text.matches("Oslo").count(), 2, "{text}");
        assert!(!text.contains("Stale"));
    }
    assert_eq!(fs::read_to_string(&path).unwrap(), raw);
    fs::write(&path, fence).unwrap();
    let blocks = markdown::parse(fence, Some(&path));
    let warning = markdown::DiagramNotice::first(&blocks, fence).unwrap();
    for preview in previews() {
        assert!(
            preview.problems().contains(&warning.message),
            "{}",
            preview.problems()
        );
    }
    assert_eq!(fs::read_to_string(path).unwrap(), fence);
}

#[test]
fn sample_documents_render_and_publish() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let library = Library::scan(&dir, |_| true).unwrap();
    assert_eq!(library.entries.len(), 4);
    let temp = Folder::new("samples");
    let folder = std::env::var_os("ARK_STUDIO_SAMPLES")
        .map(PathBuf::from)
        .unwrap_or(temp.0.clone());
    fs::create_dir_all(&folder).unwrap();
    let mut run = Release::start(&folder, paper::today(), "Samples", true).unwrap();
    for e in library.entries {
        if e.fields.status == Stage::Archived {
            assert!(run.add(&e.source, |_| false).is_err())
        } else {
            run.add(&e.source, |_| false).unwrap();
        }
    }
    run.finish(3, 3).unwrap();
}

#[test]
fn short_footnote_is_rendered() {
    let root = Folder::new("short-note");
    root.put("one.md", "Note[^n]\n\n[^n]: Footnote\n");
    let preview = Preview::load(&root.first(), "May").unwrap();
    let bytes = preview.paper.pdf().unwrap();
    assert!(native::pdf_page_text(&bytes, 0).contains("Footnote") && preview.problems().is_empty());
}

#[test]
fn external_images_require_exact_addresses_and_reach_all_pdf_paths() {
    let root = Folder::new("external images");
    let link = "https://example.org/photo.png";
    let path = root.put(
        "Photo.md",
        &format!(
            "# Gallery\n\n![Deck]({link})\n\n![Deck]({link})\n\n[Website](https://example.org/link)"
        ),
    );
    let mut entry = root.scan().entries.remove(0);
    assert_eq!(entry.urls, [link]);
    let blocked = Preview::load(&entry.source, "Today").unwrap();
    assert!(blocked.problems().contains("External images"));
    let options = publish::Export::default();
    assert!(
        options
            .write(&entry.source, None, "Today", |_| false)
            .is_err()
    );
    entry.source.images =
        ark_desktop::remote_images::ImageSet::fixture("https://example.org/other.png");
    assert!(
        !options
            .preview(&entry.source, "Today")
            .unwrap()
            .issues
            .is_empty()
    );
    entry.source.images = ark_desktop::remote_images::ImageSet::fixture(link);
    let src = entry.source;
    assert!(options.preview(&src, "Today").unwrap().issues.is_empty());
    assert!(
        Preview::proposed(
            &src,
            &Changes {
                owner: Some("Team".into()),
                ..Default::default()
            },
            "Today"
        )
        .unwrap()
        .issues
        .is_empty()
    );
    let pdf = std::fs::read(options.write(&src, None, "Today", |_| false).unwrap()).unwrap();
    assert!(pdf.windows(b"/Image".len()).any(|v| v == b"/Image"));
    let book = options
        .book(&[src.clone(), src.clone()], "Today", |_| true)
        .unwrap();
    assert!(book.issues.is_empty());
    let mut release = Release::start(&root.0, "Today".into(), "2027-02-11", true).unwrap();
    release.add(&src, |_| false).unwrap();
    assert_eq!(src.stamp, file_io::revision(&path).unwrap());
    assert!(!root.first().images.contains(link));
}

#[test]
fn accepting_warnings_cannot_replace_files_or_bypass_source_and_approval_checks() {
    let root = Folder::new("restricted export");
    let folder = Folder::new("restricted output");
    let path = root.put("A.md", "# A\n\n![Photo](missing.png)");
    let source = root.first();
    let options = publish::Export::default();
    let mut release = Release::start(&folder.0, "Today".into(), "2027-05-01", false).unwrap();
    assert!(release.add(&source, |_| panic!("ineligible file")).is_err());
    let target = folder.put("A.pdf", "Keep");
    assert!(
        options
            .write(&source, Some(&folder.0), "Today", |_| true)
            .is_err()
    );
    assert_eq!(fs::read_to_string(target).unwrap(), "Keep");
    let book = publish::Export {
        pattern: "Book".into(),
        combined: true,
        ..Default::default()
    };
    let result = book.write_book(
        &[source],
        &folder.0,
        "Today",
        |_| true,
        |_| {
            fs::write(&path, "Changed while waiting").unwrap();
            true
        },
    );
    assert!(result.is_err());
    assert!(!folder.0.join("Book.pdf").exists());
}

#[test]
fn separate_pdf_warnings_apply_only_to_one_output_and_do_not_load_images() {
    let root = Folder::new("separate warnings");
    let folder = Folder::new("separate output");
    for name in ["A.md", "B.md"] {
        root.put(
            name,
            "# Photos\n\n![Picture](https://example.org/blocked.png)",
        );
    }
    root.put("C.md", "# Clean");
    let items: Vec<_> = root.scan().entries.into_iter().map(|e| e.source).collect();
    let ctx = Context::default();
    for package in [false, true] {
        let mut job = Job::start(
            &ctx,
            if package {
                Work::Publish(
                    items.clone(),
                    folder.0.clone(),
                    true,
                    "{filename}".into(),
                    Default::default(),
                )
            } else {
                Work::Export(items.clone(), Some(folder.0.clone()), Box::default())
            },
        )
        .unwrap();
        let mut asked = vec![];
        let deadline = Instant::now() + Duration::from_secs(5);
        let report = loop {
            if let Some(result) = job.poll() {
                let Output::Report(report) = result.unwrap() else {
                    panic!()
                };
                break report;
            }
            if let Some(warning) = &job.warning {
                assert!(warning.messages[0].contains("External images"));
                asked.push(warning.name.clone());
                job.answer(asked.len() == 1);
            }
            std::thread::sleep(Duration::from_millis(3));
            assert!(Instant::now() < deadline);
        };
        assert_eq!(asked, ["A.md", "B.md"]);
        let output = report.folder.unwrap();
        assert!(output.join("A.pdf").is_file());
        assert!(!output.join("B.pdf").exists());
        assert!(output.join("C.pdf").is_file());
        if package {
            let index = fs::read_to_string(output.join("Index.md")).unwrap();
            assert!(index.contains("A.pdf") && !index.contains("B.pdf") && index.contains("C.pdf"));
        }
    }
}

#[test]
fn unmanaged_book_checks_its_local_image_before_export() {
    let root = Folder::new("Local image");
    let mut project = project::Project::open(&root.0).unwrap();
    project.rules.document_control = Some(false);
    project.save().unwrap();
    root.put("01.md", "# Introduction");
    root.put(
        "02.md",
        "# Illustration\n\n![Binder {width=120}](Studio.png)",
    );
    let image = root.0.join("Studio.png");
    fs::write(&image, include_bytes!("../../assets/Linje Binder.png")).unwrap();
    let library = root.scan();
    assert_eq!(library.entries.len(), 2);
    assert!(
        library
            .entries
            .iter()
            .all(|e| !e.fields.managed() && e.urls.is_empty())
    );
    let chapters = library
        .entries
        .iter()
        .map(|e| e.source.clone())
        .collect::<Vec<_>>();
    let export = publish::Export {
        combined: true,
        ..Default::default()
    };
    let preview = export.book(&chapters, "May", |_| true).unwrap();
    assert!(preview.issues.is_empty(), "{:?}", preview.issues);
    let pdf = preview.paper.pdf().unwrap();
    let text = (0..preview.paper.page_count())
        .map(|i| native::pdf_page_text(&pdf, i))
        .collect::<String>();
    for e in &library.entries {
        assert!(text.contains(&e.title), "{text}");
    }
    fs::remove_file(image).unwrap();
    assert!(
        !export
            .book(&chapters, "May", |_| true)
            .unwrap()
            .issues
            .is_empty()
    );
}

#[test]
fn heading1_break_uses_book_preference_without_duplicating_file_breaks() {
    let root = Folder::new("Heading 1");
    root.put(
        "A.md",
        r#"<!-- linje:document
{"layout":{"heading1_break":"always"}}
-->

# Introduction"#,
    );
    root.put("B.md", "# Second\n\nText.\n\n# Third\n\nMore.");
    let sources: Vec<_> = root.scan().entries.into_iter().map(|e| e.source).collect();
    assert_eq!(
        Preview::load(&sources[1], "Today")
            .unwrap()
            .paper
            .page_count(),
        1
    );
    let book = publish::Export::default()
        .book(&sources, "Today", |_| true)
        .unwrap();
    assert_eq!(book.paper.page_count(), 3);
}

#[cfg(target_os = "macos")]
#[test]
fn fine_tuning_recalculates_chapters_with_the_book_setting() {
    let root = Folder::new("Automatic spacing");
    let tail = "På nordsiden av fjorden ligger det gamle naustet helt nede ved sjøen. Når vinden snur, trekker de små båtene inn mot land. Det er her vi møtes med de andre i bygda før soloppgang.";
    let file = root.put("B.md", tail);
    for disabled in [false, true] {
        root.put("A.md",&format!("<!-- linje:document\n{{\"layout\":{{\"disable_fine_tuning\":{disabled}}}}}\n-->\n\n# Introduction"));
        let sources = root
            .scan()
            .entries
            .into_iter()
            .map(|e| e.source)
            .collect::<Vec<_>>();
        let single = Preview::load(&sources[1], "Today").unwrap();
        let book = publish::Export::default()
            .book(&sources, "Today", |_| true)
            .unwrap();
        for (preview, lines) in [(single, 2), (book, if disabled { 3 } else { 2 })] {
            let layout = preview
                .paper
                .inspect_layout(preview.paper.page_count())
                .unwrap();
            assert_eq!(
                layout["elements"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|item| item["kind"] == "text" && item["source_offset"].is_number())
                    .count(),
                lines
            );
        }
        assert_eq!(fs::read_to_string(&file).unwrap(), tail);
    }
}

#[test]
fn local_tracking_survives_individual_and_combined_layout() {
    let root = Folder::new("Chapter spacing");
    root.put("A.md", "# Introduction");
    root.put(
        "B.md",
        "Sample text\n\n<!-- linje:tracking -1% -->\n\nSample text",
    );
    let sources = root
        .scan()
        .entries
        .into_iter()
        .map(|e| e.source)
        .collect::<Vec<_>>();
    let single = Preview::load(&sources[1], "Today").unwrap();
    let combined = publish::Export::default()
        .book(&sources, "Today", |_| true)
        .unwrap();
    for preview in [single, combined] {
        let layout = preview
            .paper
            .inspect_layout(preview.paper.page_count())
            .unwrap();
        let widths = layout["elements"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|item| item["kind"] == "text" && item["source_offset"].is_number())
            .map(|item| item["bounds"]["width"].as_f64().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(widths.len(), 2);
        assert!(widths[1] < widths[0]);
    }
}

#[test]
fn linje_pdf_fields_follow_each_chapter_and_live_control_without_changing_files() {
    let root = Folder::new("Linje Writer metadata ø");
    let first = r#"<!-- linje:document
{"header":{"left":"By {pdf.author} · {pdf.title}"},"footer":{"left":"{pdf.number} Rev {pdf.revision} / {page}"},"pdf_metadata":{"author":"Jo","title":"Old","number":"N1","revision":"A"}}
-->

# One

| Document control | |
| --- | --- |
| Document name | Manual |
| Document number | P42 |
| Revision | B |
"#;
    let second = r#"<!-- linje:document
{"header":{"left":"By {pdf.author} · {pdf.title}"},"footer":{"left":"{pdf.number} Rev {pdf.revision} / {page}"},"pdf_metadata":{"author":"Anne","title":"Plan","number":"N2","revision":"C"}}
-->

# Two"#;
    let a = root.put("A.md", first);
    let b = root.put("B.md", second);
    let sources = root
        .scan()
        .entries
        .into_iter()
        .map(|e| e.source)
        .collect::<Vec<_>>();
    let pdf = Preview::load(&sources[0], "Today")
        .unwrap()
        .paper
        .pdf()
        .unwrap();
    let details = &ark_desktop::pdf::inspect(&pdf).unwrap()["metadata"];
    assert_eq!(details["DocumentNumber"], "P42");
    assert_eq!(details["Revision"], "B");
    assert_eq!(details["Title"], "Manual");
    assert!(native::pdf_page_text(&pdf, 0).contains("P42 Rev B / 1"));
    let book = publish::Export::default()
        .book(&sources, "Today", |_| true)
        .unwrap();
    let bytes = book.paper.pdf().unwrap();
    let meta = &ark_desktop::pdf::inspect(&bytes).unwrap()["metadata"];
    assert!(meta["Revision"].is_null() && meta["DocumentNumber"].is_null());
    for (page, header, footer) in [
        (0, "By Jo · Manual", "P42 Rev B / 1"),
        (1, "By Anne · Plan", "N2 Rev C / 2"),
    ] {
        let text = native::pdf_page_text(&bytes, page);
        assert!(text.contains(header) && text.contains(footer), "{text}");
    }
    assert_eq!(fs::read_to_string(a).unwrap(), first);
    assert_eq!(fs::read_to_string(b).unwrap(), second);
}

#[test]
fn project_defaults_respect_linje_positions_and_the_linked_author_row() {
    let root = Folder::new("Linked PDF fields");
    let path = root.put("Plan.md", r#"<!-- linje:document
{"header":{"center":"By {pdf.author}"},"footer":{"center":"{pdf.organization}"},"pdf_metadata":{"author":"Local"}}
-->

# Work"#);
    let mut p = project::Project::open(&root.0).unwrap();
    p.values.on_pages = true;
    p.values.company = "Nord".into();
    p.values.author = "Sofie".into();
    p.rules.show_control = Some(true);
    p.rules.labels = Some(control::Labels {
        written_by: Some("Written by".into()),
        ..Default::default()
    });
    p.save().unwrap();
    let source = root.first();
    let mut output = Document::from_markdown(&source.read().unwrap());
    source.output(&mut output).unwrap();
    assert!(output.settings.header.right.is_empty());
    assert!(output.settings.footer.left.is_empty());
    assert!(output.text.contains("Written by: | Sofie"));
    assert_eq!(output.settings.pdf_metadata.author, "Sofie");
    apply(
        &source,
        &Changes {
            table: control::Table::Insert,
            ..Default::default()
        },
    )
    .unwrap();
    let saved = Document::from_markdown(&fs::read_to_string(path).unwrap());
    assert_eq!(saved.saved_control().author, "Sofie");
    assert_eq!(saved.settings.pdf_metadata.author, "Local");
}

#[test]
fn single_pdf_and_book_keep_their_own_metadata() {
    let root = Folder::new("PDF fields");
    root.put("A.md", "<!-- linje:document\n{\"pdf_metadata\":{\"author\":\"Chapter writer\",\"revision\":\"A3\"}}\n-->\n\n# Chapter");
    let mut project = project::Project::open(&root.0).unwrap();
    project.values.author = "Book writer".into();
    project.values.company = "Nord".into();
    project.save().unwrap();
    let source = root.first();
    let details = |p: Preview| {
        ark_desktop::pdf::inspect(&p.paper.pdf().unwrap()).unwrap()["metadata"].clone()
    };
    let single = details(Preview::load(&source, "Today").unwrap());
    assert_eq!(single["Author"], "Chapter writer");
    assert_eq!(single["Revision"], "A3");
    let book = details(
        publish::Export::default()
            .book(&[source], "Today", |_| true)
            .unwrap(),
    );
    assert_eq!(book["Author"], "Book writer");
    assert_eq!(book["Organization"], "Nord");
    assert!(book["Revision"].is_null());
}

#[cfg(target_os = "macos")]
#[test]
fn preflight_is_separate_from_source_issues_and_applies_to_one_print_copy() {
    let folder = Folder::new("Preflight");
    folder.put("År.md", "# First");
    let source = folder.first();
    let mut release = Release::start(&folder.0, paper::today(), "2027-02-11", true).unwrap();
    release.profile = ark_desktop::pdf::Profile::PdfX4(
        ark_desktop::pdf::Press::load(std::path::Path::new(
            "/System/Library/ColorSync/Profiles/Generic CMYK Profile.icc",
        ))
        .unwrap(),
    );
    let mut asked = 0;
    for accept in [false, true] {
        let result = release.add(&source, |preview| {
            asked += 1;
            assert!(preview.issues.is_empty());
            assert!(
                preview
                    .preflight
                    .as_ref()
                    .unwrap()
                    .contains("Generic CMYK Profile")
            );
            accept
        });
        assert_eq!(result.is_ok(), accept);
        assert_eq!(release.folder.join("År.pdf").exists(), accept);
    }
    assert_eq!(asked, 2);
}
