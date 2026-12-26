//! Add extraction maps to known font encodings without changing the glyphs,
//! page content, or any existing ToUnicode stream. Quartz separately fills
//! unambiguous single-character gaps while reading its own marked content.
use super::*;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Map {
    MacRoman,
    Japan1,
    Korea1,
    Kr,
    Gb1,
    Cns1,
}

pub(super) fn has_map(doc: &Document, font: &Dictionary) -> bool {
    font.get_deref(b"ToUnicode", doc)
        .and_then(Object::as_stream)
        .is_ok_and(|s| !s.content.is_empty())
}

fn mapping(doc: &Document, font: &Dictionary) -> Option<Map> {
    if !font.has_type(b"Font") {
        return None;
    }
    let subtype = font.get(b"Subtype").ok()?.as_name().ok()?;
    // A dictionary with Differences can assign different glyphs to the same codes.
    let encoding = font.get_deref(b"Encoding", doc).ok()?.as_name().ok()?;
    match (subtype, encoding) {
        (b"TrueType" | b"Type1" | b"MMType1", b"MacRomanEncoding") => Some(Map::MacRoman),
        (b"Type0", b"Identity-H") => {
            // Identity-H maps two-byte codes directly to CIDs, not to Unicode.
            // Only use a collection whose registry, ordering and supplement match.
            let [child] = font
                .get_deref(b"DescendantFonts", doc)
                .ok()?
                .as_array()
                .ok()?
                .as_slice()
            else {
                return None;
            };
            let child = doc.dereference(child).ok()?.1.as_dict().ok()?;
            let info = child
                .get_deref(b"CIDSystemInfo", doc)
                .ok()?
                .as_dict()
                .ok()?;
            if info.get_deref(b"Registry", doc).ok()?.as_str().ok()? != b"Adobe" {
                return None;
            }
            let order = info.get_deref(b"Ordering", doc).ok()?.as_str().ok()?;
            let supplement = info.get_deref(b"Supplement", doc).ok()?.as_i64().ok()?;
            match (order, supplement) {
                (b"Japan1", 0..=7) => Some(Map::Japan1),
                (b"Korea1", 0..=2) => Some(Map::Korea1),
                (b"KR", 0..=9) => Some(Map::Kr),
                (b"GB1", 0..=5) => Some(Map::Gb1),
                (b"CNS1", 0..=7) => Some(Map::Cns1),
                _ => None,
            }
        }
        _ => None,
    }
}

fn mac_roman() -> io::Result<Stream> {
    // Use the PDF encoding, not the modern Macintosh OS character set.
    let doc = Document::new();
    let font = dictionary! {"Type"=>"Font","Subtype"=>"TrueType","Encoding"=>"MacRomanEncoding"};
    let encoding = font.get_font_encoding(&doc).map_err(invalid)?;
    let mut map = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Linje-MacRoman-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<00> <FF>\nendcodespacerange\n",
    );
    let mut entries = Vec::new();
    for code in 32u8..=255 {
        let text = encoding.bytes_to_string(&[code]).map_err(invalid)?;
        let value = match text.as_str() {
            "" | "\u{f8ff}" => continue,
            "ﬁ" => "fi",
            "ﬂ" => "fl",
            s => s,
        };
        let mut entry = format!("<{code:02X}> <");
        for unit in value.encode_utf16() {
            write!(entry, "{unit:04X}").unwrap();
        }
        entry.push_str(">\n");
        entries.push(entry);
    }
    for chunk in entries.chunks(100) {
        writeln!(map, "{} beginbfchar", chunk.len()).unwrap();
        for entry in chunk {
            map.push_str(entry)
        }
        map.push_str("endbfchar\n");
    }
    map.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    let mut stream = Stream::new(Dictionary::new(), map.into_bytes());
    stream.compress().map_err(invalid)?;
    Ok(stream)
}

impl Map {
    fn stream(self) -> io::Result<Stream> {
        // These Adobe resources already contain complete CMaps, including
        // multi-codepoint mappings. Copy the compressed bytes once per PDF.
        let data: &[u8] = match self {
            Self::MacRoman => return mac_roman(),
            Self::Japan1 => include_bytes!("../../assets/Adobe-Japan1-UCS2.cmap.z"),
            Self::Korea1 => include_bytes!("../../assets/Adobe-Korea1-UCS2.cmap.z"),
            Self::Kr => include_bytes!("../../assets/Adobe-KR-UCS2.cmap.z"),
            Self::Gb1 => include_bytes!("../../assets/Adobe-GB1-UCS2.cmap.z"),
            Self::Cns1 => include_bytes!("../../assets/Adobe-CNS1-UCS2.cmap.z"),
        };
        Ok(Stream::new(
            dictionary! {"Filter"=>"FlateDecode"},
            data.to_vec(),
        ))
    }
}

pub(super) fn complete(doc: &mut Document) -> io::Result<()> {
    // Both renderers use indirect font dictionaries, including inside forms.
    let fonts: Vec<_> = doc
        .objects
        .iter()
        .filter_map(|(&id, obj)| {
            let font = obj.as_dict().ok()?;
            if font.has(b"ToUnicode") {
                return None;
            }
            Some((id, mapping(doc, font)?))
        })
        .collect();
    let mut streams = HashMap::new();
    for (id, map) in fonts {
        let stream = match streams.entry(map) {
            std::collections::hash_map::Entry::Occupied(e) => *e.get(),
            std::collections::hash_map::Entry::Vacant(e) => {
                *e.insert(doc.add_object(map.stream()?))
            }
        };
        doc.get_dictionary_mut(id)
            .map_err(invalid)?
            .set("ToUnicode", stream);
    }
    Ok(())
}

