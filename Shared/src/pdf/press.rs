//! A colour-managed PDF/X-4 print copy. Keep the press condition separate
//! from the sRGB source colour space. No colour conversion or invented bleed.
mod colors;
mod icc;

use super::*;
use icc::valid_icc;
use sha2::{Digest, Sha256};
use std::{io::Read, path::Path, sync::Arc};

#[derive(Clone, PartialEq, Eq)]
pub struct Press {
    pub(super) name: String,
    bytes: Arc<[u8]>,
}

impl std::fmt::Debug for Press {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Press").field(&self.name).finish()
    }
}

fn invalid_icc() -> io::Error {
    invalid(tr(
        "Choose a CMYK printer profile (.icc or .icm, ICC v2 or v4) supplied by your print provider.",
        "Velg en CMYK-trykkprofil fra trykkeriet (.icc eller .icm, ICC v2 eller v4).",
    ))
}

fn unsupported() -> io::Error {
    invalid(tr(
        "Could not prepare this document for PDF/X-4. Check inserted pages and images or export a regular PDF.",
        "Kunne ikke klargjøre dokumentet for PDF/X-4. Sjekk innlagte sider og bilder eller eksporter en vanlig PDF.",
    ))
}

const LIMIT: usize = 32 * 1024 * 1024;

impl Press {
    pub fn load(path: &Path) -> io::Result<Self> {
        let file = crate::file_io::open_regular(path)?;
        if !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("icc") || s.eq_ignore_ascii_case("icm"))
            || file.metadata()?.len() > LIMIT as u64
        {
            return Err(invalid_icc());
        }
        let mut bytes = Vec::new();
        file.take(LIMIT as u64 + 1).read_to_end(&mut bytes)?;
        if bytes.len() > LIMIT || !valid_icc(&bytes) {
            return Err(invalid_icc());
        }
        let name = clean(&path.file_stem().ok_or_else(invalid_icc)?.to_string_lossy());
        if name.is_empty() {
            return Err(invalid_icc());
        }
        Ok(Self {
            name,
            bytes: bytes.into(),
        })
    }

    pub(super) fn choose() -> io::Result<Option<Self>> {
        let prompt = tr("Choose CMYK profile", "Velg CMYK-profil");
        #[cfg(target_os = "macos")]
        let path = crate::native::choose_file(&["icc", "icm"], prompt);
        #[cfg(windows)]
        let path = rfd::FileDialog::new()
            .set_title(prompt)
            .add_filter("ICC", &["icc", "icm"])
            .pick_file();
        path.as_deref().map(Self::load).transpose()
    }
}

const ID: &str = "<pdfxid:GTS_PDFXVersion>PDF/X-4</pdfxid:GTS_PDFXVersion>";
fn dictionary_of(obj: &Object) -> Option<&Dictionary> {
    match obj {
        Object::Stream(s) => Some(&s.dict),
        _ => obj.as_dict().ok(),
    }
}

