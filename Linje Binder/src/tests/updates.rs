use super::*;

#[test]
fn reviewed_updates_and_restore_keep_line_endings_and_unknown_fields() {
    let root = Folder::new("backup");
    let original = "\u{feff}<!-- linje:document\r\n{\"extra\":42,\"proofing_language\":\"english\",\"studio\":{\"future\":\"Old\"},\"layout\":{\"top\":80}}\r\n-->\r\n\r\n# Old\r\n\r\nOld data\r\n";
    let path = root.put("Økonomi årsplan.md", original);
    let backup = root.put("Økonomi årsplan.md.bak", "existing");
    let source = root.first();
    let changes = Changes {
        owner: Some("Bjørn".into()),
        review_date: Some("2027-04-01".into()),
        revision: Some("1.2".into()),
        style: Some(DocumentStyle::Corporate),
        paper: Some(PaperSize::Letter),
        status: Some(Stage::Review),
        find: "Old".into(),
        replacement: "New".into(),
        ..Default::default()
    };
    let proposal = changes.propose(&source).unwrap().unwrap();
    assert!(proposal.details.iter().any(|s| s.contains("2 ×")));
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    let receipt = apply(&source, &changes).unwrap();
    assert_eq!(fs::read_to_string(backup).unwrap(), "existing");
    assert_eq!(fs::read_to_string(&receipt.backup).unwrap(), original);
    let result = fs::read_to_string(&path).unwrap();
    assert!(result.starts_with("\u{feff}<!-- linje:document\r\n"));
    assert!(result.ends_with("\r\n\r\n# New\r\n\r\nNew data\r\n"));
    assert!(result.contains("\"future\":\"Old\""));
    let doc = Document::load(path.clone()).unwrap();
    assert_eq!(doc.settings.layout.top, Some(80.));
    assert_eq!(doc.settings.style_id(), DocumentStyle::Corporate);
    assert_eq!(doc.metadata_field("extra").unwrap(), 42);
    assert!(doc.proofing_language.is_some());
    assert!(changes.propose(&root.first()).unwrap().is_none());
    let entry = root.scan().entries.remove(0);
    assert!(entry.due("2027-04-01") && !entry.due("2027-03-31") && entry.matches("bjørn"));
    receipt.restore().unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), original);
}

#[test]
fn reviewed_replacements_preserve_mixed_line_endings() {
    let root = Folder::new("mixed-endings");
    let changes = Changes {
        find: "Old".into(),
        replacement: "New".into(),
        ..Default::default()
    };
    for original in [
        "# Old\n\nFirst\r\nLast\n",
        "# Old\r\n\r\nFirst\nLast\r\n",
        "<!-- linje:document\r\n{\"extra\":42}\r\n-->\r\n\r\n# Old\n\nLast\n",
    ] {
        let path = root.put("Mixed.md", original);
        let receipt = apply(&root.first(), &changes).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            original.replace("Old", "New")
        );
        receipt.restore().unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
    }
}

#[test]
fn conflicts_before_and_after_update_never_replace_newer_work() {
    let root = Folder::new("conflict");
    let path = root.put("a.md", "original");
    let source = root.first();
    let changes = Changes {
        tags: Some("New".into()),
        ..Default::default()
    };
    changes.propose(&source).unwrap();
    let alias = root.0.join("alias.txt");
    fs::hard_link(&path, &alias).unwrap();
    fs::write(&alias, "replaced").unwrap();
    assert!(apply(&source, &changes).is_err());
    assert!(!root.0.join("a.md.bak").exists());
    let receipt = apply(&root.first(), &changes).unwrap();
    fs::write(&receipt.backup, "tampered").unwrap();
    assert!(receipt.restore().is_err());
    let second = apply(
        &root.first(),
        &Changes {
            revision: Some("2".into()),
            ..Default::default()
        },
    )
    .unwrap();
    fs::write(&path, "newest").unwrap();
    assert!(second.restore().is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "newest");
    for bad in [
        "<!-- linje:document\n{broken}\n-->\n\nText",
        "<!-- linje:document\n{\"layout\":false}\n-->\n\nText",
    ] {
        fs::write(&path, bad).unwrap();
        assert!(changes.propose(&root.first()).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), bad);
    }
}

#[test]
fn partial_header_update_keeps_each_title_and_manual_override() {
    let temp = Folder::new("partial");
    temp.put("A.md",r#"<!-- linje:document
{"header":{"left":"A","center":"{date}","show_on_title_page":true},"studio":{"number":"Q-01","revision":"A"}}
-->

# One"#);
    temp.put("B.md",r#"<!-- linje:document
{"header":{"left":"B","center":"Team","show_on_title_page":false},"studio":{"number":"Ø-7","revision":"008"}}
-->

# Two"#);
    let changes = Changes {
        header_patch: true,
        header: Some(ark_desktop::document::MarginFields {
            right: "Dok.nr: {document_number} · Rev.nr: {revision}".into(),
            ..Default::default()
        }),
        ..Default::default()
    };
    for e in temp.scan().entries {
        apply(&e.source, &changes).unwrap();
        let h = Document::load(e.source.path).unwrap().settings.header;
        assert_eq!(h.left, e.header.left);
        assert_eq!(h.center, e.header.center);
        assert_eq!(h.show_on_title_page, e.header.show_on_title_page);
        assert_eq!(
            h.right,
            format!(
                "Dok.nr: {} · Rev.nr: {}",
                e.fields.number, e.fields.revision
            )
        );
    }
    let e = temp.scan().entries.remove(0);
    let manual = Changes {
        header: Some(e.header.clone()),
        ..Default::default()
    };
    apply(&e.source, &manual).unwrap();
    apply(
        &temp.first(),
        &Changes {
            revision: Some("D".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(temp.scan().entries[0].header.right, e.header.right);
}

#[test]
fn display_titles_follow_the_final_heading_and_ordinary_replacements_stay_plain() {
    let temp = Folder::new("titles");
    let path = temp.put("Intro.md", "# Original\n\nSome text.");
    let changes = Changes {
        find: "Original".into(),
        replacement: "Updated".into(),
        ..Default::default()
    };
    let plain = changes.propose(&temp.first()).unwrap().unwrap();
    assert_eq!(plain.text, "# Updated\n\nSome text.");
    let rich = Changes {
        header: Some(ark_desktop::document::MarginFields {
            left: "{title}".into(),
            ..Default::default()
        }),
        ..changes
    };
    apply(&temp.first(), &rich).unwrap();
    let e = temp.scan().entries.remove(0);
    assert_eq!(e.header.left, "Updated");
    assert_eq!(
        template::filename("{title}", &path, &e.fields, "pdf").unwrap(),
        "Updated.pdf"
    );
}