pub(super) fn verify(doc: &Document) -> io::Result<()> {
    for obj in doc.objects.values() {
        if let Ok(font) = obj.as_dict()
            && mapping(doc, font).is_some()
            && !has_map(doc, font)
        {
            return Err(invalid(tr(
                "Missing PDF Unicode map.",
                "Unicode-tabell mangler i PDF-en.",
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roman() -> Dictionary {
        dictionary! {"Type"=>"Font","Subtype"=>"TrueType","Encoding"=>"MacRomanEncoding"}
    }

    fn cid(order: &str, supplement: i64) -> Dictionary {
        let info = dictionary! {"Registry"=>text_string("Adobe"),"Ordering"=>text_string(order),"Supplement"=>supplement};
        let child = dictionary! {"Type"=>"Font","Subtype"=>"CIDFontType0","CIDSystemInfo"=>info};
        dictionary! {"Type"=>"Font","Subtype"=>"Type0","Encoding"=>"Identity-H","DescendantFonts"=>vec![Object::Dictionary(child)]}
    }

    #[test]
    fn shares_the_roman_map_and_decodes_norwegian_and_ligatures() {
        let mut doc = Document::new();
        let a = doc.add_object(roman());
        let b = doc.add_object(roman());
        assert!(verify(&doc).is_err());
        complete(&mut doc).unwrap();
        complete(&mut doc).unwrap();
        assert_eq!(doc.objects.len(), 3);
        verify(&doc).unwrap();
        let font = doc.get_dictionary(a).unwrap();
        assert_eq!(
            font.get(b"ToUnicode").unwrap(),
            doc.get_dictionary(b).unwrap().get(b"ToUnicode").unwrap()
        );
        let encoding = font.get_font_encoding(&doc).unwrap();
        assert!(matches!(encoding, lopdf::Encoding::UnicodeMapEncoding(_)));
        let codes = [
            0xae, 0xaf, 0x81, 0x20, 0xbe, 0xbf, 0x8c, 0xd0, 0xde, 0xdf, 0xc9,
        ];
        assert_eq!(encoding.bytes_to_string(&codes).unwrap(), "ÆØÅ æøå–fifl…");
        let id = font.get(b"ToUnicode").unwrap().as_reference().unwrap();
        doc.objects.remove(&id);
        assert!(verify(&doc).is_err());
    }

    #[test]
    fn leaves_custom_encodings_and_existing_maps_alone() {
        let mut doc = Document::new();
        let mut custom = roman();
        custom.set("Encoding",dictionary!{"BaseEncoding"=>"MacRomanEncoding","Differences"=>vec![Object::Integer(65),Object::Name(b"Z".to_vec())]});
        doc.add_object(custom);
        let mut existing = roman();
        existing.set(
            "ToUnicode",
            doc.add_object(Stream::new(Dictionary::new(), b"original".to_vec())),
        );
        doc.add_object(existing);
        doc.add_object(cid("Japan1", 8));
        doc.add_object(cid("Identity", 0));
        let mut encoded = cid("Korea1", 2);
        encoded.set("Encoding", "KSC-EUC-H");
        doc.add_object(encoded);
        let before = doc.objects.clone();
        complete(&mut doc).unwrap();
        verify(&doc).unwrap();
        assert_eq!(before, doc.objects);
    }

    #[test]
    fn collection_maps_match_their_declared_names_and_version_limits() {
        for (name, version) in [
            ("Japan1", 7),
            ("Korea1", 2),
            ("CNS1", 7),
            ("GB1", 5),
            ("KR", 9),
        ] {
            let mut doc = Document::new();
            let font = doc.add_object(cid(name, version));
            let future = doc.add_object(cid(name, version + 1));
            complete(&mut doc).unwrap();
            verify(&doc).unwrap();
            assert!(!has_map(&doc, doc.get_dictionary(future).unwrap()));
            let data = doc
                .get_dictionary(font)
                .unwrap()
                .get_deref(b"ToUnicode", &doc)
                .unwrap()
                .as_stream()
                .unwrap()
                .get_plain_content_with_limit(320_000)
                .unwrap();
            let text = String::from_utf8(data).unwrap();
            assert!(text.contains(&format!("/CMapName /Adobe-{name}-UCS2 def")));
            assert!(text.contains(&format!("/Supplement {version} def")));
            assert!(text.contains("endcmap"));
            let mut blocks = 0;
            let mut lines = text.lines();
            while let Some(line) = lines.next() {
                let Some(count) = line.strip_suffix(" beginbfrange") else {
                    continue;
                };
                let count = count.parse::<usize>().unwrap();
                assert!((1..=100).contains(&count));
                blocks += 1;
                for _ in 0..count {
                    let line = lines.next().unwrap();
                    let mut codes = line.split_ascii_whitespace().map(|word| {
                        u32::from_str_radix(word.trim_matches(['<', '>']), 16).unwrap()
                    });
                    let start = codes.next().unwrap();
                    let end = codes.next().unwrap();
                    let base = codes.next().unwrap();
                    assert!(codes.next().is_none());
                    assert!(
                        end >= start && end - start <= 255 - (base & 255),
                        "{name} {line}"
                    );
                }
                assert_eq!(lines.next(), Some("endbfrange"));
            }
            assert!(blocks > 0);
        }
    }
}