pub(super) fn prepare(
    doc: &mut Document,
    info: &mut Dictionary,
    xml: &mut String,
    source: &[u8],
    press: &Press,
) -> io::Result<()> {
    if doc.version.as_str() > "1.7" || doc.trailer.has(b"Encrypt") {
        return Err(unsupported());
    }
    doc.version = "1.6".into();
    let hash = Sha256::new()
        .chain_update(source)
        .chain_update(&press.bytes)
        .finalize();
    let id = Object::String(hash[..16].to_vec(), lopdf::StringFormat::Hexadecimal);
    doc.trailer.set("ID", vec![id.clone(), id]);
    let uuid = |bytes: &[u8]| {
        let mut v = u128::from_be_bytes(bytes.try_into().unwrap());
        v = (v & !(0xf000u128 << 64 | 3u128 << 62)) | 0x4000u128 << 64 | 2u128 << 62;
        let s = format!("{v:032x}");
        format!(
            "uuid:{}-{}-{}-{}-{}",
            &s[..8],
            &s[8..12],
            &s[12..16],
            &s[16..20],
            &s[20..]
        )
    };
    let document = uuid(&hash[..16]);
    let instance = uuid(&hash[16..]);
    info.set("Trapped", "False");
    info.set("GTS_PDFXVersion", text_string("PDF/X-4"));
    let date = xml
        .split_once("<xmp:ModifyDate>")
        .and_then(|(_, s)| s.split_once('<'))
        .ok_or_else(unsupported)?
        .0;
    let revision = info
        .get(b"Revision")
        .and_then(lopdf::decode_text_string)
        .map(|s| escaped(&s))
        .unwrap_or_else(|_| "1".into());
    let properties = format!(
        r#"<rdf:Description rdf:about="" xmlns:pdfxid="http://www.npes.org/pdfx/ns/id/" xmlns:pdf="http://ns.adobe.com/pdf/1.3/" xmlns:xmpMM="http://ns.adobe.com/xap/1.0/mm/" xmlns:xmp="http://ns.adobe.com/xap/1.0/">
{ID}
<pdf:Trapped>False</pdf:Trapped>
<xmp:MetadataDate>{date}</xmp:MetadataDate>
<xmpMM:DocumentID>{document}</xmpMM:DocumentID>
<xmpMM:InstanceID>{instance}</xmpMM:InstanceID>
<xmpMM:VersionID>{revision}</xmpMM:VersionID>
<xmpMM:RenditionClass>default</xmpMM:RenditionClass>
</rdf:Description>
"#
    );
    xml.insert_str(xml.find("</rdf:RDF>").ok_or_else(unsupported)?, &properties);
    let output = doc.add_object(Stream::new(dictionary! {"N"=>4}, press.bytes.to_vec()));
    let intent = doc.add_object(dictionary! {"Type"=>"OutputIntent","S"=>"GTS_PDFX",
    "OutputConditionIdentifier"=>text_string(&press.name),"OutputCondition"=>text_string(&press.name),
    "Info"=>text_string(&press.name),"DestOutputProfile"=>output});
    let catalog = doc.catalog_mut().map_err(invalid)?;
    catalog.remove(b"Version");
    catalog.remove(b"OpenAction");
    catalog.set("OutputIntents", vec![Object::Reference(intent)]);
    let rgb = doc.add_object(Stream::new(dictionary! {"N"=>3}, archive::SRGB.to_vec()));
    let default_rgb = doc.add_object(vec![
        Object::Name(b"ICCBased".to_vec()),
        Object::Reference(rgb),
    ]);
    for id in doc.get_pages().into_values() {
        let media = check::inherited(doc, id, b"MediaBox")
            .ok_or_else(unsupported)?
            .clone();
        let resources = check::inherited(doc, id, b"Resources")
            .cloned()
            .unwrap_or_else(|| dictionary! {}.into());
        let page = doc.get_dictionary_mut(id).map_err(invalid)?;
        page.remove(b"Annots");
        page.remove(b"ArtBox");
        page.remove(b"BleedBox");
        page.set("TrimBox", media);
        page.set("Resources", resources);
    }
    // Each form or pattern may have its own resource scope. Preserve calibrated
    // source colours and assign sRGB only to uncalibrated RGB graphics.
    let ids: Vec<_> = doc
        .objects
        .iter()
        .filter_map(|(&id, o)| {
            dictionary_of(o)
                .filter(|d| d.has(b"Resources") || d.has(b"Group"))
                .map(|_| id)
        })
        .collect();
    for id in ids {
        let d = dictionary_of(doc.get_object(id).map_err(invalid)?).ok_or_else(unsupported)?;
        let get = |d: &Dictionary, key: &[u8]| {
            d.get_deref(key, doc)
                .and_then(Object::as_dict)
                .cloned()
                .map_err(invalid)
        };
        let resources = if d.has(b"Resources") {
            let mut res = get(d, b"Resources")?;
            let mut colors = if res.has(b"ColorSpace") {
                get(&res, b"ColorSpace")?
            } else {
                Dictionary::new()
            };
            if !colors.has(b"DefaultRGB") {
                colors.set("DefaultRGB", default_rgb);
            }
            res.set("ColorSpace", colors);
            Some(res)
        } else {
            None
        };
        let group = if d.has(b"Group") {
            let mut g = get(d, b"Group")?;
            if g.get(b"S").and_then(Object::as_name).ok() == Some(b"Transparency")
                && g.get_deref(b"CS", doc).and_then(Object::as_name).ok() == Some(b"DeviceRGB")
            {
                g.set("CS", "DeviceCMYK");
            }
            Some(g)
        } else {
            None
        };
        let d = match doc.get_object_mut(id).map_err(invalid)? {
            Object::Stream(s) => &mut s.dict,
            o => o.as_dict_mut().map_err(invalid)?,
        };
        if let Some(res) = resources {
            d.set("Resources", res);
        }
        if let Some(g) = group {
            d.set("Group", g);
        }
    }
    Ok(())
}

