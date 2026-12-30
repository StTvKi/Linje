use super::*;

#[test]
fn existing_control_table_and_linje_fields_follow_the_users_numbering() {
    let temp = Folder::new("control");
    let original = r#"<!-- linje:document
{"header":{"left":"Prosedyre","right":"Dok.nr: P-001 · Rev.nr: 1.0"},"footer":{"right":"{page} av {pages}"}}
-->

# Prosedyre

| Dokumentstyring |  |
| --- | --- |
| Dokumentnavn: | Eget navn |
| Dok.nr: | P-001 |
| Rev.nr: | 1.0 |
| Rev.dato: | 17.12.2026 |
| Dokumenteier: | Øystein |
| Godkjent av: | Ingen |
| Område | **Drift** |

| Endringslogg |  |
| --- | --- |
| Rev.nr 1 - 17.12.2026 | Første utgave. |

## Ansvar

Behold dette."#;
    let path = temp.put("Prosedyre ø.md", original);
    let entry = temp.scan().entries.remove(0);
    let p = &entry.fields;
    assert_eq!(
        (&*p.number, &*p.revision, &*p.revision_date, &*p.owner),
        ("P-001", "1.0", "2026-12-17", "Øystein")
    );
    assert_eq!(entry.status(), "Draft");
    let mut header = entry.header;
    header.right = "Dok.nr: {document_number} · Rev.nr: {revision}".into();
    let mut footer = entry.footer;
    footer.left = "{document_number} / {revision}".into();
    let update = Changes {
        header: Some(header),
        footer: Some(footer),
        revision: Some("B.07".into()),
        revision_date: Some("2.1.2027".into()),
        table: control::Table::Insert,
        note: "Rutine | kontroll".into(),
        ..Default::default()
    };
    apply(&entry.source, &update).unwrap();
    let doc = Document::load(path.clone()).unwrap();
    assert_eq!(doc.settings.header.right, "Dok.nr: P-001 · Rev.nr: B.07");
    assert_eq!(doc.settings.footer.right, "{page} av {pages}");
    assert_eq!(doc.settings.footer.left, "P-001 / B.07");
    assert!(doc.text.contains("| Rev.nr: | B.07 |"));
    assert!(doc.text.contains("| Område | **Drift** |"));
    assert!(doc.text.contains("Rev.nr 1 - 17.12.2026 | Første utgave."));
    assert!(
        doc.text
            .contains("Rev.nr B.07 - 01/02/2027 | Rutine \\| kontroll")
    );
    assert_eq!(doc.text.matches("| Dokumentstyring |").count(), 1);
    assert_eq!(doc.text.matches("| Endringslogg |").count(), 1);
    assert!(doc.text.ends_with("Behold dette."));
    assert!(update.propose(&temp.first()).unwrap().is_none());
    let mut edited = doc;
    edited.settings.header.right = "Overstyrt".into();
    edited.save(path.clone()).unwrap();
    apply(
        &temp.first(),
        &Changes {
            revision: Some("C".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let doc = Document::load(path).unwrap();
    assert_eq!(doc.settings.header.right, "Overstyrt");
    assert_eq!(doc.settings.footer.left, "P-001 / C");
    assert!(doc.text.contains("| Rev.nr: | C |"));
}

#[test]
fn inserts_one_portable_table_outside_code_with_original_encoding() {
    let root = Folder::new("control-insert");
    let original = "\u{feff}# Øvelse\r\n\r\n```md\r\n| Dokumentstyring |  |\r\n| --- | --- |\r\n| Dok.nr: | Eksempel |\r\n```\r\n";
    let path = root.put("Øvelse.md", original);
    let update = Changes {
        table: control::Table::Insert,
        number: Some("HR_02".into()),
        revision: Some("001".into()),
        owner: Some("Bjørn | QA".into()),
        review_date: Some("1.4.2028".into()),
        ..Default::default()
    };
    let receipt = apply(&root.first(), &update).unwrap();
    let result = fs::read_to_string(&path).unwrap();
    assert!(result.contains("# Øvelse\r\n\r\n| Document control |"));
    assert!(result.contains("Next review: | 04/01/2028"));
    assert!(result.contains("Dok.nr: | Eksempel"));
    assert!(!result.replace("\r\n", "").contains('\n'));
    let entry = root.scan().entries.remove(0);
    assert_eq!(entry.fields.number, "HR_02");
    assert_eq!(entry.fields.owner, "Bjørn | QA");
    assert_eq!(entry.fields.name, "Øvelse");
    assert!(update.propose(&entry.source).unwrap().is_none());
    receipt.restore().unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), original);
}

#[test]
#[ignore = "exercise a local Linje Writer control document in an isolated directory"]
fn control_document_pdf_sample() {
    let temp = Folder::new("real-sample");
    let input = PathBuf::from(
        std::env::var_os("ARK_CONTROL_SAMPLE").expect("Choose a sample Markdown file"),
    );
    let original = fs::read_to_string(&input).unwrap();
    temp.put("Prosedyre.md", &original);
    let e = temp.scan().entries.remove(0);
    let mut header = e.header;
    header.right = "Dok.nr: {document_number} · Rev.nr: {revision}".into();
    let mut footer = e.footer;
    footer.left = "{document_number} · {revision}".into();
    let changes = Changes {
        header: Some(header),
        footer: Some(footer),
        table: control::Table::Insert,
        ..Default::default()
    };
    // Inserting rows can change the source. Unapproved names are hidden only in output.
    let proposal = changes.propose(&e.source).unwrap().unwrap();
    let proposed = Preview::proposed(&e.source, &changes, &paper::today()).unwrap();
    let receipt = apply(&e.source, &changes).unwrap();
    let source = temp.first();
    assert_eq!(source.read().unwrap(), proposal.text);
    let current = Document::load(source.path.clone()).unwrap();
    let props = library::Properties::read(&current).unwrap();
    assert!(!props.number.is_empty() && !props.revision.is_empty());
    let preview = Preview::load(&source, &paper::today()).unwrap();
    assert!(preview.issues.is_empty(), "{}", preview.problems());
    let bytes = preview.paper.pdf().unwrap();
    let first = native::pdf_page_text(&bytes, 0);
    assert_eq!(preview.paper.page_count(), proposed.paper.page_count());
    let proposed_pdf = proposed.paper.pdf().unwrap();
    for page in 0..preview.paper.page_count() {
        assert_eq!(
            native::pdf_page_text(&bytes, page),
            native::pdf_page_text(&proposed_pdf, page)
        );
    }
    assert!(first.contains(&props.number) && first.contains(&props.revision));
    if let Some(dir) = std::env::var_os("ARK_STUDIO_SAMPLES") {
        fs::create_dir_all(&dir).unwrap();
        fs::write(Path::new(&dir).join("Control.pdf"), bytes).unwrap();
    }
    receipt.restore().unwrap();
    assert_eq!(temp.first().read().unwrap(), original);
}

#[test]
fn quality_approver_source_display_and_restore() {
    for row in [
        "| Godkjent av: | Ingen |\r\n",
        "| Godkjent av: |  |\r\n",
        "",
    ] {
        let d = Folder::new("approval field");
        let original = format!(
            "# Prøve\r\n\r\n| Dokumentstyring |  |\r\n| --- | --- |\r\n| Dok.nr: | P-001 |\r\n| Rev.nr: | 1.0 |\r\n{row}\r\nBehold meg.\r\n"
        );
        let path = d.put("Rutine ø.md", &original);
        let changes = Changes {
            table: control::Table::Insert,
            header: Some(ark_desktop::document::MarginFields {
                left: "{document_number}".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        let receipt = apply(&d.first(), &changes).unwrap();
        let source = d.first();
        let saved = Document::load(path.clone()).unwrap();
        assert_eq!(saved.text.contains("Ingen"), row.contains("Ingen"));
        assert!(saved.text.contains("Behold meg."));
        let output = rendered(&source);
        assert!(!output.contains("Ingen") && output.contains("P-001"));
        let pdf = Preview::load(&source, "Today")
            .unwrap()
            .paper
            .pdf()
            .unwrap();
        let page = native::pdf_page_text(&pdf, 0);
        assert!(!page.contains("Ingen") && page.contains("P-001"));
        receipt.restore().unwrap();
        assert_eq!(fs::read(path).unwrap(), original.as_bytes());
    }
}
#[test]
fn ambiguous_control_and_missing_number_are_safe_to_skip() {
    let temp = Folder::new("ambiguous");
    let path = temp.put("1.md", "# Original\n");
    let changes = Changes {
        header: Some(ark_desktop::document::MarginFields {
            left: "{document_number}".into(),
            ..Default::default()
        }),
        ..Default::default()
    };
    assert!(apply(&temp.first(), &changes).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "# Original\n");
    let duplicate =
        "| Document control |  |\n| --- | --- |\n| Revision: | 2 |\n| Revision: | 3 |\n";
    fs::write(&path, duplicate).unwrap();
    assert_eq!(temp.scan().errors.len(), 1);
    assert_eq!(fs::read_to_string(path).unwrap(), duplicate);
}

#[test]
fn table_labels_survive_custom_language_changes_and_approval() {
    let root = Folder::new("custom labels");
    let path = root.put("Åpen sak.md", "# Åpen sak\n\nIntro");
    let mut p = project::Project::open(&root.0).unwrap();
    let mut labels = control::Labels {
        title: "Fiche | rapport".into(),
        history: "Historikk".into(),
        change: "Endring".into(),
        ..Default::default()
    };
    labels.rows[1] = "Réf. | №".into();
    labels.rows[4] = "Ansvarlig".into();
    p.rules.labels = Some(labels.clone());
    p.save().unwrap();
    let changes = Changes {
        table: control::Table::Insert,
        number: Some("00-b".into()),
        owner: Some("Zoë".into()),
        note: "Første".into(),
        status: Some(Stage::Approved),
        approved_by: Some("Avery".into()),
        approval_date: Some("2026-12-01".into()),
        ..Default::default()
    };
    apply(&root.first(), &changes).unwrap();
    let doc = Document::load(path.clone()).unwrap();
    assert!(doc.text.contains(r"Réf. \| №: | 00-b"));
    assert!(doc.text.contains("| Endring | Første |"));
    let e = root.scan().entries.remove(0);
    assert_eq!(e.status(), "Approved");
    assert_eq!(e.fields.number, "00-b");
    assert!(
        Changes {
            find: "Fiche".into(),
            replacement: "Unrelated".into(),
            ..Default::default()
        }
        .propose(&e.source)
        .is_err()
    );
    assert!(changes.propose(&e.source).unwrap().is_none());
    labels.title = "出版物".into();
    labels.rows[4] = "Équipe".into();
    labels.history = "Notes".into();
    let relabel = Changes {
        table: control::Table::Insert,
        labels: Some(labels.clone()),
        note: "Deux".into(),
        ..Default::default()
    };
    apply(&e.source, &relabel).unwrap();
    let doc = Document::load(path.clone()).unwrap();
    assert!(doc.text.contains("| Équipe: | Zoë |"));
    assert!(doc.text.contains("| 出版物 |") && doc.text.contains("| Notes |"));
    assert!(doc.text.contains("Første") && doc.text.contains("Deux"));
    assert!(!doc.text.contains("Historikk"));
    apply(
        &root.first(),
        &Changes {
            owner: Some("Anna".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        Document::load(path.clone())
            .unwrap()
            .text
            .contains("| Équipe: | Anna |")
    );
    labels.rows[1] = " Équipe: ".into();
    assert!(labels.validate().is_err());
    apply(
        &root.first(),
        &Changes {
            table: control::Table::Insert,
            project_labels: true,
            ..Default::default()
        },
    )
    .unwrap();
    let doc = Document::load(path).unwrap();
    assert!(doc.text.contains("| Ansvarlig: | Anna |"));
    assert_eq!(doc.text.matches("Første").count(), 1);
}

#[test]
fn choose_rows_without_losing_hidden_values_or_history() {
    let root = Folder::new("visible rows");
    let path=root.put("Note ø.md","# Note\n\n| Document control |  |\n| --- | --- |\n| Document name: | Field notes |\n| Document number: | A-02 |\n| Revision: | 1.0 |\n| Document owner: | Zoë |\n| Site | London |\n\n| Change log |  |\n| --- | --- |\n| 1.0 | First |");
    let mut labels = control::Labels {
        title: "Dokumentstyring".into(),
        history: "Endringslogg".into(),
        visible: Some([true, false, true, false, false, false, false, false, false]),
        hide_empty: true,
        ..Default::default()
    };
    labels.rows[0] = "Dokumentnavn".into();
    let mut p = project::Project::open(&root.0).unwrap();
    p.rules.labels = Some(labels.clone());
    p.save().unwrap();
    apply(&root.first(), &Changes::default()).unwrap();
    let e = root.scan().entries.remove(0);
    assert!(e.has_different_labels());
    assert!(Changes::default().propose(&e.source).unwrap().is_none());
    let relabel = Changes {
        project_labels: true,
        ..Default::default()
    };
    apply(&e.source, &relabel).unwrap();
    let e = root.scan().entries.remove(0);
    assert!(!e.has_different_labels());
    let doc = Document::load(path.clone()).unwrap();
    assert!(
        doc.text.contains("| Dokumentstyring |")
            && doc.text.contains("| Dokumentnavn: | Field notes |")
    );
    assert!(doc.text.contains("| Revision: | 1.0 |") && doc.text.contains("| Endringslogg |"));
    assert!(doc.text.contains("| Site | London |") && doc.text.contains("| 1.0 | First |"));
    assert!(!doc.text.contains("A-02") && !doc.text.contains("Zoë"));
    assert_eq!(e.fields.owner, "Zoë");
    assert_eq!(e.fields.number, "A-02");
    assert!(relabel.propose(&e.source).unwrap().is_none());
    apply(
        &e.source,
        &Changes {
            owner: Some("Jürgen".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        !Document::load(path.clone())
            .unwrap()
            .text
            .contains("Jürgen")
    );
    labels.visible = Some([true; 9]);
    let all = Changes {
        labels: Some(labels),
        table: control::Table::Insert,
        ..Default::default()
    };
    apply(&root.first(), &all).unwrap();
    let doc = Document::load(path.clone()).unwrap();
    assert!(
        doc.text
            .contains("| Document number: | A-02 |\n| Revision: | 1.0 |")
    );
    assert!(doc.text.contains("| Document owner: | Jürgen |"));
    assert!(!doc.text.contains("Approved by:"));
    assert!(all.propose(&root.first()).unwrap().is_none());
    apply(
        &root.first(),
        &Changes {
            owner: Some(String::new()),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        !Document::load(path)
            .unwrap()
            .text
            .contains("Document owner:")
    );
}

#[test]
fn table_settings_review_back_and_confirm_from_the_dialog() {
    let root = Folder::new("table buttons");
    let path = root.put("Short.md", "# Short");
    let ctx = Context::default();
    let mut app = Studio::new(&ctx, Some("unused.png".into()), VecDeque::new());
    app.root = Some(root.0.clone());
    app.library = root.scan();
    app.filter();
    let mut editor = panels::ProjectEditor::new(
        project::Project::open(&root.0).unwrap(),
        options::ProjectTab::Labels,
    );
    editor.data.values.name = "  Book  ".into();
    app.panel = Some(Panel::Project(Box::new(editor)));
    let frame = |app: &mut Studio, events| {
        ark_desktop::desktop::test_frame(
            &ctx,
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(760., 690.),
                )),
                events,
                ..Default::default()
            },
            |root| app.frame(root),
        )
    };
    let wait_for_jobs = |app: &mut Studio| {
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.job.is_some() {
            frame(app, vec![]);
            std::thread::sleep(Duration::from_millis(4));
            assert!(Instant::now() < deadline);
        }
    };
    let click = |app: &mut Studio, label: &str| {
        wait_for_jobs(app);
        for _ in 0..3 {
            frame(app, vec![]);
        }
        let out = frame(app, vec![]);
        let pos = out
            .shapes
            .iter()
            .filter_map(|shape| {
                let egui::Shape::Text(t) = &shape.shape else {
                    return None;
                };
                let rect = egui::Rect::from_min_size(t.pos, t.galley.size());
                (t.galley.text() == label && shape.clip_rect.contains_rect(rect))
                    .then_some(rect.center())
            })
            .min_by(|a, b| a.x.total_cmp(&b.x))
            .unwrap_or_else(|| panic!("Missing button {label}"));
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(app, vec![egui::Event::PointerMoved(pos), button(true)]);
        frame(app, vec![button(false)]);
    };
    click(&mut app, "Document owner");
    let Some(Panel::Project(editor)) = &app.panel else {
        panic!()
    };
    assert_eq!(
        editor.data.rules.labels.as_ref().unwrap().status.as_deref(),
        Some("Status")
    );
    click(&mut app, "Status");
    click(&mut app, "Terminology");
    click(&mut app, "Find term");
    let field = ctx.memory(|m| m.focused()).unwrap();
    let reason = "Enter a term and a different preferred term.";
    let y = |out: &egui::FullOutput, label: &str| {
        out.shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == label => Some(t.pos.y),
                _ => None,
            })
            .min_by(f32::total_cmp)
    };
    let before = frame(&mut app, vec![]);
    let first_row = y(&before, "Preferred term").unwrap();
    let footer = y(&before, "Save Project").unwrap();
    for part in ["Un", "finished"] {
        frame(&mut app, vec![egui::Event::Text(part.into())]);
        let typing = frame(&mut app, vec![]);
        assert_eq!(ctx.memory(|m| m.focused()), Some(field));
        assert_eq!(y(&typing, "Preferred term"), Some(first_row));
        assert!(y(&typing, reason).is_none());
        assert!(y(&typing, "Fix · Terminology · Row 1").is_none());
        assert!((y(&typing, "Editing…").unwrap() - footer).abs() < 6.);
    }
    click(&mut app, "General");
    let invalid = frame(&mut app, vec![]);
    assert!((y(&invalid, reason).unwrap() - footer).abs() < 6.);
    assert_eq!(y(&invalid, "Save Project"), Some(footer));
    click(&mut app, "Save Project");
    assert!(!root.0.join(project::FILE).exists());
    click(&mut app, "Fix · Terminology · Row 1");
    let Some(Panel::Project(editor)) = &app.panel else {
        panic!()
    };
    assert!(editor.tab == options::ProjectTab::Terms);
    assert_eq!(editor.data.rules.terms[0][0], "Unfinished");
    click(&mut app, "Remove");
    click(&mut app, "Save Project");
    click(&mut app, "Add missing control tables · 1");
    click(&mut app, "Review Changes");
    click(&mut app, "Back");
    assert_eq!(fs::read_to_string(&path).unwrap(), "# Short");
    assert!(!root.0.join(project::FILE).exists());
    click(&mut app, "Review Changes");
    click(&mut app, "Save Project & Update Files · 1");
    click(&mut app, "Done");
    wait_for_jobs(&mut app);
    let doc = Document::load(path.clone()).unwrap();
    assert!(doc.text.contains("| Document control |"));
    assert!(!doc.text.contains("Document owner:"));
    assert_eq!(doc.settings.header.left, "Book");
    apply(
        &root.first(),
        &Changes {
            status: Some(Stage::Approved),
            approved_by: Some("Avery".into()),
            approval_date: Some("2026-12-01".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let mut project = project::Project::open(&root.0).unwrap();
    project.rules.labels.as_mut().unwrap().title = "Dokumentstyring".into();
    project.save().unwrap();
    app.library = root.scan();
    app.filter();
    app.action(&ctx, native::STUDIO_UPDATE);
    click(&mut app, "Review project updates");
    app.desk.properties = Some(false);
    click(&mut app, "Review with Project Labels");
    click(&mut app, "Update Files · 1");
    click(&mut app, "Done");
    wait_for_jobs(&mut app);
    assert!(
        Document::load(path.clone())
            .unwrap()
            .text
            .contains("| Dokumentstyring |")
    );
    assert_eq!(app.selected().unwrap().status(), "Needs approval");
    let before = fs::read_to_string(&path).unwrap();
    click(&mut app, "Review & Approve");
    click(&mut app, "Cancel");
    assert_eq!(fs::read_to_string(&path).unwrap(), before);
    click(&mut app, "Review & Approve");
    click(&mut app, "Approver’s name (required)");
    frame(&mut app, vec![egui::Event::Text("Avery".into())]);
    click(&mut app, "Review Pages");
    wait_for_jobs(&mut app);
    assert!(matches!(
        app.panel,
        Some(Panel::Review {
            preview: Some(_),
            ..
        })
    ));
    click(&mut app, "Approve · 1");
    click(&mut app, "Done");
    wait_for_jobs(&mut app);
    assert_eq!(app.selected().unwrap().status(), "Approved");
    assert_eq!(root.scan().entries[0].status(), "Approved");
    let renewed = Document::load(path.clone()).unwrap();
    assert_eq!(
        library::Properties::read(&renewed).unwrap().approval_date,
        native::local_date()
    );
    assert!(renewed.text.contains("| Approval date: |"));
    assert!(renewed.text.contains("| Dokumentstyring |"));

    let mut project = project::Project::open(&root.0).unwrap();
    project.rules.labels.as_mut().unwrap().title = "Updated labels".into();
    project.save().unwrap();
    app.library = root.scan();
    app.filter();
    app.action(&ctx, native::STUDIO_UPDATE);
    click(&mut app, "Review project updates");
    app.desk.properties = Some(false);
    click(&mut app, "Review with Project Labels");
    click(&mut app, "Renew approval for the changed file");
    click(&mut app, "Approver’s name (required)");
    frame(&mut app, vec![egui::Event::Text("Lee".into())]);
    click(&mut app, "Update & Approve · 1");
    click(&mut app, "Done");
    wait_for_jobs(&mut app);
    assert_eq!(app.selected().unwrap().status(), "Approved");
    assert!(
        Document::load(path)
            .unwrap()
            .text
            .contains("| Updated labels |")
    );
}

#[test]
fn default_status_row_does_not_take_over_existing_markdown() {
    let root = Folder::new("status label");
    let path = root.put(
        "A.md",
        "# A\n\n| Document control |  |\n| --- | --- |\n| Status: | Approved |\n",
    );
    assert_eq!(root.scan().entries[0].fields.status, Stage::Draft);
    let original = fs::read(&path).unwrap();
    let mut c = Changes {
        table: control::Table::Insert,
        labels: Some(control::Labels {
            status: Some("Status".into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    assert!(apply(&root.first(), &c).is_err());
    assert_eq!(fs::read(&path).unwrap(), original);
    c.labels.as_mut().unwrap().status = Some("Stage".into());
    apply(&root.first(), &c).unwrap();
    c.labels.as_mut().unwrap().status = None;
    apply(&root.first(), &c).unwrap();
    let saved = Document::load(path).unwrap();
    assert!(!saved.text.contains("Stage:"));
    assert!(saved.text.contains("| Status: | Approved |"));
    assert_eq!(root.scan().entries[0].fields.status, Stage::Draft);
}

#[test]
fn imported_history_preserves_original_markdown_and_current_revision() {
    let root = Folder::new("older log");
    let original = "# Manual\r\n\r\n| Change log |  |\r\n| :--- | --- |\r\n| V3 | **Kept** |\r\n\r\nBody.\r\n\r\n| Document control |  |\r\n| --- | --- |\r\n| Revision: | D4 |\r\n| Revision date: | 2026-09-08 |";
    let path = root.put("Å manual.md", original);
    let mut edit = Changes {
        note: "Today\nwith a long description".into(),
        ..Default::default()
    };
    change_log::paste(
        &mut edit.history,
        "A.01\t31.12.2023\tFirst | draft\r\nB\t1.2.2024\tReviewed\r\nB\t1.2.2024\tReviewed\r\n",
    )
    .unwrap();
    let source = root.first();
    let proposed = edit.propose(&source).unwrap().unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    assert!(proposed.text.contains("| :--- | --- |\r\n| Revision A.01 - 12/31/2023 | First \\| draft |\r\n| Revision B - 02/01/2024 | Reviewed |\r\n| V3 | **Kept** |\r\n| Revision D4 - 09/08/2026 | Today with a long description |\r\n\r\nBody."), "{}", proposed.text);
    let receipt = apply(&source, &edit).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), proposed.text);
    let entry = root.scan().entries.remove(0);
    assert_eq!(entry.fields.revision, "D4");
    assert_eq!(entry.fields.revision_date, "2026-09-08");
    assert!(edit.propose(&entry.source).unwrap().is_none());
    receipt.restore().unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), original);
}

#[test]
fn standalone_history_reviews_many_rows_without_a_control_table() {
    let root = Folder::new("log only");
    root.put("A.md", "# A\n\nBody");
    root.put("B.md", "Body");
    let mut edit = Changes::default();
    change_log::paste(&mut edit.history, "One\n\nTwo\n").unwrap();
    change_log::paste(&mut edit.history, "v3\tThird").unwrap();
    let text = (4..=103)
        .map(|i| format!("V{i}\t\tEntry {i}\n"))
        .collect::<String>();
    change_log::paste(&mut edit.history, &text).unwrap();
    assert_eq!(edit.history.len(), 103);
    for entry in root.scan().entries {
        let receipt = apply(&entry.source, &edit).unwrap();
        let text = receipt.source.read().unwrap();
        assert!(text.contains("| Change log |  |\n| --- | --- |\n| Change | One |\n| Change | Two |\n| Revision v3 | Third |"));
        assert!(text.contains("| Revision V103 | Entry 103 |\n\nBody"));
        assert!(!text.contains("Document control"));
        assert!(edit.propose(&receipt.source).unwrap().is_none());
    }
}

#[test]
fn log_paste_rejects_excess_columns_and_keeps_incomplete_edits() {
    let mut changes = Changes::default();
    let mut legacy = serde_json::to_value(&changes).unwrap();
    legacy.as_object_mut().unwrap().remove("history");
    assert!(serde_json::from_value::<Changes>(legacy).unwrap() == changes);
    change_log::paste(&mut changes.history, "A\t\tText\nB\t30.2.2024\tReview").unwrap();
    assert!(
        changes
            .validate()
            .unwrap_err()
            .to_string()
            .contains("row 2")
    );
    changes.history[1].date = "29.2.2024".into();
    changes.validate().unwrap();
    let before = changes.clone();
    for text in ["\n", "A\tB\tC\tD", "V1\t\"unfinished"] {
        assert!(change_log::paste(&mut changes.history, text).is_err());
        assert!(before == changes);
    }
    change_log::paste(&mut changes.history, "v3\t\t\"Line 1\nLine 2 & <br>\"").unwrap();
    assert_eq!(changes.history[2].description, "Line 1\nLine 2 & <br>");
    changes.history[0].description.clear();
    assert!(
        changes
            .validate()
            .unwrap_err()
            .to_string()
            .contains("row 1")
    );
}

#[test]
fn new_standalone_log_uses_project_labels_without_renaming_existing_logs() {
    let root = Folder::new("history labels");
    root.put("A.md", "# Manual");
    root.put(
        "B.md",
        "# Other\n\n| Change log |  |\n| --- | --- |\n| Old | Original |",
    );
    let mut project = project::Project::open(&root.0).unwrap();
    project.rules.labels = Some(control::Labels {
        history: "Historikk".into(),
        change: "Endring".into(),
        ..Default::default()
    });
    project.save().unwrap();
    let mut changes = Changes::default();
    change_log::paste(&mut changes.history, "First").unwrap();
    for entry in root.scan().entries {
        apply(&entry.source, &changes).unwrap();
    }
    let entries = root.scan().entries;
    for entry in &entries {
        assert!(changes.propose(&entry.source).unwrap().is_none());
    }
    let a = Document::load(entries[0].source.path.clone()).unwrap();
    assert!(
        a.text
            .contains("| Historikk |  |\n| --- | --- |\n| Endring | First |")
    );
    let b = Document::load(entries[1].source.path.clone()).unwrap();
    assert!(
        b.text
            .contains("| Change log |  |\n| --- | --- |\n| Change | First |\n| Old | Original |")
    );
}

#[test]
fn new_tables_include_status_and_legacy_row_choices_round_trip() {
    let root = Folder::new("Visible rows");
    let path = root.put("Plan.md", "# Plan");
    apply(
        &root.first(),
        &Changes {
            table: control::Table::Insert,
            ..Default::default()
        },
    )
    .unwrap();
    let doc = Document::load(path).unwrap();
    assert!(doc.text.contains("| Status: | Draft |"), "{}", doc.text);
    let legacy: control::Labels = serde_json::from_str(
        r#"{"hide_empty":true,"visible":[false,true,false,false,false,false,false,false,false]}"#,
    )
    .unwrap();
    assert!(legacy.status.is_none() && legacy.hide_empty);
    let restored: control::Labels =
        serde_json::from_value(serde_json::to_value(&legacy).unwrap()).unwrap();
    assert!(legacy == restored);
}

fn rendered(source: &Source) -> String {
    let mut doc = Document::from_markdown(&source.read().unwrap());
    source.output(&mut doc).unwrap();
    doc.text
}

#[test]
fn project_visibility_and_document_overrides_survive_batch_writes_and_reopening() {
    use control::Table::*;
    let root = Folder::new("Table visibility");
    let original = "# Åpen sak\r\n\r\nIntro.\r\n";
    for name in ["Én.md", "To.md", "Tre.md"] {
        root.put(name, original);
    }
    let mut project = project::Project::open(&root.0).unwrap();
    project.rules.show_control = Some(true);
    project.rules.show_log = Some(true);
    let mut labels = control::Labels {
        title: "Dokumentkontroll".into(),
        history: "Endringslogg".into(),
        ..Default::default()
    };
    labels.rows[2] = "Revisjon".into();
    labels.rows[3] = "Revisjonsdato".into();
    project.rules.labels = Some(labels);
    project.save().unwrap();
    let files = root.scan();
    for entry in &files.entries {
        assert_eq!(entry.source.read().unwrap(), original);
        let preview = rendered(&entry.source);
        assert!(
            preview.starts_with("# Åpen sak\n\n| Dokumentkontroll |"),
            "{preview}"
        );
        assert!(
            preview.contains("| Endringslogg |  |\n| --- | --- |\n\nIntro."),
            "{preview}"
        );
        let saved = apply(&entry.source, &Changes::default()).unwrap();
        assert_eq!(rendered(&saved.source), preview);
        assert!(Changes::default().propose(&saved.source).unwrap().is_none());
    }
    let batch = Changes {
        table: Off,
        log: Insert,
        revision: Some("1.0".into()),
        revision_date: Some("2026-12-18".into()),
        note: "Første utgave".into(),
        ..Default::default()
    };
    for e in &root.scan().entries[..2] {
        apply(&e.source, &batch).unwrap();
    }
    project.rules.show_log = Some(false);
    project.save().unwrap();
    let files = root.scan();
    for e in &files.entries[..2] {
        let body = rendered(&e.source);
        assert!(!body.contains("Dokumentkontroll"));
        assert!(body.contains("Revisjon 1.0 - 12/18/2026 | Første utgave"));
        assert_eq!(e.fields.show_control, Some(false));
        assert_eq!(e.fields.show_log, Some(true));
    }
    let last = &files.entries[2];
    assert!(rendered(&last.source).contains("Dokumentkontroll"));
    assert!(!rendered(&last.source).contains("Endringslogg"));
    assert!(last.fields.show_control.is_none() && last.fields.show_log.is_none());
    let first = &files.entries[0];
    let follow = Changes {
        table: Project,
        log: Project,
        ..Default::default()
    };
    let receipt = apply(&first.source, &follow).unwrap();
    let body = rendered(&receipt.source);
    assert!(body.contains("Revisjonsdato: | 12/18/2026"), "{body}");
    assert!(!body.contains("Endringslogg"));
    project.rules.show_log = Some(true);
    project.save().unwrap();
    let first = root.first();
    assert!(rendered(&first).contains("Første utgave"));
    apply(&first, &Changes::default()).unwrap();
    let reopened = root.first();
    assert!(rendered(&reopened).contains("Revisjon 1.0 - 12/18/2026 | Første utgave"));
    assert!(!reopened.read().unwrap().replace("\r\n", "").contains('\n'));
}

#[test]
fn edit_saved_rows_without_appending_or_replacing_other_markdown() {
    let root = Folder::new("Edit existing log");
    let path = root.put("Å.md", "# Før\n\n| Document control |  |\n| --- | --- |\n| Revision date: | 2026-12-18 |\n| Extra | **Keep** |\n\n| Change log |  |\n| :--- | --- |\n| Revision 1 - 2026-12-18 | First |\n| Entry | Remove |\n| Custom | **Keep** |\n\nAfter");
    let entry = root.scan().entries.remove(0);
    assert_eq!(rendered(&entry.source).matches("2026-12-18").count(), 2);
    let rows = entry.fields.log_rows.as_ref().unwrap();
    let mut changes = Changes::default();
    let mut row = control::log_entry(&rows[1], None);
    assert_eq!(row.revision, "1");
    assert_eq!(row.date, "2026-12-18");
    row.description = "Edited | Æ".into();
    row.date = "1/1/2027".into();
    changes.log_edits.insert(
        0,
        change_log::Edit {
            original: rows[1].clone(),
            row: Some(row),
        },
    );
    changes.log_edits.insert(
        1,
        change_log::Edit {
            original: rows[2].clone(),
            row: None,
        },
    );
    let receipt = apply(&entry.source, &changes).unwrap();
    let doc = Document::load(path.clone()).unwrap();
    assert!(
        doc.text
            .contains("| Revision 1 - 01/01/2027 | Edited \\| Æ |\n| Custom | **Keep** |\n\nAfter")
    );
    assert!(!doc.text.contains("Remove") && !doc.text.contains("First"));
    assert!(changes.propose(&receipt.source).is_err());
    let hidden = apply(
        &receipt.source,
        &Changes {
            table: control::Table::Off,
            log: control::Table::Off,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(rendered(&hidden.source), "# Før\n\nAfter");
    apply(
        &hidden.source,
        &Changes {
            table: control::Table::Insert,
            log: control::Table::Insert,
            ..Default::default()
        },
    )
    .unwrap();
    let body = Document::load(path).unwrap().text;
    assert!(body.contains("| Extra | **Keep** |"));
    assert!(body.contains("| Custom | **Keep** |"));
    assert!(body.contains("Edited \\| Æ"));
}

#[test]
fn standalone_log_can_be_inserted_empty_and_relabelled_independently() {
    let root = Folder::new("Standalone log");
    root.put("Log.md", "# Title");
    let insert = Changes {
        log: control::Table::Insert,
        ..Default::default()
    };
    let receipt = apply(&root.first(), &insert).unwrap();
    assert!(rendered(&receipt.source).contains("| Change log |"));
    assert!(insert.propose(&receipt.source).unwrap().is_none());
    let mut p = project::Project::open(&root.0).unwrap();
    p.rules.labels = Some(control::Labels {
        history: "Endringer".into(),
        ..Default::default()
    });
    p.save().unwrap();
    assert!(root.scan().entries[0].has_different_labels());
    let receipt = apply(
        &root.first(),
        &Changes {
            project_labels: true,
            ..Default::default()
        },
    )
    .unwrap();
    let body = rendered(&receipt.source);
    assert!(body.contains("| Endringer |") && !body.contains("Document control"));
}

#[test]
fn table_dates_match_in_preview_pdf_and_markdown_with_custom_headings() {
    let root = Folder::new("Dates");
    root.put("Dokument ø.md", "# Dokument 01\n\nNotater");
    let mut labels = control::Labels {
        title: "Dokumentkontroll".into(),
        history: "Endringslogg".into(),
        ..Default::default()
    };
    labels.rows[2] = "Revisjon".into();
    labels.rows[3] = "Revisjonsdato".into();
    let changes = Changes {
        table: control::Table::Insert,
        labels: Some(labels),
        revision: Some("1.0".into()),
        revision_date: Some("2026-12-18".into()),
        valid_from: Some("18.12.2026".into()),
        history: vec![change_log::Entry {
            revision: "1.0".into(),
            date: "18/12/2026".into(),
            description: "Første utgave".into(),
        }],
        ..Default::default()
    };
    let source = root.first();
    let preview = Preview::proposed(&source, &changes, "Today").unwrap();
    let bytes = preview.paper.pdf().unwrap();
    let page = native::pdf_page_text(&bytes, 0);
    assert_eq!(page.matches("12/18/2026").count(), 3, "{page}");
    assert!(!page.contains("2026-12-18"));
    if let Some(dir) = std::env::var_os("ARK_STUDIO_SAMPLES") {
        fs::create_dir_all(&dir).unwrap();
        fs::write(Path::new(&dir).join("Dokument 01.pdf"), bytes).unwrap();
    }
    let r = apply(&source, &changes).unwrap();
    let doc = Document::load(r.source.path.clone()).unwrap();
    assert_eq!(doc.text.matches("12/18/2026").count(), 3);
    assert_eq!(doc.text, rendered(&r.source));
    assert!(changes.propose(&r.source).unwrap().is_none());
    let settings = library::Properties::read(&doc).unwrap();
    assert_eq!(settings.revision_date, "2026-12-18");
    assert_eq!(
        library::date(&library::today()).unwrap(),
        native::local_date()
    );
}

#[test]
fn project_log_visibility_needs_review_and_preserves_hidden_edits() {
    let root = Folder::new("Inherited history");
    root.put(
        "Guide.md",
        "# Guide\n\n| Change log |  |\n| --- | --- |\n| Change | One |",
    );
    let mut p = project::Project::open(&root.0).unwrap();
    p.rules.show_log = Some(true);
    p.save().unwrap();
    let approve = Changes {
        status: Some(Stage::Approved),
        approved_by: Some("Robin".into()),
        approval_date: Some("2026-12-18".into()),
        ..Default::default()
    };
    apply(&root.first(), &approve).unwrap();
    assert!(!root.scan().entries[0].changed);
    p.rules.show_log = Some(false);
    p.save().unwrap();
    let e = root.scan().entries.remove(0);
    assert!(e.changed);
    assert!(!rendered(&e.source).contains("Change log"));
    assert!(e.source.read().unwrap().contains("| Change log |"));
    apply(&e.source, &approve).unwrap();
    let e = root.scan().entries.remove(0);
    assert!(!e.changed && !e.fields.log_visible());
    let mut c = Changes::default();
    let original = e.fields.log_rows.as_ref().unwrap()[1].clone();
    c.log_edits.insert(
        0,
        change_log::Edit {
            original,
            row: Some(change_log::Entry {
                description: "Corrected".into(),
                ..Default::default()
            }),
        },
    );
    let edited = apply(&e.source, &c).unwrap();
    assert!(!rendered(&edited.source).contains("Corrected"));
    p.rules.show_log = Some(true);
    p.save().unwrap();
    assert!(rendered(&root.first()).contains("| Change | Corrected |"));
    assert!(root.scan().entries[0].changed);
}

#[test]
fn shared_log_heading_preserves_other_label_overrides() {
    let root = Folder::new("Names");
    for title in ["Å", "Ø"] {
        root.put(&format!("{title}.md"), "# Test");
    }
    let original = root.scan();
    for (e, title) in original.entries.iter().zip(["Å", "Ø"]) {
        apply(
            &e.source,
            &Changes {
                table: control::Table::Insert,
                log: control::Table::Insert,
                labels: Some(control::Labels {
                    title: title.into(),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
        .unwrap();
    }
    let shared = Changes {
        labels: Some(control::Labels {
            history: "Historikk".into(),
            ..Default::default()
        }),
        label_base: Some(Box::default()),
        ..Default::default()
    };
    for (e, title) in root.scan().entries.iter().zip(["Å", "Ø"]) {
        let r = apply(&e.source, &shared).unwrap();
        let body = rendered(&r.source);
        assert!(body.contains(&format!("| {title} |")) && body.contains("| Historikk |"));
    }
}

#[test]
fn log_dialog_edits_saved_entries_and_does_not_append_them_again() {
    let root = Folder::new("Saved dialog");
    root.put(
        "Øvelse.md",
        "# Title\n\n| Change log |  |\n| --- | --- |\n| Revision 1 - 2026-12-18 | Original |",
    );
    let file = root.scan().entries.remove(0);
    let ctx = Context::default();
    let mut changes = Changes::default();
    let frame = |changes: &mut Changes, events| {
        ark_desktop::desktop::test_frame(
            &ctx,
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(440., 690.),
                )),
                events,
                ..Default::default()
            },
            |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    change_log::show(ui, changes, &[&file]);
                });
            },
        )
    };
    let click = |changes: &mut Changes, label: &str| {
        let result = frame(changes, vec![]);
        let pos = result
            .shapes
            .iter()
            .find_map(|s| {
                let egui::Shape::Text(t) = &s.shape else {
                    return None;
                };
                (t.galley.text() == label).then(|| t.pos + t.galley.size() * 0.5)
            })
            .unwrap_or_else(|| panic!("Missing {label}"));
        for pressed in [true, false] {
            frame(
                changes,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
    };
    let initial = frame(&mut changes, vec![]);
    let left = |label: &str| {
        initial
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == label => Some(t.pos.x),
                _ => None,
            })
            .unwrap_or_else(|| panic!("Missing {label}"))
    };
    for (header, value) in [
        ("Revision", "1"),
        ("Date", "2026-12-18"),
        ("Description", "Original"),
    ] {
        assert!(
            (left(header) - left(value)).abs() < 8.,
            "{header} column does not line up, header {} value {}",
            left(header),
            left(value)
        );
    }
    assert!(changes == Changes::default());
    // Overwrite both suggestions, then append and prepend in the same view.
    click(&mut changes, "New revision");
    assert_eq!(changes.revision.as_deref(), Some("2"));
    assert_eq!(changes.revision_date, Some(library::today()));
    assert!(changes.validate().is_err());
    frame(&mut changes, vec![]);
    frame(&mut changes, vec![egui::Event::Text("Second".into())]);
    assert_eq!(changes.note, "Second");
    click(&mut changes, "2");
    let replace = |changes: &mut Changes, text: &str| {
        frame(
            changes,
            vec![
                egui::Event::Key {
                    key: Key::A,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::COMMAND,
                },
                egui::Event::Paste(text.into()),
            ],
        );
    };
    replace(&mut changes, "1");
    assert!(changes.propose(&file.source).is_err());
    assert!(changes.batch.validate(&[&file], &changes).is_err());
    replace(&mut changes, "R.009");
    click(&mut changes, &library::today());
    replace(&mut changes, "2026-12-20");
    click(&mut changes, "New revision");
    assert_eq!(changes.revision.as_deref(), Some("R.010"));
    frame(&mut changes, vec![]);
    frame(&mut changes, vec![egui::Event::Text("Third".into())]);
    frame(
        &mut changes,
        vec![egui::Event::Paste("0\t2026-10-01\tFirst draft".into())],
    );
    let draft: Changes = serde_json::from_str(&serde_json::to_string(&changes).unwrap()).unwrap();
    assert!(draft == changes);
    let proposal = draft.propose(&file.source).unwrap().unwrap();
    let doc = Document::from_markdown(&proposal.text);
    let fields = library::Properties::read(&doc).unwrap();
    assert_eq!(fields.revision, "R.010");
    assert_eq!(
        fields.revision_date,
        library::date(&library::today()).unwrap()
    );
    let rows = fields.log_rows.unwrap();
    assert_eq!(
        rows[1..].iter().map(|r| r[1].as_str()).collect::<Vec<_>>(),
        ["First draft", "Original", "Second", "Third"]
    );
    let second = control::log_entry(&rows[3], None);
    assert_eq!(second.revision, "R.009");
    assert_eq!(library::date(&second.date).as_deref(), Some("2026-12-20"));
    changes = Changes::default();
    click(&mut changes, "Original");
    frame(&mut changes, vec![egui::Event::Text("ø".into())]);
    let copy: Changes = serde_json::from_str(&serde_json::to_string(&changes).unwrap()).unwrap();
    assert!(copy == changes && copy.log_edits.len() == 1);
    let doc = Document::from_markdown(&copy.propose(&file.source).unwrap().unwrap().text);
    assert_eq!(doc.text.matches("Revision 1").count(), 1);
    assert!(doc.text.contains('ø'));
    click(&mut changes, "Remove");
    assert!(changes.log_edits[&0].row.is_none());
    let result = frame(&mut changes, vec![]);
    assert!(
        !result
            .shapes
            .iter()
            .any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text()=="Undo"))
    );
    assert!(
        !changes
            .propose(&file.source)
            .unwrap()
            .unwrap()
            .text
            .contains("| Original |")
    );
}

#[test]
fn duplicate_log_numbers_are_checked_across_edited_and_pasted_rows() {
    let root = Folder::new("Log duplicates");
    let original = "# Notes\n\n| Change log |  |\n| --- | --- |\n| Revision R1 | Original |\n| Revision R2 | Second |";
    let path = root.put("Årsplan.md", original);
    let file = root.scan().entries.remove(0);
    let rows = file.fields.log_rows.as_ref().unwrap();
    let mut c = Changes::default();
    let edit = |i: usize, number: &str| change_log::Edit {
        original: rows[i + 1].clone(),
        row: Some(change_log::Entry {
            revision: number.into(),
            description: rows[i + 1][1].clone(),
            ..Default::default()
        }),
    };
    let invalid = |c: &Changes| {
        assert!(c.batch.validate(&[&file], c).is_err());
        assert!(c.propose(&file.source).is_err());
    };
    c.log_edits.insert(0, edit(0, " r2 "));
    invalid(&c);
    c.log_edits.insert(1, edit(1, "R1"));
    assert!(c.propose(&file.source).unwrap().is_some());
    change_log::paste(&mut c.history, "R2\tEarlier").unwrap();
    invalid(&c);
    c.history[0].revision = "H".into();
    change_log::paste(&mut c.history, "H\tOther").unwrap();
    invalid(&c);
    c.history.pop();
    c.log_edits.get_mut(&0).unwrap().row = None;
    c.history[0].revision = "R2".into();
    c.batch.validate(&[&file], &c).unwrap();
    assert!(c.propose(&file.source).unwrap().is_some());
    assert_eq!(fs::read_to_string(path).unwrap(), original);
}

#[test]
fn new_document_starts_with_inherited_tables() {
    let root = Folder::new("Create");
    let mut p = project::Project::open(&root.0).unwrap();
    p.rules.show_control = Some(true);
    p.rules.show_log = Some(true);
    p.save().unwrap();
    let path = root.0.join("Nytt dokument.md");
    library::create_markdown(&path, Some(&p)).unwrap();
    let file = root.scan().entries.remove(0);
    assert_eq!(file.fields.show_log, None);
    assert_eq!(file.fields.show_control, None);
    let body = Document::load(path).unwrap().text;
    assert!(body.contains("| Document control |") && body.contains("| Change log |"));
    assert_eq!(body, rendered(&file.source));
}

#[test]
fn properties_show_resolved_values_and_leave_mixed_documents_untouched() {
    let root = Folder::new("Visibility");
    root.put("A.md", "# A");
    root.put("B.md", "# B");
    let mut p = project::Project::open(&root.0).unwrap();
    p.rules.show_log = Some(false);
    p.save().unwrap();
    let mut files = root.scan().entries;
    files[0].fields.show_log = Some(true);
    files[1].layout.landscape = true;
    let ctx = Context::default();
    let mut changes = Changes::default();
    let render = |changes: &mut Changes, files: &[Entry]| {
        let entries = files.iter().collect::<Vec<_>>();
        let output = ark_desktop::desktop::test_frame(&ctx, egui::RawInput::default(), |root| {
            egui::CentralPanel::default().show(root, |ui| {
                ui.set_width(256.);
                options::table_choice(ui, "Change log", changes, &entries, true);
                options::spacing(ui, &mut changes.measures, &entries);
            });
        });
        output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let labels = render(&mut changes, &files);
    assert!(labels.iter().any(|t| t == "Multiple values"));
    assert!(labels.iter().any(|t| t == "Style defaults"));
    assert!(!labels.iter().any(|t| t == "Keep" || t == "Use project"));
    assert!(changes == Changes::default());
    changes.log = control::Table::Project;
    let labels = render(&mut changes, &files);
    assert!(labels.iter().any(|t| t == "Project · Hidden"));
    assert!(!labels.iter().any(|t| t == "Varies"));
    assert!(
        files
            .iter()
            .all(|e| !changes.log.visible(&e.fields, Some(&p), true, false))
    );
    files[1].layout.top = Some(40.);
    assert!(render(&mut changes, &files).iter().any(|t| t == "Varies"));
    assert!(
        render(&mut changes, &files[1..])
            .iter()
            .any(|t| t == "Custom")
    );
    assert!(changes.measures.is_none());
}

#[test]
fn reset_wording_keeps_the_visibility_of_each_selected_document() {
    let root = Folder::new("Visibility and wording");
    for (index, status) in [None, Some("Stage".to_owned())].into_iter().enumerate() {
        let filename = format!("Document {index}.md");
        let path = root.put(&filename, "# Title");
        let file = root
            .scan()
            .entries
            .into_iter()
            .find(|e| e.source.path == path)
            .unwrap();
        let mut visible = [true; 9];
        visible[index] = false;
        let labels = control::Labels {
            title: "Original".into(),
            status,
            visible: Some(visible),
            ..Default::default()
        };
        let r = apply(
            &file.source,
            &Changes {
                labels: Some(labels),
                table: control::Table::Insert,
                ..Default::default()
            },
        )
        .unwrap();
        let result = apply(
            &r.source,
            &Changes {
                label_base: Some(Box::default()),
                labels: Some(control::Labels::localized()),
                reset_label_text: true,
                ..Default::default()
            },
        )
        .unwrap();
        let doc = Document::from_markdown(&result.source.read().unwrap());
        let after = library::Properties::read(&doc)
            .unwrap()
            .control_labels
            .unwrap();
        assert_eq!(after.title, "Document control");
        assert_eq!(after.visible_rows(), visible);
        assert_eq!(after.status.is_some(), index == 1);
    }
}

// Preferences are process-wide, including publication workers. Run this in
// isolation so other tests that expect the English defaults are unaffected.
#[test]
#[ignore = "changes process locale"]
fn language_and_date_formats_round_trip_without_changing_approval() {
    use crate::locale::{self, DateFormat::*, Language::*, Locale};
    let root = Folder::new("Språk og dato");
    let path = root.put("Blå håndbok.md", "# Håndbok");
    let day = "2026-03-04";
    let changes = Changes {
        table: control::Table::Insert,
        revision: Some("1".into()),
        revision_date: Some(day.into()),
        status: Some(Stage::Approved),
        approved_by: Some("Åse".into()),
        approval_date: Some(day.into()),
        history: vec![change_log::Entry {
            revision: "1".into(),
            date: day.into(),
            description: "Start".into(),
        }],
        ..Default::default()
    };
    apply(&root.first(), &changes).unwrap();
    let original = fs::read(&path).unwrap();
    let output_before = rendered(&root.first());
    let english_names = library::StatusNames::default();
    for (language, dates, expected, hint) in [
        (Bokmal, Automatic, "04.03.2026", "DD.MM.ÅÅÅÅ"),
        (English, Norwegian, "04.03.2026", "DD.MM.YYYY"),
        (Bokmal, American, "03/04/2026", "MM/DD/ÅÅÅÅ"),
        (English, Iso, "2026-03-04", "YYYY-MM-DD"),
        (English, Automatic, "03/04/2026", "MM/DD/YYYY"),
    ] {
        Locale { language, dates }.install();
        let company = template::filename("{company}", &path, &Default::default(), "pdf")
            .unwrap_err()
            .to_string();
        assert!(company.contains(if language == Bokmal {
            "Prosjektinnstillinger → Generelt"
        } else {
            "Project Settings → General"
        }));
        assert_eq!(locale::dates().hint(), hint);
        for (language, printed) in [
            (library::DocumentLanguage::Bokmal, "04.03.2026"),
            (library::DocumentLanguage::English, "03/04/2026"),
        ] {
            let mut fields = library::Properties::read(&Document::from_markdown("# Test")).unwrap();
            fields.document_language = Some(language);
            assert_eq!(fields.output_date(day), printed);
            assert_eq!(fields.automatic_date(day), printed);
        }
        assert_eq!(library::today(), crate::paper::today());
        assert_eq!(
            library::date(&library::today()).unwrap(),
            native::local_date()
        );
        assert_eq!(library::date(expected).unwrap(), day);
        let e = root.scan().entries.remove(0);
        assert!(!e.changed);
        assert!(
            Changes::default().propose(&e.source).unwrap().is_none(),
            "{language:?} {dates:?}"
        );
        assert_eq!(e.fields.approval_date, day);
        assert_eq!(e.fields.revision_date, day);
        let text = rendered(&e.source);
        assert_eq!(text, output_before);
        assert_eq!(english_names.display(2), "Approved");
        let status = if language == Bokmal {
            "Godkjent"
        } else {
            "Approved"
        };
        assert_eq!(e.status(), status);
        assert!(text.contains("Status: | Approved"), "{text}");
        assert_eq!(library::display_date(day), expected);
        assert_eq!(text.matches("03/04/2026").count(), 3, "{text}");
        assert_eq!(fs::read(&path).unwrap(), original);
    }
    Locale {
        language: Bokmal,
        dates: Automatic,
    }
    .install();
    let old_labels = crate::control::Labels {
        title: "Dokumentkontroll".into(),
        ..Default::default()
    };
    assert_eq!(
        old_labels.wording(crate::control::HEADING),
        "Dokumentkontroll"
    );
    assert_eq!(old_labels.title, "Dokumentkontroll");
    let external = Folder::new("Ekstern endring");
    let legacy = String::from_utf8(original.clone())
        .unwrap()
        .replace("Document control", "Dokumentkontroll");
    let legacy_path = external.put("Gammel.md", &legacy);
    let e = external.scan().entries.remove(0);
    assert!(e.changed);
    let pending = rendered(&e.source);
    assert!(pending.contains("| Dokumentkontroll |"));
    assert!(
        pending.contains("Status: | Krever godkjenning"),
        "{pending}"
    );
    assert_eq!(fs::read_to_string(legacy_path).unwrap(), legacy);
    let fresh = Folder::new("Ny kontroll");
    fresh.put("Å.md", "# Nytt");
    let saved = apply(&fresh.first(), &changes).unwrap();
    let nb = rendered(&saved.source);
    for word in [
        "Dokumentstyring",
        "Dokumentnummer",
        "Revisjonsdato",
        "Status: | Godkjent",
        "Endringslogg",
        "Revisjon 1 - 04.03.2026",
    ] {
        assert!(nb.contains(word), "{word}: {nb}");
    }
    let custom = control::Labels {
        status: None,
        visible: Some([true, true, true, true, false, true, false, true, false]),
        ..Default::default()
    };
    let reset = custom.reset();
    assert_eq!(reset.rows[4], "Dokumenteier");
    assert_eq!(reset.rows[7], "Neste gjennomgang");
    assert_eq!(reset.visible, custom.visible);
    assert!(reset.status.is_none());
    assert_eq!(reset.change, "Endring");
    let imported = Folder::new("Importert kontroll");
    imported.put(
        "Kontroll.md",
        "# Tittel\n\n| Dokumentstyring |  |\n| --- | --- |\n| Rev.nr: | 1 |",
    );
    let added = apply(
        &imported.first(),
        &Changes {
            history: changes.history.clone(),
            ..Default::default()
        },
    )
    .unwrap();
    let body = rendered(&added.source);
    assert!(body.contains("| Dokumentstyring |") && body.contains("| Endringslogg |"));
    let fields = imported.scan().entries.remove(0).fields;
    assert_eq!(
        control::log_entry(&fields.log_rows.unwrap()[1], None).revision,
        "1"
    );
    let standalone = Folder::new("Ny logg");
    standalone.put("Ø.md", "# Logg");
    let log = apply(
        &standalone.first(),
        &Changes {
            history: changes.history.clone(),
            ..Default::default()
        },
    )
    .unwrap();
    let body = rendered(&log.source);
    assert!(body.contains("| Endringslogg |") && !body.contains("| Dokumentstyring |"));
    Locale {
        language: English,
        dates: Automatic,
    }
    .install();
    assert_eq!(reset.reset().title, "Document control");
    assert_eq!(library::StatusNames::localized().0[0], "Draft");
    assert!(!fresh.scan().entries[0].changed);
    assert!(
        Changes::default()
            .propose(&fresh.first())
            .unwrap()
            .is_none()
    );
    assert!(rendered(&fresh.first()).contains("Status: | Godkjent"));
    assert!(fresh.first().read().unwrap().contains("Status: | Godkjent"));
}

#[test]
fn new_log_description_requires_a_distinct_revision_even_after_a_date_change() {
    let root = Folder::new("Ny revisjon");
    let text = "# Rutine\n\n| Dokumentstyring |  |\n| --- | --- |\n| Revisjon: | 1.0 |\n| Revisjonsdato: | 18.12.2026 |\n\n| Endringslogg |  |\n| --- | --- |\n| Revisjon 1.0 - 18.12.2026 | Første utgave |";
    let a = root.put("A.md", text);
    root.put("B.md", &text.replace("1.0", "1.1"));
    let library = root.scan();
    let files: Vec<_> = library.entries.iter().collect();
    let mut update = Changes {
        revision_date: Some("19.12.2026".into()),
        note: "Oppdatert".into(),
        ..Default::default()
    };
    assert!(update.propose(&files[0].source).is_err());
    update.revision = Some("1.1".into());
    assert!(update.batch.validate(&files, &update).is_err());
    update.batch.set(
        &files[1].source.path,
        batch::Field::Revision,
        Some("1.2".into()),
    );
    update.batch.validate(&files, &update).unwrap();
    for (e, number) in files.iter().zip(["1.1", "1.2"]) {
        let proposal = update.propose(&e.source).unwrap().unwrap();
        let doc = Document::from_markdown(&proposal.text);
        let fields = library::Properties::read(&doc).unwrap();
        assert_eq!(fields.revision, number);
        assert_eq!(fields.revision_date, "2026-12-19");
        let rows = fields.log_rows.unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1][1], "Første utgave");
        assert_eq!(rows[2][1], "Oppdatert");
        assert_eq!(control::log_entry(&rows[2], None).revision, number);
    }
    assert_eq!(fs::read_to_string(a).unwrap(), text);
}

#[test]
fn author_row_follows_project_and_per_file_metadata_after_reopen() {
    let root = Folder::new("Author row");
    let a = root.put("Åpen fil.md", "# One");
    let b = root.put("To.md", "# Two");
    let mut p = project::Project::open(&root.0).unwrap();
    p.values.author = "Ada".into();
    p.rules.show_control = Some(true);
    p.rules.labels = Some(control::Labels {
        written_by: Some("Skrevet av".into()),
        ..Default::default()
    });
    p.save().unwrap();
    let mut batch = Changes::default();
    batch
        .batch
        .set(&a, batch::Field::Author, Some("Jørn".into()));
    batch
        .batch
        .set(&b, batch::Field::Author, Some(String::new()));
    for e in &root.scan().entries {
        assert!(rendered(&e.source).contains("| Skrevet av: | Ada |"));
        apply(&e.source, &batch).unwrap();
    }
    p.values.author = "Liv".into();
    p.save().unwrap();
    for e in &root.scan().entries {
        let local = e.source.path == a;
        assert_eq!(e.fields.author, if local { "Jørn" } else { "" });
        let expected = if local { "Jørn" } else { "Liv" };
        let output = rendered(&e.source);
        assert!(
            output.contains(&format!("| Skrevet av: | {expected} |")),
            "{output}"
        );
        let labels = control::Labels {
            written_by: Some("Forfattet av".into()),
            ..Default::default()
        };
        apply(
            &e.source,
            &Changes {
                labels: Some(labels),
                ..Default::default()
            },
        )
        .unwrap();
    }
    for e in &root.scan().entries {
        let expected = e.fields.author_name();
        let raw = e.source.read().unwrap();
        assert!(raw.contains(&format!("| Forfattet av: | {expected} |")));
        assert!(!raw.contains("| Skrevet av: |"));
        assert!(
            publish::Export::default()
                .preview(&e.source, &paper::today())
                .unwrap()
                .paper
                .page_count()
                > 0
        );
        let receipt = apply(
            &e.source,
            &Changes {
                labels: Some(control::Labels::default()),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(!rendered(&receipt.source).contains("Forfattet av:"));
    }
    for e in &root.scan().entries {
        assert_eq!(
            e.fields.author_name(),
            if e.source.path == a { "Jørn" } else { "Liv" }
        );
    }
}

#[test]
fn mixed_row_choices_can_be_set_to_the_first_files_value() {
    let root = Folder::new("Mixed row labels");
    root.put("A.md", "# A");
    root.put("B.md", "# B");
    let first = control::Labels::default();
    let mut other = first.clone();
    other.visible.as_mut().unwrap()[1] = false;
    other.rows[1] = "Identifier".into();
    other.rows[4] = "Manager".into();
    for (e, labels) in root.scan().entries.iter().zip([first.clone(), other]) {
        apply(
            &e.source,
            &Changes {
                labels: Some(labels),
                table: control::Table::Insert,
                ..Default::default()
            },
        )
        .unwrap();
    }
    let mut c = Changes {
        labels: Some(first.clone()),
        label_base: Some(Box::new(first)),
        ..Default::default()
    };
    c.label_edits.checked[1] = true;
    c.label_edits.text[1] = true;
    let files = root.scan();
    let updated = apply(&files.entries[1].source, &c).unwrap();
    let body = rendered(&updated.source);
    assert!(
        body.contains("Document number:") && body.contains("Manager:"),
        "{body}"
    );
}

#[test]
fn portable_document_settings_preserve_live_fields_history_and_unknown_metadata() {
    use library::{DocumentDates::*, DocumentLanguage::*};
    use update::Setting::{Inherit, Value};
    let root = Folder::new("Prosjekt æ");
    let mut project = project::Project::open(&root.0).unwrap();
    project.rules.document_language = Some(Bokmal);
    project.rules.date_format = Some(Norwegian);
    project.rules.footer = Some(ark_desktop::document::MarginFields {
        left: "{status}".into(),
        center: "{valid_from}".into(),
        right: "{date}".into(),
        ..Default::default()
    });
    project.save().unwrap();
    let path = root.put(
        "Årsplan 1.md",
        r#"<!-- linje:document
{"studio":{"preserve":9},"unknown":"keep"}
-->

# Plan"#,
    );
    let changes = Changes {
        number: Some("003,04".into()),
        revision: Some("1.00".into()),
        revision_date: Some("2026-03-04".into()),
        valid_from: Some("2026-03-04".into()),
        table: control::Table::Insert,
        note: "Do not translate".into(),
        status: Some(Stage::Approved),
        approved_by: Some("Ægir".into()),
        approval_date: Some("2026-03-04".into()),
        ..Default::default()
    };
    apply(&root.first(), &changes).unwrap();
    let raw = fs::read_to_string(&path).unwrap();
    let doc = Document::from_markdown(&raw);
    let data = doc.metadata_field("studio").unwrap();
    assert_eq!(data["document_language"], "nb");
    assert_eq!(data["date_format"], "DD.MM.YYYY");
    assert_eq!(data["preserve"], 9);
    assert_eq!(data["approval_date"], "2026-03-04");
    assert!(data.get("override_language").is_none());
    assert_eq!(doc.settings.footer.left, "Godkjent");
    assert!(doc.text.contains("Revisjon 1.00 - 04.03.2026"));
    let moved = Folder::new("Uten prosjekt");
    moved.put("Årsplan 1.md", &raw);
    let e = moved.scan().entries.remove(0);
    assert!(!e.changed);
    let preview = Preview::load(&e.source, "2000-01-02").unwrap();
    assert_eq!(preview.margins[1].center, "04.03.2026");
    assert_eq!(
        preview.margins[1].right,
        Norwegian.format().display(&native::local_date())
    );
    let page = native::pdf_page_text(&preview.paper.pdf().unwrap(), 0);
    assert!(
        page.contains("Godkjent") && page.contains("003,04"),
        "{page}"
    );
    let changed = Changes {
        document_language: Some(Value(English)),
        date_format: Some(Value(Iso)),
        ..Default::default()
    };
    let proposal = changed.propose(&root.first()).unwrap().unwrap();
    assert!(proposal.text.contains("Needs approval"));
    assert!(proposal.text.contains("Do not translate"));
    assert!(proposal.text.contains("Revisjon 1.00 - 2026-03-04"));
    assert_eq!(fs::read_to_string(&path).unwrap(), raw);
    apply(&root.first(), &changed).unwrap();
    let e = root.scan().entries.remove(0);
    assert!(e.fields.override_language && e.fields.override_dates && e.changed);
    assert_eq!(e.footer.left, "Needs approval");
    assert_eq!(e.footer.center, "2026-03-04");
    let follow = Changes {
        document_language: Some(Inherit),
        date_format: Some(Inherit),
        ..Default::default()
    };
    // Removing a local exception outside a configured project must keep the portable fallback.
    let detached = Folder::new("Fristilt");
    detached.put("Plan.md", &fs::read_to_string(&path).unwrap());
    apply(&detached.first(), &follow).unwrap();
    let saved = detached.scan().entries.remove(0).fields;
    assert!(!saved.override_language && !saved.override_dates);
    assert_eq!(saved.document_language, Some(English));
    assert_eq!(saved.date_format, Some(Iso));
    let mixed = Changes {
        owner: Some("Team".into()),
        header_patch: true,
        header: Some(Default::default()),
        footer_patch: true,
        footer: Some(Default::default()),
        ..Default::default()
    };
    assert_eq!(
        mixed.propose(&e.source).unwrap().unwrap().text,
        mixed.shared().propose(&e.source).unwrap().unwrap().text,
    );
    apply(&e.source, &follow).unwrap();
    let e = root.scan().entries.remove(0);
    assert!(!e.fields.override_language && !e.fields.override_dates);
    assert_eq!(e.fields.document_language, Some(Bokmal));
    assert_eq!(e.footer.left, "Krever godkjenning");
    assert_eq!(e.footer.center, "04.03.2026");
    assert!(follow.propose(&e.source).unwrap().is_none());
}

#[test]
fn legacy_dates_need_corresponding_iso_and_never_change_history_by_accident() {
    let root = Folder::new("Ukjente datoer");
    let path = root.put(
        "Dato.md",
        r#"<!-- linje:document
{"studio":{"revision_date":"2026-04-03","review_date":"2025-04-03"}}
-->

# Plan

| Document control |  |
| --- | --- |
| Revision date: | 03/04/2026 |
| Next review: | 03/04/2026 |
| Valid from: | 03/04/2026 |

| Change log |  |
| --- | --- |
| Revision 1.0 - 03/04/2026 | Legacy |
| Revision 1.1 - 18.12.2026 | Later |"#,
    );
    let e = root.scan().entries.remove(0);
    assert_eq!(e.fields.revision_date, "2026-04-03");
    assert_eq!(e.fields.valid_from, "03/04/2026");
    assert!(!e.due("2030-01-01"));
    assert_eq!(e.fields.review_date, "03/04/2026");
    apply(
        &e.source,
        &Changes {
            owner: Some("Åse".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let s = fs::read_to_string(path).unwrap();
    assert!(s.contains("| Revision 1.0 - 03/04/2026 | Legacy |"));
    assert!(s.contains("| Revision 1.1 - 18.12.2026 | Later |"));
    assert_eq!(
        library::saved_date("03/04/2026", Some("2026-03-04")),
        "2026-03-04"
    );
}

#[test]
fn empty_margin_is_an_override_until_explicitly_released() {
    let root = Folder::new("Empty footer");
    let mut project = project::Project::open(&root.0).unwrap();
    project.rules.footer = Some(ark_desktop::document::MarginFields {
        left: "{title}".into(),
        ..Default::default()
    });
    project.save().unwrap();
    root.put("Å.md", "# Title");
    let empty = Changes {
        footer: Some(Default::default()),
        ..Default::default()
    };
    apply(&root.first(), &empty).unwrap();
    let e = root.scan().entries.remove(0);
    assert!(e.fields.custom_footer && e.footer.left.is_empty());
    assert!(empty.propose(&e.source).unwrap().is_none());
    apply(
        &e.source,
        &Changes {
            follow_footer: true,
            ..Default::default()
        },
    )
    .unwrap();
    let e = root.scan().entries.remove(0);
    assert!(!e.fields.custom_footer);
    assert_eq!(e.footer.left, "Title");
}

#[test]
fn log_placement_round_trips_raw_history_and_follows_project_per_chapter() {
    use control::Table::*;
    let root = Folder::new("Log placement");
    let output = Folder::new("Chapter logs");
    let log =
        "| Change log |  |\n| --- | --- |\n| Revision 1 - 03/04/2026 | Aardvark \\| **first** |";
    let body = "Only this main text.\n\n~~~md\n| Change log |  |\n| --- | --- |\n~~~";
    let original = format!("# Opening\n\n{log}\n\n{body}\n");
    let path = root.put("01 ø.md", &original.replace('\n', "\r\n"));
    let mut project = project::Project::open(&root.0).unwrap();
    project.rules.show_log = Some(true);
    project.rules.log_at_end = true;
    project.save().unwrap();
    let last = format!("# Opening\n\n{body}\n\n{log}\n");
    let source = root.first();
    assert_eq!(rendered(&source), last);
    assert_eq!(Document::load(path.clone()).unwrap().text, original);
    apply(&source, &Changes::default()).unwrap();
    assert_eq!(Document::load(path.clone()).unwrap().text, last);
    assert!(
        !fs::read_to_string(&path)
            .unwrap()
            .replace("\r\n", "")
            .contains('\n')
    );
    for (choice, expected) in [
        (Off, format!("# Opening\n\n{body}\n")),
        (Insert, original.clone()),
        (End, last.clone()),
        (Project, last.clone()),
    ] {
        let edit = Changes {
            log: choice,
            ..Default::default()
        };
        apply(&root.first(), &edit).unwrap();
        let doc = Document::load(path.clone()).unwrap();
        assert_eq!(doc.text, expected);
        let p = library::Properties::read(&doc).unwrap();
        assert_eq!(p.log_rows.unwrap().len(), 2);
        assert_eq!(p.hidden_log.as_deref(), (choice == Off).then_some(log));
        assert_eq!(p.show_log.is_none(), choice == Project);
        assert!(edit.propose(&root.first()).unwrap().is_none());
    }
    root.put("02.md", "# Closing\n\nNext chapter.");
    let files = root
        .scan()
        .entries
        .into_iter()
        .map(|e| e.source)
        .collect::<Vec<_>>();
    let options = publish::Export::default();
    let pdf = options
        .write(&files[0], Some(&output.0), "Today", |_| false)
        .unwrap();
    let page = native::pdf_page_text(&fs::read(pdf).unwrap(), 0);
    assert!(
        page.contains("Only this")
            && page.find("Only this").unwrap() < page.find("Aardvark").unwrap(),
        "{page}"
    );
    let book = publish::Export {
        combined: true,
        pattern: "Chapters".into(),
        ..Default::default()
    };
    let pdf = book
        .write_book(&files, &output.0, "Today", |_| true, |_| false)
        .unwrap();
    let bytes = fs::read(pdf).unwrap();
    let first = native::pdf_page_text(&bytes, 0);
    assert!(first.find("Only this").unwrap() < first.find("Aardvark").unwrap());
    let next = native::pdf_page_text(&bytes, 1);
    assert!(next.contains("Next chapter") && !next.contains("Aardvark"));
}

#[test]
fn long_log_moves_once_and_rejects_an_unclosed_code_fence() {
    let root = Folder::new("Long logs");
    let mut log = String::from("| Change log |  |\n| --- | --- |");
    for i in 0..180 {
        log.push_str(&format!("\n| Revision {i} | History{i} |"));
    }
    let original = format!("# Overview\n\n{log}\n\nBody");
    let path = root.put("Log.md", &original);
    let edit = Changes {
        log: control::Table::End,
        ..Default::default()
    };
    apply(&root.first(), &edit).unwrap();
    assert_eq!(
        Document::load(path.clone()).unwrap().text,
        format!("# Overview\n\nBody\n\n{log}")
    );
    let preview = publish::Export::default()
        .preview(&root.first(), "Today")
        .unwrap();
    assert!(preview.paper.page_count() > 2);
    let bytes = preview.paper.pdf().unwrap();
    assert!(native::pdf_page_text(&bytes, preview.paper.page_count() - 1).contains("History179"));
    let unsafe_body = format!("{original}\n\n```md\nUnfinished");
    fs::write(&path, &unsafe_body).unwrap();
    assert!(edit.propose(&root.first()).is_err());
    assert_eq!(fs::read_to_string(path).unwrap(), unsafe_body);
}
