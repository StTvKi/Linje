//! Core Text sometimes draws a variant glyph in a separate TrueType subset
//! (e.g. a proportional digit). Quartz supplies the character in a marked
//! Span, but leaves a hole in the subset's single-byte ToUnicode map.
use crate::pdf::{Dictionary, Document, Object, Stream, invalid};
use lopdf::{ObjectId, content::Content};
use std::{
    collections::{BTreeMap, HashMap},
    fmt::Write,
    io,
};

const HEADER: &str = "/CIDInit /ProcSet findresource begin
12 dict begin
begincmap
/CIDSystemInfo <<
  /Registry (Adobe)
  /Ordering (UCS)
  /Supplement 0
>> def
/CMapName /Adobe-Identity-UCS def
/CMapType 2 def
1 begincodespacerange
<00><FF>
endcodespacerange
";
const TRAILER: &str = "endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n";

struct Subset {
    ranges: String,
    gaps: BTreeMap<u8, Option<char>>,
}

impl Subset {
    fn read(doc: &Document, font: &Dictionary) -> Option<Self> {
        if !font.has_type(b"Font")
            || font.has(b"Encoding")
            || font.get(b"Subtype").ok()?.as_name().ok()? != b"TrueType"
        {
            return None;
        }
        let code = |key: &[u8]| u8::try_from(font.get(key).ok()?.as_i64().ok()?).ok();
        let mut gaps: BTreeMap<_, _> = (code(b"FirstChar")?..=code(b"LastChar")?)
            .map(|v| (v, None))
            .collect();
        let map = font.get_deref(b"ToUnicode", doc).ok()?.as_stream().ok()?;
        let source = String::from_utf8(map.get_plain_content_with_limit(32768).ok()?).ok()?;
        // Accept only Quartz's one-byte codespace and simple range blocks.
        // Skip unfamiliar syntax instead of risking a duplicate mapping.
        let ranges = source.strip_prefix(HEADER)?.strip_suffix(TRAILER)?;
        let mut lines = ranges.lines();
        while let Some(header) = lines.next() {
            let n = header
                .strip_suffix(" beginbfrange")?
                .parse::<usize>()
                .ok()?;
            for _ in 0..n {
                let row = lines.next()?.strip_prefix('<')?.strip_suffix('>')?;
                let (start, row) = row.split_once("><")?;
                let (end, _) = row.split_once("><")?;
                let start = u8::from_str_radix(start, 16).ok()?;
                let end = u8::from_str_radix(end, 16).ok()?;
                if end < start {
                    return None;
                }
                for byte in start..=end {
                    gaps.remove(&byte);
                }
            }
            if lines.next()? != "endbfrange" {
                return None;
            }
        }
        (!gaps.is_empty()).then(|| Self {
            ranges: ranges.to_owned(),
            gaps,
        })
    }

    fn observe(&mut self, code: u8, actual: Option<char>) {
        let Some(slot) = self.gaps.get_mut(&code) else {
            return;
        };
        if actual.is_none() || slot.is_some() && *slot != actual {
            // A single ambiguous use vetoes the mapping across all pages.
            self.gaps.remove(&code);
        } else {
            *slot = actual;
        }
    }

    fn completed(self) -> Option<Stream> {
        let entries: Vec<_> = self
            .gaps
            .into_iter()
            .filter_map(|(k, v)| Some((k, v?)))
            .collect();
        if entries.is_empty() {
            return None;
        }
        let mut data = String::from(HEADER);
        data.push_str(&self.ranges);
        for block in entries.chunks(100) {
            writeln!(data, "{} beginbfchar", block.len()).unwrap();
            for &(code, c) in block {
                writeln!(data, "<{code:02X}> <{:04X}>", c as u32).unwrap();
            }
            data.push_str("endbfchar\n");
        }
        data.push_str(TRAILER);
        let mut stream = Stream::new(Dictionary::new(), data.into_bytes());
        stream.compress().ok()?;
        Some(stream)
    }
}

fn character(args: &[Object]) -> Option<char> {
    let [Object::Name(tag), Object::Dictionary(props)] = args else {
        return None;
    };
    if tag != b"Span" {
        return None;
    }
    // Only a literal single printable ASCII character. Longer replacements
    // may describe a ligature, a formula or an entire run.
    let [byte] = props.get(b"ActualText").ok()?.as_str().ok()? else {
        return None;
    };
    byte.is_ascii_graphic().then_some(char::from(*byte))
}

