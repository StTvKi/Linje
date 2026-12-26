use super::*;

#[test]
fn approval_detects_linje_edits_and_survives_plain_markdown_transfer() {
    let root = Folder::new("approved");
    let original = "# New policy\n\nHello world.\n";
    let path = root.put("Policy.md", original);
    let changes = Changes {
        status: Some(Stage::Approved),
        approved_by: Some("Avery".into()),
        approval_date: Some("2026-12-01".into()),
        ..Default::default()
    };
    apply(&root.first(), &changes).unwrap();
    let mut in_linje = Document::load(path.clone()).unwrap();
    assert_eq!(in_linje.text, original);
    assert_eq!(
        in_linje.settings,
        Document::from_markdown(original).settings
    );
    assert_eq!(root.scan().entries[0].status(), "Approved");
    let mut release = Release::start(&root.0, paper::today(), "2027-02-11", false).unwrap();
    release.add(&root.first(), |_| false).unwrap();
    in_linje.text.push_str("New paragraph.");
    in_linje.save(path.clone()).unwrap();
    assert!(root.scan().entries[0].changed);
    assert!(release.add(&root.first(), |_| false).is_err());
    apply(&root.first(), &changes).unwrap();
    assert!(!root.scan().entries[0].changed);
    let changed = Changes {
        paper: Some(PaperSize::A5),
        ..Default::default()
    };
    apply(&root.first(), &changed).unwrap();
    assert!(root.scan().entries[0].changed);
    fs::copy(path, root.0.join("Copy.md")).unwrap();
    assert!(root.scan().entries.iter().all(|e| e.changed));
}

#[test]
fn updating_a_controlled_identifier_requires_new_approval() {
    let temp = Folder::new("identifiers");
    temp.put("1.md", "# First\n");
    let approve = Changes {
        status: Some(Stage::Approved),
        approved_by: Some("Avery".into()),
        approval_date: Some("2026-12-01".into()),
        ..Default::default()
    };
    apply(&temp.first(), &approve).unwrap();
    let changes = Changes {
        number: Some("Q-001".to_string()),
        ..Default::default()
    };
    apply(&temp.first(), &changes).unwrap();
    assert!(temp.scan().entries[0].changed);
    apply(&temp.first(), &approve).unwrap();
    assert_eq!(temp.scan().entries[0].status(), "Approved");
    let source = temp.first();
    let text = source.read().unwrap();
    let mut metadata = Document::from_markdown(&text)
        .metadata_field("studio")
        .unwrap()
        .clone();
    metadata["number"] = "External change".into();
    fs::write(
        &source.path,
        Document::with_metadata_field(&text, "studio", metadata).unwrap(),
    )
    .unwrap();
    assert!(temp.scan().entries[0].changed);
}

#[test]
fn review_can_approve_the_final_layout_log_and_text_in_one_update() {
    let temp = Folder::new("review-final");
    let path = temp.put("note.md", "# A short note\n\nOld text.");
    let source = temp.first();
    let mut changes = Changes {
        style: Some(DocumentStyle::Corporate),
        status: Some(Stage::Approved),
        approved_by: Some("Sam".into()),
        approval_date: Some("1/4/2027".into()),
        table: control::Table::Insert,
        note: "First edition".into(),
        header: Some(ark_desktop::document::MarginFields {
            right: "{document_number} / {revision}".into(),
            ..Default::default()
        }),
        find: "Old".into(),
        replacement: "New".into(),
        ..Default::default()
    };
    changes
        .batch
        .set(&path, batch::Field::Number, Some("ED-009".into()));
    changes
        .batch
        .set(&path, batch::Field::Revision, Some("01".into()));
    let Output::Review(ready, changes, details, _) =
        jobs::run(Work::Review(vec![source], changes), |_| true).unwrap()
    else {
        panic!()
    };
    assert_eq!(ready.len(), 1, "{details:?}");
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "# A short note\n\nOld text."
    );
    let preview = Preview::proposed(&ready[0], &changes, &paper::today()).unwrap();
    let page = native::pdf_page_text(&preview.paper.pdf().unwrap(), 0);
    assert!(page.contains("ED-009") && page.contains("New text."));
    let receipt = apply(&ready[0], &changes).unwrap();
    let saved = Preview::load(&receipt.source, &paper::today()).unwrap();
    assert_eq!(page, native::pdf_page_text(&saved.paper.pdf().unwrap(), 0));
    let entry = temp.scan().entries.remove(0);
    assert_eq!(entry.status(), "Approved");
    assert_eq!(entry.header.right, "ED-009 / 01");
    let text = entry.source.read().unwrap();
    assert!(
        text.contains("| Document control |")
            && text.contains("| Change log |")
            && text.contains("New text.")
    );
    let output = Folder::new("final-release");
    let mut release = Release::start(&output.0, paper::today(), "2027-04-01", false).unwrap();
    release.add(&entry.source, |_| false).unwrap();
    receipt.restore().unwrap();
    assert_eq!(temp.scan().entries[0].status(), "Draft");
}

