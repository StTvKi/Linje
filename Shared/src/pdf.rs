//! Finalize the two native renderers' output before any checked file replacement.
use crate::{locale::pick as tr, native::Product};
use lopdf::{Dictionary, Document, Object, Stream, dictionary, text_string};
use serde::{Deserialize, Serialize};
use std::{fmt::Write, io};

mod archive;
mod catalog;
mod check;
mod format;
mod preflight;
mod press;
#[cfg(feature = "pdf-reader")]
pub mod reader;
pub use format::Format;
pub use press::Press;
#[cfg(target_os = "macos")]
mod quartz;
mod structure;
mod tags;
mod unicode;
pub use check::inspect;
pub use structure::ReadingOrder;
pub(crate) use tags::Member;
#[cfg(windows)]
pub use tags::WindowsTags;
pub use tags::{TextRole, TextTag};

/// Chosen for an export only. Never stored in the source or used for printing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Profile {
    #[default]
    Standard,
    PdfA2b,
    PdfX4(Press),
}

/// Final, verified bytes and the advisory report for this exact copy.
/// UI callers review the report before handing the bytes to a checked writer.
pub struct Output {
    pub bytes: Vec<u8>,
    pub preflight: Option<String>,
}

impl Output {
    pub fn confirm(&self) -> bool {
        self.preflight
            .as_deref()
            .is_none_or(crate::native::confirm_preflight)
    }
}

impl Profile {
    pub fn for_archive(archive: bool) -> Self {
        if archive {
            Self::PdfA2b
        } else {
            Self::Standard
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Metadata {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub author: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub organization: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub subject: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub keywords: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub copyright: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub number: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub revision: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub language: String,
}

fn escaped(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn clean(s: &str) -> String {
    s.trim()
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}') {
                ' '
            } else {
                c
            }
        })
        .collect()
}