pub(super) struct Subsets(BTreeMap<ObjectId, Subset>);

impl Subsets {
    pub(super) fn new(doc: &Document) -> Self {
        Self(
            doc.objects
                .iter()
                .filter_map(|(&id, obj)| Some((id, Subset::read(doc, obj.as_dict().ok()?)?)))
                .collect(),
        )
    }

    pub(super) fn scan(&mut self, doc: &Document, resources: &Dictionary, data: &[u8]) {
        self.with_fonts(doc, resources, |this, fonts| this.observe(fonts, data));
    }

    fn with_fonts(
        &mut self,
        doc: &Document,
        resources: &Dictionary,
        inspect: impl FnOnce(&mut Self, &HashMap<&[u8], ObjectId>) -> Option<()>,
    ) {
        if self.0.is_empty() {
            return;
        }
        let Ok(fonts) = resources.get_deref(b"Font", doc).and_then(Object::as_dict) else {
            return;
        };
        let fonts: HashMap<_, _> = fonts
            .iter()
            .filter_map(|(name, font)| {
                let id = font.as_reference().ok()?;
                self.0.contains_key(&id).then_some((name.as_slice(), id))
            })
            .collect();
        if !fonts.is_empty() && inspect(self, &fonts).is_none() {
            // Never apply partial evidence from an unreadable stream.
            for id in fonts.values() {
                self.0.remove(id);
            }
        }
    }

