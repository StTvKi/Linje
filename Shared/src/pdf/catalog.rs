//! Complete the native renderers' catalog and keep the two metadata views in sync.
use super::*;
use lopdf::{ObjectId, decode_text_string};
use std::collections::HashSet;

fn broken() -> io::Error {
    invalid(tr(
        "Invalid PDF bookmarks or properties.",
        "Ugyldige PDF-bokmerker eller egenskaper.",
    ))
}

// Quartz writes First/Last and sibling links, but omits Parent on each entry.
// Walk the original sibling order without relying on the missing links.
fn outlines(doc: &Document) -> io::Result<Vec<(ObjectId, ObjectId)>> {
    let catalog = doc.catalog().map_err(invalid)?;
    if !catalog.has(b"Outlines") {
        return Ok(vec![]);
    }
    let root = catalog
        .get(b"Outlines")
        .and_then(Object::as_reference)
        .map_err(invalid)?;
    let mut pending = vec![root];
    let mut seen = HashSet::from([root]);
    let mut entries = Vec::new();
    while let Some(parent) = pending.pop() {
        let dict = doc.get_dictionary(parent).map_err(invalid)?;
        let reference = |d: &Dictionary, k: &[u8]| {
            d.get(k)
                .ok()
                .map(Object::as_reference)
                .transpose()
                .map_err(invalid)
        };
        let mut current = reference(dict, b"First")?;
        let mut prev = None;
        while let Some(id) = current {
            let d = doc.get_dictionary(id).map_err(invalid)?;
            if !seen.insert(id) || reference(d, b"Prev")? != prev {
                return Err(broken());
            }
            entries.push((id, parent));
            if d.has(b"First") || d.has(b"Last") {
                pending.push(id)
            }
            prev = Some(id);
            current = reference(d, b"Next")?;
        }
        if prev != reference(dict, b"Last")? {
            return Err(broken());
        }
    }
    Ok(entries)
}

fn dates(seconds: u64) -> (String, String) {
    let (year, month, day) =
        crate::calendar::date_parts(crate::calendar::year_start(1970) + (seconds / 86400) as i32);
    let (h, m, s) = (seconds / 3600 % 24, seconds / 60 % 60, seconds % 60);
    (
        format!("D:{year:04}{month:02}{day:02}{h:02}{m:02}{s:02}Z"),
        format!("{year:04}-{month:02}-{day:02}T{h:02}:{m:02}:{s:02}Z"),
    )
}

// Quartz only accepts a destination rectangle. A literal FitR on our
// 1 x 18 pt marker can zoom into a sliver of the page. Use its top left
// and leave the reader's zoom unchanged, as the Windows renderer does.
#[cfg(target_os = "macos")]
fn position_bookmark(entry: &mut Dictionary) {
    let Ok(dest) = entry.get_mut(b"Dest").and_then(Object::as_array_mut) else {
        return;
    };
    let [
        page @ Object::Reference(_),
        Object::Name(kind),
        x,
        bottom,
        right,
        top,
    ] = dest.as_slice()
    else {
        return;
    };
    let size = |a: &Object, b: &Object, expected: f64| matches!((a.as_float_f64(), b.as_float_f64()), (Ok(a), Ok(b)) if (b - a - expected).abs() < 0.01);
    if kind == b"FitR" && size(x, right, 1.) && size(bottom, top, 18.) {
        *dest = vec![
            page.clone(),
            Object::Name(b"XYZ".to_vec()),
            x.clone(),
            top.clone(),
            Object::Null,
        ];
    }
}

pub(super) fn finish(
    doc: &mut Document,
    info: &mut Dictionary,
    xml: &mut String,
) -> io::Result<()> {
    for (id, parent) in outlines(doc)? {
        let entry = doc.get_dictionary_mut(id).map_err(invalid)?;
        entry.set("Parent", parent);
        #[cfg(target_os = "macos")]
        position_bookmark(entry);
    }
    let mut prefs = doc
        .catalog()
        .map_err(invalid)?
        .get_deref(b"ViewerPreferences", doc)
        .and_then(Object::as_dict)
        .cloned()
        .unwrap_or_default();
    prefs.set("DisplayDocTitle", true);
    doc.catalog_mut()
        .map_err(invalid)?
        .set("ViewerPreferences", prefs);

    // Both timestamps refer to this newly generated PDF, not the source file.
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(invalid)?
        .as_secs();
    let (pdf, xmp) = dates(seconds);
    let producer = info
        .get_deref(b"Producer", doc)
        .and_then(decode_text_string)
        .map(|s| clean(&s))
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Linje".into());
    info.set("Producer", text_string(&producer));
    for key in ["CreationDate", "ModDate"] {
        info.set(key, text_string(&pdf));
    }
    let at = xml.find("</rdf:Description>").ok_or_else(broken)?;
    xml.insert_str(at,&format!("<xmp:CreateDate>{xmp}</xmp:CreateDate>\n<xmp:ModifyDate>{xmp}</xmp:ModifyDate>\n<pdf:Producer>{}</pdf:Producer>\n",escaped(&producer)));
    Ok(())
}