#[test]
fn renewal_only_targets_previously_approved_documents_and_guards_external_edits() {
    let folder = Folder::new("approval scope");
    let first = folder.put("Åpen.md", "# Test");
    apply(
        &folder.first(),
        &Changes {
            status: Some(Stage::Approved),
            approved_by: Some("Avery".into()),
            approval_date: Some("2026-12-01".into()),
            ..Default::default()
        },
    )
    .unwrap();
    folder.put("Draft.md", "# Draft");
    let changes = Changes {
        style: Some(DocumentStyle::Corporate),
        ..Default::default()
    };
    let sources = folder
        .scan()
        .entries
        .into_iter()
        .map(|e| e.source)
        .collect();
    let Output::Review(ready, mut changes, _, pending) =
        jobs::run(Work::Review(sources, changes), |_| true).unwrap()
    else {
        panic!()
    };
    assert_eq!((pending, ready.len()), (1, 2));
    changes.renew = Some(("2026-12-11".into(), "Robin".into()));
    let Output::Report(report) = jobs::run(Work::Update(ready, *changes), |_| true).unwrap() else {
        panic!()
    };
    assert_eq!(report.backups.len(), 2);
    assert!(report.title.contains("1 approved"));
    assert_eq!(
        folder
            .scan()
            .entries
            .iter()
            .filter(|e| e.status() == "Draft")
            .count(),
        1
    );
    let e = folder
        .scan()
        .entries
        .into_iter()
        .find(|e| e.source.path == first)
        .unwrap();
    assert_eq!(e.status(), "Approved");
    let original = e.source.read().unwrap();
    fs::write(&first, format!("{original}\n\nEdit")).unwrap();
    let e = folder
        .scan()
        .entries
        .into_iter()
        .find(|e| e.source.path == first)
        .unwrap();
    assert!(e.changed);
    let renew = Changes {
        renew: Some(("2026-12-12".into(), "Robin".into())),
        ..Default::default()
    };
    let proposal = renew.propose(&e.source).unwrap().unwrap();
    assert!(proposal.approval == update::Approval::Granted);
    fs::write(&first, "A different edit").unwrap();
    assert!(apply(&e.source, &renew).is_err());
    assert_eq!(fs::read_to_string(first).unwrap(), "A different edit");
}

