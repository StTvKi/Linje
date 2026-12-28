//! Share the current document by changing recognised ranges of the original
//! Markdown. Rebuilding the body from rendered spans would lose source text.
use crate::{
    document::{Document, TitlePage},
    locale::pick as tr,
    markdown::{self, BlockKind, Element, ImageSource, Span},
    mermaid::Routing,
    sheet,
};
use std::{collections::BTreeSet, ops::Range, path::PathBuf};

#[derive(Default)]
pub struct Export {
    pub text: String,
    pub sources: Vec<PathBuf>,
    warnings: BTreeSet<&'static str>,
}

impl Export {
    pub fn warning(&self) -> Option<String> {
        (!self.warnings.is_empty()).then(|| {
            self.warnings
                .iter()
                .copied()
                .collect::<Vec<_>>()
                .join("\n\n")
        })
    }

    fn title(&mut self, page: &TitlePage) -> String {
        if page.imported().is_some() {
            self.warnings.insert(tr(
                "The linked PDF cover will be omitted. Export PDF to include it.",
                "Den tilkoblede PDF-forsiden utelates. Eksporter PDF for å få den med.",
            ));
            // Inactive text behind a PDF cover can be private or obsolete.
            return String::new();
        }
        let mut parts = Vec::new();
        for (prefix, field) in [
            ("# ", &page.title),
            ("", &page.subtitle),
            ("", &page.details),
        ] {
            if field.trim().is_empty() {
                continue;
            }
            let mut part = prefix.to_owned();
            for (i, line) in field.trim().lines().enumerate() {
                if i > 0 {
                    part.push_str("  \n");
                }
                for ch in line.trim().chars() {
                    if "\\`*_{}[]<>#|~$".contains(ch) {
                        part.push('\\');
                    }
                    part.push(ch);
                }
            }
            parts.push(part);
        }
        parts.join("\n\n")
    }
}

type Edits = Vec<(Range<usize>, String)>;

fn table_values(at: usize, line: &str, depth: usize, cells: &[Vec<Span>], edits: &mut Edits) {
    if !line.contains('=') {
        return;
    }
    // Match the quote prefixes stripped by markdown::calculate_tables.
    let mut row = line.trim_start();
    for _ in 0..depth {
        row = row.strip_prefix('>').unwrap_or(row).trim_start();
    }
    let offset = at + line.len() - row.len();
    let mut cells = cells.iter();
    sheet::visit_fields(row, |range| {
        if let Some([result]) = cells.next().map(Vec::as_slice)
            && row[range.clone()].starts_with('=')
        {
            edits.push((
                offset + range.start..offset + range.end,
                result.text.clone(),
            ));
        }
    });
}

fn image_width(source: &str, bytes: &[usize], span: &Span) -> Option<Range<usize>> {
    let width = span.image_width?;
    let range = span.source.as_ref()?;
    let start = *bytes.get(range.start)?;
    let end = *bytes.get(range.end)?;
    // Foundation reports the description, pulldown-cmark the entire image.
    let raw = source.get(start..end)?;
    let (at, label) = if let Some(rest) = raw.strip_prefix("![") {
        (start + 2, &rest[..markdown::image_label_end(rest)?])
    } else {
        (start, raw)
    };
    let (text, value) = label.strip_suffix('}')?.rsplit_once(" {width=")?;
    if value.parse::<u32>().ok()?.min(3000) as f64 != width {
        return None;
    }
    Some(at + text.len()..at + label.len())
}

fn remove_routing(source: &str, range: Range<usize>, edits: &mut Edits) {
    let mut lines = source[range.clone()].split_inclusive('\n');
    let mut at = range.start + lines.next().unwrap_or("").len();
    let Some(header) = lines.find(|line| {
        at += line.len();
        !line.trim().is_empty()
    }) else {
        return;
    };
    if !matches!(
        header.split_whitespace().next(),
        Some("graph" | "flowchart")
    ) {
        return;
    }
    for line in lines {
        if line.trim().is_empty() {
            at += line.len();
            continue;
        }
        if Routing::read(&mut std::iter::once(line).peekable()) != Routing::Orthogonal {
            edits.push((at..at + line.len(), String::new()));
        }
        break;
    }
}

