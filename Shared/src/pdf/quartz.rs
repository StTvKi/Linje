//! Quartz's legacy tag API uses document-wide MCIDs and can leave ParentTree
//! and IDTree pointing to unwritten objects. Finish only our own flat tag tree.
//! Reuse the page stream to identify missing glyph mappings. Keep drawing
//! operators and inline images byte-for-byte.
mod glyphs;

use super::*;
use lopdf::ObjectId;
use std::collections::HashMap;

// On some macOS versions the PDF context emits replacement text for a
// single glyph in a transparency layer but omits every matching EMC. A
// reader can then replace the rest of the box with that one character.
// Only Linje Layout creates these native transparency groups. Leave imported
// content, balanced forms and unfamiliar sequences alone.
pub(super) fn close_form_spans(doc: &mut Document) -> io::Result<()> {
    for obj in doc.objects.values_mut() {
        let Object::Stream(form) = obj else { continue };
        if form.dict.get(b"Subtype").and_then(Object::as_name).ok() != Some(b"Form")
            || form
                .dict
                .get(b"Group")
                .and_then(Object::as_dict)
                .and_then(|group| group.get(b"S"))
                .and_then(Object::as_name)
                .ok()
                != Some(b"Transparency")
        {
            continue;
        }
        if let Ok(data) = form.get_plain_content_with_limit(4 * 1024 * 1024)
            && let Some(repaired) = close_spans(&data)
        {
            form.set_plain_content(repaired);
            form.compress().map_err(invalid)?;
        }
    }
    Ok(())
}

fn close_spans(data: &[u8]) -> Option<Vec<u8>> {
    use lopdf::content::Content;
    if !data.windows(11).any(|s| s == b"/ActualText") {
        return None;
    }
    let content = Content::decode_strict(data).ok()?;
    let mut ends = data.windows(2).enumerate().filter_map(|(i, bytes)| {
        (bytes == b"ET"
            && i > 0
            && data[i - 1].is_ascii_whitespace()
            && data.get(i + 2).is_none_or(u8::is_ascii_whitespace))
        .then_some(i + 2)
    });
    let mut out = Vec::new();
    let mut start = 0;
    let mut expected: &[&str] = &[];
    for op in content.operations {
        let in_span = !expected.is_empty();
        if let Some((next, rest)) = expected.split_first() {
            if op.operator != *next {
                return None;
            }
            expected = rest;
        }
        match op.operator.as_str() {
            "EMC" | "BMC" | "BI" => return None,
            "BDC" => {
                let [Object::Name(tag), Object::Dictionary(props)] = op.operands.as_slice() else {
                    return None;
                };
                if tag != b"Span" || !props.has(b"ActualText") {
                    return None;
                }
                expected = &["BT", "Tm", "Tf", "Tj", "ET"];
            }
            "ET" => {
                let end = ends.next()?;
                if in_span {
                    out.extend_from_slice(&data[start..end]);
                    out.extend_from_slice(b" EMC");
                    start = end;
                }
            }
            _ => {}
        }
    }
    if start == 0 || ends.next().is_some() || !expected.is_empty() {
        return None;
    }
    out.extend_from_slice(&data[start..]);
    Some(out)
}

fn bad_tags() -> io::Error {
    invalid(tr(
        "Could not match the PDF reading order to the page content.",
        "Kunne ikke koble leserekkefølgen til innholdet på PDF-siden.",
    ))
}

// The tag API emits exactly this property list, allowing line breaks between
// tokens. Only rewrite sequences that match the page's structure elements.
fn marker(input: &[u8]) -> Option<(i64, usize)> {
    let rest = input
        .strip_prefix(b"/P")?
        .trim_ascii_start()
        .strip_prefix(b"<<")?
        .trim_ascii_start()
        .strip_prefix(b"/MCID")?
        .trim_ascii_start();
    let digits = rest.iter().take_while(|b| b.is_ascii_digit()).count();
    let id = std::str::from_utf8(&rest[..digits]).ok()?.parse().ok()?;
    let end = rest[digits..]
        .trim_ascii_start()
        .strip_prefix(b">>")?
        .trim_ascii_start()
        .strip_prefix(b"BDC")?;
    Some((id, input.len() - end.len()))
}

// PDFKit exposes display formulas as images. Put the linear expression on
// the Formula as its label and keep copyable text on the content-bearing Span.
// The page's parent tree must resolve its MCID to that innermost element.
fn connect_content(
    doc: &mut Document,
    id: ObjectId,
    page: ObjectId,
    local: i64,
) -> io::Result<ObjectId> {
    let tag = doc.get_dictionary_mut(id).map_err(invalid)?;
    if tag.get(b"S").and_then(Object::as_name).ok() != Some(b"Formula") {
        tag.set("K", local);
        return Ok(id);
    }
    let actual = tag.remove(b"ActualText").ok_or_else(bad_tags)?;
    if !tag.has(b"Alt") {
        tag.set("Alt", actual.clone());
    }
    let span = doc.add_object(dictionary! {
        "Type"=>"StructElem", "S"=>"Span", "P"=>id, "Pg"=>page,
        "ActualText"=>actual, "K"=>local,
    });
    doc.get_dictionary_mut(id).map_err(invalid)?.set("K", span);
    Ok(span)
}