#[test]
fn status_text_follows_the_reviewed_version_on_pages_and_in_markdown() {
    use ark_desktop::document::MarginFields;
    let root = Folder::new("status text");
    let dest = Folder::new("status export");
    let path = root.put("Prøve.md", "# Policy\n\nOriginal text");
    let mut project = project::Project::open(&root.0).unwrap();
    project.rules.status_names = Some(library::StatusNames(
        [
            "Kladd",
            "Til vurdering",
            "Godkjent",
            "Arkivert",
            "Må godkjennes",
        ]
        .map(String::from),
    ));
    project.rules.header = Some(MarginFields {
        left: "{status}".into(),
        ..Default::default()
    });
    project.save().unwrap();
    let mut change = Changes {
        table: control::Table::Insert,
        labels: Some(control::Labels {
            status: Some("Tilstand".into()),
            visible: Some([false; 9]),
            ..Default::default()
        }),
        footer: Some(MarginFields {
            right: "{status}".into(),
            ..Default::default()
        }),
        ..Default::default()
    };
    for (stage, name) in [
        (Stage::Draft, "Kladd"),
        (Stage::Review, "Til vurdering"),
        (Stage::Archived, "Arkivert"),
        (Stage::Approved, "Godkjent"),
    ] {
        change.status = Some(stage);
        change.approved_by = (stage == Stage::Approved).then(|| "Avery".into());
        change.approval_date = (stage == Stage::Approved).then(|| "2026-12-01".into());
        let source = root.first();
        let proposed = Preview::proposed(&source, &change, "Today").unwrap();
        let page = native::pdf_page_text(&proposed.paper.pdf().unwrap(), 0);
        assert_eq!(page.matches(name).count(), 3, "{page}");
        apply(&source, &change).unwrap();
        let doc = Document::load(path.clone()).unwrap();
        assert_eq!(doc.settings.header.left, name);
        assert_eq!(doc.settings.footer.right, name);
        assert!(
            doc.text.contains(&format!("| Tilstand: | {name} |")),
            "{}",
            doc.text
        );
        let entry = root.scan().entries.remove(0);
        assert_eq!(entry.status(), name);
        assert!(!entry.changed);
        assert!(change.propose(&entry.source).unwrap().is_none());
    }
    let mut edited = Document::load(path.clone()).unwrap();
    edited.text.push_str("\n\nExternally edited.");
    edited.save(path.clone()).unwrap();
    let original = fs::read(&path).unwrap();
    let pending = root.first();
    assert!(
        Release::start(&dest.0, paper::today(), "2026-12-17", true)
            .unwrap()
            .add(&pending, |_| false)
            .is_err()
    );
    let options = publish::Export {
        pattern: "{filename}_{status}_2026-12-17".into(),
        ..Default::default()
    };
    let pdf = options
        .write(&pending, Some(&dest.0), "Today", |_| false)
        .unwrap();
    assert!(pdf.ends_with("Prøve_Må godkjennes_2026-12-17.pdf"));
    let page = native::pdf_page_text(&fs::read(pdf).unwrap(), 0);
    assert_eq!(page.matches("Må godkjennes").count(), 3, "{page}");
    assert_eq!(fs::read(&path).unwrap(), original);
    let renew = Changes {
        renew: Some(("2026-12-12".into(), "Robin".into())),
        ..Default::default()
    };
    apply(&pending, &renew).unwrap();
    assert_eq!(root.scan().entries[0].status(), "Godkjent");
    let replace = Changes {
        find: "Original".into(),
        replacement: "Changed".into(),
        ..Default::default()
    };
    apply(&root.first(), &replace).unwrap();
    let doc = Document::load(path.clone()).unwrap();
    assert_eq!(doc.settings.footer.right, "Må godkjennes");
    assert!(doc.text.contains("| Tilstand: | Må godkjennes |"));
    assert_eq!(root.scan().entries[0].status(), "Må godkjennes");
    apply(&root.first(), &renew).unwrap();
    let doc = Document::load(path).unwrap();
    assert_eq!(doc.settings.footer.right, "Godkjent");
    assert!(doc.text.contains("| Tilstand: | Godkjent |"));
    assert_eq!(root.scan().entries[0].status(), "Godkjent");
}

#[test]
fn valid_from_and_next_review_are_independent_on_pages_and_in_the_register() {
    let root = Folder::new("date fields");
    let path = root.put("Håndbok.md", "# Guide");
    let update = Changes {
        table: control::Table::Insert,
        valid_from: Some("15.1.2027".into()),
        review_date: Some("01.07.2027".into()),
        header: Some(ark_desktop::document::MarginFields {
            left: "{valid_from}".into(),
            right: "{next_review}".into(),
            ..Default::default()
        }),
        ..Default::default()
    };
    apply(&root.first(), &update).unwrap();
    let e = root.scan().entries.remove(0);
    assert_eq!(e.header.left, "2027-01-15");
    assert_eq!(e.header.right, "2027-07-01");
    let mut output = Document::load(path.clone()).unwrap();
    e.source.output(&mut output).unwrap();
    assert_eq!(output.settings.header.left, "01/15/2027");
    assert_eq!(output.settings.header.right, "07/01/2027");
    assert!(!e.due("2027-01-15"));
    assert!(e.due("2027-07-01"));
    let doc = Document::load(path.clone()).unwrap();
    assert!(doc.text.contains("| Valid from: | 01/15/2027 |"));
    assert!(doc.text.contains("| Next review: | 07/01/2027 |"));
    assert_eq!(
        template::filename(
            "{filename}_{valid_from}_{next_review}",
            &path,
            &e.fields,
            "pdf"
        )
        .unwrap(),
        "Håndbok_01-15-2027_07-01-2027.pdf"
    );
    let register = publish::register([&e].into_iter());
    let sheet =
        ark_core::sheet::Sheet::parse(register.split_once("\n\n").unwrap().1.trim()).unwrap();
    for (name, expected) in [("Valid from", "01/15/2027"), ("Next review", "07/01/2027")] {
        let index = sheet.rows[0].iter().position(|s| s == name).unwrap();
        assert_eq!(sheet.rows[1][index], expected);
    }
    apply(
        &e.source,
        &Changes {
            review_date: Some(String::new()),
            ..Default::default()
        },
    )
    .unwrap();
    let e = root.scan().entries.remove(0);
    assert!(e.header.right.is_empty());
    assert_eq!(e.header.left, "2027-01-15");
    assert!(!e.due("2030-01-01"));
    assert!(template::filename("{next_review}", &path, &e.fields, "pdf").is_err());
}