pub fn export(doc: &Document) -> Result<Export, &'static str> {
    // Document.text already excludes the settings comment, including unknown
    // extensions and Binder fields. Do not accidentally share malformed JSON.
    let source = &doc.text;
    if source.trim_start().starts_with("<!-- linje:document") {
        return Err(tr(
            "Check the unrecognised Linje settings at the start of the document before sharing.",
            "Kontroller de ukjente Linje-innstillingene først i dokumentet før du deler det.",
        ));
    }
    let settings = &doc.settings;
    let mut out = Export::default();
    out.sources.extend(doc.path.iter().cloned());
    out.sources.extend(
        settings
            .titles()
            .filter_map(|t| t.pdf.as_ref()?.resolve(doc.path.as_deref()).ok()),
    );
    if settings.title_page.enabled {
        out.text = out.title(&settings.title_page);
        if !out.text.is_empty() && !source.is_empty() {
            out.text.push_str("\n\n");
        }
    }
    let blocks = markdown::parse_shared(source, doc.path.as_deref());
    let mut bytes = markdown::character_offsets(source);
    bytes.push(source.len());
    let mut edits = Edits::new();
    let mut contents = settings.contents;
    for block in blocks.iter() {
        let cells = match &block.kind {
            BlockKind::TableRow { cells, .. } => cells.as_slice(),
            _ => &[],
        };
        for span in block.spans.iter().chain(cells.iter().flatten()) {
            if let Some(image) = &span.image {
                if let ImageSource::Local(path) = image {
                    out.sources.push(path.clone());
                }
                if !matches!(image, ImageSource::Remote(_)) {
                    out.warnings.insert(tr(
                        "Local images remain links. Move the images with the Markdown file.",
                        "Lokale bilder beholdes som lenker. Flytt bildene sammen med Markdown-filen.",
                    ));
                }
                if let Some(range) = image_width(source, &bytes, span) {
                    edits.push((range, String::new()));
                }
            }
        }
        let Some(&at) = block.source_start.and_then(|i| bytes.get(i)) else {
            continue;
        };
        if let Some(target) = block.tracking
            && target.value.is_some()
        {
            edits.push((bytes[target.start]..at, String::new()));
        }
        let line = source[at..].lines().next().unwrap_or("");
        match &block.kind {
            BlockKind::PageBreak | BlockKind::Title(_) | BlockKind::Contents { .. } => {
                contents |= matches!(block.kind, BlockKind::Contents { .. });
                let text = block
                    .title_number()
                    .map(|n| out.title(settings.title(n)))
                    .unwrap_or_default();
                if line.trim().starts_with("<!-- linje:") && line.trim_end().ends_with("-->") {
                    let mut end = at + line.len();
                    // Drop an empty marker paragraph without joining adjacent prose.
                    if text.is_empty() && (at == 0 || source[..at].ends_with("\n\n")) {
                        let rest = &source[end..];
                        end += rest.len() - rest.trim_start_matches('\n').len();
                    }
                    edits.push((at..end, text));
                }
            }
            BlockKind::Heading(_) if block.heading_number.is_none() || block.omit_from_contents => {
                let raw = line.trim_end();
                let before = raw.trim_end_matches('#');
                let end = if before.ends_with([' ', '\t']) {
                    before.trim_end()
                } else {
                    raw
                };
                let mut label = end;
                while let Some(prefix) = label
                    .strip_suffix("{-}")
                    .or_else(|| label.strip_suffix("{-toc}"))
                    && prefix.ends_with([' ', '\t'])
                {
                    label = prefix.trim_end();
                }
                edits.push((at + label.len()..at + end.len(), String::new()));
            }
            BlockKind::TableRow { header: false, .. } => {
                if block.calculation_error.is_some() {
                    out.warnings.insert(tr(
                        "Some table formulas have errors. The copy will show error codes in those cells.",
                        "Noen tabellformler har feil. Kopien viser feilkoder i disse cellene.",
                    ));
                }
                table_values(at, line, block.quote_depth, cells, &mut edits);
            }
            _ => {}
        }
    }
    if contents || settings.numbered_headings {
        out.warnings.insert(tr(
            "Generated contents lists and automatic heading numbers are omitted. The headings are kept.",
            "Genererte innholdsfortegnelser og automatisk nummerering utelates. Overskriftene beholdes.",
        ));
    }
    if [&settings.header, &settings.footer].iter().any(|fields| {
        [&fields.left, &fields.center, &fields.right]
            .iter()
            .any(|v| !matches!(v.trim(), "" | "{page}" | "{pages}"))
    }) {
        out.warnings.insert(tr(
            "Header and footer text will be omitted.",
            "Topptekst og bunntekst utelates.",
        ));
    }
    if source.contains("%% linje:routing ") {
        for target in markdown::editor_targets(source, &blocks) {
            if target.kind == Element::Diagram {
                remove_routing(source, target.bytes, &mut edits);
            }
        }
    }
    edits.sort_unstable_by_key(|(range, _)| range.start);
    let mut cursor = 0;
    for (range, value) in edits {
        let Some(before) = source.get(cursor..range.start) else {
            return Err(tr(
                "Overlapping Markdown changes. Check the source.",
                "Overlappende endringer i Markdown. Kontroller kilden.",
            ));
        };
        out.text.push_str(before);
        out.text.push_str(&value);
        cursor = range.end;
    }
    out.text.push_str(&source[cursor..]);
    if out.text.trim().is_empty() {
        return Err(tr(
            "There is no Markdown text to share.",
            "Det er ingen Markdown-tekst å dele.",
        ));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_tracking_removes_only_active_markers() {
        let source = "Øy\n\n<!-- linje:tracking 4.0% -->\n\n## Plan\n\n<!-- linje:tracking 0% -->\nText\n\n~~~\n<!-- linje:tracking 1% -->\n~~~\n\n<!-- linje:tracking 99% -->\n\nEnd";
        let copy = export(&Document::from_markdown(source)).unwrap();
        assert_eq!(
            copy.text,
            source
                .replace("<!-- linje:tracking 4.0% -->\n\n", "")
                .replace("<!-- linje:tracking 0% -->\n", "")
        );
    }

    #[test]
    fn strips_only_writer_markup_and_keeps_authored_markdown() {
        let source = r#"<!-- linje:document
{"studio":{"author":"Private"},"custom":"private"}
-->

# Øvelse 🧭 {-toc} {-} ###

<!-- linje:contents local 2 | Deler -->

<!-- linje:pagebreak -->

## Del {-}

![Ferga ø {width=240}](foto.png "Caption")

Tekst med `{-toc}`, **fet**, $x^2$, [lenke](#del) og note[^k].

$$
\frac{1}{2}
$$

```mermaid
flowchart TD
%% linje:routing curved
%% My comment
A([Start]) --> B([Done])
```

<!-- another comment -->

[^k]: Kilde"#;
        let doc = Document::from_markdown(source);
        let copy = export(&doc).unwrap();
        assert!(copy.warning().is_some());
        assert!(copy.text.starts_with("# Øvelse 🧭 ###"), "{}", copy.text);
        assert!(copy.text.contains("## Del\n"));
        assert!(
            copy.text.contains("![Ferga ø](foto.png \"Caption\")"),
            "{}",
            copy.text
        );
        assert!(!copy.text.contains("linje:"));
        assert!(!copy.text.contains("private"));
        assert!(copy.text.ends_with(
            &source[source.find("Tekst").unwrap()..].replace("%% linje:routing curved\n", "")
        ));
        assert!(!doc.dirty());
    }

    #[test]
    fn calculations_replace_only_the_actual_formula_in_each_row() {
        let raw = r#"Øvelse

| Navn | Antall | Pris | Sum |
| ---- | ---: | ---: | ---: |
| **Fisk** \| kjøtt | 5 | 10 |  =B1*C1  |
| `=1+2` | 3 | 20 | =B2*C2 |
| Sum | | | =SUM(D1:D2) |

Etterpå

A | B
---|---
3 | =A1*4
"#;
        let copy = export(&Document::from_markdown(raw)).unwrap();
        assert_eq!(
            copy.text,
            raw.replace("=B1*C1", "50")
                .replace("=B2*C2", "60")
                .replace("=SUM(D1:D2)", "110")
                .replace("=A1*4", "12")
        );
        assert!(copy.warning().is_none());
        let broken = export(&Document::from_markdown("| A |\n|---|\n| =1/0 |")).unwrap();
        assert!(broken.warning().is_some());
        assert!(broken.text.contains("#DIV/0!"), "{}", broken.text);
    }

    #[test]
    fn blank_markers_and_multiple_tables_do_not_disrupt_reading_order() {
        let raw = "<!-- linje:contents -->\n\n# Øvelse\n\n<!-- linje:pagebreak -->\n\n| A | B |\n|---|---|\n| 3 | =A1+4 |\n\n> | A | B |\n> |---|---|\n> | 2 | =A1*4 |\n\n~~~mermaid\ngraph LR\n%% linje:routing rounded\nA --> B\n~~~";
        let copy = export(&Document::from_markdown(raw)).unwrap();
        assert_eq!(
            copy.text,
            "# Øvelse\n\n| A | B |\n|---|---|\n| 3 | 7 |\n\n> | A | B |\n> |---|---|\n> | 2 | 8 |\n\n~~~mermaid\ngraph LR\nA --> B\n~~~"
        );
    }

    #[test]
    fn code_examples_and_unknown_comments_stay_literal() {
        let raw = r#"# Literal `{-}`

<!-- Author's comment -->

````md
# Title {-toc}
<!-- linje:pagebreak -->
<!-- linje:title 1 -->
![A {width=40}](x.png)
| A |
|---|
| =2*2 |
```mermaid
flowchart LR
%% linje:routing curved
A --> B
```
````

~~~mermaid
graph LR
%% linje:routing future
A --> B
~~~
"#;
        let copy = export(&Document::from_markdown(raw)).unwrap();
        assert_eq!(copy.text, raw);
        assert!(copy.warning().is_none());
    }

    #[test]
    fn exports_front_and_placed_titles_but_never_hidden_fields() {
        let mut doc = Document::from_markdown(
            "Intro\n\n<!-- linje:title 1 -->\n\nText\n\n<!-- linje:title 2 -->\n",
        );
        doc.settings.title_page = TitlePage {
            enabled: true,
            title: "Årsrapport".into(),
            subtitle: "A * B".into(),
            details: "En\nTo".into(),
            ..Default::default()
        };
        doc.settings.title_pages.insert(
            1,
            TitlePage {
                enabled: true,
                title: "Del 1".into(),
                ..Default::default()
            },
        );
        doc.settings.title_pages.insert(
            2,
            TitlePage {
                enabled: true,
                title: "Hidden".into(),
                pdf: Some(crate::document::PdfCover {
                    path: "cover.pdf".into(),
                    sha256: String::new(),
                }),
                ..Default::default()
            },
        );
        doc.settings.title_pages.insert(
            3,
            TitlePage {
                title: "Unused".into(),
                ..Default::default()
            },
        );
        let copy = export(&doc).unwrap();
        assert!(
            copy.text
                .starts_with("# Årsrapport\n\nA \\* B\n\nEn  \nTo\n\nIntro\n\n# Del 1\n\nText"),
            "{}",
            copy.text
        );
        assert!(
            !copy.text.contains("Hidden")
                && !copy.text.contains("Unused")
                && !copy.text.contains("linje:")
        );
        assert!(copy.warning().unwrap().contains("PDF"));
        for invalid in [
            "",
            "<!-- linje:pagebreak -->",
            "<!-- linje:document\n{broken}\n-->\n\nText",
        ] {
            assert!(export(&Document::from_markdown(invalid)).is_err());
        }
    }
}