    fn observe(&mut self, fonts: &HashMap<&[u8], ObjectId>, data: &[u8]) -> Option<()> {
        let mut font = None;
        let mut saved = Vec::new();
        let mut actual = None;
        let mut pending: Option<(ObjectId, u8, char)> = None;
        for op in Content::decode_iter(data) {
            let op = op.ok()?;
            let args = &op.operands;
            let operator = op.operator.as_str();
            // Only a single Tj within a Span can identify a character. Wait
            // for EMC before committing it and reject nested or longer runs.
            if matches!(
                operator,
                "BDC" | "BMC" | "EMC" | "Tj" | "TJ" | "'" | "\"" | "Do" | "BI"
            ) && let Some((id, code, c)) = pending.take()
            {
                self.0
                    .get_mut(&id)?
                    .observe(code, (operator == "EMC").then_some(c));
            }
            match operator {
                "q" => saved.push(font),
                "Q" => font = saved.pop()?,
                "Tf" => {
                    font = args
                        .first()
                        .and_then(|n| n.as_name().ok())
                        .and_then(|n| fonts.get(n))
                        .copied()
                }
                "BDC" => actual = character(args),
                "BMC" | "EMC" | "Do" | "BI" => actual = None,
                "Tj" | "TJ" | "'" | "\"" => {
                    let value = actual.take();
                    let Some(id) = font else { continue };
                    let arg = args.last()?;
                    if operator == "Tj"
                        && let Some(c) = value
                        && let Ok([code]) = arg.as_str()
                    {
                        pending = Some((id, *code, c));
                    } else {
                        let parts = arg
                            .as_array()
                            .map_or_else(|_| std::slice::from_ref(arg), Vec::as_slice);
                        let subset = self.0.get_mut(&id)?;
                        for bytes in parts.iter().filter_map(|part| part.as_str().ok()) {
                            for &code in bytes {
                                subset.observe(code, None);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        (pending.is_none() && saved.is_empty()).then_some(())
    }

    pub(super) fn finish(mut self, doc: &mut Document) -> io::Result<()> {
        if self.0.is_empty() {
            return Ok(());
        }
        // Translucent Linje Layout boxes use Form XObjects with local font names.
        for obj in doc.objects.values() {
            if let Ok(form) = obj.as_stream()
                && form.dict.get(b"Subtype").and_then(Object::as_name).ok() == Some(b"Form")
                && let Ok(resources) = form
                    .dict
                    .get_deref(b"Resources", doc)
                    .and_then(Object::as_dict)
            {
                self.with_fonts(doc, resources, |this, fonts| {
                    let data = form.get_plain_content_with_limit(16 * 1024 * 1024).ok()?;
                    this.observe(fonts, &data)
                });
            }
        }
        for (id, subset) in self.0 {
            if let Some(stream) = subset.completed() {
                // A CMap may be shared between unrelated subsets.
                let map = doc.add_object(stream);
                doc.get_dictionary_mut(id)
                    .map_err(invalid)?
                    .set("ToUnicode", map);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::dictionary;

    fn fixture() -> (Document, ObjectId, Dictionary) {
        let mut doc = Document::new();
        let text = format!("{HEADER}1 beginbfrange\n<22><23><00e5>\nendbfrange\n{TRAILER}");
        let map = doc.add_object(Stream::new(Dictionary::new(), text.into_bytes()));
        let font = dictionary! {
            "Type"=>"Font", "Subtype"=>"TrueType", "ToUnicode"=>map,
            "FirstChar"=>33, "LastChar"=>52,
        };
        let id = doc.add_object(font.clone());
        let other = doc.add_object(font);
        (
            doc,
            id,
            dictionary! {"Font"=>dictionary!{"TT2"=>id,"TT3"=>other}},
        )
    }

    const DIGIT: &[u8] = b"/Span << /ActualText (1) >> BDC BT /TT2 1 Tf (!) Tj ET EMC";

    #[test]
    fn repairs_only_the_identified_subset_and_keeps_existing_ranges() {
        let (mut doc, id, resources) = fixture();
        let original = doc
            .get_dictionary(id)
            .unwrap()
            .get(b"ToUnicode")
            .unwrap()
            .clone();
        let mut subsets = Subsets::new(&doc);
        subsets.scan(&doc, &resources, DIGIT);
        subsets.scan(&doc,&resources,b"BT /TT2 1 Tf q /TT3 1 Tf (!) Tj Q /Span << /ActualText (7) >> BDC <34> Tj EMC /Span << /ActualText (X) >> BDC <22> Tj EMC ET");
        subsets.finish(&mut doc).unwrap();
        let font = doc.get_dictionary(id).unwrap();
        let encoding = font.get_font_encoding(&doc).unwrap();
        assert_eq!(encoding.bytes_to_string(&[33, 34, 35, 52]).unwrap(), "1åæ7");
        let other = resources
            .get(b"Font")
            .unwrap()
            .as_dict()
            .unwrap()
            .get_deref(b"TT3", &doc)
            .unwrap()
            .as_dict()
            .unwrap();
        assert_eq!(other.get(b"ToUnicode").unwrap(), &original);
        assert!(!Subsets::new(&doc).0.contains_key(&id));
    }

    #[test]
    fn ambiguous_or_unmarked_uses_veto_a_repair_across_pages() {
        for stream in [
            "/Span << /ActualText (2) >> BDC BT /TT2 1 Tf (!) Tj ET EMC",
            "/Span << /ActualText (fi) >> BDC BT /TT2 1 Tf (!) Tj ET EMC",
            "/Span << /ActualText (1) >> BDC BT /TT2 1 Tf (!) Tj (x) Tj ET EMC",
            "BT /TT2 1 Tf [(x) -20 (!)] TJ ET",
            "BT /TT2 1 Tf (!) Tj ET",
        ] {
            let (mut doc, _, resources) = fixture();
            let before = doc.objects.clone();
            let mut subsets = Subsets::new(&doc);
            subsets.scan(&doc, &resources, DIGIT);
            subsets.scan(&doc, &resources, stream.as_bytes());
            subsets.scan(&doc, &resources, DIGIT);
            subsets.finish(&mut doc).unwrap();
            assert_eq!(doc.objects, before, "{stream}");
        }
    }

    #[test]
    fn form_resources_cannot_override_the_page_mapping() {
        let (mut doc, _, resources) = fixture();
        doc.add_object(Stream::new(
            dictionary! {"Subtype"=>"Form","Resources"=>resources.clone()},
            b"BT /TT2 1 Tf (!) Tj ET".to_vec(),
        ));
        let before = doc.objects.clone();
        let mut subsets = Subsets::new(&doc);
        subsets.scan(&doc, &resources, DIGIT);
        subsets.finish(&mut doc).unwrap();
        assert_eq!(doc.objects, before);
    }
}