#[test]
fn legacy_validity_labels_and_hidden_rows_keep_their_dates() {
    let root = Folder::new("old dates");
    let labels = serde_json::json!({
        "title": "Dokumentstyring",
        "rows": ["Dokumentnavn","Dokumentnummer","Revision","Revisionsdato","Dokumenteier","Godkjent av","Godkjent dato","Gyldig fra"],
        "visible": [true,false,false,false,false,false,false,true]
    });
    let mut project = project::Project::open(&root.0).unwrap();
    project.values.name = "Operations".into();
    project.save().unwrap();
    let project_path = root.0.join(project::FILE);
    let settings = serde_json::json!({"labels":labels});
    let old = format!(
        "{}\n## Publishing settings\n\n```json\n{settings}\n```\n",
        fs::read_to_string(&project_path).unwrap()
    );
    fs::write(&project_path, &old).unwrap();
    let metadata = serde_json::json!({"status":"Approved","approved_hash":"v3:873d462664910ded49f55a4fd9b9cf9db79b66b6be39a81b2a534a5ba0e6b88f","review_date":"2026-12-01","control_labels":labels});
    let original = Document::with_metadata_field(
        "# Plan\n\n| Dokumentstyring |  |\n| --- | --- |\n| Gyldig fra: | 17.12.2026 |\n",
        "studio",
        metadata.clone(),
    )
    .unwrap();
    let path = root.put("Plan.md", &original);
    let entry = root.scan().entries.remove(0);
    assert_eq!(entry.status(), "Needs approval");
    assert!(!entry.due("2027-01-01"));
    assert_eq!(entry.fields.valid_from, "2026-12-17");
    assert!(entry.fields.review_date.is_empty());
    let loaded = project::Project::open(&root.0).unwrap();
    let names = loaded.rules.labels.as_ref().unwrap();
    assert!(entry.fields.control_labels.as_ref() == Some(names));
    assert_eq!(&names.rows[7..], &["Neste gjennomgang", "Gyldig fra"]);
    assert_eq!(&names.visible_rows()[7..], &[false, true]);
    assert_eq!(fs::read_to_string(&project_path).unwrap(), old);
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    apply(
        &entry.source,
        &Changes {
            review_date: Some("17.12.2027".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let reopened = root.scan().entries.remove(0);
    assert!(!reopened.due("2027-12-16") && reopened.due("2027-12-17"));
    assert_eq!(reopened.fields.valid_from, "2026-12-17");
    let text = Document::load(path).unwrap().text;
    assert_eq!(text.matches("Gyldig fra").count(), 1);
    assert!(!text.contains("Neste gjennomgang"));
    let hidden = Document::with_metadata_field("# No table", "studio", metadata).unwrap();
    let f = library::Properties::read(&Document::from_markdown(&hidden)).unwrap();
    assert_eq!(f.valid_from, "2026-12-01");
    assert!(f.review_date.is_empty());
}

#[test]
fn legacy_review_dates_remain_deadlines_and_validity_is_checked_on_approval() {
    let root = Folder::new("approval dates");
    let path = root.put(
        "old.md",
        "# Guide\n\n| Document control |  |\n| --- | --- |\n| Review date: | 2028-01-01 |\n",
    );
    let e = root.scan().entries.remove(0);
    assert!(e.due("2028-01-01"));
    assert!(e.fields.valid_from.is_empty());
    apply(
        &e.source,
        &Changes {
            review_date: Some("02.02.2028".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let text = Document::load(path.clone()).unwrap().text;
    assert!(text.contains("| Review date: | 02/02/2028 |"));
    assert!(!text.contains("Next review"));
    fs::write(&path, "# Guide").unwrap();
    apply(
        &root.first(),
        &Changes {
            valid_from: Some("2028-01-01".into()),
            status: Some(Stage::Approved),
            approved_by: Some("Avery".into()),
            approval_date: Some("2026-12-01".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let entry = root.scan().entries.remove(0);
    assert!(entry.matches("2028-01-01"));
    assert_eq!(entry.status(), "Approved");
    let text = fs::read_to_string(&path).unwrap();
    let mut fields = Document::from_markdown(&text)
        .metadata_field("studio")
        .unwrap()
        .clone();
    fields["valid_from"] = "2028-02-01".into();
    fs::write(
        &path,
        Document::with_metadata_field(&text, "studio", fields).unwrap(),
    )
    .unwrap();
    assert!(root.scan().entries[0].changed);
}

#[test]
fn approval_date_and_status_are_one_reviewed_change() {
    let root = Folder::new("status rules");
    let original = "# Øvelse\n\nText";
    let path = root.put("Plan ø.md", original);
    let source = root.first();
    for name in [None, Some(""), Some("  "), Some("A\nB")] {
        let invalid = Changes {
            status: Some(Stage::Approved),
            approved_by: name.map(str::to_string),
            approval_date: Some("2026-01-01".into()),
            ..Default::default()
        };
        assert!(apply(&source, &invalid).is_err());
    }
    for day in [None, Some(""), Some("  "), Some("29.02.2025")] {
        let invalid = Changes {
            status: Some(Stage::Approved),
            approved_by: Some("Avery".into()),
            approval_date: day.map(str::to_string),
            ..Default::default()
        };
        assert!(invalid.validate().is_err());
        assert!(apply(&source, &invalid).is_err());
    }
    for status in [
        None,
        Some(Stage::Draft),
        Some(Stage::Review),
        Some(Stage::Archived),
    ] {
        let mut invalid = Changes {
            status,
            approval_date: Some("2026-01-01".into()),
            ..Default::default()
        };
        assert!(apply(&source, &invalid).is_err());
        invalid.approval_date = None;
        invalid
            .batch
            .set(&path, batch::Field::ApprovalDate, Some("2026-01-01".into()));
        assert!(apply(&source, &invalid).is_err());
        assert!(invalid.validate().is_err());
    }
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    assert_eq!(fs::read_dir(&root.0).unwrap().count(), 1);

    let mut approve = Changes {
        status: Some(Stage::Approved),
        approved_by: Some("Sofia".into()),
        approval_date: Some("3.2.2026".into()),
        review_date: Some("2026-09-01".into()),
        valid_from: Some("2026-03-01".into()),
        table: control::Table::Insert,
        labels: Some(control::Labels {
            status: Some("Stage".into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    approve
        .batch
        .set(&path, batch::Field::ApprovalDate, Some(String::new()));
    assert!(apply(&source, &approve).is_err());
    approve.batch.clear_unassigned_approvals();
    for next in [Stage::Review, Stage::Draft, Stage::Archived] {
        apply(&root.first(), &approve).unwrap();
        let entry = root.scan().entries.remove(0);
        assert_eq!(entry.fields.approval_date, "2026-02-03");
        let table = Document::load(path.clone()).unwrap().text;
        assert!(table.find("| Stage:").unwrap() < table.find("| Approved by:").unwrap());
        assert_eq!(entry.status(), "Approved");
        assert!(entry.fields.can_publish(entry.changed, false));
        let change = Changes {
            status: Some(next),
            ..Default::default()
        };
        apply(&entry.source, &change).unwrap();
        let e = root.scan().entries.remove(0);
        assert_eq!(e.status(), next.label());
        assert_eq!(e.due("2027-01-01"), next != Stage::Archived);
        assert_eq!(
            e.fields.can_publish(e.changed, true),
            next != Stage::Archived
        );
        assert!(!e.fields.can_publish(e.changed, false));
        let doc = Document::load(path.clone()).unwrap();
        let saved = library::Properties::read(&doc).unwrap();
        assert!(
            saved.approved_hash.is_none()
                && saved.approval_date.is_empty()
                && saved.approved_by.is_empty()
        );
        assert_eq!(saved.review_date, "2026-09-01");
        assert_eq!(saved.valid_from, "2026-03-01");
        assert!(!doc.text.contains("Sofia") && !doc.text.contains("02/03/2026"));
        assert!(doc.text.contains(&format!("| Stage: | {} |", next.label())));
    }
}

#[test]
fn external_edit_hides_stale_approval_until_renewal_without_rewriting_markdown() {
    let root = Folder::new("previous approval");
    let path = root.put("Plan.md", "# Plan\n\nOriginal");
    let approve = Changes {
        status: Some(Stage::Approved),
        approved_by: Some("Sofia".into()),
        approval_date: Some("2025-11-03".into()),
        table: control::Table::Insert,
        header: Some(ark_desktop::document::MarginFields {
            left: "{status}".into(),
            ..Default::default()
        }),
        ..Default::default()
    };
    apply(&root.first(), &approve).unwrap();
    let text = fs::read_to_string(&path)
        .unwrap()
        .replace("Original", "Edited");
    assert!(text.contains("| Approval date: | 11/03/2025 |"));
    fs::write(&path, &text).unwrap();
    let e = root.scan().entries.remove(0);
    assert_eq!(e.status(), "Needs approval");
    assert_eq!(e.header.left, "Needs approval");
    assert!(!e.fields.can_publish(e.changed, true));
    let register = publish::register(std::iter::once(&e));
    let preview = Preview::load(&e.source, "Today").unwrap();
    let page = native::pdf_page_text(&preview.paper.pdf().unwrap(), 0);
    for output in [page, register] {
        assert!(output.contains("Needs approval"), "{output}");
        assert!(
            !output.contains("11/03/2025")
                && !output.contains("2025-11-03")
                && !output.contains("Sofia"),
            "{output}"
        );
    }
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
    let changes = Changes {
        renew: Some(("2026-02-01".into(), "Robin".into())),
        ..Default::default()
    };
    let proposed = changes.propose(&e.source).unwrap().unwrap();
    apply(&e.source, &changes).unwrap();
    let renewed = root.scan().entries.remove(0);
    assert_eq!(renewed.status(), "Approved");
    assert_eq!(renewed.fields.approval_date, "2026-02-01");
    assert_eq!(renewed.fields.approved_by, "Robin");
    assert_eq!(renewed.source.read().unwrap(), proposed.text);
    assert!(proposed.text.contains("| Approval date: | 02/01/2026 |"));
    let change = Changes {
        find: "Edited".into(),
        replacement: "Again".into(),
        ..Default::default()
    };
    apply(&renewed.source, &change).unwrap();
    let saved = Document::load(path).unwrap();
    assert!(!saved.text.contains("02/01/2026"));
    assert_eq!(saved.settings.header.left, "Needs approval");
    assert!(
        library::Properties::read(&saved)
            .unwrap()
            .approval_date
            .is_empty()
    );
}

#[test]
fn row_status_and_approval_survive_shared_edits_and_match_the_reviewed_files() {
    use batch::{Field, Tab};
    let root = Folder::new("Row status ø");
    for name in ["A/01.md", "B/01.md", "C.md", "D.md"] {
        root.put(name, "# Report");
    }
    let library = root.scan();
    for (index, entry) in library.entries.iter().enumerate() {
        apply(
            &entry.source,
            &Changes {
                owner: Some(format!("Team {index}")),
                revision: Some(format!("Old {index}")),
                status: Some(Stage::Approved),
                approved_by: Some("Initial".into()),
                approval_date: Some("2026-11-01".into()),
                ..Default::default()
            },
        )
        .unwrap();
    }
    let library = root.scan();
    let entries = library.entries.iter().collect::<Vec<_>>();
    let mut c = Changes::default();
    let mut shared = c.shared();
    c.batch
        .paste(&entries, &mut shared, "A-01\tLocal\nB-01")
        .unwrap();
    c.batch.tab = Tab::Review;
    c.batch
        .paste(
            &entries,
            &mut shared,
            "Approved\tKari\t2026-12-15\nArchived\nIn review\t\t\t2027-03-31",
        )
        .unwrap();
    c.validate().unwrap();
    c.batch.validate(&entries, &c).unwrap();
    let before = c.batch.rows.clone();
    for bad in [
        "Approved\tBo\t2026-12-01\nDraft\tLise",
        "Approved\tBo\t2026-12-01\nArchived\t\t2026-01-01",
        "Draft\nNeeds approval",
        "Approved\tLise\t2026-02-29",
    ] {
        assert!(c.batch.paste(&entries, &mut shared, bad).is_err());
        assert!(c.batch.rows == before);
    }
    c.revision = Some("Common".into());
    c.status = Some(Stage::Approved);
    c.approved_by = Some("Robin".into());
    c.approval_date = Some("2026-12-18".into());
    c.batch.validate(&entries, &c).unwrap();
    let mut recovered: Changes = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
    recovered.status = Some(Stage::Draft);
    recovered.approved_by = None;
    recovered.approval_date = None;
    recovered.batch.set(
        &entries[3].source.path,
        Field::Approver,
        Some("Dependent on shared approval".into()),
    );
    assert!(recovered.validate().is_err());
    recovered.batch.clear_unassigned_approvals();
    recovered.validate().unwrap();
    recovered.batch.validate(&entries, &recovered).unwrap();
    assert!(recovered.batch.rows == before);
    assert_eq!(
        recovered.batch.rows[&entries[0].source.path][&Field::Approver],
        "Kari"
    );
    let sources = entries.iter().map(|e| e.source.clone()).collect();
    let Output::Review(ready, c, messages, pending) =
        jobs::run(Work::Review(sources, c), |_| true).unwrap()
    else {
        panic!()
    };
    assert_eq!((ready.len(), pending), (4, 0));
    assert!(
        messages[0].contains("Revision · Old 0 → Local")
            && messages[0].contains("Approved by · Initial → Kari")
    );
    assert!(
        messages[1].contains("Revision · Old 1 → Common")
            && messages[1].contains("Remove the previous approval")
    );
    for source in &ready {
        source.verify().unwrap();
        let expected = c.propose(source).unwrap().unwrap().text;
        apply(source, &c).unwrap();
        assert_eq!(fs::read_to_string(&source.path).unwrap(), expected);
    }
    let saved = root.scan();
    for (i, (stage, name, date)) in [
        (Stage::Approved, "Kari", "2026-12-15"),
        (Stage::Archived, "", ""),
        (Stage::Review, "", ""),
        (Stage::Approved, "Robin", "2026-12-18"),
    ]
    .into_iter()
    .enumerate()
    {
        let e = &saved.entries[i];
        assert!(!e.changed);
        assert_eq!(e.fields.status, stage);
        assert_eq!(e.fields.approved_by, name);
        assert_eq!(e.fields.approval_date, date);
        assert_eq!(e.fields.owner, format!("Team {i}"));
    }
    assert_eq!(saved.entries[2].fields.review_date, "2027-03-31");
}

#[test]
fn disabling_approval_keeps_evidence_and_never_certifies_later_changes() {
    use update::Setting::*;
    let root = Folder::new("Optional approval");
    let path = root.put("A ø.md", "# First\n\nBody");
    let mut p = project::Project::open(&root.0).unwrap();
    p.rules.footer = Some(ark_desktop::document::MarginFields {
        left: "{status}".into(),
        ..Default::default()
    });
    p.save().unwrap();
    let approve = Changes {
        status: Some(Stage::Approved),
        approved_by: Some("Avery".into()),
        approval_date: Some("2026-12-18".into()),
        table: control::Table::Insert,
        ..Default::default()
    };
    apply(&root.first(), &approve).unwrap();
    let prior = root.scan().entries.remove(0);
    let approved = fs::read(&path).unwrap();
    assert_eq!(prior.status(), "Approved");
    p.rules.document_control = Some(false);
    p.save().unwrap();
    let entry = root.scan().entries.remove(0);
    assert_eq!(entry.status(), "");
    assert!(!entry.changed && entry.fields.can_publish(false, false));
    let status_only = Changes {
        status: Some(Stage::Approved),
        approved_by: Some("Lee".into()),
        approval_date: Some("2026-12-19".into()),
        ..Default::default()
    };
    assert!(status_only.propose(&entry.source).unwrap().is_none());
    assert!(!publish::register(std::iter::once(&entry)).contains("Avery"));
    let mut release = Release::start(&root.0, paper::today(), "2026-12-18", false).unwrap();
    release.add(&entry.source, |_| false).unwrap();
    let mut doc = Document::load(path.clone()).unwrap();
    entry.source.output(&mut doc).unwrap();
    assert!(
        doc.text.contains("Document control")
            && !doc.text.contains("Avery")
            && !doc.text.contains("Approved")
    );
    assert!(doc.settings.footer.left.is_empty());
    assert_eq!(fs::read(&path).unwrap(), approved);
    p.rules.document_control = None;
    p.save().unwrap();
    assert_eq!(root.scan().entries[0].status(), "Approved");
    p.rules.document_control = Some(false);
    p.save().unwrap();
    let change = Changes {
        find: "Body".into(),
        replacement: "Revised".into(),
        ..Default::default()
    };
    assert!(
        change.propose(&root.first()).unwrap().unwrap().approval == update::Approval::Unchanged
    );
    apply(&root.first(), &change).unwrap();
    let result = Document::load(path.clone()).unwrap();
    assert!(result.text.contains("Revised") && !result.text.contains("Avery"));
    let f = library::Properties::read(&result).unwrap();
    assert_eq!(f.approved_hash, prior.fields.approved_hash);
    assert_eq!(f.approved_by, "Avery");
    assert_eq!(f.approval_date, "2026-12-18");
    assert!(f.status == Stage::Approved && !f.managed());
    p.rules.document_control = None;
    p.save().unwrap();
    assert_eq!(root.scan().entries[0].status(), "Needs approval");
    apply(
        &root.first(),
        &Changes {
            document_control: Some(Value(false)),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(root.scan().entries[0].status(), "");
    apply(
        &root.first(),
        &Changes {
            document_control: Some(Inherit),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(root.scan().entries[0].status(), "Needs approval");
    apply(&root.first(), &approve).unwrap();
    assert_eq!(root.scan().entries[0].status(), "Approved");
}

#[test]
fn project_control_overrides_and_shared_status_actions_respect_mixed_selection() {
    use update::Setting::*;
    let root = Folder::new("Mixed control");
    root.put("1.md", "# A\n\nText");
    let mut p = project::Project::open(&root.0).unwrap();
    p.rules.document_control = Some(false);
    p.rules.show_control = Some(false);
    p.save().unwrap();
    apply(
        &root.first(),
        &Changes {
            document_control: Some(Value(true)),
            ..Default::default()
        },
    )
    .unwrap();
    root.put("2.md", "# B\n\nText");
    let files = root.scan();
    let shared = Changes {
        status: Some(Stage::Approved),
        approved_by: Some("Jordan".into()),
        approval_date: Some("2026-12-01".into()),
        owner: Some("Both".into()),
        ..Default::default()
    };
    for e in files.entries {
        apply(&e.source, &shared).unwrap();
    }
    let files = root.scan();
    assert!(
        files
            .entries
            .iter()
            .all(|e| e.fields.owner == "Both" && e.fields.existing_labels.is_none())
    );
    assert_eq!(files.entries[0].status(), "Approved");
    assert!(
        files.entries[1].fields.approved_by.is_empty()
            && files.entries[1].fields.status == Stage::Draft
    );
    assert!(files.entries[1].fields.can_publish(false, false));
    apply(
        &root.first(),
        &Changes {
            document_control: Some(Inherit),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(root.scan().entries.iter().all(|e| !e.fields.managed()));
}

#[test]
fn approval_follows_image_contents_across_review_move_and_release() {
    let root = Folder::new("approved images");
    root.put("Policy.md", "# Blå\n\n![Photo](logo.png)\n");
    let img = root.0.join("logo.png");
    let approve = Changes {
        status: Some(Stage::Approved),
        approved_by: Some("Avery".into()),
        approval_date: Some("2026-12-01".into()),
        ..Default::default()
    };
    assert!(approve.propose(&root.first()).is_err());
    let logo = include_bytes!("../../../Linje Solve/assets/Linje Solve.png");
    fs::write(&img, logo).unwrap();
    let mut source = root.first();
    source.reviewed_approval = approve.propose(&source).unwrap().unwrap().reviewed_approval;
    assert!(source.reviewed_approval.is_some());
    fs::write(
        &img,
        include_bytes!("../../../Linje Layout/assets/Linje Layout.png"),
    )
    .unwrap();
    assert!(approve.propose(&source).is_err());
    apply(&root.first(), &approve).unwrap();
    assert!(!root.scan().entries[0].changed);
    let original = root.first();
    fs::write(&img, logo).unwrap();
    assert!(root.scan().entries[0].changed);
    let mut release = Release::start(&root.0, paper::today(), "2027-02-11", false).unwrap();
    assert!(release.add(&original, |_| true).is_err());
    apply(&root.first(), &approve).unwrap();
    let copy = Folder::new("moved");
    fs::copy(&original.path, copy.0.join("Policy.md")).unwrap();
    assert!(copy.scan().entries[0].changed);
    fs::copy(img, copy.0.join("logo.png")).unwrap();
    assert!(!copy.scan().entries[0].changed);
}

#[test]
fn approval_uses_only_consented_remote_pixels() {
    let root = Folder::new("approval remote");
    let url = "https://example.org/photo.png";
    root.put("Doc.md", &format!("# News\n\n![Photo]({url})"));
    let approve = Changes {
        status: Some(Stage::Approved),
        approved_by: Some("Avery".into()),
        approval_date: Some("2026-12-01".into()),
        ..Default::default()
    };
    let mut source = root.first();
    assert!(approve.propose(&source).is_err());
    source.images = ark_desktop::remote_images::ImageSet::fixture(url);
    apply(&source, &approve).unwrap();
    let mut entry = root.scan().entries.remove(0);
    assert!(entry.changed);
    entry.attach_images(&source.images);
    assert!(!entry.changed);
}
