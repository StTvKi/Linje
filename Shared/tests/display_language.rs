//! This test owns its process because the UI and publishing workers share a locale.
use ark_desktop::{
    document::Document,
    export,
    locale::{Language, Locale},
    markdown,
};

#[test]
fn unchanged_source_refreshes_table_and_diagram_diagnostics() {
    let doc = Document::from_markdown(
        "| A | B |\n| --- | --- |\n| 2 | =1/0 |\n\n```mermaid\n%% no diagram type\n```\n",
    );
    for (language, table, diagram) in [
        (
            Language::English,
            "Cannot divide by zero.",
            "Start the block",
        ),
        (Language::Bokmal, "Kan ikke dele på null.", "Start blokken"),
        (
            Language::English,
            "Cannot divide by zero.",
            "Start the block",
        ),
    ] {
        Locale {
            language,
            ..Default::default()
        }
        .install();
        let blocks = markdown::parse_shared(&doc.text, None);
        let issues = export::issues(&doc, &blocks, None);
        for text in [table, diagram] {
            assert!(issues.iter().any(|s| s.contains(text)), "{issues:?}");
        }
    }
}