impl Metadata {
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }

    pub fn fields(&mut self) -> [(&'static str, &'static str, &mut String); 8] {
        [
            ("title", tr("Title", "Tittel"), &mut self.title),
            ("author", tr("Author", "Forfatter"), &mut self.author),
            (
                "organization",
                tr("Organization", "Organisasjon"),
                &mut self.organization,
            ),
            ("subject", tr("Subject", "Emne"), &mut self.subject),
            ("keywords", tr("Keywords", "Nøkkelord"), &mut self.keywords),
            (
                "copyright",
                tr("Copyright", "Opphavsrett"),
                &mut self.copyright,
            ),
            (
                "number",
                tr("Document number", "Dokumentnummer"),
                &mut self.number,
            ),
            ("revision", tr("Revision", "Revisjon"), &mut self.revision),
        ]
    }

    pub fn value(&self, key: &str) -> Option<&str> {
        Some(match key {
            "title" => &self.title,
            "author" => &self.author,
            "organization" => &self.organization,
            "subject" => &self.subject,
            "keywords" => &self.keywords,
            "copyright" => &self.copyright,
            "number" => &self.number,
            "revision" => &self.revision,
            _ => return None,
        })
    }

    /// Only the output copy receives controlled values. Empty properties
    /// leave the standalone document's explicit PDF fields intact.
    pub fn apply_control(&mut self, title: &str, author: &str, number: &str, revision: &str) {
        for (dest, value) in [
            (&mut self.title, title),
            (&mut self.author, author),
            (&mut self.number, number),
            (&mut self.revision, revision),
        ] {
            if !value.trim().is_empty() {
                *dest = value.trim().to_owned();
            }
        }
    }

    pub(crate) fn for_output(&self, title: &str) -> Self {
        let mut meta = self.clone();
        if meta.title.trim().is_empty() {
            meta.title = title.into();
        }
        for (_, _, field) in meta.fields() {
            *field = clean(field);
        }
        meta
    }

    fn language_or(&mut self, default: &str) {
        if self.language.is_empty() {
            self.language = default.into();
        }
    }

    fn info<'a>(&'a self, creator: &'a str) -> [(&'static str, &'a str); 9] {
        [
            ("Title", &self.title),
            ("Author", &self.author),
            ("Subject", &self.subject),
            ("Keywords", &self.keywords),
            ("Creator", creator),
            ("Organization", &self.organization),
            ("Copyright", &self.copyright),
            ("DocumentNumber", &self.number),
            ("Revision", &self.revision),
        ]
    }

    fn xmp(&self, creator: &str) -> String {
        let mut xml = String::from(
            r#"<?xpacket begin="﻿" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/">
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:pdf="http://ns.adobe.com/pdf/1.3/" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:ark="https://github.com/StTvKi/Ark/ns/1.0/">
<dc:format>application/pdf</dc:format>
"#,
        );
        for (key, value) in [
            ("title", &self.title),
            ("description", &self.subject),
            ("rights", &self.copyright),
        ] {
            if !value.is_empty() {
                writeln!(xml,r#"<dc:{key}><rdf:Alt><rdf:li xml:lang="x-default">{}</rdf:li></rdf:Alt></dc:{key}>"#,escaped(value)).unwrap();
            }
        }
        for (key, value) in [
            ("xmp:CreatorTool", creator),
            ("pdf:Keywords", &self.keywords),
            ("dc:identifier", &self.number),
            ("ark:Revision", &self.revision),
        ] {
            if !value.is_empty() {
                writeln!(xml, "<{key}>{}</{key}>", escaped(value)).unwrap();
            }
        }
        for (key, kind, value) in [
            ("creator", "Seq", &self.author),
            ("publisher", "Bag", &self.organization),
            ("language", "Bag", &self.language),
            ("subject", "Bag", &self.keywords),
        ] {
            if value.is_empty() {
                continue;
            }
            write!(xml, "<dc:{key}><rdf:{kind}>").unwrap();
            for part in value
                .split(|c| key == "subject" && matches!(c, ',' | ';'))
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                write!(xml, "<rdf:li>{}</rdf:li>", escaped(part)).unwrap();
            }
            writeln!(xml, "</rdf:{kind}></dc:{key}>").unwrap();
        }
        xml.push_str("</rdf:Description>\n</rdf:RDF>\n</x:xmpmeta>\n<?xpacket end=\"w\"?>");
        xml
    }

    pub fn finish(
        &self,
        (bytes, order): (Vec<u8>, ReadingOrder),
        profile: Profile,
        product: Product,
        title: &str,
        pages: usize,
        size: (f64, f64),
    ) -> io::Result<Output> {
        let mut meta = self.for_output(title);
        let creator = product.name();
        if meta.title.is_empty() {
            meta.title = creator.into();
        }
        meta.language_or(if crate::locale::bokmal() { "nb" } else { "en" });
        if !matches!(meta.language.as_str(), "nb" | "en") {
            return Err(io::Error::other(tr(
                "Choose English or Norwegian Bokmål for the PDF.",
                "Velg engelsk eller norsk bokmål for PDF-en.",
            )));
        }
        let mut xml = meta.xmp(creator);
        let mut doc = Document::load_mem(&bytes).map_err(invalid)?;
        if profile == Profile::PdfA2b {
            archive::prepare(&mut doc, &mut xml, &bytes)?;
        }

        #[cfg(target_os = "macos")]
        if product == Product::Folio {
            quartz::close_form_spans(&mut doc)?;
        }
        #[cfg(target_os = "macos")]
        quartz::connect(&mut doc, order.imported_only)?;
        order.apply(&mut doc, !matches!(profile, Profile::PdfX4(_)))?;
        let mut info = doc
            .trailer
            .get_deref(b"Info", &doc)
            .and_then(Object::as_dict)
            .cloned()
            .unwrap_or_default();
        for (key, value) in meta.info(creator) {
            if value.is_empty() {
                info.remove(key.as_bytes());
            } else {
                info.set(key, text_string(value));
            }
        }
        catalog::finish(&mut doc, &mut info, &mut xml)?;
        if let Profile::PdfX4(press) = &profile {
            press::prepare(&mut doc, &mut info, &mut xml, &bytes, press)?;
        }
        drop(bytes);
        let id = doc.add_object(info);
        doc.trailer.set("Info", id);
        let stream = Stream::new(
            dictionary! {"Type"=>"Metadata","Subtype"=>"XML"},
            xml.as_bytes().to_vec(),
        );
        let id = doc.add_object(stream);
        let catalog = doc.catalog_mut().map_err(invalid)?;
        catalog.set("Metadata", id);
        catalog.set("Lang", text_string(&meta.language));
        // Remove the old Info and XMP objects as well as any unreferenced private data.
        doc.prune_objects();
        unicode::complete(&mut doc)?;
        let mut output = Vec::new();
        doc.save_to(&mut output)?;
        drop(doc);
        let preflight = check::verify(&output, pages, size, &meta, creator, &xml, profile)?;
        Ok(Output {
            bytes: output,
            preflight,
        })
    }
}

