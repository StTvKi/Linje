//! Portable parts of the Windows renderer, also tested on macOS.
use super::Digits;
use harfrust::{Buffer, Direction, Feature, Language, ShapeOptions, ShaperFont};

// OS/2 fsType. Before version 3 the most permissive embedding bit wins.
// Version 2 introduced the no-subsetting and bitmap-only flags.
pub(super) fn allows_embedding(version: u16, flags: u16) -> bool {
    if version >= 2 && flags & 0x0300 != 0 {
        return false;
    }
    let permission = flags & 0x000f;
    permission == 0
        || if version <= 2 {
            permission & 0x000c != 0
        } else {
            matches!(permission, 4 | 8)
        }
}

pub(super) fn shape(
    font: &skrifa::Font,
    text: &str,
    rtl: bool,
    language: Option<&Language>,
    digits: Digits,
) -> Buffer {
    let mut buffer = Buffer::new();
    buffer.push_str(text);
    buffer.set_direction(if rtl {
        Direction::RightToLeft
    } else {
        Direction::LeftToRight
    });
    buffer.set_language(language.cloned());
    buffer.guess_segment_properties();
    let feature = match digits {
        Digits::Tabular => Some("tnum"),
        Digits::Proportional => Some("pnum"),
        Digits::Natural => None,
    }
    .map(|s| s.parse::<Feature>().expect("valid digit feature"));
    let options = ShapeOptions::new().features(feature.as_slice());
    harfrust::shape(&ShaperFont::new(font), &mut buffer, options)
        .expect("a fresh Unicode buffer has explicit direction and no preset plan");
    buffer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedding_requires_permission_for_subset_outlines() {
        for flags in [0, 4, 8] {
            assert!(allows_embedding(4, flags));
        }
        for flags in [2, 6, 0x100, 0x204, 0x308] {
            assert!(!allows_embedding(4, flags));
        }
        assert!(allows_embedding(2, 6));
        assert!(allows_embedding(1, 0x108));
        assert!(!allows_embedding(2, 0x108));
    }

    #[test]
    fn shaping_preserves_utf8_clusters_and_advances() {
        let definitions = eframe::egui::FontDefinitions::default();
        let data =
            &definitions.font_data[&definitions.families[&eframe::egui::FontFamily::Monospace][0]];
        let font = skrifa::Font::new(data.font.clone(), data.index).unwrap();
        for (text, rtl, digits) in [
            ("Blåbær 123", false, Digits::Tabular),
            ("e\u{301}23", false, Digits::Proportional),
            ("אבג", true, Digits::Natural),
        ] {
            let shaped = shape(&font, text, rtl, Some(&"nb".parse().unwrap()), digits);
            let info = shaped.glyph_infos();
            assert!(info.len() >= 2);
            assert!(info.iter().all(|g| {
                text.get(g.cluster as usize..)
                    .is_some_and(|s| !s.is_empty())
            }));
            assert_eq!(info[0].cluster > info.last().unwrap().cluster, rtl);
            assert!(shaped.glyph_positions().iter().any(|p| p.x_advance > 0));
        }
    }
}
