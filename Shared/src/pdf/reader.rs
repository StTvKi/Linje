//! Read-only inspection, independent of pagination, output validation and preflight.
use super::{Dictionary, Document, Object, check};
use eframe::egui::{Rect, pos2};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io,
};

pub(crate) fn invalid() -> io::Error {
    io::Error::other("Unreadable or locked PDF")
}

#[derive(Default)]
pub struct Text {
    pub string: String,
    /// A top-left normalized rectangle per Unicode scalar, in reading order.
    pub boxes: Vec<Rect>,
}
impl Text {
    pub(crate) fn push(&mut self, c: char, r: Rect) {
        self.string.push(c);
        self.boxes.push(r);
    }
}

pub(crate) fn normalized([x, y, w, h]: [f64; 4], rotation: i64, coords: [f64; 4]) -> Rect {
    let xy = |a: f64, b: f64| {
        let (u, v) = (((a - x) / w) as f32, ((b - y) / h) as f32);
        match rotation.rem_euclid(360) {
            90 => pos2(v, u),
            180 => pos2(1. - u, v),
            270 => pos2(1. - v, 1. - u),
            _ => pos2(u, 1. - v),
        }
    };
    let rect = Rect::from_two_pos(xy(coords[0], coords[1]), xy(coords[2], coords[3]));
    if !rect.is_finite() {
        return Rect::NOTHING;
    }
    rect.intersect(Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)))
}

pub type Fields = BTreeMap<String, String>;

fn xmp(data: &[u8], out: &mut Fields) {
    use quick_xml::{Reader, XmlVersion, events::Event};
    let mut reader = Reader::from_reader(data);
    reader.config_mut().expand_empty_elements = true;
    let mut version = XmlVersion::Implicit1_0;
    let mut value = String::new();
    let mut field = None;
    let mut depth = 0;
    let key = |q: &[u8]| {
        Some(match q {
            b"dc:title" => "Title",
            b"dc:creator" => "Author",
            b"dc:publisher" => "Organization",
            b"dc:description" => "Subject",
            b"dc:rights" => "Copyright",
            b"pdf:Keywords" => "Keywords",
            b"dc:identifier" => "DocumentNumber",
            b"ark:Revision" => "Revision",
            b"xmp:CreatorTool" => "Creator",
            b"xmp:CreateDate" => "CreationDate",
            b"xmp:ModifyDate" => "ModDate",
            b"pdf:Producer" => "Producer",
            b"pdfaid:part" => "Part",
            b"pdfaid:conformance" => "Conformance",
            b"pdfxid:GTS_PDFXVersion" => "GTS_PDFXVersion",
            _ => return None,
        })
    };
    let mut insert = |k: &str, v: &str| {
        if !v.trim().is_empty() {
            out.entry(k.to_owned())
                .or_insert_with(|| v.trim().chars().take(2048).collect());
        }
    };
    loop {
        match reader.read_event() {
            Ok(Event::Decl(decl)) => {
                if let Ok(declared) = decl.xml_version() {
                    version = declared;
                }
            }
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => {
                for attr in e.attributes().flatten() {
                    if let Some(k) = key(attr.key.as_ref())
                        && let Ok(v) = attr.decoded_and_normalized_value(version, reader.decoder())
                    {
                        insert(k, &v)
                    }
                }
                if let Some(k) = key(e.name().as_ref()) {
                    field = Some((k, depth));
                    value.clear();
                }
                if e.name().as_ref() == b"rdf:li" && !value.trim().is_empty() {
                    value.push_str(", ")
                }
                depth += 1;
                if depth > 64 {
                    break;
                }
            }
            Ok(Event::Text(t)) if field.is_some() => {
                if let Ok(s) = t.decode()
                    && !s.trim().is_empty()
                {
                    value.push_str(&s)
                }
            }
            Ok(Event::CData(t)) if field.is_some() => {
                if let Ok(s) = t.decode() {
                    value.push_str(&s)
                }
            }
            Ok(Event::GeneralRef(r)) if field.is_some() => {
                if let Ok(Some(c)) = r.resolve_char_ref() {
                    value.push(c)
                } else if let Ok(s) = r.decode()
                    && let Some(s) = quick_xml::escape::resolve_predefined_entity(&s)
                {
                    value.push_str(s)
                }
            }
            Ok(Event::End(_)) => {
                depth -= 1;
                if let Some((k, d)) = field
                    && depth == d
                {
                    insert(k, &value);
                    field = None
                }
            }
            Err(_) | Ok(Event::Eof | Event::DocType(_)) => break,
            _ => {}
        }
    }
}

