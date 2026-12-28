use super::*;
use std::fs::{self, File};

#[test]
fn adoption_requires_an_unlocked_source_and_an_empty_destination() {
    let root = std::env::temp_dir().join(format!("Linje ø adoption {}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let old = root.join("Recovery");
    let previous = Recovery::open(&old).unwrap();
    let current = Recovery::open(&root.join("Linje/Recovery")).unwrap();
    previous.store_draft(&"older").unwrap();
    current.adopt(&old).unwrap();
    assert!(current.can_start_fresh());
    drop(previous);

    current.store_draft(&"newer").unwrap();
    current.adopt(&old).unwrap();
    assert_eq!(
        current.read_draft::<String>().unwrap().as_deref(),
        Some("newer")
    );
    current.clear().unwrap();
    current.adopt(&old).unwrap();
    assert_eq!(
        current.read_draft::<String>().unwrap().as_deref(),
        Some("older")
    );
    assert!(Recovery::open(&old).unwrap().can_start_fresh());
    drop(current);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn windows_have_separate_recovery_drafts() {
    let path = std::env::temp_dir().join(format!("linje-slots-{}", std::process::id()));
    let a = Recovery::for_window(&path).unwrap();
    let b = Recovery::for_window(&path).unwrap();
    let mut doc = Document::default();
    doc.text.push_str("andre");
    b.checkpoint(&doc).unwrap();
    assert!(a.restore().unwrap().is_none());
    drop(a);
    drop(b);
    let store = Recovery::for_window(&path).unwrap();
    assert_eq!(store.restore().unwrap().unwrap().text, "andre");
    drop(store);
    fs::remove_dir_all(path).unwrap();
}

#[test]
fn pagination_fixture_has_the_expected_layout() {
    let document = Document::pagination_sample();
    assert_eq!(document.title(), "Untitled.md");
    assert!(document.path.is_none());
    assert!(!document.dirty());
    assert!(document.text.starts_with("## Introduction\n"));
    assert!(document.text.ends_with("End of document.\n"));
    assert_eq!(document.settings.style_id(), DocumentStyle::Signature);
    assert!(document.settings.title_page.enabled);
    assert!(document.settings.title_page.details.starts_with("Edition:"));
    assert!(document.settings.contents && document.settings.contents_own_page);
    assert!(document.settings.numbered_headings);
    assert_eq!(document.settings.footer.left, "{date}");
    assert_eq!(document.settings.footer.right, "{page}");
}

#[test]
fn switching_styles_preserves_paper_and_explicit_measurements_at_the_old_default() {
    let mut settings = Settings::default();
    settings.layout.body_size = Some(settings.style().measures.size);
    settings.layout.left = Some(settings.style().measures.sides);
    settings.layout.landscape = true;
    settings.layout.paper = PaperSize::Letter;
    settings.contents = true;
    let original_layout = settings.layout.clone();
    for style in DocumentStyle::ALL {
        settings.document_style = Some(style);
        let stored = serde_json::to_value(&settings).unwrap();
        assert!(stored["layout"].get("right").is_none());
        assert_eq!(
            serde_json::from_value::<Settings>(stored).unwrap(),
            settings
        );
        assert_eq!(settings.layout, original_layout);
        assert!(settings.contents);
    }
}

#[test]
fn old_editorial_keeps_one_column_and_explicit_measurements() {
    let old = r#"{"document_style":"editorial","layout":{"left":77,"right":77,"body_size":13,"leading_percent":150,"paragraph_gap":12}}"#;
    let mut settings: Settings = serde_json::from_str(old).unwrap();
    assert_eq!(settings.style_id(), DocumentStyle::Contemporary);
    assert_eq!(settings.layout.body_size, Some(13.0));
    assert!(!settings.style().two_columns);
    settings.document_style = Some(DocumentStyle::Editorial);
    assert_eq!(
        serde_json::to_value(&settings).unwrap()["document_style"],
        "editorial_v2"
    );
    assert_eq!(settings.layout.left, Some(77.0));
    assert!(settings.style().two_columns);
}

#[test]
fn untitled_draft_restores_text_and_settings_until_discarded() {
    let directory = std::env::temp_dir().join(format!("linje-untitled-{}", std::process::id()));
    let recovery = Recovery::open(&directory).unwrap();
    let mut draft = Document::pagination_sample();
    draft.text.push_str("Et nytt avsnitt.");
    draft.settings.title_page.enabled = false;
    recovery.checkpoint(&draft).unwrap();
    assert!(Recovery::open(&directory).is_err());
    drop(recovery);

    let recovery = Recovery::open(&directory).unwrap();
    let restored = recovery.restore().unwrap().unwrap();
    assert_eq!(restored.text, draft.text);
    assert_eq!(restored.settings, draft.settings);
    assert_eq!(restored.title(), draft.title());
    assert!(restored.path.is_none());
    assert!(restored.dirty());
    recovery.clear().unwrap();
    assert!(recovery.restore().unwrap().is_none());
    drop(recovery);
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn checkpoint_preserves_original_file_and_skips_an_already_saved_draft() {
    let directory = std::env::temp_dir().join(format!("linje-file-draft-{}", std::process::id()));
    let recovery = Recovery::open(&directory).unwrap();
    let path = directory.join("Kladd.md");
    fs::write(&path, "Original.").unwrap();
    let mut document = Document::load(path.clone()).unwrap();
    document.text = "Endrede ord.".into();
    recovery.checkpoint(&document).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "Original.");

    let mut restored = recovery.restore().unwrap().unwrap();
    assert_eq!(restored.text, document.text);
    assert_eq!(restored.path.as_deref(), Some(path.as_path()));
    assert!(restored.dirty());
    restored.text = "Original.".into();
    recovery.checkpoint(&restored).unwrap();
    assert!(recovery.restore().unwrap().is_none());

    recovery.checkpoint(&document).unwrap();
    document.save(path).unwrap();
    assert!(recovery.restore().unwrap().is_none());
    drop(recovery);
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn delayed_file_timestamps_after_save_do_not_conflict_with_the_next_edit() {
    let directory = std::env::temp_dir().join(format!("linje-watch-{}", std::process::id()));
    let recovery = Recovery::open(&directory).unwrap();
    let path = directory.join("Brev – 東京.md");
    let mut doc = Document::from_markdown("\u{feff}First\r\n");
    doc.settings.contents = true;
    for n in 0..4 {
        doc.text.push_str("Æøå\n");
        doc.save(path.clone()).unwrap();
        assert!(!doc.external_change().unwrap());
        let saved = fs::read(&path).unwrap();
        doc.text.push_str("Unsaved\n");
        // Simulate a delayed timestamp update after close, even after another edit.
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(100 + n))
            .unwrap();
        recovery.checkpoint(&doc).unwrap();
        doc = recovery.restore().unwrap().unwrap();
        assert!(!doc.external_change().unwrap());
        assert_eq!(
            doc.original_revision(),
            Some(&file_io::revision(&path).unwrap())
        );
        assert!(doc.dirty());
        assert_eq!(fs::read(&path).unwrap(), saved);
    }
    drop(recovery);
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn a_hard_link_shares_conflict_checks_but_save_as_updates_the_chosen_name() {
    let dir = std::env::temp_dir().join(format!("ark-links-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("Original.md");
    let alias = dir.join("Kopi ø.md");
    fs::write(&path, "source").unwrap();
    fs::hard_link(&path, &alias).unwrap();
    let mut doc = Document::load(path.clone()).unwrap();
    assert!(doc.is_original(&alias));
    doc.text = "local".into();
    fs::write(&path, "edited").unwrap();
    assert!(doc.save(alias.clone()).is_err());
    assert_eq!(fs::read_to_string(&alias).unwrap(), "edited");
    let mut doc = Document::load(path.clone()).unwrap();
    doc.text = "local".into();
    doc.save(alias.clone()).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "edited");
    assert_eq!(fs::read_to_string(&alias).unwrap(), "local");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn timestamp_refresh_preserves_raw_settings_and_detects_metadata_edits() {
    let path = std::env::temp_dir().join(format!("linje-prefix-{}.md", std::process::id()));
    let source = "\u{feff}<!-- linje:document\r\n{ \"future\" : 1 }\r\n-->\r\n\r\nLine\r\n";
    fs::write(&path, source).unwrap();
    let mut doc = Document::load(path.clone()).unwrap();
    doc.settings.contents = !doc.settings.contents;
    File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(200))
        .unwrap();
    assert!(!doc.external_change().unwrap());
    assert!(doc.dirty());
    fs::write(&path, source.replace('1', "2")).unwrap();
    assert!(doc.external_change().unwrap());
    assert!(doc.save(path.clone()).is_err());
    fs::remove_file(path).unwrap();
}

#[test]
fn immediate_same_length_external_edit_is_never_adopted_as_our_save() {
    let directory = std::env::temp_dir().join(format!("linje-immediate-{}", std::process::id()));
    fs::create_dir_all(&directory).unwrap();
    let path = directory.join("File.md");
    let mut doc = Document::from_markdown("first");
    doc.save(path.clone()).unwrap();
    doc.text = "local".into();
    doc.save(path.clone()).unwrap();
    let baseline = doc.original_revision().cloned();
    doc.text = "draft".into();
    fs::write(&path, "other").unwrap();
    assert!(doc.external_change().unwrap());
    assert_eq!(doc.original_revision(), baseline.as_ref());
    assert!(doc.save(path.clone()).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "other");
    assert_eq!(doc.text, "draft");
    assert!(doc.dirty());
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn external_replacement_and_recovered_draft_require_a_fresh_confirmation() {
    let directory = std::env::temp_dir().join(format!("linje-conflict-{}", std::process::id()));
    let recovery = Recovery::open(&directory).unwrap();
    let path = directory.join("Original.md");
    fs::write(&path, "first").unwrap();
    let mut document = Document::load(path.clone()).unwrap();
    document.text = "draft".into();
    recovery.checkpoint(&document).unwrap();
    write_atomic(&path, b"newer").unwrap();
    let mut draft = recovery.restore().unwrap().unwrap();
    assert!(draft.external_change().unwrap());
    assert!(draft.save(path.clone()).is_err());
    let confirmed = file_io::revision(&path).unwrap();
    write_atomic(&path, b"newest").unwrap();
    assert!(draft.save_checked(path.clone(), Some(&confirmed)).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "newest");
    let copy = directory.join("Copy.md");
    draft.save(copy.clone()).unwrap();
    assert_eq!(fs::read_to_string(copy).unwrap(), "draft");
    assert!(!draft.external_change().unwrap());
    drop(recovery);
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn saving_after_an_external_move_preserves_the_original_and_the_recovery_draft() {
    let directory = std::env::temp_dir().join(format!("linje-moved-{}", std::process::id()));
    let recovery = Recovery::open(&directory).unwrap();
    let path = directory.join("Original.md");
    let moved = directory.join("Moved.md");
    fs::write(&path, "original").unwrap();
    let mut document = Document::load(path.clone()).unwrap();
    document.text = "unsaved".into();
    recovery.checkpoint(&document).unwrap();
    fs::rename(&path, &moved).unwrap();
    assert_eq!(
        document.save(path.clone()).unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );
    assert!(!path.exists());
    assert!(document.dirty());
    assert_eq!(fs::read_to_string(&moved).unwrap(), "original");
    assert_eq!(recovery.restore().unwrap().unwrap().text, "unsaved");

    fs::remove_file(moved).unwrap();
    assert_eq!(
        document.save(path).unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );
    assert_eq!(recovery.restore().unwrap().unwrap().text, "unsaved");
    drop(recovery);
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn quarantines_a_corrupt_draft_and_keeps_recovery_available() {
    let directory =
        std::env::temp_dir().join(format!("linje-damaged-draft-{}", std::process::id()));
    let recovery = Recovery::open(&directory).unwrap();
    fs::write(directory.join("draft.json"), "{incomplete").unwrap();
    assert!(recovery.restore().is_err());
    assert!(recovery.can_start_fresh());
    assert_eq!(
        fs::read_to_string(directory.join("draft.damaged-0.json")).unwrap(),
        "{incomplete"
    );
    let fresh = Document {
        text: "Et nytt dokument".into(),
        ..Document::default()
    };
    recovery.checkpoint(&fresh).unwrap();
    assert_eq!(recovery.restore().unwrap().unwrap().text, fresh.text);
    drop(recovery);
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn damaged_and_future_metadata_survive_crlf_round_trip() {
    let directory = std::env::temp_dir().join(format!("linje-metadata-{}", std::process::id()));
    fs::create_dir_all(&directory).unwrap();
    let path = directory.join("Metadata.md");
    let original = "\u{feff}<!-- linje:document\r\n{\"contents\":true,\"document_style\":\"future\",\"header\":{\"left\":\"old\",\"other\":42}}\r\n-->\r\n\r\nBody\r\n";
    fs::write(&path, original).unwrap();
    let mut doc = Document::load(path.clone()).unwrap();
    assert!(doc.settings.contents);
    assert_eq!(doc.settings.header.left, "old");
    assert_eq!(doc.text, "Body\n");
    doc.settings.header.left = "new".into();
    doc.save(path.clone()).unwrap();
    let reopened = Document::load(path.clone()).unwrap();
    let metadata = reopened.metadata.unwrap();
    assert_eq!(metadata["document_style"], "future");
    assert_eq!(metadata["header"]["other"], 42);
    assert_eq!(metadata["header"]["left"], "new");
    assert!(
        fs::read_to_string(&path)
            .unwrap()
            .ends_with("\r\n\r\nBody\r\n")
    );

    let damaged = "<!-- linje:document\n{damaged\n-->\n\nBehold teksten.\n";
    write_atomic(&path, damaged.as_bytes()).unwrap();
    let mut doc = Document::load(path.clone()).unwrap();
    assert_eq!(doc.text, damaged);
    doc.save(path.clone()).unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), damaged);
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn automatic_values_mix_with_text_and_expand_once() {
    assert_eq!(
        evaluate_field(
            "Rapport – {date}, side {page} av {pages} · {filename} ({ukjent})",
            "6. des. 2026",
            "12",
            "17",
            "A-{page}.md"
        ),
        "Rapport – 6. des. 2026, side 12 av 17 · A-{page}.md ({ukjent})",
    );
    assert_eq!(
        evaluate_field("{{date} {page}/{page}", "6. des. 2026", "3", "9", ""),
        "{date} 3/3"
    );
}

#[test]
fn markdown_depth_round_trips_with_the_shared_six_level_default() {
    let original = "<!-- linje:document\n{\"contents\":true,\"contents_depth\":6,\"future\":42}\n-->\n\n# Title";
    let settings = Document::from_markdown(original).settings;
    assert!(settings.contents_depth.includes(6));
    assert!(
        serde_json::to_value(&settings)
            .unwrap()
            .get("contents_depth")
            .is_none()
    );
    for level in [0, 7] {
        assert!(
            serde_json::from_value::<Settings>(serde_json::json!({"contents_depth":level}))
                .is_err()
        );
    }
    let limited = Document::settings_update(original, |s| s.contents_depth = ContentsDepth(2))
        .unwrap()
        .unwrap();
    let doc = Document::from_markdown(&limited);
    assert_eq!(doc.settings.contents_depth, ContentsDepth(2));
    assert_eq!(doc.metadata_field("contents_depth").unwrap(), 2);
    let restored =
        Document::settings_update(&limited, |s| s.contents_depth = ContentsDepth::default())
            .unwrap()
            .unwrap();
    assert_eq!(restored, original);
}

#[test]
fn legacy_settings_preserve_text_and_page_number_preference() {
    let legacy = serde_json::from_str::<Settings>(
            r#"{"header":"Rapport {date}","footer":"Arkiv","page_numbers":true,"title_own_page":true,"contents":true}"#,
        ).unwrap();
    assert_eq!(
        legacy.header.evaluate("i dag", "4", "4", "fil.md")[0],
        "Rapport {date}"
    );
    assert_eq!(
        legacy.footer.evaluate("i dag", "4", "4", "fil.md"),
        ["Arkiv", "", "4"]
    );
    assert!(legacy.contents);
    assert!(legacy.title_page.enabled);
    assert!(legacy.title_page.title.is_empty());
    assert_eq!(legacy.document_style, None);
    assert_eq!(legacy.style_id(), DocumentStyle::Contemporary);
    let stored_fields = serde_json::from_str::<Settings>(
        r#"{"header":{"left":"Report"},"footer":{"right":"{page}"}}"#,
    )
    .unwrap();
    for fields in [
        &legacy.header,
        &legacy.footer,
        &stored_fields.header,
        &stored_fields.footer,
    ] {
        assert!(!fields.show_on_title_page);
        assert!(!fields.show_on_contents);
    }

    let without_number = serde_json::from_str::<Settings>(r#"{"page_numbers":false}"#).unwrap();
    assert!(without_number.footer.right.is_empty());
    assert_eq!(
        serde_json::from_str::<Settings>("{}").unwrap(),
        Settings {
            contents_depth: ContentsDepth(6),
            document_style: None,
            ..Settings::default()
        }
    );
}

#[test]
fn contents_gets_its_own_page_unless_the_document_opts_out() {
    assert_eq!(Settings::default().contents_depth, ContentsDepth(2));
    assert!(Settings::default().contents_own_page);
    for (stored, own_page) in [
        (r#"{"contents":true}"#, true),
        (r#"{"contents":true,"contents_own_page":true}"#, true),
        (r#"{"contents":true,"contents_own_page":false}"#, false),
    ] {
        let settings = serde_json::from_str::<Settings>(stored).unwrap();
        assert_eq!(settings.contents_own_page, own_page);
        let saved = serde_json::to_string(&settings).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&saved).unwrap(), settings);
    }
}

#[test]
fn settings_survive_save_and_reopen_without_changing_markdown() {
    let path = std::env::temp_dir().join(format!("linje-settings-{}.md", std::process::id()));
    let renamed = path.with_file_name(format!("linje-renamed-{}.md", std::process::id()));
    let mut document = Document {
        text: "# Behold denne H1\n\nTekst med **Markdown**.\n".into(),
        settings: Settings {
            title_page: TitlePage {
                enabled: true,
                title: "Rapport".into(),
                subtitle: "Utgave 2".into(),
                details: "Ada Lovelace\nOrganisasjon --> Linje Writer".into(),
                ..Default::default()
            },
            header: MarginFields {
                left: "Rapport – {date}".into(),
                center: "{filename}".into(),
                right: "Versjon 2".into(),
                show_on_title_page: true,
                show_on_contents: false,
            },
            footer: MarginFields {
                left: "Side {page}".into(),
                center: "Arkiv".into(),
                right: String::new(),
                show_on_title_page: false,
                show_on_contents: true,
            },
            contents: true,
            contents_title: "Innholdsfortegnelse – vår".into(),
            contents_own_page: true,
            numbered_headings: true,
            document_style: Some(DocumentStyle::Contemporary),
            ..Settings::default()
        },
        ..Document::default()
    };
    assert_eq!(
        Document::default().settings.document_style,
        Some(DocumentStyle::Contemporary)
    );
    for style in DocumentStyle::ALL {
        document.settings.document_style = Some(style);
        document.save(path.clone()).unwrap();
        let reopened = Document::load(path.clone()).unwrap();
        assert_eq!(reopened.text, document.text);
        assert_eq!(reopened.settings, document.settings);
        assert!(!reopened.dirty());
        assert!(fs::read_to_string(&path).unwrap().ends_with(&document.text));
    }

    let mut reopened = Document::load(path.clone()).unwrap();
    reopened.save(renamed.clone()).unwrap();
    let renamed_doc = Document::load(renamed.clone()).unwrap();
    assert_eq!(
        renamed_doc
            .settings
            .header
            .evaluate("", "", "", &renamed_doc.title())[1],
        renamed_doc.title()
    );
    assert_ne!(renamed_doc.title(), document.title());
    fs::remove_file(path).unwrap();
    fs::remove_file(renamed).unwrap();
}

#[test]
fn document_spelling_language_round_trips_without_changing_plain_markdown() {
    use crate::preferences::ProofingLanguage;

    let path =
        std::env::temp_dir().join(format!("linje-spelling-language-{}.md", std::process::id()));
    let markdown = "# Original\r\n\r\nDette er teksten.\r\n";
    std::fs::write(&path, markdown).unwrap();
    let mut document = Document::load(path.clone()).unwrap();
    let original_settings = document.settings.clone();
    assert_eq!(document.proofing_language, None);

    for language in [
        Some(ProofingLanguage::Norwegian),
        Some(ProofingLanguage::Automatic),
        None,
    ] {
        document.proofing_language = language;
        assert!(document.dirty());
        document.save(path.clone()).unwrap();
        assert!(!document.dirty());
        document = Document::load(path.clone()).unwrap();
        assert_eq!(document.proofing_language, language);
        assert_eq!(document.settings, original_settings);
    }
    assert_eq!(std::fs::read_to_string(&path).unwrap(), markdown);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn note_settings_convert_without_rewriting_markdown_or_unknown_fields() {
    let body = "Kilde[^æ].\r\n\r\n[^æ]: **Første** avsnitt.\r\n\r\n    Mer.\r\n";
    let original = format!(
        "<!-- linje:document\r\n{{\"notes\":{{\"future\":true}},\"other\":1}}\r\n-->\r\n\r\n{body}"
    );
    let mut file = original;
    for placement in [
        NotePlacement::Document,
        NotePlacement::Chapter,
        NotePlacement::Page,
    ] {
        file = Document::settings_update(&file, |s| {
            s.notes.set_placement("æ", placement);
            s.notes.numbering = NoteNumbering::Chapter;
        })
        .unwrap()
        .unwrap();
        let doc = Document::from_markdown(&file);
        assert!(file.ends_with(body));
        assert_eq!(doc.settings.notes.placement_for("æ"), placement);
        assert_eq!(doc.settings.notes.numbering, NoteNumbering::Chapter);
        assert_eq!(doc.metadata_field("notes").unwrap()["future"], true);
        assert_eq!(doc.metadata_field("other").unwrap(), 1);
    }
}

#[test]
fn plain_markdown_uses_writer_defaults_without_adding_metadata() {
    for source in ["# Title\n\nBody\n", "\u{feff}# Øy\r\n\r\nBody\r\n"] {
        let mut doc = Document::from_markdown(source);
        assert_eq!(doc.settings, Settings::default());
        assert!(!doc.dirty());
        doc.text = doc.text.replace("Body", "Tekst");
        assert_eq!(
            doc.current_source().unwrap(),
            source.replace("Body", "Tekst")
        );
        doc.settings.numbered_headings = true;
        let saved = doc.current_source().unwrap();
        let reopened = Document::from_markdown(&saved);
        assert_eq!(doc.settings, reopened.settings);
        assert_eq!(doc.text, reopened.text);
        for key in ["title_page", "contents", "contents_own_page"] {
            assert!(reopened.metadata_field(key).is_none());
        }
    }
    let minimal = Document::from_markdown("<!-- linje:document\n{\"other\":1}\n-->\n\n# Title");
    assert_eq!(minimal.settings, Settings::default());
}

#[test]
fn former_style_names_upgrade_on_save_without_replacing_layout_or_unknown_values() {
    for (old, new) in [
        ("classic", "signature"),
        ("hybrid", "corporate"),
        ("modern", "technical"),
        ("editorial", "contemporary"),
        ("editorial_v2", "editorial_v2"),
    ] {
        let fields = serde_json::json!({"document_style": old, "layout": {"left":83, "other":42}});
        let original = format!("<!-- linje:document\n{fields}\n-->\n\n# Title");
        let doc = Document::from_markdown(&original);
        assert!(!doc.dirty());
        assert_eq!(doc.metadata_field("document_style").unwrap(), old);
        let reopened = Document::from_markdown(&doc.current_source().unwrap());
        assert_eq!(reopened.metadata_field("document_style").unwrap(), new);
        assert_eq!(
            reopened.metadata_field("layout").unwrap(),
            &fields["layout"]
        );
        assert_eq!(doc.settings, reopened.settings);
    }
}

#[test]
fn generated_front_converts_once_and_keeps_six_levels_and_linked_covers() {
    for data in [
        serde_json::json!({"title_own_page":true, "contents":true}),
        serde_json::json!({"title_page":{"enabled":true,"title":"Cover"},"contents":true}),
        serde_json::json!({"title_page":{"enabled":true,"pdf":{"path":"Cover.pdf","sha256":"stored"}},"contents":true}),
    ] {
        let source = format!("<!-- linje:document\n{data}\n-->\n\n# Title\n\n###### Last");
        let doc = Document::from_markdown(&source).with_structure_lines();
        assert!(!doc.dirty());
        assert_eq!(doc.text.matches("<!-- linje:title 1 -->").count(), 1);
        assert_eq!(doc.text.matches("<!-- linje:contents -->").count(), 1);
        assert!(doc.text.contains("<!-- linje:pagebreak -->"));
        let saved = doc.current_source().unwrap();
        let reopened = Document::from_markdown(&saved).with_structure_lines();
        for key in [
            "title_page",
            "title_own_page",
            "contents",
            "contents_own_page",
        ] {
            assert!(reopened.metadata_field(key).is_none(), "{saved}");
        }
        assert_eq!(reopened.settings.contents_depth.level(), 6);
        assert_eq!(
            reopened.settings.title(1).imported().is_some(),
            data["title_page"]["pdf"].is_object()
        );
        assert_eq!(reopened.settings, doc.settings);
        assert_eq!(reopened.current_source().unwrap(), saved);
    }
}

#[test]
fn compacting_marker_settings_preserves_inactive_fields_and_future_keys() {
    let source = r#"<!-- linje:document
{"contents":false,"contents_own_page":true,"title_page":{"enabled":false,"title":"Keep","future":true},"title_pages":{"1":{"enabled":false,"title":"Part","extra":42}}}
-->

<!-- linje:title 1 -->

<!-- linje:contents -->

# Main"#;
    let doc = Document::from_markdown(source).with_structure_lines();
    let saved = doc.current_source().unwrap();
    let reopened = Document::from_markdown(&saved);
    assert_eq!(reopened.text, doc.text);
    assert_eq!(reopened.settings, doc.settings);
    assert_eq!(reopened.settings.title_page.title, "Keep");
    assert_eq!(
        reopened.metadata_field("title_page").unwrap()["future"],
        true
    );
    let numbered = &reopened.metadata_field("title_pages").unwrap()["1"];
    assert!(numbered.get("enabled").is_none());
    assert_eq!(numbered["extra"], 42);
    assert!(reopened.metadata_field("contents").is_none());
    assert!(reopened.metadata_field("contents_own_page").is_none());
}

#[test]
fn heading1_break_round_trips_without_adding_breaks_to_markdown() {
    for choice in [Heading1Break::Prefer, Heading1Break::Always] {
        let text = "# Blåbær\n\n# Tyttebær";
        let mut doc = Document::from_markdown(text);
        assert_eq!(doc.current_source().unwrap(), text);
        doc.settings.layout.heading1_break = choice;
        let saved = doc.current_source().unwrap();
        assert!(!saved.contains("linje:pagebreak"));
        let mut loaded = Document::from_markdown(&saved);
        assert_eq!(loaded.settings.layout.heading1_break, choice);
        assert_eq!(loaded.text, text);
        loaded.settings.layout.heading1_break = Heading1Break::Automatic;
        assert!(!loaded.current_source().unwrap().contains("heading1_break"));
    }
}

#[test]
fn fine_tuning_strength_round_trips_without_changing_legacy_defaults() {
    let mut doc = Document::from_markdown("# Åpen");
    for step in [-1, 1, 2] {
        doc.settings.layout.fine_tuning_strength = step;
        let saved = doc.current_source().unwrap();
        let reopened = Document::from_markdown(&saved);
        assert_eq!(reopened.settings.layout.fine_tuning_step(), step);
        assert_eq!(reopened.text, "# Åpen");
        assert!(!saved.contains("disable_fine_tuning"));
    }
    doc.settings.layout.fine_tuning_strength = 0;
    assert_eq!(doc.current_source().unwrap(), "# Åpen");
    let old = Document::from_markdown(
        "<!-- linje:document\n{\"layout\":{\"disable_fine_tuning\":true}}\n-->\n\n# Åpen",
    );
    assert_eq!(old.settings.layout.fine_tuning_step(), -2);
}

#[test]
fn writer_adjustments_round_trip_negative_values_and_reset_independently() {
    let source = "<!-- linje:document\n{\"layout\":{\"top\":50,\"future\":-5},\"custom\":\"a--b\"}\n-->\n\n# Blåbær";
    let mut doc = Document::from_markdown(source);
    doc.settings.layout.pagination_balance = -2;
    doc.settings.layout.disable_fine_tuning = true;
    doc.settings.layout.body_tracking = -10;
    doc.settings.layout.heading_tracking = 45;
    let encoded = doc.current_source().unwrap();
    assert!(!encoded.lines().nth(1).unwrap().contains("--"));
    let mut reopened = Document::from_markdown(&encoded);
    assert_eq!(reopened.settings, doc.settings);
    assert_eq!(reopened.text, "# Blåbær");
    assert_eq!(reopened.metadata_field("custom").unwrap(), "a--b");
    reopened.settings.layout.body_tracking = 0;
    reopened.settings.layout.heading_tracking = 0;
    reopened.settings.layout.pagination_balance = 0;
    reopened.settings.layout.disable_fine_tuning = false;
    let reset = reopened.current_source().unwrap();
    assert!(!reset.contains("disable_fine_tuning"));
    assert!(!reset.contains("tracking") && !reset.contains("pagination_balance"));
    assert_eq!(
        Document::from_markdown(&reset)
            .metadata_field("layout")
            .unwrap()["future"],
        -5
    );
    let plain = Document::from_markdown("## A");
    assert_eq!(plain.current_source().unwrap(), "## A");
}
