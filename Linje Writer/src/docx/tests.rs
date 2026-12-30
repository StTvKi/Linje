use super::*;
use ark_desktop::paper::Geometry;

const M: &str = "http://schemas.openxmlformats.org/officeDocument/2006/math";

fn twips(points: f64) -> u32 {
    (points * 20.).round() as u32
}

fn export(doc: &Document, language: Option<&str>) -> io::Result<Vec<u8>> {
    super::export(doc, language, &ImageSet::default()).map(|package| package.bytes)
}

// Store writes uncompressed entries. Read only the part under test so a
// character in a checksum, offset or embedded image cannot affect assertions.
fn xml_part<'a>(mut bytes: &'a [u8], name: &str) -> &'a str {
    while bytes.starts_with(b"PK\x03\x04") {
        let size = u32::from_le_bytes(bytes[18..22].try_into().unwrap()) as usize;
        let name_end = 30 + u16::from_le_bytes(bytes[26..28].try_into().unwrap()) as usize;
        let start = name_end + u16::from_le_bytes(bytes[28..30].try_into().unwrap()) as usize;
        if &bytes[30..name_end] == name.as_bytes() {
            return std::str::from_utf8(&bytes[start..start + size]).unwrap();
        }
        bytes = &bytes[start + size..];
    }
    panic!("Missing {name}");
}

