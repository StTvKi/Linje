//! Reopen the exact bytes passed to the atomic writer. No changes to the destination on failure.
use super::*;
use lopdf::{ObjectId, decode_text_string};
use std::collections::{BTreeSet, HashSet};

pub(super) fn field(doc: &Document, dict: &Dictionary, key: &[u8]) -> Option<String> {
    decode_text_string(dict.get_deref(key, doc).ok()?).ok()
}

pub(super) fn inherited<'a>(doc: &'a Document, id: ObjectId, key: &[u8]) -> Option<&'a Object> {
    let mut page = doc.get_dictionary(id).ok()?;
    for _ in 0..64 {
        if page.has(key) {
            return page.get_deref(key, doc).ok();
        }
        page = page.get_deref(b"Parent", doc).ok()?.as_dict().ok()?;
    }
    None
}

fn embedded(doc: &Document, font: &Dictionary) -> bool {
    if font
        .get(b"Subtype")
        .and_then(Object::as_name)
        .is_ok_and(|s| s == b"Type3")
    {
        return font
            .get_deref(b"CharProcs", doc)
            .and_then(Object::as_dict)
            .is_ok_and(|d| !d.is_empty());
    }
    let Ok(descriptor) = font
        .get_deref(b"FontDescriptor", doc)
        .and_then(Object::as_dict)
    else {
        return false;
    };
    [b"FontFile".as_slice(), b"FontFile2", b"FontFile3"]
        .iter()
        .any(|key| {
            descriptor
                .get_deref(key, doc)
                .and_then(Object::as_stream)
                .is_ok_and(|s| !s.content.is_empty())
        })
}

#[derive(Default)]
pub(super) struct Fonts {
    seen: BTreeSet<ObjectId>,
    pub(super) names: BTreeSet<String>,
    pub(super) missing: BTreeSet<String>,
    without_to_unicode: BTreeSet<String>,
}

impl Fonts {
    fn scan(&mut self, doc: &Document, resources: &Dictionary, depth: usize) -> io::Result<()> {
        if depth > 64 {
            return Err(invalid(tr(
                "Too many nested PDF resources.",
                "For mange nivåer med PDF-ressurser.",
            )));
        }
        for kind in [b"Font".as_slice(), b"XObject", b"Pattern"] {
            if !resources.has(kind) {
                continue;
            }
            let entries = resources
                .get_deref(kind, doc)
                .and_then(Object::as_dict)
                .map_err(invalid)?;
            for (key, entry) in entries.iter() {
                let (id, value) = doc.dereference(entry).map_err(invalid)?;
                if id.is_some_and(|id| !self.seen.insert(id)) {
                    continue;
                }
                let dict = match value {
                    Object::Stream(s) => &s.dict,
                    _ => value.as_dict().map_err(invalid)?,
                };
                if dict.has(b"Resources") {
                    self.scan(
                        doc,
                        dict.get_deref(b"Resources", doc)
                            .and_then(Object::as_dict)
                            .map_err(invalid)?,
                        depth + 1,
                    )?;
                }
                if kind != b"Font" {
                    continue;
                }
                let name = String::from_utf8_lossy(
                    dict.get(b"BaseFont")
                        .and_then(Object::as_name)
                        .unwrap_or(key),
                )
                .into_owned();
                let ok = if dict.has(b"DescendantFonts") {
                    let fonts = dict
                        .get_deref(b"DescendantFonts", doc)
                        .and_then(Object::as_array)
                        .map_err(invalid)?;
                    !fonts.is_empty()
                        && fonts.iter().all(|f| {
                            doc.dereference(f)
                                .and_then(|(_, obj)| obj.as_dict())
                                .is_ok_and(|d| embedded(doc, d))
                        })
                } else {
                    embedded(doc, dict)
                };
                if !unicode::has_map(doc, dict) {
                    self.without_to_unicode.insert(name.clone());
                }
                self.names.insert(name.clone());
                if !ok {
                    self.missing.insert(name);
                }
            }
        }
        Ok(())
    }

    pub(super) fn page(&mut self, doc: &Document, id: ObjectId) -> io::Result<()> {
        if let Some(resources) = inherited(doc, id, b"Resources") {
            self.scan(doc, resources.as_dict().map_err(invalid)?, 0)?;
        }
        Ok(())
    }
}