fn same_box(a: &Object, b: &Object) -> bool {
    let (Ok(a), Ok(b)) = (a.as_array(), b.as_array()) else {
        return false;
    };
    a.len() == 4
        && b.len() == 4
        && a.iter()
            .zip(b)
            .all(|(x, y)| matches!((x.as_float_f64(), y.as_float_f64()), (Ok(x), Ok(y)) if x == y))
}

// Report evidence from the saved bytes. A version string alone does not
// identify a print profile or establish PDF/X conformance.
pub(super) fn inspect_print(doc: &Document, catalog: &Dictionary) -> Option<serde_json::Value> {
    let text = |d: &Dictionary, key: &[u8]| {
        let value = lopdf::decode_text_string(d.get_deref(key, doc).ok()?).ok()?;
        Some(value.chars().take(512).collect::<String>())
    };
    let version = doc
        .trailer
        .get_deref(b"Info", doc)
        .and_then(Object::as_dict)
        .ok()
        .and_then(|info| text(info, b"GTS_PDFXVersion"));
    let mut intents = catalog
        .get_deref(b"OutputIntents", doc)
        .and_then(Object::as_array)
        .into_iter()
        .flatten()
        .filter_map(|item| doc.dereference(item).ok()?.1.as_dict().ok())
        .filter(|d| d.get_deref(b"S", doc).and_then(Object::as_name).ok() == Some(b"GTS_PDFX"));
    let first = intents.next();
    if first.is_none() && version.is_none() {
        return None;
    }
    let count = usize::from(first.is_some()) + intents.count();
    let intent = first.filter(|_| count == 1);
    let profile = intent.and_then(|d| {
        let stream = d
            .get_deref(b"DestOutputProfile", doc)
            .ok()?
            .as_stream()
            .ok()?;
        let bytes = stream.get_plain_content_with_limit(LIMIT).ok()?;
        let n = stream
            .dict
            .get_deref(b"N", doc)
            .and_then(Object::as_i64)
            .ok();
        Some(serde_json::json!({
            "sha256": format!("{:x}", Sha256::digest(&bytes)),
            "components": n,
            "supported_cmyk": n == Some(4) && valid_icc(&bytes)
        }))
    });
    let mut trim = 0;
    let mut matching = 0;
    let mut bleed = 0;
    for id in doc.page_iter() {
        let page = doc.get_dictionary(id).ok()?;
        if let Ok(bounds) = page.get_deref(b"TrimBox", doc) {
            trim += 1;
            if check::inherited(doc, id, b"MediaBox").is_some_and(|media| same_box(bounds, media)) {
                matching += 1;
            }
        }
        if page.has(b"BleedBox") {
            bleed += 1;
        }
    }
    Some(serde_json::json!({
        "pdfx_version": version,
        "pdfx_intents": count,
        "output_condition": intent.and_then(|d| text(d, b"OutputConditionIdentifier")),
        "profile": profile,
        "trim_box_pages": trim, "trim_matches_media_pages": matching, "bleed_box_pages": bleed
    }))
}