fn sample() -> Document {
    Document::from_markdown(
        r#"<!-- linje:document
{"layout":{"landscape":true},"header":{"left":"{pdf.title}","right":"{pdf.number} · Rev. {pdf.revision}"},"footer":{"left":"{{page} Av {pdf.author}","right":"Side {page} av {pages}"},"pdf_metadata":{"title":"Et år & en dag","author":"Bjørn {page}","number":"P-24","revision":"old"},"studio":{"document_control":true,"revision":"1.2"}}
-->

# Plan

Ærlig **tekst** og *kursiv*. [Linje](https://example.org/linje?a=1&b=2) [Del](#del)

> [!NOTE]
> Les dette.

- Mål
- Tiltak

| Navn | Antall |
| --- | ---: |
| Brød | 25 |

<!-- linje:pagebreak -->

## Del

Høst[^kilde].

[^kilde]: Et notat
"#,
    )
}

#[test]
fn docx_preserves_editable_structure_and_word_fields() {
    let doc = sample();
    let bytes = export(&doc, Some("nb")).unwrap();
    assert!(bytes.starts_with(b"PK\x03\x04"));
    assert_eq!(doc.settings.pdf_metadata.revision, "old");
    assert!(!doc.dirty());
    // Stored ZIP parts can also be inspected on machines without an office suite.
    let text = String::from_utf8_lossy(&bytes);
    // The relationship type and the XML namespace have different URIs.
    for expected in [
        r#"xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties""#,
        r#"Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties""#,
        r#"<w:pStyle w:val="Heading2"/>"#,
        "<w:b/>",
        "<w:i/>",
        "Merknad",
        r#"w:anchor="Heading1""#,
        "a=1&amp;b=2",
        "w:tblHeader",
        "w:tblGrid",
        "w:tc",
        "Brød",
        "w:footnoteReference",
        "Et notat",
        r#"w:type="page""#,
        r#"w:orient="landscape""#,
        " PAGE ",
        " NUMPAGES ",
        "{page}",
        "Bjørn {page}",
        "P-24",
        "Et år &amp; en dag",
        "1.2",
        "nb-NO",
    ] {
        assert!(text.contains(expected), "{expected}");
    }
    assert!(!text.contains("linje:document") && !text.contains("old</w:t>"));
    assert_eq!(text.matches(" PAGE ").count(), 1);
    save_sample("Plan ø.docx", &bytes);
}

fn save_sample(name: &str, bytes: &[u8]) {
    if let Some(folder) = std::env::var_os("ARK_DOCX_SAMPLES") {
        let path = std::path::PathBuf::from(folder).join(name);
        std::fs::File::create_new(path)
            .and_then(|mut file| std::io::Write::write_all(&mut file, bytes))
            .unwrap();
    }
}

#[test]
fn docx_rejects_incomplete_conversions_and_does_not_fetch_images() {
    for source in [
        "![Alt](missing.png)",
        "![Alt](https://example.org/image.png)",
        "$$\\unknown{x}$$",
        "[See](file:///tmp/secret)",
        "\x60\x60\x60mermaid\nclassDiagram\n A --> B\n\x60\x60\x60",
    ] {
        assert!(
            export(&Document::from_markdown(source), None).is_err(),
            "{source}"
        );
    }
    let mut doc = sample();
    doc.settings.title_page.enabled = true;
    doc.settings.title_page.pdf = Some(ark_desktop::document::PdfCover {
        path: "cover.pdf".into(),
        sha256: String::new(),
    });
    assert!(export(&doc, None).is_err());
    doc.settings.title_page.enabled = false;
    assert!(export(&doc, None).is_ok());
}

#[test]
fn docx_keeps_blank_documents_editable() {
    let bytes = export(&Document::default(), Some("en")).unwrap();
    assert!(String::from_utf8_lossy(&bytes).contains("<w:body><w:p/><w:sectPr>"));
}

#[test]
fn docx_embeds_pixels_once_with_separate_descriptions_sizes_and_captions() {
    use eframe::icon_data::IconDataExt;
    use std::fs;
    let folder = std::env::temp_dir().join(format!("Linje Writer bilde ø {}", std::process::id()));
    fs::create_dir(&folder).unwrap();
    let image = folder.join("Blå sjø.png");
    let pixels = eframe::egui::IconData {
        rgba: [25, 115, 190, 180].repeat(240 * 120),
        width: 240,
        height: 120,
    };
    let mut png = pixels.to_png_bytes().unwrap();
    png.extend_from_slice(b"private-camera-info");
    fs::write(&image, png).unwrap();
    let path = folder.join("Rapport.md");
    let src = ark_desktop::writing::image_destination(&image, Some(&path));
    fs::write(
        &path,
        format!(
            r#"# Havet

![Bølger & skum {{width=100}}]({src})

*Figur 1. Langs kysten*

![Havblikk]({src})

![]({src})

En kilde[^k].

[^k]: [Les mer](https://example.org/sea?a=1&b=2)
"#
        ),
    )
    .unwrap();
    let doc = Document::load(path.clone()).unwrap();
    let package = super::export(&doc, Some("nb"), &ImageSet::default()).unwrap();
    assert_eq!(package.sources.len(), 2);
    assert!(
        package
            .sources
            .iter()
            .any(|p| ark_desktop::file_io::same_path(p, &image))
    );
    assert!(!doc.dirty());
    let bytes = &package.bytes;
    let text = String::from_utf8_lossy(bytes);
    for item in [
        r#"Extension="png" ContentType="image/png""#,
        r#"descr="Bølger &amp; skum""#,
        r#"<wp:extent cx="1270000" cy="635000"/>"#,
        r#"<wp:extent cx="3048000" cy="1524000"/>"#,
        r#"<wp:docPr id="3""#,
        "adec:decorative",
        "word/_rels/footnotes.xml.rels",
        "example.org/sea?a=1&amp;b=2",
        "Figur 1. Langs kysten",
        r#"w:pStyle w:val="Caption""#,
        ">Havblikk</w:t>",
    ] {
        assert!(text.contains(item), "{item}");
    }
    assert_eq!(text.matches(r#"w:pStyle w:val="Caption""#).count(), 2);
    assert_eq!(text.matches("Bølger").count(), 1);
    assert_eq!(text.matches("r:embed=\"image1\"").count(), 3);
    assert_eq!(text.matches("Target=\"media/image1.png\"").count(), 1);
    for private in ["Blå", "private-camera-info", "file://", "{width="] {
        assert!(!text.contains(private));
    }
    let start = bytes
        .windows(8)
        .position(|s| s == b"\x89PNG\r\n\x1a\n")
        .unwrap();
    assert_eq!(
        eframe::icon_data::from_png_bytes(&bytes[start..])
            .unwrap()
            .rgba,
        pixels.rgba
    );
    save_sample("Havet ø.docx", bytes);
    fs::write(&image, b"broken").unwrap();
    assert!(export(&doc, None).is_err());
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn docx_uses_only_approved_remote_pixels_and_preserves_inline_text() {
    let url = "https://example.org/private-photo.png";
    let doc = Document::from_markdown(&format!(
        "Start ![Foto {{width=48}}]({url}) slutt\n\n| Navn | Symbol |\n| --- | --- |\n| Hav | ![Hav]({url}) |"
    ));
    assert!(export(&doc, None).is_err());
    let approved = ImageSet::fixture(url);
    let output = super::export(&doc, None, &approved).unwrap();
    let xml = String::from_utf8_lossy(&output.bytes);
    assert!(xml.contains("descr=\"Foto\""));
    assert!(!xml.contains("example.org") && !xml.contains("TargetMode=\"External\""));
    let drawing = xml.find("<w:drawing>").unwrap();
    assert!(xml[..drawing].contains("Start") && xml[drawing..].contains("slutt"));
    let table = xml
        .split_once("<w:tbl>")
        .unwrap()
        .1
        .split_once("</w:tbl>")
        .unwrap()
        .0;
    assert!(table.contains(r#"descr="Hav""#));
    let width = table
        .split_once(r#"<wp:extent cx=""#)
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap()
        .parse::<u32>()
        .unwrap();
    let area = Geometry::new(&doc.settings);
    assert!(width > 0 && width < ((area.right - area.left) * 12700. / 2.) as u32);
    assert!(output.sources.is_empty());
    assert!(export(&doc, None).is_err());
}

#[test]
fn docx_body_and_footnote_relationships_resolve_independently() {
    let url = "https://example.org/figure.png";
    let doc = Document::from_markdown(&format!(
        "[Info](https://example.org/body) ![Foto]({url}) tekst[^a].\n\n[^a]: [Kilde](https://example.org/note) ![Kart]({url})"
    ));
    let output = super::export(&doc, None, &ImageSet::fixture(url)).unwrap();
    let xml = String::from_utf8_lossy(&output.bytes);
    assert_eq!(xml.matches("Target=\"media/image1.png\"").count(), 2);
    assert_eq!(xml.matches("Id=\"link1\"").count(), 2);
    assert!(xml.contains("descr=\"Kart\""));
    assert!(!xml.contains("image2.png"));
    save_sample("Kilder.docx", &output.bytes);
}

fn report() -> Document {
    let mut doc = Document::from_markdown(
        "# Første del\n\nStart her.\n\n### Detalj\n\n## Resultat\n\nTall og tekst.\n\n# Første del\n\nSlutt.",
    );
    let s = &mut doc.settings;
    s.title_page.enabled = true;
    s.title_page.title = "Nordlys & hav".into();
    s.title_page.subtitle = "Prosjektrapport".into();
    s.title_page.details = "Versjon 1.2\n\nØya <vest>".into();
    s.contents = true;
    s.contents_title = " Innhold & oversikt ".into();
    s.contents_own_page = true;
    s.contents_depth = ark_desktop::document::ContentsDepth::ALL[1];
    s.numbered_headings = true;
    s.header.left = "Nordlys".into();
    s.header.show_on_title_page = true;
    s.footer.right = "Side {page} av {pages}".into();
    s.footer.show_on_contents = true;
    doc
}

#[test]
fn skipped_heading_numbers_match_the_cached_word_contents() {
    let mut doc = Document::from_markdown(
        "# Plan {-toc}\n\n## Intro {-}\n\n### Purpose\n\n## Strategy\n\n# End {-toc} {-}\n\n## More",
    );
    doc.settings.numbered_headings = true;
    doc.settings.contents = true;
    doc.settings.contents_depth = ark_desktop::document::ContentsDepth::ALL[2];
    let bytes = export(&doc, Some("en")).unwrap();
    let xml = xml_part(&bytes, "word/document.xml");
    for label in ["1.1", "1.2", "2"] {
        assert_eq!(xml.matches(&format!(">{label} </w:t>")).count(), 2);
    }
    assert_eq!(xml.matches(">1 </w:t>").count(), 1);
    assert_eq!(xml.matches(">Intro</w:t>").count(), 2);
    assert!(!xml.contains("{-"));
}

#[test]
fn individual_list_fields_and_excluded_styles_are_written_to_word() {
    let doc = Document::from_markdown(
        "<!-- linje:contents 1 | First -->\n\n# Main\n\n<!-- linje:contents local 3 | Second -->\n\n## Private {-toc}\n\n### Child\n\n# Final {-toc} {-}",
    );
    let bytes = export(&doc, Some("nb")).unwrap();
    let xml = xml_part(&bytes, "word/document.xml");
    let styles = xml_part(&bytes, "word/styles.xml");
    save_sample("Valgte overskrifter.docx", &bytes);
    assert!(xml.contains(r#"TOC \o "1-1""#) && xml.contains(r#"\o "1-3""#));
    assert!(xml.contains("First") && xml.contains("Second") && xml.contains("LinjeSection"));
    assert_eq!(xml.matches("Private").count(), 1);
    assert_eq!(xml.matches("Child").count(), 2);
    assert_eq!(xml.matches("Final").count(), 1);
    assert!(!xml.contains("{-"));
    for level in [1, 2] {
        let id = format!("LinjeNoToc{level}");
        assert!(xml.contains(&id));
        let style = styles
            .split_once(&id)
            .unwrap()
            .1
            .split("</w:style>")
            .next()
            .unwrap();
        assert!(!style.contains("outlineLvl"));
    }
}

#[test]
fn editorial_opening_headline_remains_an_editable_single_column_word_heading() {
    let mut doc = Document::from_markdown(
        "<!-- linje:title 1 -->\n\n<!-- linje:contents | Innhold -->\n\n<!-- linje:pagebreak -->\n\n# Overordnet metode for testing av programvare\n\n## Innledning\n\nTekst.",
    );
    doc.settings.document_style = Some(ark_desktop::document::DocumentStyle::Editorial);
    doc.settings.title_mut(1).title = "Forside".into();
    let bytes = export(&doc, Some("nb")).unwrap();
    let xml = xml_part(&bytes, "word/document.xml");
    assert!(!xml.contains("<w:cols"));
    let (front, body) = xml.split_once(r#"<w:pStyle w:val="Heading1"/>"#).unwrap();
    assert!(front.contains("Forside") && front.contains("TOC "));
    let (heading, rest) = body.split_once("</w:p>").unwrap();
    assert!(heading.contains("Overordnet metode for testing av programvare"));
    assert!(!heading.contains("<w:ind ") && !heading.contains("<w:br"));
    assert!(rest.contains(r#"<w:pStyle w:val="Heading2"/>"#));
    save_sample("Editorial opening.docx", &bytes);
}

#[test]
fn placed_title_and_scoped_contents_use_separate_word_sections() {
    let mut doc = report();
    *doc.settings.title_mut(1) = std::mem::take(&mut doc.settings.title_page);
    let next = doc.settings.title_mut(2);
    next.title = "Next".into();
    next.subtitle = "Subtitle".into();
    next.details = "More".into();
    doc.text="Foreword\n\n<!-- linje:title 1 -->\n\n<!-- linje:pagebreak -->\n\n<!-- linje:contents -->\n\n<!-- linje:pagebreak -->\n\n# Main\n\n<!-- linje:contents local -->\n\n## In scope\n\n<!-- linje:title 2 -->\n\n# Outside".into();
    let bytes = export(&doc, Some("nb")).unwrap();
    let xml = xml_part(&bytes, "word/document.xml");
    let sections: Vec<_> = xml.split("</w:sectPr>").collect();
    assert_eq!(sections.len(), 7);
    assert!(sections[0].contains("Foreword") && sections[0].contains("footerReference"));
    assert!(sections[1].contains("Nordlys &amp; hav") && sections[1].contains("blankfooter"));
    assert!(sections[2].contains("blankheader") && sections[2].contains("Outside"));
    assert!(
        sections[3].contains(r"TOC \b LinjeSection")
            && sections[3].contains("In scope")
            && !sections[3].contains("Outside")
    );
    assert!(
        sections[4].contains("Next")
            && sections[4].contains("Subtitle")
            && sections[4].contains("More")
    );
    assert!(sections[5].contains("Outside") && !sections[5].contains("blankfooter"));
    assert_eq!(xml.matches(" TOC ").count(), 2);
    assert!(!xml.contains("w:br w:type=\"page\""));
    save_sample("Innhold.docx", &bytes);

    doc.settings.title_mut(2).title = "Tillegg ø".into();
    let bytes = export(&doc, Some("nb")).unwrap();
    let xml = xml_part(&bytes, "word/document.xml");
    assert!(xml.contains("Tillegg ø") && xml.contains("Nordlys &amp; hav"));
    doc.settings.title_mut(2).enabled = true;
    doc.settings.title_mut(2).pdf = Some(crate::document::PdfCover {
        path: "a.pdf".into(),
        sha256: String::new(),
    });
    assert!(export(&doc, Some("nb")).is_err());
}

#[test]
fn docx_title_and_native_contents_preserve_depth_bookmarks_and_section_margins() {
    let doc = report();
    let bytes = export(&doc, Some("nb")).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    let body = text
        .split_once("<w:body>")
        .unwrap()
        .1
        .split_once("</w:body>")
        .unwrap()
        .0;
    let sections: Vec<_> = body.split("</w:sectPr>").collect();
    assert_eq!(sections.len(), 4);
    let (cover, contents, body) = (sections[0], sections[1], sections[2]);
    for value in [
        "Nordlys &amp; hav",
        "Prosjektrapport",
        "Versjon 1.2",
        "Øya &lt;vest&gt;",
        "w:headerReference",
        "w:vAlign",
    ] {
        assert!(cover.contains(value), "{value}");
    }
    assert!(!cover.contains("w:footerReference"));
    assert_eq!(cover.matches(r#"w:pStyle w:val="TitleDetails""#).count(), 1);
    assert!(cover.contains("Versjon 1.2</w:t><w:br/><w:br/>"));
    assert!(contents.contains("Innhold &amp; oversikt"));
    assert!(contents.contains(r#" TOC \o "1-2" \h \z "#));
    assert!(contents.contains("blankheader") && contents.contains("w:footerReference"));
    assert!(contents.contains(">1 ") && contents.contains("Resultat"));
    assert!(!contents.contains("Detalj"));
    for id in [0, 2, 3] {
        assert!(contents.contains(&format!(r#"w:anchor="Heading{id}""#)));
    }
    assert_eq!(contents.matches("<w:hyperlink ").count(), 3);
    assert!(
        body.contains("Detalj")
            && body.contains("w:footerReference")
            && body.contains("w:headerReference")
    );
    assert!(text.contains(r#"<w:updateFields w:val="true"/>"#));
    assert!(text.contains(r#"Target="settings.xml""#));
    save_sample("Rapport ø.docx", &bytes);
}

#[test]
fn docx_shared_contents_uses_first_page_fields_and_omits_empty_contents() {
    let mut doc = report();
    doc.settings.contents_own_page = false;
    doc.settings.title_page.enabled = false;
    doc.settings.contents_depth = ark_desktop::document::ContentsDepth::ALL[0];
    doc.settings.contents_title.clear();
    let bytes = export(&doc, None).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains(doc.settings.contents_label()));
    assert!(text.contains(r#" TOC \o "1-1" \h \z "#));
    assert!(text.contains(r#"w:leader="dot""#));
    assert_eq!(text.matches("<w:sectPr>").count(), 1);
    assert!(text.contains("<w:titlePg/>") && text.contains(r#"<w:footerReference w:type="first""#));
    assert!(!text.contains(r#"<w:headerReference w:type="first""#));
    assert_eq!(text.matches("<w:hyperlink ").count(), 2);
    save_sample("Shared.docx", &bytes);
    doc.text = "## Only a subheading".into();
    let bytes = export(&doc, None).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(
        !text.contains(" TOC ") && !text.contains("<w:titlePg/>") && !text.contains("settings.xml")
    );
    doc.settings.title_page.enabled = true;
    doc.text.clear();
    let bytes = export(&doc, None).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert_eq!(text.matches("<w:sectPr>").count(), 1);
    assert!(text.contains("Prosjektrapport") && !text.contains(" TOC "));
}

#[test]
fn docx_lists_preserve_starts_continuations_and_mixed_nested_levels() {
    let source = r#"# Arbeidsplan

4. **Første** oppgave
   - Kontroller tall
   - Kontroller [kilden](https://example.org)
5. Neste oppgave

   Dette er fortsatt samme punkt.

   - Lagre utkast
6. Lever

Pause

1. Ny liste
2. Nytt punkt

- Rød
  1. Mørk
  2. Lys
- Blå
  1. Himmel
  2. Hav

- [ ] Sjekk resultatet
- [x] Ferdig

> 3. Sitat
> 4. Fortsett
"#;
    let doc = Document::from_markdown(source);
    let bytes = export(&doc, Some("nb")).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    let body = text
        .split_once("<w:body>")
        .unwrap()
        .1
        .split_once("</w:body>")
        .unwrap()
        .0;
    let num = text
        .split_once("<w:numbering ")
        .unwrap()
        .1
        .split_once("</w:numbering>")
        .unwrap()
        .0;
    assert!(text.contains(r#"Target="numbering.xml""#));
    assert!(text.contains("wordprocessingml.numbering+xml"));
    for item in [
        r#"<w:start w:val="4"/>"#,
        r#"<w:start w:val="3"/>"#,
        r#"w:lvlText w:val="%1.""#,
        r#"w:lvlText w:val="%2.""#,
        r#"w:lvlText w:val="◦""#,
        r#"w:lvlText w:val="•""#,
    ] {
        assert!(num.contains(item), "{item}");
    }
    let paragraphs: Vec<_> = body.split("</w:p>").collect();
    let paragraph = |text: &str| {
        *paragraphs
            .iter()
            .find(|p| p.contains(text))
            .unwrap_or_else(|| panic!("{text}"))
    };
    for title in [
        "Første",
        "Neste oppgave",
        "Lever",
        "Kontroller tall",
        "Lagre utkast",
    ] {
        assert!(
            paragraph(title).contains(r#"<w:numId w:val="1"/>"#),
            "{title}"
        );
    }
    assert!(paragraph("Neste oppgave").contains(r#"w:ilvl w:val="0""#));
    assert!(paragraph("Kontroller tall").contains(r#"w:ilvl w:val="1""#));
    assert!(paragraph("Første").contains("<w:b/>"));
    assert!(paragraph("kilden").contains("<w:hyperlink "));
    assert!(paragraph("Ny liste").contains(r#"w:numId w:val="2""#));
    assert!(paragraph("Sitat").contains(r#"w:left="720""#));
    assert!(paragraph("Mørk").contains(r#"w:numId w:val="3""#));
    assert!(paragraph("Blå").contains(r#"w:numId w:val="3""#));
    for title in ["Himmel", "Hav"] {
        assert!(paragraph(title).contains(r#"w:numId w:val="4""#));
        assert!(paragraph(title).contains(r#"w:ilvl w:val="1""#));
    }
    for label in [
        "fortsatt samme",
        "Pause",
        "Arbeidsplan",
        "Ferdig",
        "Sjekk resultatet",
    ] {
        assert!(!paragraph(label).contains("<w:numPr>"), "{label}");
    }
    assert_eq!(body.matches("<w:numPr>").count(), 16);
    for (title, checked, symbol) in [("Sjekk resultatet", 0, '☐'), ("Ferdig", 1, '☑')] {
        assert!(paragraph(title).contains(&format!(r#"<w14:checked w14:val="{checked}"/>"#)));
        assert!(paragraph(title).contains(symbol));
    }
    assert!(!body.contains(">4. ") && !body.contains('•') && !body.contains('◦'));
    assert_eq!(doc.text.trim(), source.trim());
    assert!(!doc.dirty());
    save_sample("Lister ø.docx", &bytes);
}

#[test]
fn docx_lists_distinguish_adjacent_sequences_and_leave_plain_text_alone() {
    let source = "0. Null\n1. En\n2) To\n3) Tre\n\n- Rød\n* Grønn";
    let bytes = export(&Document::from_markdown(source), None).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains(r#"<w:start w:val="0"/>"#));
    assert_eq!(text.matches("<w:numPr>").count(), 6);
    assert_eq!(text.matches("<w:num w:numId=").count(), 4);
    let plain = export(
        &Document::from_markdown("Tekst\n\n    1. Kode\n    - Behold\n\n- [x] Bare oppgave"),
        None,
    )
    .unwrap();
    let plain = String::from_utf8_lossy(&plain);
    assert!(plain.contains("1. Kode") && plain.contains("- Behold"));
    assert!(!plain.contains("numbering.xml") && !plain.contains("<w:numPr>"));
}

#[test]
fn docx_lists_keep_deep_items_and_resume_the_parent_counter() {
    let mut source = String::from("7. Start\n");
    for depth in 1..=9 {
        source.push_str(&format!(
            "   {}- Nivå {}\n",
            "  ".repeat(depth - 1),
            depth + 1
        ));
    }
    source.push_str("8. Slutt\n");
    let bytes = export(&Document::from_markdown(&source), None).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains(r#"<w:ilvl w:val="8"/>"#));
    assert!(!text.contains(r#"<w:ilvl w:val="9"/>"#));
    assert_eq!(text.matches("<w:numPr>").count(), 10);
    assert_eq!(text.matches(r#"<w:numId w:val="1"/>"#).count(), 10);
    let deep = text
        .split("</w:p>")
        .find(|p| p.contains("Nivå 10"))
        .unwrap();
    assert!(deep.contains("▪ ") && !deep.contains("<w:numPr>"));
}

#[test]
fn docx_contents_leave_space_for_page_numbers_at_every_level() {
    let mut doc = report();
    doc.settings.contents_depth = ark_desktop::document::ContentsDepth::ALL[5];
    doc.text = (1..=12).map(|i| format!(
        "{} {i:02} Målinger fra den årlige kontrollen av sikkerhetsventiler i laboratoriet på vestkysten\n\nResultater.\n\n",
        "#".repeat((i-1)%6+1)
    )).collect::<Vec<_>>().join("<!-- linje:pagebreak -->\n\n");
    for narrow in [false, true] {
        if narrow {
            doc.settings.layout.left = Some(165.);
            doc.settings.layout.right = Some(155.);
            doc.settings.layout.body_size = Some(18.);
        }
        let area = Geometry::new(&doc.output_settings());
        let tab = twips(area.right - area.left) - 40;
        let bytes = export(&doc, Some("nb")).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        for level in 1..=6 {
            let style = text
                .split_once(&format!(r#"w:styleId="TOC{level}""#))
                .unwrap()
                .1
                .split_once("</w:style>")
                .unwrap()
                .0;
            assert!(style.contains(&format!(r#"w:val="right" w:leader="dot" w:pos="{tab}""#)));
            assert!(style.contains(r#"w:ascii="Times New Roman""#));
            assert!(style.contains(r#"<w:sz w:val="20"/>"#) && style.contains("<w:keepLines/>"));
        }
        assert!(text.contains(r#" TOC \o "1-6" \h \z "#));
        assert!(text.contains(r#"</w:hyperlink></w:p><w:p><w:pPr><w:pStyle w:val="Normal"/></w:pPr><w:r><w:fldChar w:fldCharType="end"/>"#));
        save_sample(if narrow { "Smal.docx" } else { "Kapitler.docx" }, &bytes);
    }
}

#[test]
fn docx_notes_follow_references_with_independent_series_and_relationships() {
    use ark_desktop::document::NotePlacement;
    let mut doc = Document::from_markdown(
        "# Kysten\n\nFørst[^kart] og så[^tall].\n\n## Nord\n\nMer[^to] og igjen[^kart] og[^tall].\n\n[^to]: Siste sluttnote.\n\n[^tall]: [Tabeller](https://example.org/data)\n\n[^kart]: [Sjøkart](https://example.org/kart) og [kapittel](#nord).",
    );
    doc.settings.contents = true;
    doc.settings.notes.placement = NotePlacement::Document;
    doc.settings
        .notes
        .set_placement("tall", NotePlacement::Page);
    let bytes = export(&doc, Some("nb")).unwrap();
    let xml = String::from_utf8_lossy(&bytes);
    for expected in [
        r#"Target="endnotes.xml""#,
        r#"Target="footnotes.xml""#,
        r#"w:pos w:val="docEnd""#,
        r#"w:pos w:val="pageBottom""#,
        r#"w:numFmt w:val="lowerRoman""#,
        r#"w:numFmt w:val="decimal""#,
        r#"<w:endnoteReference w:id="1"/>"#,
        r#"<w:footnoteReference w:id="2"/>"#,
        r#"<w:endnoteReference w:id="3"/>"#,
        r#"w:name="LinjeNote1""#,
        r#" NOTEREF LinjeNote1 \f \h "#,
        r#" NOTEREF LinjeNote2 \f \h "#,
        r#">i</w:t></w:r></w:fldSimple>"#,
        r#">1</w:t></w:r></w:fldSimple>"#,
        "word/_rels/footnotes.xml.rels",
        "word/_rels/endnotes.xml.rels",
        "wordprocessingml.endnotes+xml",
        "wordprocessingml.footnotes+xml",
    ] {
        assert!(xml.contains(expected), "{expected}");
    }
    assert_eq!(xml.matches("<w:footnoteReference ").count(), 1);
    assert_eq!(xml.matches("<w:endnoteReference ").count(), 2);
    assert_eq!(xml.matches("<w:settings ").count(), 1);
    assert_eq!(xml.matches("<w:updateFields ").count(), 1);
    assert_eq!(xml.matches("Sjøkart").count(), 1);
    assert!(doc.dirty());
    save_sample("Blandede noter.docx", &bytes);
}

#[test]
fn placed_title_must_not_move_chapter_endnotes_in_word() {
    let mut doc = Document::from_markdown(
        "# One\n\nText[^a]\n\n<!-- linje:title 1 -->\n\n## Same chapter\n\n[^a]: Note",
    );
    doc.settings.notes.placement = ark_desktop::document::NotePlacement::Chapter;
    assert!(export(&doc, None).is_err());
    doc.text = doc.text.replace("## Same chapter", "# Next chapter");
    let bytes = export(&doc, None).unwrap();
    assert_eq!(
        xml_part(&bytes, "word/document.xml")
            .matches("<w:sectPr>")
            .count(),
        3
    );
}

#[test]
fn docx_notes_use_chapter_sections_and_keep_explicit_breaks() {
    use ark_desktop::document::{NoteNumbering, NotePlacement};
    let mut doc = Document::from_markdown(
        "# Del én\n\nStart[^a] og mer[^b].\n\n## Resultat\n\nSom før[^a].\n\n<!-- linje:pagebreak -->\n\n# Del to\n\nSlutt[^c] og om igjen[^c].\n\n[^c]: Tredje kilde.\n\n[^b]: Andre kilde.\n\n[^a]: Første kilde.",
    );
    doc.settings.contents = true;
    doc.settings.contents_own_page = false;
    doc.settings.notes.placement = NotePlacement::Chapter;
    doc.settings.notes.numbering = NoteNumbering::Chapter;
    let bytes = export(&doc, Some("nb")).unwrap();
    let xml = String::from_utf8_lossy(&bytes);
    assert!(xml.contains(r#"w:pos w:val="sectEnd""#));
    assert!(xml.contains(r#"w:numRestart w:val="eachSect""#));
    assert_eq!(xml.matches("<w:sectPr>").count(), 2);
    assert_eq!(xml.matches("<w:titlePg/>").count(), 1);
    assert_eq!(xml.matches(r#"<w:type w:val="nextPage"/>"#).count(), 1);
    assert!(!xml.contains(r#"<w:br w:type="page"/>"#));
    assert_eq!(xml.matches(">i</w:t></w:r></w:fldSimple>").count(), 2);
    assert!(!xml.contains("footnotes.xml"));
    save_sample("Kapittelnoter.docx", &bytes);
    doc.settings.notes.placement = NotePlacement::Document;
    doc.settings.notes.numbering = NoteNumbering::Continuous;
    let bytes = export(&doc, Some("nb")).unwrap();
    let xml = String::from_utf8_lossy(&bytes);
    assert!(xml.contains(">iii</w:t></w:r></w:fldSimple>"));
    assert_eq!(xml.matches("<w:sectPr>").count(), 1);
    assert_eq!(xml.matches(r#"<w:br w:type="page"/>"#).count(), 1);
    save_sample("Sluttnoter.docx", &bytes);
    doc.settings.notes.placement = NotePlacement::Page;
    let bytes = export(&doc, Some("nb")).unwrap();
    assert!(String::from_utf8_lossy(&bytes).contains(">3</w:t></w:r></w:fldSimple>"));
    save_sample("Fotnoter.docx", &bytes);
}

#[test]
fn docx_notes_reject_ambiguous_settings_and_restart_footnotes_by_page() {
    use ark_desktop::document::{NoteNumbering, NotePlacement};
    let mut doc = Document::from_markdown(
        "En[^a].\n\n| A |\n|---|\n| To[^b] |\n\n[^a]: Fot A\n\n[^b]: Fot B",
    );
    doc.settings.notes.numbering = NoteNumbering::Page;
    let bytes = export(&doc, None).unwrap();
    let xml = String::from_utf8_lossy(&bytes);
    assert!(xml.contains(r#"w:numRestart w:val="eachPage""#));
    assert!(!xml.contains("endnotes.xml") && !xml.contains("w:updateFields"));
    assert_eq!(xml.matches("w:footnoteReference ").count(), 2);
    doc.settings.notes.placement = NotePlacement::Document;
    assert!(export(&doc, None).is_err());
    doc.settings.notes.numbering = NoteNumbering::Continuous;
    doc.settings
        .notes
        .set_placement("b", NotePlacement::Chapter);
    assert!(export(&doc, None).is_err());
    let mut repeated = Document::from_markdown("See[^a] and again[^a].\n\n[^a]: Twice");
    repeated.settings.notes.numbering = NoteNumbering::Page;
    assert!(export(&repeated, None).is_err());
    repeated.settings.notes.numbering = NoteNumbering::Continuous;
    let bytes = export(&repeated, None).unwrap();
    let xml = String::from_utf8_lossy(&bytes);
    assert!(xml.contains("w:updateFields") && xml.contains("NOTEREF"));
}

#[test]
fn docx_notes_split_only_after_chapter_dependent_references() {
    use ark_desktop::document::{NoteNumbering, NotePlacement};
    let mut doc = Document::from_markdown(
        "# Innledning\n\nUten noter.\n\n# Kapittel\n\nBlå[^a].\n\n# Neste\n\nFørste[^b].\n\n# Siste\n\nSlutt.\n\n[^b]: Fargen.\n\n[^a]: Himmel.",
    );
    doc.settings.notes.numbering = NoteNumbering::Chapter;
    let bytes = export(&doc, Some("nb")).unwrap();
    let xml = String::from_utf8_lossy(&bytes);
    assert_eq!(xml.matches(r#"<w:type w:val="nextPage"/>"#).count(), 2);
    assert!(xml.contains(r#"<w:numRestart w:val="eachSect"/>"#));
    assert!(!xml.contains("endnotes.xml"));
    doc.settings.notes.numbering = NoteNumbering::Continuous;
    doc.settings
        .notes
        .set_placement("a", NotePlacement::Chapter);
    let bytes = export(&doc, Some("nb")).unwrap();
    let xml = String::from_utf8_lossy(&bytes);
    assert_eq!(xml.matches(r#"<w:type w:val="nextPage"/>"#).count(), 1);
    assert_eq!(
        xml.matches(r#"<w:numRestart w:val="continuous"/>"#).count(),
        2
    );
}

#[test]
fn docx_notes_share_image_bytes_with_independent_targets() {
    let url = "https://example.org/note.png";
    let mut doc = Document::from_markdown(&format!(
        "![Foto]({url}) tekst[^a] og kart[^b].\n\n[^a]: ![Utsnitt]({url})\n\n[^b]: ![Kart]({url})"
    ));
    doc.settings
        .notes
        .set_placement("b", ark_desktop::document::NotePlacement::Document);
    let output = super::export(&doc, None, &ImageSet::fixture(url)).unwrap();
    let xml = String::from_utf8_lossy(&output.bytes);
    assert_eq!(xml.matches("Target=\"media/image1.png\"").count(), 3);
    assert!(!xml.contains("image2.png") && !xml.contains(url));
    save_sample("Notebilder.docx", &output.bytes);
}

#[test]
fn docx_writes_inline_and_display_office_math_without_changing_markdown() {
    let source = r#"# Målinger

Før $x_i^2 < 3$ og $\alpha \geq 0$ etter.

$$
\bar{x} = \frac{1}{n}\sum_{i=1}^{n}x_i
$$

$$y=\sqrt{x^2 + \sqrt[3]{8}}$$

$$A=\begin{bmatrix}1 & 2 \\ 3 & 4\end{bmatrix}$$

$$\vec{v} = \hat{x} + \tilde{y} + \dot{z} + \ddot{w}$$

$$\int_0^1 x^2 dx = \frac{1}{3}$$

| Symbol | Verdi |
| --- | ---: |
| $\pi$ | $\approx 3.14$ |

Se [$a+b$](https://example.org/formel) og kommentaren[^tall].

[^tall]: For $n > 0$.
"#;
    let doc = Document::from_markdown(source);
    let bytes = export(&doc, Some("nb")).unwrap();
    let xml = [
        xml_part(&bytes, "word/document.xml"),
        xml_part(&bytes, "word/footnotes.xml"),
    ]
    .concat();
    assert_eq!(doc.text, source);
    assert!(!doc.dirty());
    assert_eq!(xml.matches("<m:oMathPara>").count(), 5);
    assert_eq!(xml.matches("<m:oMath>").count(), 11);
    for expected in [
        "<m:sSubSup><m:e>",
        " &lt; 3",
        "α ≥ 0",
        "<m:bar>",
        "<m:f><m:num>",
        "<m:limUpp><m:e><m:limLow>",
        ">∑</m:t>",
        "<m:sSub>",
        "<m:sSup>",
        r#"<m:degHide m:val="1"/></m:radPr><m:deg/>"#,
        "<m:rad><m:deg><m:r>",
        r#"<m:begChr m:val="["/><m:endChr m:val="]"/>"#,
        r#"<m:count m:val="2"/>"#,
        ">∫</m:t>",
        ">π</m:t>",
        "≈ 3.14",
        "</m:oMath></w:hyperlink>",
        "n &gt; 0",
    ] {
        assert!(xml.contains(expected), "{expected}");
    }
    assert_eq!(xml.matches("<m:acc>").count(), 5);
    assert_eq!(xml.matches("<m:mr>").count(), 2);
    assert!(!xml.contains('$'));
    assert!(!String::from_utf8_lossy(&bytes).contains("word/media/"));
    save_sample("Formler ø.docx", &bytes);
}

#[test]
fn docx_equations_survive_contents_and_both_note_parts() {
    use ark_desktop::document::NotePlacement;
    let mut doc = Document::from_markdown(
        "# Energi $E=mc^2$\n\nSe her[^a] og her[^b].\n\n[^a]: $a_1$\n\n[^b]: $b_2$",
    );
    doc.settings.contents = true;
    doc.settings
        .notes
        .set_placement("b", NotePlacement::Document);
    let bytes = export(&doc, None).unwrap();
    let xml = [
        xml_part(&bytes, "word/document.xml"),
        xml_part(&bytes, "word/footnotes.xml"),
        xml_part(&bytes, "word/endnotes.xml"),
    ]
    .concat();
    assert_eq!(xml.matches(&format!(r#"xmlns:m="{M}""#)).count(), 3);
    assert_eq!(xml.matches("<m:oMath>").count(), 4);
    assert_eq!(xml.matches(">E=m</m:t>").count(), 2);
    assert!(!xml.contains('$'));
    save_sample("Energi.docx", &bytes);
}

#[test]
fn docx_equations_keep_literal_code_and_report_invalid_display_source() {
    let doc = Document::from_markdown(
        "Skriv `$x^2$`, $\\ukjent{y}$ eller $a \\& b$.\n\n```text\n$$x^2$$\n```",
    );
    let bytes = export(&doc, None).unwrap();
    let xml = String::from_utf8_lossy(&bytes);
    assert_eq!(xml.matches("<m:oMath>").count(), 1);
    assert!(xml.contains("$x^2$") && xml.contains("$$x^2$$") && xml.contains("a &amp; b"));
    assert!(xml.contains(r"$\ukjent{y}$"));
    let doc = Document::from_markdown("$$x^2$$\n$$\\unknown{y}$$");
    let error = export(&doc, None).unwrap_err().to_string();
    assert!(error.contains(r"\unknown{y}"));
}

#[test]
fn docx_pads_short_matrix_rows_and_keeps_unfenced_matrices_open() {
    let doc = Document::from_markdown(r"$$\begin{matrix}1 & 2 \\ 3\end{matrix}$$");
    let bytes = export(&doc, None).unwrap();
    let xml = String::from_utf8_lossy(&bytes);
    assert!(xml.contains("<m:e/></m:mr></m:m>"));
    assert!(!xml.contains("<m:d>"));
}

#[test]
fn docx_renders_all_mermaid_families_with_visible_labels_only() {
    let source = r#"# Publisering

## Godkjenning

```mermaid
flowchart TD
%% private-review-comment
privateStart[Les & vurder] --> B{Godkjent?}
B -->|Ja| C[Publiser]
B -->|Nei| D[Revider]
D --> B
```

## Meldinger

~~~Mermaid
sequenceDiagram
actor R as Redaktør
participant F as Forfatter
R->>F: Kan du se over?
F-->>R: Ferdig
~~~

<!-- linje:pagebreak -->

## Ressurser

```mermaid
pie showData title Timer per oppgave
"Skriving": 8
"Kontroll": 3
"Publisering": 1
```

## Tidsplan

```mermaid
gantt
dateFormat DD.MM.YYYY
axisFormat %d.%m
section Arbeid
Utkast :done, privateTask, 01.12.2026, 3d
Kontroll :active, review, after privateTask, 1w
Utgivelse :crit, milestone, after review, 0d
```

## Besøk

```mermaid
xychart horizontal
%% private-sales-note
title "Besøk og mål"
x-axis [Jan, Feb, Mar]
bar "Lesere" [3, 8, 12]
line "Mål" [6, 8, 10]
```

Rapporten er klar.
"#;
    let doc = Document::from_markdown(source);
    let package = super::export(&doc, Some("nb"), &ImageSet::default()).unwrap();
    assert_eq!(doc.text, source);
    assert!(!doc.dirty() && package.sources.is_empty());
    let bytes = &package.bytes;
    let text = String::from_utf8_lossy(bytes);
    assert_eq!(text.matches("<w:drawing>").count(), 5);
    assert_eq!(
        text.matches(r#"Extension="png" ContentType="image/png""#)
            .count(),
        1
    );
    for expected in [
        r#"descr="Flytskjema"#,
        "Les &amp; vurder",
        "Godkjent?",
        r#"descr="Sekvensdiagram"#,
        "Redaktør",
        "Kan du se over?",
        r#"descr="Sektordiagram"#,
        "Timer per oppgave · 1. Skriving · 8 (66.7%)",
        r#"descr="Gantt-diagram"#,
        "Utgivelse",
        r#"descr="XY-diagram · Besøk og mål"#,
        "Lesere",
        "Rapporten er klar.",
    ] {
        assert!(text.contains(expected), "{expected}");
    }
    for hidden in [
        "private-review-comment",
        "privateStart",
        "privateTask",
        "flowchart TD",
        "sequenceDiagram",
        "dateFormat",
        "xychart",
        "private-sales-note",
        "adec:decorative",
    ] {
        assert!(!text.contains(hidden), "{hidden}");
    }
    for id in 1..=5 {
        assert_eq!(
            text.matches(&format!(r#"Target="media/image{id}.png""#))
                .count(),
            1
        );
        assert!(text.contains(&format!(r#"r:embed="image{id}""#)));
        let name = format!("word/media/image{id}.png");
        let start = bytes
            .windows(name.len())
            .position(|s| s == name.as_bytes())
            .unwrap()
            + name.len();
        let image = eframe::icon_data::from_png_bytes(&bytes[start..]).unwrap();
        assert!(image.width > 100 && image.height > 100);
        assert!(
            image
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .any(|rgba| rgba[0] < 120 && rgba[3] == 255)
        );
    }
    save_sample("Diagrammer ø.docx", bytes);
}

#[test]
fn docx_reuses_diagrams_alongside_images_and_preserves_literal_examples() {
    let diagram = "```mermaid\nflowchart LR\nA[Start] --> B[Done]\n```";
    let url = "https://example.org/photo.png";
    let doc = Document::from_markdown(&format!(
        "{diagram}\n\n![Photo]({url})\n\n{diagram}\n\n```text\nflowchart LR\nA --> B\n```"
    ));
    let package = super::export(&doc, Some("en"), &ImageSet::fixture(url)).unwrap();
    let xml = String::from_utf8_lossy(&package.bytes);
    assert_eq!(xml.matches(r#"descr="Flowchart"#).count(), 2);
    assert_eq!(xml.matches(r#"r:embed="image1""#).count(), 2);
    assert_eq!(xml.matches(r#"r:embed="image2""#).count(), 1);
    assert_eq!(xml.matches(r#"Target="media/"#).count(), 2);
    assert!(xml.contains(r#"<wp:docPr id="3""#));
    assert_eq!(xml.matches("flowchart LR").count(), 1);
    assert!(!xml.contains(url));
}

#[test]
fn docx_limits_tall_diagrams_and_preserves_pixel_aspect_ratio() {
    let mut source = String::from("```mermaid\nflowchart TD\n");
    for i in 0..12 {
        source.push_str(&format!("N{i} --> N{}\n", i + 1));
    }
    source.push_str("```");
    let mut doc = Document::from_markdown(&source);
    doc.settings.layout.landscape = true;
    let bytes = export(&doc, None).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    let dimensions = text.split_once(r#"<wp:extent cx=""#).unwrap().1;
    let (w, h) = dimensions.split_once(r#"" cy=""#).unwrap();
    let w = w.parse::<f64>().unwrap();
    let h = h.split_once('"').unwrap().0.parse::<f64>().unwrap();
    let area = Geometry::new(&doc.output_settings());
    assert!(w > 0. && w <= (area.right - area.left) * 12700. + 1.);
    assert!((h - (area.bottom - area.top) * 0.72 * 12700.).abs() < 1.);
    let start = bytes
        .windows(8)
        .position(|s| s == b"\x89PNG\r\n\x1a\n")
        .unwrap();
    let image = eframe::icon_data::from_png_bytes(&bytes[start..]).unwrap();
    assert!((w / h - f64::from(image.width) / f64::from(image.height)).abs() < 0.00001);
}

#[test]
fn docx_uses_document_style_and_fits_wide_diagrams_between_margins() {
    use ark_desktop::document::DocumentStyle;
    let mut doc =
        Document::from_markdown("~~~mermaid\nflowchart LR\nA --> B --> C --> D --> E --> F\n~~~");
    doc.settings.layout.left = Some(155.);
    doc.settings.layout.right = Some(155.);
    let area = Geometry::new(&doc.output_settings());
    let expected = format!(r#"<wp:extent cx="{}""#, twips(area.right - area.left) * 635);
    let render = |doc: &Document| {
        let bytes = export(doc, Some("en")).unwrap();
        assert!(String::from_utf8_lossy(&bytes).contains(&expected));
        let start = bytes
            .windows(8)
            .position(|s| s == b"\x89PNG\r\n\x1a\n")
            .unwrap();
        eframe::icon_data::from_png_bytes(&bytes[start..])
            .unwrap()
            .rgba
    };
    doc.settings.document_style = Some(DocumentStyle::Contemporary);
    let contemporary = render(&doc);
    doc.settings.document_style = Some(DocumentStyle::Technical);
    assert!(contemporary != render(&doc));
}

#[test]
fn linked_charts_use_distinct_current_pictures_and_accessible_labels() {
    // The diagram snapshots are identical, but the tables have diverged.
    let fence =
        "~~~mermaid\nxychart\n%% linje:table A B *\nx-axis Place [Old]\nbar Visits [999]\n~~~";
    let chapter = |place: &str, count: usize| {
        format!("| Place | Visits |\n| --- | --- |\n| {place} | {count} |\n\n{fence}")
    };
    let source = format!("{}\n\n{}", chapter("Tromsø", 20), chapter("Bodø", 500));
    let doc = Document::from_markdown(&source);
    let bytes = export(&doc, Some("en")).unwrap();
    let xml = xml_part(&bytes, "word/document.xml");
    let descriptions: Vec<_> = xml
        .split("descr=\"XY chart")
        .skip(1)
        .map(|description| description.split_once('"').unwrap().0)
        .collect();
    assert_eq!(descriptions.len(), 2);
    assert!(descriptions[0].contains("Tromsø") && descriptions[1].contains("Bodø"));
    assert!(xml.contains(r#"r:embed="image1""#) && xml.contains(r#"r:embed="image2""#));
    assert!(!xml.contains("linje:table") && !xml.contains("Old"));
    assert_eq!(doc.text, source);
    let broken = Document::from_markdown(fence);
    let blocks = markdown::parse_shared(fence, None);
    let warning = markdown::DiagramNotice::first(&blocks, fence).unwrap();
    assert_eq!(
        export(&broken, None).unwrap_err().to_string(),
        warning.message
    );
}

#[test]
fn docx_rejects_invalid_diagrams_with_the_editor_diagnostic() {
    let source = "# Først\n\n```mermaid\nflowchart TD\nA --> B\n```\n\n```mermaid\ngantt\nBad date :2026-02-31, 1d\n```";
    let doc = Document::from_markdown(source);
    let blocks = markdown::parse_shared(source, None);
    let warning = markdown::DiagramNotice::first(&blocks, source).unwrap();
    let error = export(&doc, None).unwrap_err().to_string();
    assert_eq!(error, warning.message);
    assert!(error.contains("10"), "{error}");
    assert_eq!(doc.text, source);
}

fn style_xml<'a>(styles: &'a str, id: &str) -> &'a str {
    styles
        .split_once(&format!(r#"w:styleId="{id}""#))
        .unwrap()
        .1
        .split_once("</w:style>")
        .unwrap()
        .0
}

#[test]
fn docx_exports_each_document_style_as_editable_paragraphs() {
    use ark_desktop::document::DocumentStyle;
    let source = r#"# Fjorden i endring

Langs strandlinjen registrerte vi **nye arter** i tre områder.[^felt]

Vi fulgte samme rute som året før. Målingene ble tatt ved lavvann.

> Sporene var tydeligst ved den gamle brygga.

## Resultater

| Område | 2025 | 2026 |
| --- | ---: | ---: |
| Nord | 11 | 15 |
| Sør | 9 | 14 |
| Øst | 15 | 17 |

> [!TIP]
> Sammenlign målinger fra samme årstid.

### Metode

Kjør `oppsummer` for å vise endringen.

```rust
let endring = antall - tidligere;
```

[^felt]: Feltarbeidet ble utført i juni.
"#;
    for style in DocumentStyle::ALL {
        let mut doc = Document::from_markdown(source);
        doc.settings.document_style = Some(style);
        doc.settings.header.right = "Feltarbeid".into();
        let bytes = export(&doc, Some("nb")).unwrap();
        let sheet = xml_part(&bytes, "word/styles.xml");
        let body = xml_part(&bytes, "word/document.xml");
        let design = doc.settings.style();
        for (i, heading) in design.headings.iter().enumerate() {
            let h = style_xml(sheet, &format!("Heading{}", i + 1));
            assert!(h.contains(&format!(
                r#"<w:sz w:val="{}"/>"#,
                (heading.size * 2.).round()
            )));
            assert_eq!(h.contains("<w:b/>"), heading.bold);
            assert_eq!(h.contains("<w:i/>"), heading.italic);
            assert!(h.contains(&format!(r#"<w:outlineLvl w:val="{i}"/>"#)));
        }
        for name in [
            "Heading1",
            "Heading2",
            "Heading3",
            "Quote",
            "LinjeTip",
            "LinjeCode",
            "LinjeTableHeader",
            "LinjeTableText",
        ] {
            assert!(
                body.contains(&format!(r#"<w:pStyle w:val="{name}"/>"#)),
                "{style:?} {name}"
            );
        }
        assert!(body.contains(r#"<w:rStyle w:val="LinjeTipLabel"/>"#));
        assert!(body.contains(r#"<w:rStyle w:val="LinjeInlineCode"/>"#));
        assert!(
            body.contains("Tips") && body.contains("nye arter") && body.contains("<w:tblHeader/>")
        );
        assert!(!body.contains("<w:drawing>"));
        assert_eq!(
            body.matches("w:firstLine=").count(),
            usize::from(design.measures.first_indent > 0.)
        );
        assert_eq!(
            style_xml(sheet, "LinjeTip").contains("<w:shd"),
            design.quote.alert_tint
        );
        assert!(xml_part(&bytes, "word/footnotes.xml").contains("FootnoteText"));
        assert!(xml_part(&bytes, "word/header.xml").contains("LinjeMargin"));
        assert_eq!(doc.text, source);
        save_sample(&format!("Style {style:?}.docx"), &bytes);
    }
}

#[test]
fn docx_styles_respect_overrides_and_restart_table_bands() {
    use ark_desktop::document::DocumentStyle;
    let table = "| Kolonne | Tall |\n| --- | ---: |\n| A | 1 |\n| B | 2 |";
    let mut doc = Document::from_markdown(&format!("{table}\n\nNy del\n\n{table}"));
    doc.settings.layout.body_size = Some(13.5);
    doc.settings.layout.leading_percent = Some(160.);
    doc.settings.layout.paragraph_gap = Some(8.);
    for (style, fills) in [
        (DocumentStyle::Contemporary, 8),
        (DocumentStyle::Corporate, 4),
        (DocumentStyle::Literary, 0),
    ] {
        doc.settings.document_style = Some(style);
        let bytes = export(&doc, Some("en")).unwrap();
        let sheet = xml_part(&bytes, "word/styles.xml");
        let body = xml_part(&bytes, "word/document.xml");
        let normal = style_xml(sheet, "Normal");
        assert!(normal.contains(r#"w:after="160" w:line="432" w:lineRule="atLeast""#));
        assert!(normal.contains(r#"<w:sz w:val="27"/>"#));
        assert_eq!(body.matches("<w:shd ").count(), fills);
        assert_eq!(body.matches("<w:tblHeader/>").count(), 2);
        if style == DocumentStyle::Contemporary {
            assert!(normal.contains(r#"w:ascii="Georgia""#));
            assert!(style_xml(sheet, "Heading1").contains("264D68"));
            assert!(style_xml(sheet, "Heading2").contains("2A2A28"));
        }
    }
}

#[test]
fn docx_multi_paragraph_callouts_do_not_restyle_the_next_quote() {
    let mut doc = Document::from_markdown(
        "> [!WARNING]\n> Først.\n>\n> Les videre.\n\n> Eget sitat.\n\nVanlig tekst.",
    );
    doc.settings.document_style = Some(ark_desktop::document::DocumentStyle::Contemporary);
    let bytes = export(&doc, Some("nb")).unwrap();
    let body = xml_part(&bytes, "word/document.xml");
    assert_eq!(
        body.matches(r#"w:pStyle w:val="LinjeWarning""#).count(),
        2,
        "{body}"
    );
    assert_eq!(body.matches("Advarsel").count(), 1);
    assert_eq!(body.matches(r#"w:pStyle w:val="Quote""#).count(), 1);
}

#[test]
fn docx_combined_report_preserves_notes_links_tables_and_page_boundaries() {
    use ark_desktop::document::NoteNumbering;
    let mut doc = report();
    doc.settings.notes.numbering = NoteNumbering::Chapter;
    let url = "https://example.org/kart.png";
    doc.text = r#"<!-- linje:pagebreak -->

# Feltarbeid[^kart]

Se [siste måling](#resultater-1) og [kildedata](https://example.org/data?a=1&b=2).

## Resultater

| Sted | Antall | Pris | Sum |
| --- | ---: | ---: | ---: |
| Frøya | 7 | 13 | =B1*C1 |

| Måling | Resultat |
| --- | ---: |
| Avvik[^avvik] | $x^2$ |

> [!TIP]
> Sammenlign med forrige måling.

```mermaid
flowchart LR
A[Måling] --> B[Kontroll]
```

<!-- linje:pagebreak -->

[^kart]: [Kartgrunnlag](https://example.org/kilde) ![Utsnitt {width=24}](https://example.org/kart.png)

<!-- linje:pagebreak -->

# Oppfølging

## Resultater

![Målepunkt {width=100}](https://example.org/kart.png)

*Figur 1. Målepunkt på Frøya*

- [x] Måling utført
- [ ] Gjenta måling

Metoden[^metode] er kontrollert. Se også kartet[^kart].

<!-- linje:pagebreak -->

[^avvik]: Beregnet med $x^2$.
[^metode]: Se [første måling](#resultater)."#.into();
    let original = doc.text.clone();
    let package = super::export(&doc, Some("nb"), &ImageSet::fixture(url)).unwrap();
    let bytes = &package.bytes;
    save_sample("Feltarbeid ø.docx", bytes);
    let body = xml_part(bytes, "word/document.xml");
    let notes = xml_part(bytes, "word/footnotes.xml");
    assert_eq!(doc.text, original);
    let sections: Vec<_> = body.split("</w:sectPr>").collect();
    assert_eq!(sections.len(), 5);
    assert!(sections[1].contains(">Feltarbeid</w:t>"));
    assert!(!sections[1].contains(">1</w:t>"));
    assert_eq!(sections[2].matches("<w:tbl>").count(), 2);
    assert!(!body.contains("</w:tbl><w:tbl>"));
    assert!(sections[2].contains(">91</w:t>"));
    assert!(sections[2].contains(r#"w:anchor="Heading3""#));
    assert!(sections[2].contains("<m:oMath>") && notes.contains("<m:oMath>"));
    assert!(sections[2].contains("Flytskjema"));
    assert!(sections[3].contains("Figur 1.") && sections[3].contains("NOTEREF LinjeNote1"));
    assert_eq!(sections[3].matches("<w14:checkbox>").count(), 2);
    assert!(notes.contains(r#"w:anchor="Heading1""#));
    assert_eq!(body.matches("<w:footnoteReference ").count(), 3);
    assert!(!body.contains(r#"<w:br w:type="page"/>"#));
    assert!(!body.contains("<w:pageBreakBefore"));
    assert!(!String::from_utf8_lossy(bytes).contains(url));

    // A second sample for readers that drop references in table cells.
    // Keep an explicit page break without the chapter section this time.
    doc.settings.notes.numbering = NoteNumbering::Continuous;
    doc.text = original
        .replace("Avvik[^avvik]", "Avvik")
        .replace("> [!TIP]", "Se beregningen av avviket[^avvik].\n\n> [!TIP]");
    let package = super::export(&doc, Some("nb"), &ImageSet::fixture(url)).unwrap();
    let xml = xml_part(&package.bytes, "word/document.xml");
    assert_eq!(xml.matches(r#"w:type="page""#).count(), 1);
    assert_eq!(xml.matches("<w:footnoteReference ").count(), 3);
    save_sample("Feltarbeid med tekstnoter.docx", &package.bytes);
}

#[test]
fn docx_breaks_need_content_and_never_add_an_empty_title_section() {
    const BREAK: &str = "<!-- linje:pagebreak -->";
    let mut doc = report();
    doc.text = format!("{BREAK}\n\n{BREAK}");
    let bytes = export(&doc, None).unwrap();
    let xml = xml_part(&bytes, "word/document.xml");
    assert!(xml.contains("Nordlys &amp; hav"));
    assert_eq!(xml.matches("<w:sectPr>").count(), 1);
    assert!(!xml.contains(r#"w:type="page""#));

    doc.text = format!(
        "{BREAK}\n\n# Start\n\nA[^a]\n\n{BREAK}\n\n[^a]: Note.\n\n{BREAK}\n\n## Slutt\n\n{BREAK}"
    );
    for shared in [false, true] {
        doc.settings.contents_own_page = !shared;
        let bytes = export(&doc, None).unwrap();
        let xml = xml_part(&bytes, "word/document.xml");
        let (first, last) = xml.split_once(">Start</w:t></w:r><w:bookmarkEnd").unwrap();
        assert_eq!(
            first.matches(r#"w:type="page""#).count(),
            usize::from(shared)
        );
        assert_eq!(last.matches(r#"w:type="page""#).count(), 1);
        assert!(last.find(r#"w:type="page""#).unwrap() < last.find(">Slutt</w:t>").unwrap());
    }
}

#[test]
fn docx_final_table_ends_in_an_editable_paragraph_even_with_trailing_notes() {
    let doc = Document::from_markdown("| A | B |\n| --- | --- |\n| Kort[^k] | 4 |\n\n[^k]: Kilde.");
    let bytes = export(&doc, None).unwrap();
    let body = xml_part(&bytes, "word/document.xml");
    assert!(body.contains("</w:tbl><w:p>"));
    assert!(body.contains("</w:pPr></w:p><w:sectPr>"));
    assert!(body.contains("<w:footnoteReference"));
    assert!(xml_part(&bytes, "word/footnotes.xml").contains("Kilde."));
}

#[test]
fn heading1_break_uses_word_paragraph_starts_and_coalesces_manual_breaks() {
    use ark_desktop::document::Heading1Break;
    let mut doc = Document::from_markdown(
        "# First\n\nText.\n\n## Sub\n\n<!-- linje:pagebreak -->\n\n# Second {-toc}\n\nText.\n\n# Third",
    );
    for choice in [
        Heading1Break::Automatic,
        Heading1Break::Prefer,
        Heading1Break::Always,
    ] {
        doc.settings.layout.heading1_break = choice;
        let bytes = export(&doc, None).unwrap();
        let body = xml_part(&bytes, "word/document.xml");
        let forced = choice == Heading1Break::Always;
        assert_eq!(
            body.matches("<w:pageBreakBefore/>").count(),
            if forced { 2 } else { 0 }
        );
        assert_eq!(
            body.matches(r#"<w:br w:type="page"/>"#).count(),
            usize::from(!forced)
        );
    }
}

#[test]
fn fine_tuning_keeps_word_typography_independent() {
    let mut doc = Document::from_markdown(
        "På nordsiden av fjorden ligger det gamle naustet helt nede ved sjøen. Når vinden snur, trekker de små båtene inn mot land. Det er her vi møtes med de andre i bygda før soloppgang.",
    );
    let auto = export(&doc, None).unwrap();
    doc.settings.layout.disable_fine_tuning = true;
    let fixed = export(&doc, None).unwrap();
    for part in ["word/document.xml", "word/styles.xml"] {
        assert_eq!(xml_part(&auto, part), xml_part(&fixed, part));
    }
}

#[test]
fn docx_local_tracking_overrides_the_style_except_in_code() {
    let mut doc = Document::from_markdown(
        "<!-- linje:tracking 10% -->\n\n# Plan\n\n<!-- linje:tracking -1% -->\n\nText **bold** \u{60}code\u{60}\n\n<!-- linje:tracking 0% -->\n\nDefault\n\nAfter",
    );
    doc.settings.layout.body_size = Some(10.);
    doc.settings.layout.body_tracking = 20;
    let bytes = export(&doc, None).unwrap();
    let xml = xml_part(&bytes, "word/document.xml");
    for (text, expected) in [
        ("Plan", Some("38")),
        ("Text ", Some("-2")),
        ("bold", Some("-2")),
        ("code", None),
        ("Default", Some("0")),
        ("After", None),
    ] {
        let run = xml
            .split("<w:r>")
            .find(|r| r.contains(&format!(">{text}</w:t>")))
            .unwrap()
            .split("</w:r>")
            .next()
            .unwrap();
        if let Some(value) = expected {
            assert!(
                run.contains(&format!(r#"<w:spacing w:val="{value}"/>"#)),
                "{run}"
            );
        } else {
            assert!(!run.contains("<w:spacing"), "{run}");
        }
    }
    assert!(!xml.contains("linje:tracking"));
}

#[test]
fn writer_adjustments_in_word_use_signed_run_spacing_without_global_inheritance() {
    let mut doc = Document::from_markdown("# Plan\n\nA short paragraph with `code`.\n\n> Quote\n");
    doc.settings.layout.body_size = Some(10.);
    doc.settings.layout.body_tracking = -10;
    doc.settings.layout.heading_tracking = 100;
    let bytes = export(&doc, None).unwrap();
    let styles = xml_part(&bytes, "word/styles.xml");
    let text = xml_part(&bytes, "word/document.xml");
    assert!(styles.contains(r#"<w:spacing w:val="-2"/>"#));
    assert!(styles.contains(r#"<w:spacing w:val="38"/>"#));
    assert!(
        !styles
            .split("</w:style>")
            .next()
            .unwrap()
            .contains("<w:spacing w:val=")
    );
    assert_eq!(text.matches(r#"<w:pStyle w:val="LinjeBody"/>"#).count(), 1);
    assert!(text.contains(r#"<w:pStyle w:val="Quote"/>"#));
}

#[test]
fn docx_preserves_math_alphabets_limits_and_fences_in_editable_runs() {
    let source =
        r"$$\lim_{x\to 0}\left(\frac{\sin x}{x}\right)=\mathbf{x_i}+\mathrm{m}+\text{før - nå}$$";
    let doc = Document::from_markdown(source);
    let bytes = export(&doc, Some("nb")).unwrap();
    let xml = xml_part(&bytes, "word/document.xml");
    for part in [
        "<m:limLow>",
        "<m:sSub>",
        "<m:f>",
        r#"<m:begChr m:val="("/><m:endChr m:val=")"/>"#,
        r#"<m:sty m:val="p"/>"#,
        "<m:nor/>",
        "før - nå",
    ] {
        assert!(xml.contains(part), "{part}");
    }
    assert_eq!(xml.matches(r#"<m:sty m:val="b"/>"#).count(), 2);
    assert_eq!(doc.text, source);
}
