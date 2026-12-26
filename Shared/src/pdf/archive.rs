//! PDF/A-2b for the two Linje renderers. These checks apply to our own output,
//! not to arbitrary input PDFs or as a replacement for an ISO validator.
use super::*;
use sha2::{Digest, Sha256};

pub(super) const SRGB: &[u8] = include_bytes!("../../assets/sRGB-v2-magic.icc");
const IDENTIFICATION: &str = r#"<rdf:Description rdf:about="" xmlns:pdfaid="http://www.aiim.org/pdfa/ns/id/">
<pdfaid:part>2</pdfaid:part><pdfaid:conformance>B</pdfaid:conformance>
</rdf:Description>
"#;
const REVISION_SCHEMA: &str = r#"<rdf:Description rdf:about=""
 xmlns:pdfaExtension="http://www.aiim.org/pdfa/ns/extension/"
 xmlns:pdfaSchema="http://www.aiim.org/pdfa/ns/schema#"
 xmlns:pdfaProperty="http://www.aiim.org/pdfa/ns/property#">
<pdfaExtension:schemas><rdf:Bag><rdf:li rdf:parseType="Resource">
<pdfaSchema:schema>Ark document metadata</pdfaSchema:schema>
<pdfaSchema:namespaceURI>https://github.com/StTvKi/Ark/ns/1.0/</pdfaSchema:namespaceURI>
<pdfaSchema:prefix>ark</pdfaSchema:prefix>
<pdfaSchema:property><rdf:Seq><rdf:li rdf:parseType="Resource">
<pdfaProperty:name>Revision</pdfaProperty:name>
<pdfaProperty:valueType>Text</pdfaProperty:valueType>
<pdfaProperty:category>external</pdfaProperty:category>
<pdfaProperty:description>Document revision</pdfaProperty:description>
</rdf:li></rdf:Seq></pdfaSchema:property>
</rdf:li></rdf:Bag></pdfaExtension:schemas>
</rdf:Description>
"#;

fn unsupported() -> io::Error {
    invalid(tr(
        "This document contains content that Linje cannot preserve in PDF/A-2b. Check images and inserted pages or export a regular PDF.",
        "Dokumentet inneholder innhold som Linje ikke kan bevare i PDF/A-2b. Sjekk bilder og innlagte sider eller eksporter en vanlig PDF.",
    ))
}

pub(super) fn prepare(doc: &mut Document, xml: &mut String, source: &[u8]) -> io::Result<()> {
    if doc.version.as_str() > "1.7" || doc.trailer.has(b"Encrypt") {
        return Err(unsupported());
    }
    doc.version = "1.7".into();
    let hash = Sha256::digest(source);
    let id = Object::String(hash[..16].to_vec(), lopdf::StringFormat::Hexadecimal);
    doc.trailer.set("ID", vec![id.clone(), id]);
    let end = xml.find("</rdf:RDF>").ok_or_else(unsupported)?;
    xml.insert_str(end, IDENTIFICATION);
    if xml.contains("<ark:Revision>") {
        xml.insert_str(end, REVISION_SCHEMA);
    }
    let profile = doc.add_object(Stream::new(dictionary! {"N"=>3}, SRGB.to_vec()));
    let intent = doc.add_object(dictionary! {
        "Type"=>"OutputIntent","S"=>"GTS_PDFA1",
        "OutputConditionIdentifier"=>text_string("sRGB IEC61966-2.1"),
        "Info"=>text_string("sRGB IEC61966-2.1"),
        "DestOutputProfile"=>profile
    });
    doc.catalog_mut()
        .map_err(invalid)?
        .set("OutputIntents", vec![Object::Reference(intent)]);
    for object in doc.objects.values_mut() {
        match object {
            Object::Stream(s) if subtype(&s.dict) == Some(b"Image") => {
                // PDF viewers may otherwise choose different resampling algorithms.
                s.dict.remove(b"Interpolate");
            }
            Object::Dictionary(d) if subtype(d) == Some(b"Link") => {
                let flags = d.get(b"F").and_then(Object::as_i64).unwrap_or(0);
                d.set("F", (flags | 4) & !(1 | 2 | 32 | 256));
            }
            _ => {}
        }
    }
    Ok(())
}

fn subtype(dict: &Dictionary) -> Option<&[u8]> {
    dict.get(b"Subtype").ok()?.as_name().ok()
}