pub(super) fn verify(doc: &Document, xml: &str, press: &Press) -> io::Result<()> {
    let catalog = doc.catalog().map_err(invalid)?;
    let info = doc
        .trailer
        .get_deref(b"Info", doc)
        .and_then(Object::as_dict)
        .map_err(invalid)?;
    let [intent] = catalog
        .get(b"OutputIntents")
        .and_then(Object::as_array)
        .map_err(invalid)?
        .as_slice()
    else {
        return Err(unsupported());
    };
    let intent = doc
        .dereference(intent)
        .and_then(|(_, o)| o.as_dict())
        .map_err(invalid)?;
    let icc = intent
        .get_deref(b"DestOutputProfile", doc)
        .and_then(Object::as_stream)
        .map_err(invalid)?;
    if doc.version != "1.6"
        || catalog.has(b"Version")
        || doc.trailer.has(b"Encrypt")
        || !doc
            .trailer
            .get(b"ID")
            .and_then(Object::as_array)
            .is_ok_and(|a| {
                a.len() == 2
                    && a.iter()
                        .all(|id| id.as_str().is_ok_and(|bytes| bytes.len() == 16))
            })
        || info.get(b"GTS_PDFXVersion").and_then(Object::as_str).ok() != Some(b"PDF/X-4")
        || intent
            .get(b"OutputConditionIdentifier")
            .and_then(lopdf::decode_text_string)
            .ok()
            .as_ref()
            != Some(&press.name)
        || !xml.contains(ID)
        || !xml.contains("<pdf:Trapped>False</pdf:Trapped>")
        || xml.contains("<pdfaid:part>")
        || info.get(b"Trapped").and_then(Object::as_name).ok() != Some(b"False")
        || intent.get(b"S").and_then(Object::as_name).ok() != Some(b"GTS_PDFX")
        || intent.has(b"DestOutputProfileRef")
        || icc.dict.has(b"Filter")
        || icc.dict.get(b"N").and_then(Object::as_i64).ok() != Some(4)
        || icc.content != press.bytes.as_ref()
    {
        return Err(unsupported());
    }
    for id in doc.page_iter() {
        let page = doc.get_dictionary(id).map_err(invalid)?;
        let media = check::inherited(doc, id, b"MediaBox").ok_or_else(unsupported)?;
        if page.has(b"Annots")
            || page.has(b"ArtBox")
            || page.has(b"BleedBox")
            || !page
                .get_deref(b"TrimBox", doc)
                .is_ok_and(|trim| same_box(trim, media))
            || check::inherited(doc, id, b"CropBox").is_some_and(|crop| !same_box(crop, media))
            || check::inherited(doc, id, b"Rotate").is_some_and(|r| r.as_i64().ok() != Some(0))
            || (page.has(b"UserUnit")
                && page
                    .get_deref(b"UserUnit", doc)
                    .and_then(Object::as_float_f64)
                    .ok()
                    != Some(1.0))
            || !page.has(b"Resources")
        {
            return Err(unsupported());
        }
    }
    let mut colors = colors::Check::default();
    for obj in doc.objects.values() {
        let Some(d) = dictionary_of(obj) else {
            continue;
        };
        if let Object::Stream(stream) = obj
            && (d.has(b"F")
                || (d.has(b"Filter")
                    && stream
                        .filters()
                        .map_err(invalid)?
                        .into_iter()
                        .any(|filter| {
                            !matches!(
                                filter,
                                b"ASCIIHexDecode"
                                    | b"ASCII85Decode"
                                    | b"FlateDecode"
                                    | b"RunLengthDecode"
                                    | b"CCITTFaxDecode"
                                    | b"JBIG2Decode"
                                    | b"DCTDecode"
                                    | b"JPXDecode"
                            )
                        })))
        {
            return Err(unsupported());
        }
        if [
            b"AA".as_slice(),
            b"JavaScript",
            b"EmbeddedFiles",
            b"AcroForm",
            b"OPI",
            b"Alternates",
            b"PresSteps",
            b"Ref",
            b"TR",
            b"TR2",
        ]
        .iter()
        .any(|key| d.has(key))
            || matches!(
                d.get(b"S").and_then(Object::as_name).ok(),
                Some(b"JavaScript" | b"Launch" | b"GoToR" | b"URI")
            )
            || matches!(
                d.get(b"Subtype").and_then(Object::as_name).ok(),
                Some(b"Link" | b"PS")
            )
        {
            return Err(unsupported());
        }
        colors.check(doc, d, press)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "macos")]
    use crate::{document, markdown, paper::Paper};

    #[test]
    fn report_identifies_the_decoded_profile_and_avoids_ambiguous_intents() {
        let mut doc = Document::new();
        let mut stream = Stream::new(dictionary! {"N"=>3}, archive::SRGB.to_vec());
        stream.compress().unwrap();
        let profile = doc.add_object(stream);
        let intent = doc.add_object(dictionary! {"S"=>"GTS_PDFX", "DestOutputProfile"=>profile});
        let mut catalog = dictionary! {};
        assert!(inspect_print(&doc, &catalog).is_none());
        catalog.set("OutputIntents", vec![intent.into()]);
        let report = inspect_print(&doc, &catalog).unwrap();
        assert_eq!(
            report["profile"]["sha256"],
            format!("{:x}", Sha256::digest(archive::SRGB))
        );
        assert_eq!(report["profile"]["supported_cmyk"], false);
        catalog.set("OutputIntents", vec![intent.into(), intent.into()]);
        let report = inspect_print(&doc, &catalog).unwrap();
        assert_eq!(report["pdfx_intents"], 2);
        assert!(report["profile"].is_null());
    }

    #[test]
    fn reject_display_profiles_and_incomplete_press_data() {
        assert!(!valid_icc(archive::SRGB));
        let mut bad = vec![0u8; 160];
        bad[..4].copy_from_slice(&160u32.to_be_bytes());
        bad[8] = 4;
        bad[12..24].copy_from_slice(b"prtrCMYKLab ");
        bad[36..40].copy_from_slice(b"acsp");
        for count in [0u32, 1, u32::MAX] {
            bad[128..132].copy_from_slice(&count.to_be_bytes());
            bad[136..140].copy_from_slice(&u32::MAX.to_be_bytes());
            assert!(!valid_icc(&bad));
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn output_profile_and_trim_are_checked_without_changing_the_interactive_copy() {
        let profile = Press::load(Path::new(
            "/System/Library/ColorSync/Profiles/Generic CMYK Profile.icc",
        ))
        .unwrap();
        let mut damaged = profile.bytes.to_vec();
        damaged[16..20].copy_from_slice(b"RGB ");
        assert!(!valid_icc(&damaged));
        let mut source = document::Document::from_markdown(
            "# Åse\n\n## Bok\n\n[Les mer](https://example.org)\n\n- Ett\n- To",
        );
        source.settings.pdf_metadata.revision = "1.2 & 3".into();
        let paper = Paper::compose(
            &source,
            &markdown::parse(&source.text, None),
            "",
            None,
            Some("nb"),
        );
        let output = paper.prepare_pdf(Profile::PdfX4(profile.clone())).unwrap();
        let report = output.preflight.unwrap();
        assert!(
            report.contains("Generic CMYK Profile") && report.contains("mm"),
            "{report}"
        );
        assert!(
            paper
                .prepare_pdf(Profile::Standard)
                .unwrap()
                .preflight
                .is_none()
        );
        let bytes = output.bytes;
        assert_eq!(inspect(&bytes).unwrap()["links"], 0);
        assert_eq!(inspect(&bytes).unwrap()["bookmarks"], true);
        let normal = paper.pdf().unwrap();
        assert_eq!(inspect(&normal).unwrap()["links"], 1);
        assert!(
            !Document::load_mem(&normal)
                .unwrap()
                .catalog()
                .unwrap()
                .has(b"OutputIntents")
        );
        let mut doc = Document::load_mem(&bytes).unwrap();
        let xml = String::from_utf8(
            doc.catalog()
                .unwrap()
                .get_deref(b"Metadata", &doc)
                .unwrap()
                .as_stream()
                .unwrap()
                .content
                .clone(),
        )
        .unwrap();
        verify(&doc, &xml, &profile).unwrap();
        assert!(xml.contains("<xmpMM:VersionID>1.2 &amp; 3</xmpMM:VersionID>"));
        let mut broken = doc.clone();
        broken.add_object(Stream::new(dictionary! {"Filter"=>"LZWDecode"}, vec![1]));
        assert!(verify(&broken, &xml, &profile).is_err());
        let mut bad = profile.clone();
        bad.bytes = archive::SRGB.into();
        assert!(verify(&doc, &xml, &bad).is_err());
        let page = doc.get_pages()[&1];
        for (key, value) in [
            (
                "CropBox",
                Object::Array(vec![0.into(), 0.into(), 50.into(), 50.into()]),
            ),
            ("UserUnit", 2.into()),
            ("Rotate", 90.into()),
            ("BleedBox", Object::Null),
        ] {
            let mut changed = doc.clone();
            changed.get_dictionary_mut(page).unwrap().set(key, value);
            assert!(verify(&changed, &xml, &profile).is_err(), "{key}");
        }
        let mut wrong = doc.clone();
        let rgb = wrong.add_object(Stream::new(dictionary! {"N"=>3}, profile.bytes.to_vec()));
        let space = vec![Object::Name(b"ICCBased".to_vec()), Object::Reference(rgb)];
        wrong.get_dictionary_mut(page).unwrap().set(
            "Resources",
            dictionary! {
                "ColorSpace"=>dictionary!{"DefaultRGB"=>space}
            },
        );
        assert!(verify(&wrong, &xml, &profile).is_err());
        doc.get_dictionary_mut(page).unwrap().remove(b"TrimBox");
        let report = inspect_print(&doc, doc.catalog().unwrap()).unwrap();
        assert_eq!(report["trim_box_pages"], 0);
        assert_eq!(report["trim_matches_media_pages"], 0);
        assert!(verify(&doc, &xml, &profile).is_err());
    }
}