pub(super) fn connect(doc: &mut Document, imported_only: bool) -> io::Result<()> {
    // The isolated import worker redraws a single foreign page. Quartz can
    // copy its entire structure tree and then ignore our own tags when the
    // result is drawn again as the first page of a book.
    if imported_only {
        let catalog = doc.catalog_mut().map_err(invalid)?;
        catalog.remove(b"StructTreeRoot");
        catalog.remove(b"MarkInfo");
        for page in doc.get_pages().into_values() {
            doc.get_dictionary_mut(page)
                .map_err(invalid)?
                .remove(b"StructParents");
        }
        return Ok(());
    }
    let Some(root) = doc.catalog().map_err(invalid)?.get(b"StructTreeRoot").ok() else {
        return Ok(());
    };
    let root = root.as_reference().map_err(invalid)?;
    let top = doc
        .get_dictionary(root)
        .and_then(|d| d.get(b"K"))
        .and_then(Object::as_reference)
        .map_err(invalid)?;
    let children = doc
        .get_dictionary(top)
        .and_then(|d| d.get(b"K"))
        .map_err(invalid)?;
    let mut order = vec![];
    let mut pages = HashMap::<ObjectId, HashMap<i64, (ObjectId, bool)>>::new();
    for child in children
        .as_array()
        .map_or_else(|_| std::slice::from_ref(children), Vec::as_slice)
    {
        let id = child.as_reference().map_err(invalid)?;
        let tag = doc.get_dictionary(id).map_err(invalid)?;
        let page = tag
            .get(b"Pg")
            .and_then(Object::as_reference)
            .map_err(invalid)?;
        let number = tag.get(b"K").and_then(Object::as_i64).map_err(invalid)?;
        let artifact = tag.get(b"S").and_then(Object::as_name).map_err(invalid)? == b"NonStruct";
        if pages
            .entry(page)
            .or_default()
            .insert(number, (id, artifact))
            .is_some()
        {
            return Err(bad_tags());
        }
        if !artifact {
            order.push(child.clone());
        }
    }

    let mut subsets = glyphs::Subsets::new(doc);
    let mut nums = vec![];
    for (page_index, page) in doc.get_pages() {
        let Some(mut ids) = pages.remove(&page) else {
            continue;
        };
        let mut parents = vec![];
        let data = doc
            .get_page_content_with_limit(page, 256 * 1024 * 1024)
            .map_err(invalid)?;
        if let Some(Object::Dictionary(resources)) = check::inherited(doc, page, b"Resources") {
            subsets.scan(doc, resources, &data);
        }
        let mut out = Vec::with_capacity(data.len());
        let mut from = 0;
        for (at, _) in data.iter().enumerate().filter(|(_, b)| **b == b'/') {
            let Some((old, len)) = marker(&data[at..]) else {
                continue;
            };
            let Some((id, artifact)) = ids.remove(&old) else {
                return Err(bad_tags());
            };
            out.extend_from_slice(&data[from..at]);
            from = at + len;
            if artifact {
                out.extend_from_slice(b"/Artifact BMC");
            } else {
                let local = parents.len() as i64;
                out.extend_from_slice(format!("/P << /MCID {local} >> BDC").as_bytes());
                let content = connect_content(doc, id, page, local)?;
                parents.push(Object::Reference(content));
            }
        }
        if !ids.is_empty() {
            return Err(bad_tags());
        }
        out.extend_from_slice(&data[from..]);
        doc.change_page_content(page, out).map_err(invalid)?;
        if !parents.is_empty() {
            let key = i64::from(page_index - 1);
            doc.get_dictionary_mut(page)
                .map_err(invalid)?
                .set("StructParents", key);
            nums.extend([Object::Integer(key), Object::Array(parents)]);
        }
    }
    subsets.finish(doc)?;
    if !pages.is_empty() {
        return Err(bad_tags());
    }
    if order.is_empty() {
        let catalog = doc.catalog_mut().map_err(invalid)?;
        catalog.remove(b"StructTreeRoot");
        catalog.remove(b"MarkInfo");
    } else {
        doc.get_dictionary_mut(top)
            .map_err(invalid)?
            .set("K", order);
        let parents = doc.add_object(dictionary! {"Nums"=>nums});
        let tree = doc.get_dictionary_mut(root).map_err(invalid)?;
        tree.set("ParentTree", parents);
        tree.remove(b"IDTree");
        if doc.version.as_str() < "1.7" {
            doc.version = "1.7".into();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::close_spans;

    #[test]
    fn closes_only_unterminated_quartz_glyphs_inside_a_form() {
        let first = "BT /TT1 1 Tf (Before) Tj ET";
        let space = "/Span << /ActualText ( ) >> BDC BT 12 0 0 12 50 100 Tm /TT1 1 Tf ( ) Tj ET";
        let letters =
            "/Span << /ActualText (fi) >> BDC BT 12 0 0 12 55 100 Tm /TT1 1 Tf <de> Tj ET";
        let last = "BT /TT1 1 Tf (nal 123) Tj ET";
        let raw = format!("q {first} {space}\n{letters} {last} Q");
        let fixed = format!("q {first} {space} EMC\n{letters} EMC {last} Q");
        assert_eq!(close_spans(raw.as_bytes()).unwrap(), fixed.as_bytes());
        assert!(close_spans(fixed.as_bytes()).is_none());
        assert!(close_spans(raw.replace("(Before)", "(literal ET here)").as_bytes()).is_none());
        assert!(close_spans(raw.replace("( ) Tj", "( ) Tj (x) Tj").as_bytes()).is_none());
        assert!(close_spans(raw.replace("/Span", "/Figure").as_bytes()).is_none());
    }
}