fn invalid(e: impl std::fmt::Display) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        crate::tr_format!("PDF check failed. {e}", "PDF-kontrollen mislyktes. {e}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{document, markdown, paper::Paper};

    #[test]
    fn saved_fields_reach_info_xmp_and_the_pdf_catalog() {
        let metadata = Metadata {
            author: "Åse <A> & B".into(),
            title: "Vår 🌱".into(),
            keywords: "øya, mål; vekst".into(),
            organization: "Forskning & utvikling".into(),
            number: "AB-42".into(),
            revision: "C".into(),
            subject: "Øvelse".into(),
            copyright: "© 2026".into(),
            ..Default::default()
        };
        let original =
            "<!-- linje:document\n{\"extra\":true}\n-->\n\n# Test\n\n[Linje](https://example.org)";
        let updated =
            document::Document::settings_update(original, |s| s.pdf_metadata = metadata.clone())
                .unwrap()
                .unwrap();
        let doc = document::Document::from_markdown(&updated);
        assert_eq!(doc.settings.pdf_metadata, metadata);
        assert_eq!(doc.metadata_field("extra"), Some(&serde_json::json!(true)));
        let paper = Paper::compose(
            &doc,
            &markdown::parse(&doc.text, None),
            "",
            None,
            Some("nb"),
        );
        let pdf = paper.pdf().unwrap();
        let details = inspect(&pdf).unwrap();
        assert_eq!(details["language"], "nb");
        assert_eq!(details["metadata"]["Author"], metadata.author);
        assert_eq!(details["metadata"]["Title"], metadata.title);
        assert_eq!(details["links"], 1);
        assert_eq!(details["bookmarks"], true);
        assert_eq!(details["missing_embedded_fonts"], serde_json::json!([]));
        let xml = String::from_utf8_lossy(&pdf);
        assert!(xml.contains("Åse &lt;A&gt; &amp; B"));
        assert!(xml.contains("<rdf:li>mål</rdf:li>"));
        assert!(xml.contains("<dc:identifier>AB-42</dc:identifier>"));
        assert!(xml.contains("<ark:Revision>C</ark:Revision>"));
        assert!(xml.contains("© 2026"));
        let mut notebook = crate::calculations::notebook::Layout::default();
        notebook.page.pdf_metadata = metadata;
        let (body, saved) =
            crate::calculations::notebook::Layout::decode(&notebook.encode("2 + 2")).unwrap();
        assert_eq!(body, "2 + 2");
        assert_eq!(saved, notebook);
    }

    #[test]
    fn tagged_pdf_links_wrapped_headings_and_paragraphs_to_each_page_in_order() {
        fn items(object: &Object) -> &[Object] {
            object
                .as_array()
                .map_or_else(|_| std::slice::from_ref(object), Vec::as_slice)
        }
        let text = format!(
            "# {}\n\n{}\n\n## Next\n\n<!-- linje:pagebreak -->\n\n### Three\n\n#### Four\n\n##### Five\n\n###### Six\n\nEnd.",
            "A long heading that wraps ".repeat(4),
            "Long paragraph. ".repeat(15)
        );
        let mut source = document::Document::from_markdown(&text);
        source.settings.header.left = "Running title".into();
        source.settings.footer.right = "{page}".into();
        source.settings.numbered_headings = true;
        let paper = Paper::compose(
            &source,
            &markdown::parse(&source.text, None),
            "",
            None,
            Some("nb"),
        );
        assert_eq!(paper.page_count(), 2);
        let bytes = paper.pdf().unwrap();
        assert_eq!(inspect(&bytes).unwrap()["tagged"], true);
        let doc = Document::load_mem(&bytes).unwrap();
        let root = doc
            .catalog()
            .unwrap()
            .get_deref(b"StructTreeRoot", &doc)
            .unwrap()
            .as_dict()
            .unwrap();
        let top = items(root.get(b"K").unwrap())[0].as_reference().unwrap();
        let document = doc.get_dictionary(top).unwrap();
        assert_eq!(document.get(b"S").unwrap().as_name().unwrap(), b"Document");
        let nodes = items(document.get(b"K").unwrap());
        let nums = root
            .get_deref(b"ParentTree", &doc)
            .unwrap()
            .as_dict()
            .unwrap()
            .get(b"Nums")
            .unwrap()
            .as_array()
            .unwrap();
        let mut sequence = vec![];
        for (number, page) in doc.get_pages() {
            let key = doc
                .get_dictionary(page)
                .unwrap()
                .get(b"StructParents")
                .unwrap()
                .as_i64()
                .unwrap();
            let pair = nums
                .as_chunks::<2>()
                .0
                .iter()
                .find(|pair| pair[0].as_i64().unwrap() == key)
                .unwrap();
            let parents = doc.dereference(&pair[1]).unwrap().1.as_array().unwrap();
            let content = doc.get_and_decode_page_content(page).unwrap();
            assert!(content.operations.iter().any(|op| matches!(
                op.operator.as_str(),
                "BMC" | "BDC"
            ) && op.operands[0].as_name().unwrap()
                == b"Artifact"));
            let mut count = 0;
            for op in content.operations.iter().filter(|op| op.operator == "BDC") {
                let Ok(props) = op.operands[1].as_dict() else {
                    continue;
                };
                let Ok(id) = props.get(b"MCID") else { continue };
                let index = id.as_i64().unwrap();
                assert_eq!(index, count);
                count += 1;
                let owner = parents[index as usize].as_reference().unwrap();
                let node = doc.get_dictionary(owner).unwrap();
                assert_eq!(node.get(b"P").unwrap().as_reference().unwrap(), top);
                assert_eq!(node.get(b"Pg").unwrap().as_reference().unwrap(), page);
                assert!(
                    items(node.get(b"K").unwrap())
                        .iter()
                        .any(|k| k.as_i64().unwrap() == index)
                );
                if sequence.last() != Some(&owner) {
                    sequence.push(owner);
                }
            }
            assert_eq!(count as usize, parents.len());
            assert_eq!(sequence.len(), if number == 1 { 3 } else { 8 });
        }
        assert_eq!(
            sequence,
            nodes
                .iter()
                .map(|o| o.as_reference().unwrap())
                .collect::<Vec<_>>()
        );
        let roles = sequence
            .iter()
            .map(|&id| {
                std::str::from_utf8(
                    doc.get_dictionary(id)
                        .unwrap()
                        .get(b"S")
                        .unwrap()
                        .as_name()
                        .unwrap(),
                )
                .unwrap()
            })
            .collect::<Vec<_>>();
        assert_eq!(roles, ["H1", "P", "H2", "H3", "H4", "H5", "H6", "P"]);
    }

    #[test]
    fn inspect_pdf_reads_nested_headings_in_tree_order_and_handles_cycles() {
        let mut doc = Document::new();
        let first = doc.add_object(dictionary! {"S"=>"H4", "K"=>0});
        let second = doc.add_object(dictionary! {"S"=>"H1", "K"=>1});
        let section = doc.add_object(dictionary! {"S"=>"Sect", "K"=>vec![
            second.into(), Object::Dictionary(dictionary!{"S"=>"CustomHeading","K"=>2}),
            first.into(), Object::Dictionary(dictionary!{"S"=>"H6","K"=>3})
        ]});
        let tree = doc.add_object(dictionary! {"Type"=>"StructTreeRoot", "K"=>section,
        "RoleMap"=>dictionary!{"CustomHeading"=>"H2"}});
        let pages =
            doc.add_object(dictionary! {"Type"=>"Pages", "Count"=>0, "Kids"=>Vec::<Object>::new()});
        let catalog =
            doc.add_object(dictionary! {"Type"=>"Catalog", "Pages"=>pages, "StructTreeRoot"=>tree});
        doc.trailer.set("Root", catalog);
        let report = |pdf: &mut Document| {
            let mut bytes = vec![];
            pdf.save_to(&mut bytes).unwrap();
            inspect(&bytes).unwrap()["headings"].clone()
        };
        assert_eq!(
            report(&mut doc),
            serde_json::json!({
                "by_level":[1,1,0,1,0,1], "level_jumps":2,
                "first_jump":{"heading":3,"from":2,"to":4}
            })
        );
        doc.get_dictionary_mut(first).unwrap().set("K", section);
        assert!(report(&mut doc).is_null());
        doc.catalog_mut().unwrap().remove(b"StructTreeRoot");
        assert!(report(&mut doc).is_null());
    }

    #[test]
    fn preflight_rejects_wrong_geometry_missing_fonts_and_metadata_damage() {
        let doc = document::Document::from_markdown("# Overskrift\n\n## Del");
        let paper = Paper::compose(
            &doc,
            &markdown::parse(&doc.text, None),
            "",
            None,
            Some("nb"),
        );
        let bytes = paper.pdf().unwrap();
        let meta = Metadata {
            title: doc.title(),
            language: "nb".into(),
            ..Default::default()
        };
        let saved = Document::load_mem(&bytes).unwrap();
        let xml = String::from_utf8(
            saved
                .catalog()
                .unwrap()
                .get_deref(b"Metadata", &saved)
                .unwrap()
                .as_stream()
                .unwrap()
                .content
                .clone(),
        )
        .unwrap();
        let verify = |b: &[u8], p, s, x: &str| {
            check::verify(b, p, s, &meta, "Linje Writer", x, Profile::Standard)
        };
        let size = paper.dimensions();
        verify(&bytes, 1, size, &xml).unwrap();
        assert!(verify(&bytes, 2, size, &xml).is_err());
        assert!(verify(&bytes, 1, (10., 10.), &xml).is_err());
        assert!(verify(&bytes, 1, size, "bad XMP").is_err());
        assert!(verify(b"%PDF-", 1, size, &xml).is_err());
        let retag = |from: &[u8], to: &str| {
            let mut pdf = saved.clone();
            let heading = pdf
                .objects
                .values_mut()
                .filter_map(|obj| obj.as_dict_mut().ok())
                .find(|node| node.get(b"S").and_then(Object::as_name).ok() == Some(from))
                .unwrap();
            heading.set("S", to);
            let mut changed = vec![];
            pdf.save_to(&mut changed).unwrap();
            changed
        };
        let skipped = retag(b"H1", "H3");
        assert_eq!(
            inspect(&skipped).unwrap()["headings"]["first_jump"],
            serde_json::json!({"heading":1,"from":0,"to":3})
        );
        let message = verify(&skipped, 1, size, &xml).unwrap_err().to_string();
        assert!(message.contains("H3") && message.contains("H1") && !message.contains("H0"));
        let jumped = retag(b"H2", "H4");
        let message = verify(&jumped, 1, size, &xml).unwrap_err().to_string();
        assert!(message.contains("heading 2") || message.contains("overskrift 2"));
        assert!(message.contains("H1") && message.contains("H4"));
        let mut pdf = saved;
        pdf.catalog_mut().unwrap().remove(b"MarkInfo");
        let mut unmarked = vec![];
        pdf.save_to(&mut unmarked).unwrap();
        let message = verify(&unmarked, 1, size, &xml).unwrap_err().to_string();
        assert!(message.contains("reading order") || message.contains("leserekkefølgen"));
        let mut pdf = Document::load_mem(&bytes).unwrap();
        let font = pdf
            .add_object(dictionary! {"Type"=>"Font","Subtype"=>"Type1","BaseFont"=>"Unembedded"});
        let nested=pdf.add_object(Stream::new(dictionary!{"Subtype"=>"Form","Resources"=>dictionary!{"Font"=>dictionary!{"Missing"=>font}}},vec![]));
        let page = pdf.get_pages()[&1];
        pdf.get_dictionary_mut(page).unwrap().set(
            "Resources",
            dictionary! {"XObject"=>dictionary!{"Form"=>nested}},
        );
        let mut broken = vec![];
        pdf.save_to(&mut broken).unwrap();
        assert!(
            verify(&broken, 1, size, &xml)
                .unwrap_err()
                .to_string()
                .contains("Unembedded")
        );
        assert_eq!(
            inspect(&broken).unwrap()["missing_embedded_fonts"][0],
            "Unembedded"
        );
    }
}
