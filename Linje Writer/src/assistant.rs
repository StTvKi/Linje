use ark_desktop::{document::Document, export, markdown, mcp, native, paper};
use serde_json::{Value, json};
use std::io;

// Only suggest an unambiguous, whole-field match. Short titles, escaped tokens
// and deliberate fixed wording must survive every inspection and save.
fn field_suggestions(doc: &Document) -> Vec<Value> {
    let settings = doc.output_settings();
    let mut metadata = settings.pdf_metadata.clone();
    let fields = metadata.fields();
    let mut suggestions = Vec::new();
    for (name, margin) in [("header", &settings.header), ("footer", &settings.footer)] {
        for (side, text) in [
            ("left", &margin.left),
            ("center", &margin.center),
            ("right", &margin.right),
        ] {
            if text.trim().is_empty() || text.contains(['{', '}']) {
                continue;
            }
            let mut matches = fields.iter().filter(|(_, _, value)| value.trim() == text);
            if let Some((key, _, _)) = matches.next()
                && matches.next().is_none()
            {
                suggestions.push(json!({
                    "field":format!("{name}.{side}"),
                    "token":format!("{{pdf.{key}}}"),
                }));
            }
        }
    }
    suggestions
}

const EDITOR: mcp::Editor = mcp::Editor {
    extensions: native::MARKDOWN_EXTENSIONS,
    guide: include_str!("../help/user-guide.md"),
    source_description: "Complete Markdown you write for Linje Writer. For line or bar charts use fenced mermaid blocks with xychart and up to six series of 1–64 points each. To link a chart to the Markdown table immediately above it, put %% linje:table A B,C * on its own line after xychart. A holds categories, B and C are series in order. Match column headings and list current results in the Mermaid arrays. Use * for all rows or 2:5 for an inclusive range. Omit the comment for independent data. See guide for syntax. Plain Markdown defaults to Contemporary and two contents levels. Use a leading linje:document JSON comment for layout overrides. For chapter starts use layout.heading1_break (prefer for pages at least three-quarters full, always for every top-level Heading 1, omit for automatic). Avoid redundant manual breaks. Keep the style defaults unless explicitly asked to fine-tune layout. Use layout.pagination_balance (-2 to 2, positive compares whole layouts for better page fill and allows more list and table splits), layout.body_tracking (-20 to 30) or layout.heading_tracking (-50 to 120). Tracking uses tenths of a percent of font size. Omit zero document values. Writer weighs related paragraphs, short lines, splits and gaps across pages for preview, PDF and print. In one column, automatic fine-tuning can also adjust default line spacing, figure gaps and the size of standalone images without a specified width. Preserve explicit measurements. Start with both sliders at Standard. Nonfinal lines can expand individually within the chosen strength. Strong with Fill pages can also reduce space around headings throughout the document. Local tracking, even 0%, locks that paragraph. Never write its adjustments into the text. Omit layout.fine_tuning_strength for the style default, or set it to -1 (subtle), 1 (enhanced) or 2 (strong) when requested. To switch it off, set layout.disable_fine_tuning to true and omit the strength. Only when requested, place a standalone <!-- linje:tracking -0.5% --> above one ordinary paragraph or heading, separated by a blank line. This percentage replaces the document value for that block, even at 0%. Preserve existing markers with their text. Place <!-- linje:contents --> or <!-- linje:title 1 --> on separate lines. Use title_pages keyed by positive number for all markers. Place the first title on a line too. Omit the automatic contents and title_page switches. A list can specify scope, depth and title, e.g. <!-- linje:contents local 3 | Overview -->. End a heading with {-toc} to omit it from contents lists, {-} to skip it in numbering, or both in either order. Children still count under the nearest numbered ancestor. Reuse a number to repeat a page. See guide for local contents. Set pdf_metadata once and reference it in headers and footers, e.g. {pdf.author}. See guide for example_source.",
    inspect_description: "Inspect one Linje Writer draft or saved document. Check details.structure for rendered title and contents pages, plus headings, words, settings and optional details.field_suggestions for literal header or footer text that could use metadata.",
    example_source: r#"<!-- linje:document
{"document_style":"contemporary","numbered_headings":true,"pdf_metadata":{"title":"Field notes","author":"Example author"},"header":{"left":"{pdf.title}","right":"{pdf.author}"},"footer":{"right":"Page {page} of {pages}"}}
-->

# Observations

The tide covered the lower steps by noon.
"#,
    compose: |source, path| {
        let mut doc = Document::from_markdown(source);
        doc.path = Some(path.to_owned());
        let blocks = markdown::parse(&doc.text, Some(path));
        let content = markdown::EditorContent::from_blocks(&blocks);
        let mut issues = export::issues(&doc, &blocks, None);
        let paper = paper::Paper::compose(&doc, &blocks, &paper::today(), None, None);
        if let Some(e) = paper.cover_error() {
            issues.insert(e.to_string());
        }
        let headings: Vec<_> = content
            .headings
            .iter()
            .map(|h| json!({"title": h.title, "level": h.level}))
            .collect();
        let structure = paper.inspect_structure();
        Ok(mcp::Output {
            paper,
            issues: issues.into_iter().collect(),
            details: json!({
                "settings":doc.settings.markdown_settings()?, "structure":structure,
                "words":content.word_count, "headings":headings,
                "field_suggestions":field_suggestions(&doc),
            }),
        })
    },
};
pub fn serve() -> io::Result<()> {
    mcp::Server {
        name: env!("CARGO_PKG_NAME"),
        version: env!("CARGO_PKG_VERSION"),
        instructions: "Linje Writer creates standalone Markdown documents and PDFs. For a writing request, you draft the requested prose in Markdown and pass it as source. No existing file or Binder project is needed. \
            Start with guide. Use native styles, headings, contents, notes and page fields. Reuse metadata such as {pdf.author} in headers and footers. Check details.field_suggestions and preserve intentional fixed wording. \
            Use inspect_document, validate and preview. Create a requested .md with save_document and use that path and revision for export_pdf. For edits preserve the linje:document comment and use patch_document with revision. Use local PNG, JPEG or WebP images up to 128 MiB in the workspace, with alternative text in brackets and an optional quoted caption after the file path. Keep existing note labels and their placement overrides. Choose an unused label for each new note. For manual renaming, place the caret in a reference or definition and use the Notes pencil in Writer to update references and placement together.",
        catalog: EDITOR.catalog(),
        call: |root, name, args| EDITOR.call(root, name, args),
    }
    .serve()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_suggests_only_unique_literals_from_effective_metadata() {
        let doc = Document::from_markdown(
            r#"<!-- linje:document
{"pdf_metadata":{"title":"Annual report","author":"Local","organization":"North","subject":"North","number":"X-42","revision":"1.2"},
"studio":{"document_control":true,"author":"Åse"},
"header":{"left":"Annual","center":"Local","right":"Åse"},
"footer":{"left":"North","center":"X-42","right":"Rev. 1.2 · {page}"}}
-->

Test"#,
        );
        assert_eq!(
            field_suggestions(&doc),
            vec![
                json!({"field":"header.right","token":"{pdf.author}"}),
                json!({"field":"footer.center","token":"{pdf.number}"}),
            ]
        );
        assert_eq!(doc.settings.pdf_metadata.author, "Local");
        assert!(!doc.dirty());
    }

    #[test]
    fn inspection_distinguishes_rendered_pages_from_settings() {
        let inspect = |source| {
            (EDITOR.compose)(source, std::path::Path::new("Example.md"))
                .unwrap()
                .details
        };
        let empty = inspect("<!-- linje:contents -->\n\n### Too deep");
        assert_eq!(empty["settings"]["contents_depth"], 2);
        assert_eq!(empty["settings"]["document_style"], "contemporary");
        assert_eq!(
            empty["structure"],
            json!({"title_pages":[], "contents_pages":[]})
        );
        let repeated = inspect(
            "<!-- linje:title 1 -->\n\n<!-- linje:contents 3 -->\n\n### Detail\n\n<!-- linje:title 1 -->",
        );
        assert_eq!(repeated["structure"]["contents_pages"], json!([2]));
        assert_eq!(
            repeated["structure"]["title_pages"],
            json!([
                {"number":1,"first_page":1,"last_page":1},
                {"number":1,"first_page":3,"last_page":3}
            ])
        );
        for key in ["title_page", "contents", "contents_own_page"] {
            assert!(repeated["settings"].get(key).is_none());
        }
    }

    #[test]
    fn mcp_keeps_dynamic_and_escaped_fields_literal() {
        let mut doc = Document::from_markdown(EDITOR.example_source);
        assert_eq!(doc.settings.header.right, "{pdf.author}");
        assert!(field_suggestions(&doc).is_empty());
        doc.settings.pdf_metadata.author = "{pdf.author}".into();
        doc.settings.footer.left = "{{pdf.author}".into();
        doc.settings.pdf_metadata.subject = "{{pdf.author}".into();
        assert!(field_suggestions(&doc).is_empty());
    }
}