pub(super) fn verify(doc: &Document, info: &Dictionary, xml: &str) -> io::Result<()> {
    for (id, parent) in outlines(doc)? {
        if doc
            .get_dictionary(id)
            .and_then(|d| d.get(b"Parent"))
            .and_then(Object::as_reference)
            .ok()
            != Some(parent)
        {
            return Err(broken());
        }
    }
    let display = doc
        .catalog()
        .and_then(|d| d.get_deref(b"ViewerPreferences", doc))
        .and_then(Object::as_dict)
        .and_then(|d| d.get(b"DisplayDocTitle"))
        .and_then(Object::as_bool);
    let value = |k: &[u8]| info.get(k).and_then(decode_text_string).map_err(invalid);
    let date = value(b"CreationDate")?;
    if display.ok() != Some(true)
        || date != value(b"ModDate")?
        || !date.is_ascii()
        || date.len() != 17
        || !date.starts_with("D:")
        || !date.ends_with('Z')
        || !xml.contains(&format!(
            "<pdf:Producer>{}</pdf:Producer>",
            escaped(&value(b"Producer")?)
        ))
    {
        return Err(broken());
    }
    let xmp = format!(
        "{}-{}-{}T{}:{}:{}Z",
        &date[2..6],
        &date[6..8],
        &date[8..10],
        &date[10..12],
        &date[12..14],
        &date[14..16]
    );
    for key in ["CreateDate", "ModifyDate"] {
        if !xml.contains(&format!("<xmp:{key}>{xmp}</xmp:{key}>")) {
            return Err(broken());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "macos")]
    #[test]
    fn quartz_positions_only_ark_bookmark_rectangles() {
        let page = Object::Reference((1, 0));
        for right in [21., 520.] {
            let dest = Object::Array(vec![
                page.clone(),
                Object::Name(b"FitR".to_vec()),
                20.into(),
                100.into(),
                Object::Real(right),
                118.into(),
            ]);
            let mut entry = dictionary! {"Dest"=>dest.clone()};
            position_bookmark(&mut entry);
            let result = entry.get(b"Dest").unwrap();
            if right == 21. {
                assert_eq!(
                    result,
                    &Object::Array(vec![
                        page.clone(),
                        Object::Name(b"XYZ".to_vec()),
                        20.into(),
                        118.into(),
                        Object::Null
                    ])
                );
            } else {
                assert_eq!(result, &dest);
            }
        }
    }

    #[test]
    fn quartz_nested_bookmarks_get_exact_parents_and_cycles_fail() {
        let mut doc = Document::new();
        let nested = doc.add_object(dictionary! {});
        let first = doc.add_object(dictionary! {"First"=>nested,"Last"=>nested});
        let last = doc.add_object(dictionary! {"Prev"=>first});
        doc.get_dictionary_mut(first).unwrap().set("Next", last);
        let root = doc.add_object(dictionary! {"First"=>first,"Last"=>last});
        let catalog = doc.add_object(
            dictionary! {"Outlines"=>root,"ViewerPreferences"=>dictionary!{"FitWindow"=>true}},
        );
        doc.trailer.set("Root", catalog);
        let mut info = dictionary! {"Producer"=>text_string("A & B")};
        let mut xml = Metadata::default().xmp("Test");
        finish(&mut doc, &mut info, &mut xml).unwrap();
        verify(&doc, &info, &xml).unwrap();
        assert!(xml.contains("A &amp; B"));
        assert!(
            doc.catalog()
                .unwrap()
                .get(b"ViewerPreferences")
                .unwrap()
                .as_dict()
                .unwrap()
                .has(b"FitWindow")
        );
        assert_eq!(
            outlines(&doc).unwrap(),
            [(first, root), (last, root), (nested, first)]
        );
        doc.get_dictionary_mut(nested).unwrap().remove(b"Parent");
        assert!(verify(&doc, &info, &xml).is_err());
        doc.get_dictionary_mut(last).unwrap().set("Next", first);
        assert!(outlines(&doc).is_err());
        assert_eq!(dates(1709164800).1, "2024-02-29T00:00:00Z");
    }
}