pub fn details(bytes: &[u8], technical: bool) -> io::Result<Fields> {
    let doc = Document::load_mem(bytes).map_err(|_| invalid())?;
    let catalog = doc.catalog().map_err(|_| invalid())?;
    let mut out = Fields::new();
    out.insert("Version".into(), doc.version.clone());
    if let Some(lang) = check::field(&doc, catalog, b"Lang") {
        out.insert("Language".into(), lang);
    }
    if let Ok(info) = doc
        .trailer
        .get_deref(b"Info", &doc)
        .and_then(Object::as_dict)
    {
        for key in [
            "Title",
            "Author",
            "Subject",
            "Keywords",
            "Creator",
            "Producer",
            "Organization",
            "Copyright",
            "DocumentNumber",
            "Revision",
            "CreationDate",
            "ModDate",
            "GTS_PDFXVersion",
        ] {
            if let Some(s) = check::field(&doc, info, key.as_bytes())
                && !s.is_empty()
            {
                out.insert(key.to_owned(), s.chars().take(2048).collect());
            }
        }
    }
    if let Ok(stream) = catalog
        .get_deref(b"Metadata", &doc)
        .and_then(Object::as_stream)
        && stream.content.len() <= 2_097_152
        && let Ok(data) = stream.get_plain_content_with_limit(2_097_152)
    {
        xmp(&data, &mut out);
    }
    if !technical {
        return Ok(out);
    }
    if let Some(part) = out.get("Part") {
        out.insert(
            "Archive".into(),
            format!(
                "PDF/A-{part}{}",
                out.get("Conformance")
                    .cloned()
                    .unwrap_or_default()
                    .to_lowercase()
            ),
        );
    }
    if let Ok(intents) = catalog
        .get_deref(b"OutputIntents", &doc)
        .and_then(Object::as_array)
    {
        for intent in intents {
            if let Ok((_, Object::Dictionary(d))) = doc.dereference(intent)
                && let Some(name) = check::field(&doc, d, b"OutputConditionIdentifier")
                    .or_else(|| check::field(&doc, d, b"Info"))
            {
                out.insert("Profile".into(), name);
                break;
            }
        }
    }
    let mut fonts = check::Fonts::default();
    for id in doc.page_iter() {
        fonts.page(&doc, id)?
    }
    let embedded: Vec<_> = fonts.names.difference(&fonts.missing).cloned().collect();
    out.insert("Embedded".into(), embedded.join("\n"));
    out.insert(
        "Missing".into(),
        fonts.missing.into_iter().collect::<Vec<_>>().join("\n"),
    );
    out.insert("Tagged".into(), check::tagged(&doc, catalog).to_string());
    out.insert(
        "Bookmarks".into(),
        catalog
            .get_deref(b"Outlines", &doc)
            .and_then(Object::as_dict)
            .is_ok_and(|d| d.has(b"First"))
            .to_string(),
    );
    Ok(out)
}