pub(super) fn verify(
    bytes: &[u8],
    pages: usize,
    size: (f64, f64),
    metadata: &Metadata,
    creator: &str,
    xml: &str,
    profile: Profile,
) -> io::Result<Option<String>> {
    let doc = Document::load_mem(bytes).map_err(invalid)?;
    let catalog = doc.catalog().map_err(invalid)?;
    unicode::verify(&doc)?;
    if profile == Profile::PdfA2b {
        archive::verify(&doc, xml)?;
    } else if let Profile::PdfX4(press) = &profile {
        press::verify(&doc, xml, press)?;
    }
    if catalog.has(b"StructTreeRoot") {
        verify_tags(&doc, catalog)?;
    }
    let count = catalog
        .get_deref(b"Pages", &doc)
        .and_then(Object::as_dict)
        .and_then(|d| d.get(b"Count"))
        .and_then(Object::as_i64)
        .map_err(invalid)?;
    let ids = doc.get_pages();
    if pages == 0 || count != pages as i64 || ids.len() != pages {
        return Err(invalid(tr("Unexpected page count.", "Uventet sidetall.")));
    }
    let info = doc
        .trailer
        .get_deref(b"Info", &doc)
        .and_then(Object::as_dict)
        .map_err(invalid)?;
    let xmp = catalog
        .get_deref(b"Metadata", &doc)
        .and_then(Object::as_stream)
        .map_err(invalid)?;
    catalog::verify(&doc, info, xml)?;
    if xmp.content != xml.as_bytes()
        || field(&doc, catalog, b"Lang").as_ref() != Some(&metadata.language)
        || metadata
            .info(creator)
            .iter()
            .any(|(key, value)| field(&doc, info, key.as_bytes()).unwrap_or_default() != *value)
    {
        return Err(invalid(tr(
            "The metadata does not match the document.",
            "Metadataene stemmer ikke med dokumentet.",
        )));
    }
    let mut fonts = Fonts::default();
    for (number, id) in ids {
        let bounds = inherited(&doc, id, b"MediaBox")
            .and_then(|v| v.as_array().ok())
            .and_then(|a| <&[Object; 4]>::try_from(a.as_slice()).ok())
            .and_then(|[x, y, r, t]| {
                Some((
                    r.as_float_f64().ok()? - x.as_float_f64().ok()?,
                    t.as_float_f64().ok()? - y.as_float_f64().ok()?,
                ))
            });
        if !bounds.is_some_and(|(w, h)| (w - size.0).abs() <= 0.1 && (h - size.1).abs() <= 0.1) {
            return Err(invalid(crate::tr_format!(
                "Unexpected size on page {number}.",
                "Uventet størrelse på side {number}."
            )));
        }
        let page = doc.get_dictionary(id).map_err(invalid)?;
        if page.has(b"Contents") {
            let content = page.get_deref(b"Contents", &doc).map_err(invalid)?;
            if let Object::Array(streams) = content {
                for stream in streams {
                    doc.dereference(stream)
                        .and_then(|(_, o)| o.as_stream())
                        .map_err(invalid)?;
                }
            } else {
                content.as_stream().map_err(invalid)?;
            }
        }
        fonts.page(&doc, id)?;
    }
    if !fonts.missing.is_empty() {
        let names = fonts.missing.into_iter().collect::<Vec<_>>().join(", ");
        return Err(invalid(crate::tr_format!(
            "Missing embedded fonts. Check the document and any inserted PDFs. {names}",
            "Skrifttyper mangler i PDF-en. Kontroller dokumentet og eventuelle innlagte PDF-er. {names}"
        )));
    }
    Ok(match profile {
        Profile::PdfX4(press) => {
            Some(preflight::scan(&doc).message(pages, size, &press.name, &fonts.names))
        }
        _ => None,
    })
}

pub(super) fn tagged(doc: &Document, catalog: &Dictionary) -> bool {
    catalog
        .get_deref(b"MarkInfo", doc)
        .and_then(Object::as_dict)
        .and_then(|info| info.get(b"Marked"))
        .and_then(Object::as_bool)
        .unwrap_or(false)
        && catalog
            .get_deref(b"StructTreeRoot", doc)
            .and_then(Object::as_dict)
            .is_ok_and(|root| {
                root.has(b"K")
                    && root
                        .get_deref(b"ParentTree", doc)
                        .and_then(Object::as_dict)
                        .is_ok()
            })
}

#[derive(Default, Serialize)]
struct Headings {
    // Counts in H1..H6 order, independent of page and object numbers.
    by_level: [usize; 6],
    level_jumps: usize,
    first_jump: Option<HeadingJump>,
}

#[derive(Serialize)]
struct HeadingJump {
    heading: usize,
    from: u8,
    to: u8,
}