pub(super) fn verify(doc: &Document, xml: &str) -> io::Result<()> {
    let catalog = doc.catalog().map_err(invalid)?;
    let intents = catalog
        .get(b"OutputIntents")
        .and_then(Object::as_array)
        .map_err(invalid)?;
    let [intent] = intents.as_slice() else {
        return Err(unsupported());
    };
    let intent = doc
        .dereference(intent)
        .and_then(|(_, o)| o.as_dict())
        .map_err(invalid)?;
    let profile = intent
        .get_deref(b"DestOutputProfile", doc)
        .and_then(Object::as_stream)
        .map_err(invalid)?;
    if doc.version != "1.7"
        || doc.trailer.has(b"Encrypt")
        || !doc
            .trailer
            .get(b"ID")
            .and_then(Object::as_array)
            .is_ok_and(|a| {
                a.len() == 2 && a.iter().all(|id| id.as_str().is_ok_and(|s| !s.is_empty()))
            })
        || !xml.contains(IDENTIFICATION)
        || (xml.contains("<ark:Revision>") && !xml.contains(REVISION_SCHEMA))
        || intent.get(b"S").and_then(Object::as_name).ok() != Some(b"GTS_PDFA1")
        || profile.dict.get(b"N").and_then(Object::as_i64).ok() != Some(3)
        || profile.content != SRGB
    {
        return Err(unsupported());
    }
    for object in doc.objects.values() {
        let d = match object {
            Object::Dictionary(d) => d,
            Object::Stream(s) => &s.dict,
            _ => continue,
        };
        if d.has(b"AA")
            || d.has(b"JavaScript")
            || d.has(b"EmbeddedFiles")
            || matches!(
                d.get(b"S").and_then(Object::as_name).ok(),
                Some(b"JavaScript" | b"Launch" | b"GoToR")
            )
            || (subtype(d) == Some(b"Link")
                && !d
                    .get(b"F")
                    .and_then(Object::as_i64)
                    .is_ok_and(|f| f & (1 | 2 | 4 | 32 | 256) == 4))
            || (subtype(d) == Some(b"Image") && d.has(b"Interpolate"))
            || d.get_deref(b"ColorSpace", doc)
                .and_then(Object::as_name)
                .ok()
                == Some(b"DeviceCMYK")
        {
            return Err(unsupported());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{document, markdown, paper::Paper};

    #[test]
    fn pdf_a_is_opt_in_and_preserves_links_tags_and_revision() {
        let mut source = document::Document::from_markdown(
            "# Økonomi\n\n[Linje](https://example.org)\n\n- Først\n- Sist",
        );
        source.settings.pdf_metadata.revision = "R&D 4".into();
        let blocks = markdown::parse(&source.text, None);
        let paper = Paper::compose(&source, &blocks, "", None, Some("nb"));
        let normal = paper.pdf().unwrap();
        let archive = paper.pdf_with(Profile::PdfA2b).unwrap();
        for (bytes, expected) in [
            (&normal, false),
            (&archive, true),
            (&paper.pdf().unwrap(), false),
        ] {
            let pdf = Document::load_mem(bytes).unwrap();
            let catalog = pdf.catalog().unwrap();
            let xmp = catalog
                .get_deref(b"Metadata", &pdf)
                .unwrap()
                .as_stream()
                .unwrap();
            let xml = std::str::from_utf8(&xmp.content).unwrap();
            assert_eq!(xml.contains(IDENTIFICATION), expected);
            assert_eq!(xml.contains(REVISION_SCHEMA), expected);
            assert!(xml.contains("<ark:Revision>R&amp;D 4</ark:Revision>"));
            let details = inspect(bytes).unwrap();
            assert_eq!(details["tagged"], true);
            assert_eq!(details["links"], 1);
            assert_eq!(details["bookmarks"], true);
            if expected {
                verify(&pdf, xml).unwrap();
                let mut damaged = pdf.clone();
                damaged.catalog_mut().unwrap().remove(b"OutputIntents");
                assert!(verify(&damaged, xml).is_err());
                let mut damaged = pdf.clone();
                damaged.trailer.remove(b"ID");
                assert!(verify(&damaged, xml).is_err());
                let mut damaged = pdf.clone();
                for object in damaged.objects.values_mut() {
                    if let Ok(d) = object.as_dict_mut()
                        && subtype(d) == Some(b"Link")
                    {
                        d.set("F", 0);
                    }
                }
                assert!(verify(&damaged, xml).is_err());
            }
        }
    }

    #[test]
    fn pdf_a_preserves_image_samples_and_rejects_unsupported_colour() {
        let mut doc = Document::new();
        let catalog = doc.add_object(dictionary! {"Type"=>"Catalog"});
        doc.trailer.set("Root", catalog);
        let image = doc.add_object(Stream::new(
            dictionary! {
                "Subtype"=>"Image", "Interpolate"=>true, "ColorSpace"=>"DeviceRGB"
            },
            vec![14, 31, 65],
        ));
        let mut xml = Metadata::default().xmp("Linje Layout");
        prepare(&mut doc, &mut xml, b"sample").unwrap();
        assert!(!xml.contains(REVISION_SCHEMA));
        let stream = doc.get_object(image).unwrap().as_stream().unwrap();
        assert_eq!(stream.content, [14, 31, 65]);
        assert!(!stream.dict.has(b"Interpolate"));
        verify(&doc, &xml).unwrap();
        doc.get_object_mut(image)
            .unwrap()
            .as_stream_mut()
            .unwrap()
            .dict
            .set("ColorSpace", "DeviceCMYK");
        assert!(verify(&doc, &xml).is_err());
    }
}