#[derive(Default)]
pub struct Navigation {
    pub bookmarks: Vec<Bookmark>,
    pub links: HashMap<usize, Vec<(Rect, Target)>>,
}
pub struct Bookmark {
    pub depth: usize,
    pub title: String,
    // Some outlines use headings purely to group child destinations.
    pub destination: Option<Destination>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Destination {
    pub page: usize,
    /// Distance from the top of the displayed crop box, as a fraction of its height.
    /// Page-only destinations leave the reading position unspecified.
    pub top: Option<f32>,
}

#[derive(Clone)]
pub enum Target {
    Page(Destination),
    Url(String),
}

fn coords(obj: &Object) -> Option<[f64; 4]> {
    let arr = obj.as_array().ok()?;
    let num = |i: usize| arr.get(i)?.as_float().ok().map(f64::from);
    Some([num(0)?, num(1)?, num(2)?, num(3)?])
}
fn name(o: &Object) -> Option<&[u8]> {
    o.as_str().or_else(|_| o.as_name()).ok()
}

fn page_box(doc: &Document, id: lopdf::ObjectId) -> Option<([f64; 4], i64)> {
    let [x, y, right, top] = check::inherited(doc, id, b"CropBox")
        .or_else(|| check::inherited(doc, id, b"MediaBox"))
        .and_then(coords)?;
    let rotation = check::inherited(doc, id, b"Rotate")
        .and_then(|o| o.as_i64().ok())
        .unwrap_or_default()
        .rem_euclid(360);
    (right > x && top > y).then_some(([x, y, right - x, top - y], rotation))
}

// Keep the user's zoom. Like link rectangles, destinations are specified in
// unrotated PDF space with the origin at the bottom left.
fn destination_top(doc: &Document, id: lopdf::ObjectId, args: &[Object]) -> Option<f32> {
    let kind = args.get(1)?.as_name().ok()?;
    if !matches!(
        kind,
        b"XYZ" | b"FitH" | b"FitBH" | b"FitV" | b"FitBV" | b"FitR"
    ) {
        return None;
    }
    let ([x, y, w, h], rotation) = page_box(doc, id)?;
    let num = |i: usize| doc.dereference(args.get(i)?).ok()?.1.as_float_f64().ok();
    let top = match (rotation, kind) {
        (0, b"XYZ") => (y + h - num(3)?) / h,
        (0, b"FitR") => (y + h - num(5)?) / h,
        (0, b"FitH" | b"FitBH") => (y + h - num(2)?) / h,
        (90, b"XYZ" | b"FitR" | b"FitV" | b"FitBV") => (num(2)? - x) / w,
        (180, b"XYZ" | b"FitR") => (num(3)? - y) / h,
        (180, b"FitH" | b"FitBH") => (num(2)? - y) / h,
        (270, b"FitR") => (x + w - num(4)?) / w,
        (270, b"XYZ" | b"FitV" | b"FitBV") => (x + w - num(2)?) / w,
        _ => return None,
    };
    top.is_finite().then(|| top.clamp(0., 1.) as f32)
}

pub fn navigation(bytes: &[u8]) -> io::Result<Navigation> {
    let doc = Document::load_mem(bytes).map_err(|_| invalid())?;
    let catalog = doc.catalog().map_err(|_| invalid())?;
    let pages: HashMap<_, _> = doc.page_iter().enumerate().map(|(n, id)| (id, n)).collect();
    let mut named = HashMap::new();
    let dest = |obj: &Object| {
        let obj = doc.dereference(obj).ok()?.1;
        let arr = if let Ok(d) = obj.as_dict() {
            d.get_deref(b"D", &doc).ok()?
        } else {
            obj
        };
        let args = arr.as_array().ok()?;
        let id = args.first()?.as_reference().ok()?;
        Some(Destination {
            page: *pages.get(&id)?,
            top: destination_top(&doc, id, args),
        })
    };
    if let Ok(d) = catalog.get_deref(b"Dests", &doc).and_then(Object::as_dict) {
        for (k, v) in d.iter() {
            if let Some(n) = dest(v) {
                named.insert(k.as_slice(), n);
            }
        }
    }
    if let Ok(tree) = catalog
        .get_deref(b"Names", &doc)
        .and_then(Object::as_dict)
        .and_then(|d| d.get(b"Dests"))
    {
        let mut stack = vec![tree];
        let mut seen = HashSet::new();
        while let Some(node) = stack.pop() {
            let Ok((id, Object::Dictionary(d))) = doc.dereference(node) else {
                continue;
            };
            if let Some(id) = id
                && !seen.insert(id)
            {
                continue;
            }
            if let Ok(kids) = d.get_deref(b"Kids", &doc).and_then(Object::as_array) {
                stack.extend(kids)
            }
            if let Ok(pairs) = d.get_deref(b"Names", &doc).and_then(Object::as_array) {
                for pair in pairs.as_chunks::<2>().0 {
                    if let (Some(key), Some(n)) = (name(&pair[0]), dest(&pair[1])) {
                        named.insert(key, n);
                    }
                }
            }
        }
    }
    let target = |item: &Dictionary| {
        let obj = if let Ok(o) = item.get_deref(b"Dest", &doc) {
            o
        } else {
            let a = item.get_deref(b"A", &doc).ok()?.as_dict().ok()?;
            match a.get(b"S").ok()?.as_name().ok()? {
                b"GoTo" => a.get_deref(b"D", &doc).ok()?,
                b"URI" => {
                    let url = check::field(&doc, a, b"URI")?;
                    return (url.len() < 4096
                        && !url.contains(char::is_control)
                        && (url.starts_with("https://") || url.starts_with("http://")))
                    .then_some(Target::Url(url));
                }
                _ => return None,
            }
        };
        dest(obj)
            .or_else(|| named.get(name(obj)?).copied())
            .map(Target::Page)
    };
    let mut nav = Navigation::default();
    let mut stack = vec![];
    if let Ok(root) = catalog
        .get_deref(b"Outlines", &doc)
        .and_then(Object::as_dict)
        && let Ok(first) = root.get(b"First")
    {
        stack.push((0, first))
    }
    let mut seen = HashSet::new();
    while let Some((depth, item)) = stack.pop() {
        let Ok((id, Object::Dictionary(d))) = doc.dereference(item) else {
            continue;
        };
        if let Some(id) = id
            && !seen.insert(id)
        {
            continue;
        }
        if let Ok(next) = d.get(b"Next") {
            stack.push((depth, next))
        }
        if depth < 48
            && let Ok(kid) = d.get(b"First")
        {
            stack.push((depth + 1, kid))
        }
        if let Some(title) = check::field(&doc, d, b"Title") {
            let destination = match target(d) {
                Some(Target::Page(dest)) => Some(dest),
                _ if d.has(b"First") => None,
                _ => continue,
            };
            nav.bookmarks.push(Bookmark {
                depth,
                title: title
                    .chars()
                    .take(1024)
                    .collect::<String>()
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" "),
                destination,
            });
        }
    }
    for (&id, &n) in &pages {
        let Ok(annotations) = doc.get_page_annotations(id) else {
            continue;
        };
        if annotations.is_empty() {
            continue;
        }
        let Some((bounds, rot)) = page_box(&doc, id) else {
            continue;
        };
        for item in annotations {
            if item.get(b"Subtype").and_then(Object::as_name).ok() != Some(b"Link".as_slice()) {
                continue;
            }
            if let Some(rect) = item.get_deref(b"Rect", &doc).ok().and_then(coords)
                && let Some(to) = target(item)
            {
                nav.links
                    .entry(n)
                    .or_default()
                    .push((normalized(bounds, rot, rect), to));
            }
        }
    }
    Ok(nav)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{Stream, dictionary};
    #[test]
    fn rotated_crop_and_link_follow_the_painted_region() {
        let mut doc = Document::new();
        let pages = doc.new_object_id();
        let contents = doc.add_object(Stream::new(
            dictionary! {},
            b"1 0 0 rg 20 40 50 50 re f".to_vec(),
        ));
        let mut kids = vec![];
        for angle in [0, 90, 180, 270] {
            let annotation = doc.add_object(dictionary! {
                "Type"=>"Annot","Subtype"=>"Link",
                "Rect"=>vec![20.into(),40.into(),70.into(),90.into()],
                "A"=>dictionary!{"S"=>"URI","URI"=>Object::string_literal("https://example.com")}
            });
            let page = doc.add_object(dictionary! {
                "Type"=>"Page","Parent"=>pages,"Resources"=>dictionary!{},
                "MediaBox"=>vec![0.into(),0.into(),160.into(),120.into()],
                "CropBox"=>vec![20.into(),40.into(),120.into(),90.into()],
                "Contents"=>contents,"Rotate"=>angle,"Annots"=>vec![annotation.into()]
            });
            kids.push(page.into());
        }
        doc.objects.insert(
            pages,
            dictionary! {"Type"=>"Pages","Count"=>4,"Kids"=>kids}.into(),
        );
        let root = doc.add_object(dictionary! {"Type"=>"Catalog","Pages"=>pages});
        doc.trailer.set("Root", root);
        let mut data = vec![];
        doc.save_to(&mut data).unwrap();
        let pdf = crate::native::PdfSource::open(&data).unwrap();
        let nav = navigation(&data).unwrap();
        assert_eq!(pdf.count(), 4);
        for i in 0..4 {
            let size = if i % 2 == 0 { [100, 50] } else { [50, 100] };
            // Windows reports 96-dpi units as f32. Converting back to PDF
            // points can land one representable value away from the crop size.
            let actual = pdf.size(i).unwrap();
            for (measured, expected) in actual.into_iter().zip(size.map(|s| s as f32)) {
                assert!(
                    measured.to_bits().abs_diff(expected.to_bits()) <= 1,
                    "page {i}: expected {size:?} points, got {actual:?}"
                );
            }
            let image = pdf.render(i, size).unwrap();
            let center = nav.links[&i][0].0.center();
            let x = (center.x * size[0] as f32) as usize;
            let y = (center.y * size[1] as f32) as usize;
            let p = image.pixels()[y * size[0] + x];
            assert!(p.r() > 180 && p.g() < 80, "page {i} {x} {y}: {p:?}");
            let other = image.pixels()[(size[1] - y - 1) * size[0] + (size[0] - x - 1)];
            assert!(other.g() > 200);
        }
    }
    #[test]
    fn pdf_reader_named_positions_and_group_only_parents() {
        let mut doc = Document::new();
        let pages = doc.new_object_id();
        let page = doc.add_object(dictionary! { "Type" => "Page", "Parent" => pages });
        doc.objects.insert(
            pages,
            dictionary! {
                "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1,
                "MediaBox" => vec![0.into(),0.into(),600.into(),840.into()],
                "CropBox" => vec![20.into(),40.into(),420.into(),640.into()]
            }
            .into(),
        );
        let position = vec![
            page.into(),
            "XYZ".into(),
            120.into(),
            190.into(),
            Object::Null,
        ];
        for (r, expected) in [(0, 0.75), (90, 0.25), (180, 0.25), (270, 0.75)] {
            doc.get_dictionary_mut(page).unwrap().set("Rotate", r);
            assert_eq!(destination_top(&doc, page, &position), Some(expected));
        }
        doc.get_dictionary_mut(page).unwrap().set("Rotate", 0);
        let end = doc.add_object(dictionary! {
            "Title" => Object::string_literal("Whole page"), "Dest" => vec![page.into(),"Fit".into()]
        });
        let middle = doc.add_object(dictionary! {
            "Title" => Object::string_literal("Second"), "Next" => end,
            "A" => dictionary!{"S" => "GoTo", "D" => Object::string_literal("named")}
        });
        let first = doc.add_object(dictionary! {
            "Title" => Object::string_literal("First"), "Next" => middle,
            "Dest" => vec![page.into(),"FitH".into(),490.into()]
        });
        let group = doc.add_object(
            dictionary! { "Title" => Object::string_literal("Group"), "First" => first },
        );
        let root = doc.add_object(dictionary! {
            "Type" => "Catalog","Pages" => pages, "Outlines" => dictionary!{"First" => group},
            "Dests" => dictionary!{"named" => dictionary!{"D" => position}}
        });
        doc.trailer.set("Root", root);
        let mut data = vec![];
        doc.save_to(&mut data).unwrap();
        let b = navigation(&data).unwrap().bookmarks;
        assert_eq!(b.len(), 4);
        assert_eq!(b[0].depth, 0);
        assert!(b[0].destination.is_none());
        assert!(b[1..].iter().all(|b| b.depth == 1));
        assert_eq!(b[1].destination.unwrap().top, Some(0.25));
        assert_eq!(b[2].destination.unwrap().top, Some(0.75));
        assert_eq!(b[3].destination.unwrap().top, None);
    }
    #[test]
    fn reader_xmp_decodes_escaped_attributes_with_or_without_a_declaration() {
        for declaration in ["", r#"<?xml version="1.0" encoding="UTF-8"?>"#] {
            let xml = format!(
                r#"{declaration}<rdf:Description dc:title="Kyst &amp; fjell &#x2013; &#197;lesund" ark:Revision="A&amp;B"/>"#
            );
            let mut fields = Fields::new();
            xmp(xml.as_bytes(), &mut fields);
            assert_eq!(fields["Title"], "Kyst & fjell – Ålesund");
            assert_eq!(fields["Revision"], "A&B");
        }
    }

    #[test]
    fn reader_xmp_preserves_revision_escapes_and_info() {
        let mut fields = Fields::new();
        fields.insert("Title".into(), "Saved title".into());
        xmp(br#"<rdf:Description pdfaid:part="2" pdfaid:conformance="B"><dc:title>Other</dc:title><dc:creator><rdf:Seq><rdf:li>Fred &amp; Bob</rdf:li><rdf:li>Bob</rdf:li></rdf:Seq></dc:creator><ark:Revision>R&amp;D &#xC5;</ark:Revision></rdf:Description>"#,&mut fields);
        assert_eq!(fields["Title"], "Saved title");
        assert_eq!(fields["Author"], "Fred & Bob, Bob");
        assert_eq!(fields["Revision"], "R&D Å");
        assert_eq!(fields["Part"], "2");
        assert_eq!(fields["Conformance"], "B");
    }
}