fn verify_tags(doc: &Document, catalog: &Dictionary) -> io::Result<()> {
    let unreadable = || {
        invalid(tr(
            "Linje could not verify the reading order in the generated PDF. No PDF was saved.",
            "Linje kunne ikke kontrollere leserekkefølgen i den genererte PDF-en. Ingen PDF ble lagret.",
        ))
    };
    if !tagged(doc, catalog) {
        return Err(unreadable());
    }
    let report = headings(doc, catalog).ok_or_else(unreadable)?;
    if let Some(HeadingJump { heading, from, to }) = report.first_jump {
        return Err(invalid(if from == 0 {
            crate::tr_format!(
                "Linje tagged the first PDF heading as H{to}. It must start at H1. No PDF was saved.",
                "Linje merket den første overskriften i PDF-en som H{to}. Den må starte på H1. Ingen PDF ble lagret."
            )
        } else {
            crate::tr_format!(
                "Linje jumped from H{from} to H{to} when tagging heading {heading} in the PDF. No PDF was saved.",
                "Linje hoppet fra H{from} til H{to} ved overskrift {heading} i PDF-en. Ingen PDF ble lagret."
            )
        }));
    }
    Ok(())
}

// Follow /K in reading order, including nested lists and sections. Inspecting
// an external PDF must not turn an unreadable tree into a clean report.
fn headings(doc: &Document, catalog: &Dictionary) -> Option<Headings> {
    let root = catalog
        .get_deref(b"StructTreeRoot", doc)
        .ok()?
        .as_dict()
        .ok()?;
    let roles = root
        .get_deref(b"RoleMap", doc)
        .ok()
        .and_then(|o| o.as_dict().ok());
    let mut pending = vec![root.get(b"K").ok()?];
    let mut visited = HashSet::new();
    let mut report = Headings::default();
    let mut previous = 0;
    let mut number = 0;
    while let Some(child) = pending.pop() {
        match child {
            Object::Reference(id) => {
                if !visited.insert(*id) {
                    return None;
                }
                pending.push(doc.objects.get(id)?);
            }
            Object::Array(children) => pending.extend(children.iter().rev()),
            Object::Integer(_) => {} // Marked content ID
            Object::Dictionary(node) => {
                if matches!(
                    node.get(b"Type").and_then(Object::as_name).ok(),
                    Some(b"OBJR" | b"MCR")
                ) {
                    continue;
                }
                let role = node.get_deref(b"S", doc).ok()?.as_name().ok()?;
                let role = roles
                    .and_then(|map| map.get_deref(role, doc).ok()?.as_name().ok())
                    .unwrap_or(role);
                if let [b'H', digit @ b'1'..=b'6'] = role {
                    let level = digit - b'0';
                    number += 1;
                    report.by_level[usize::from(level - 1)] += 1;
                    if level > previous + 1 {
                        report.level_jumps += 1;
                        report.first_jump.get_or_insert(HeadingJump {
                            heading: number,
                            from: previous,
                            to: level,
                        });
                    }
                    previous = level;
                }
                if let Ok(kids) = node.get(b"K") {
                    pending.push(kids);
                }
            }
            _ => return None,
        }
    }
    Some(report)
}

/// Report the actual file, including PDFs from outside Linje. No conformance claims.
pub fn inspect(bytes: &[u8]) -> io::Result<serde_json::Value> {
    let doc = Document::load_mem(bytes).map_err(invalid)?;
    let catalog = doc.catalog().map_err(invalid)?;
    let mut fonts = Fonts::default();
    let mut links = 0;
    for id in doc.page_iter() {
        fonts.page(&doc, id)?;
        links += doc
            .get_page_annotations(id)
            .map_err(invalid)?
            .iter()
            .filter(|d| {
                d.get(b"Subtype")
                    .and_then(Object::as_name)
                    .is_ok_and(|n| n == b"Link")
            })
            .count();
    }
    let mut values = serde_json::Map::new();
    if let Ok(info) = doc
        .trailer
        .get_deref(b"Info", &doc)
        .and_then(Object::as_dict)
    {
        for (key, _) in Metadata::default().info("") {
            if let Some(value) = field(&doc, info, key.as_bytes()) {
                values.insert(
                    key.to_owned(),
                    value.chars().take(2048).collect::<String>().into(),
                );
            }
        }
    }
    let print = press::inspect_print(&doc, catalog);
    let preflight = print.as_ref().map(|_| preflight::scan(&doc));
    Ok(
        serde_json::json!({"metadata":values,"language":field(&doc,catalog,b"Lang"),
        "tagged":tagged(&doc, catalog),
        "headings":headings(&doc, catalog),
        "print":print, "preflight":preflight,
        "xmp":catalog.get_deref(b"Metadata",&doc).and_then(Object::as_stream).is_ok_and(|s|!s.content.is_empty()),
        "fonts":fonts.names, "missing_embedded_fonts":fonts.missing,
        "fonts_without_to_unicode":fonts.without_to_unicode, "links":links,
        "bookmarks":catalog.get_deref(b"Outlines",&doc).and_then(Object::as_dict).is_ok_and(|d|d.has(b"First"))}),
    )
}
