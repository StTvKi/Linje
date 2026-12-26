//! Shared literals live in Defaults. Resolve only complete property values,
//! so references never change Markdown, source offsets or image paths.
use super::{Kind, Options, structure};
use std::collections::BTreeMap;

pub struct Definition {
    pub line: usize,
    pub name: String,
    pub value: String,
}

#[derive(Default)]
pub struct Values(BTreeMap<String, Definition>);

pub fn valid_name(key: &str) -> bool {
    key.strip_prefix('$').is_some_and(|name| {
        name.starts_with(|c: char| c.is_ascii_alphabetic())
            && name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
    })
}

pub fn supported(key: &str) -> bool {
    super::style_key(key)
        || matches!(
            key,
            "gap" | "space" | "margin" | "columns" | "width" | "height" | "line style"
        )
}

pub fn swatch(value: &str) -> Option<super::Color> {
    super::color(&value.to_ascii_lowercase()).ok()
}

impl Values {
    // Collect before parsing so the order of settings in Defaults is immaterial.
    pub fn read(src: &str) -> Self {
        Self::editing(src, None)
    }

    pub(super) fn editing(src: &str, pending: Option<usize>) -> Self {
        let mut values = Self::default();
        if !src.contains('$') {
            return values;
        }
        let mut lines = structure::scan_editing(src, pending).enumerate();
        if lines.any(|(_, l)| l.kind == Kind::Defaults) {
            for (i, l) in lines.take_while(|(_, l)| l.kind == Kind::Property) {
                let Some((key, value)) = l.raw.split_once(':') else {
                    continue;
                };
                let name = key.trim();
                if valid_name(name) {
                    values
                        .0
                        .entry(name.to_ascii_lowercase())
                        .or_insert_with(|| Definition {
                            line: i + 1,
                            name: name.into(),
                            value: value.trim().into(),
                        });
                }
            }
        }
        values
    }

    pub fn iter(&self) -> impl Iterator<Item = &Definition> {
        self.0.values()
    }

    pub fn get(&self, name: &str) -> Option<&Definition> {
        self.0.get(&name.to_ascii_lowercase())
    }

    pub(super) fn check(&self, line: usize, key: &str, value: &str) -> Result<(), String> {
        if !valid_name(key) {
            return Err(
                ark_desktop::locale::pick("Start a shared value with $ and a letter, then use letters, digits, - or _.", "Start en delt verdi med $ og en bokstav. Bruk deretter bokstaver, sifre, - eller _.")
                    .into(),
            );
        }
        let Some(first) = self.get(key) else {
            return Err(ark_desktop::locale::pick(
                "Define shared values in Defaults.",
                "Definer delte verdier i Defaults.",
            )
            .into());
        };
        if first.line != line {
            return Err(ark_desktop::tr_format!(
                "'{key}' is already defined on line {}.",
                "«{key}» er allerede definert på linje {}.",
                first.line
            ));
        }
        if value.is_empty() || value.starts_with('$') {
            return Err(ark_desktop::tr_format!(
                "Give '{key}' a literal value such as teal or 12.",
                "Gi «{key}» en direkte verdi som teal eller 12."
            ));
        }
        Ok(())
    }

    pub fn resolve<'a>(&'a self, value: &'a str) -> Result<&'a str, String> {
        if !value.starts_with('$') {
            return Ok(value);
        }
        self.get(value).map(|d| d.value.as_str()).ok_or_else(|| {
            ark_desktop::tr_format!(
                "Unknown shared value '{value}'. Define it in Defaults.",
                "Ukjent delt verdi «{value}». Definer den i Defaults."
            )
        })
    }
}

impl Definition {
    pub fn fits(&self, key: &str, member: bool) -> bool {
        if !supported(key) {
            return false;
        }
        let v = self.value.to_ascii_lowercase();
        if member && key == "width" {
            let mut group = super::GroupSpec::new(1, &Options::default(), false);
            group.add_box(2);
            return group.property(3, key, &v).is_ok();
        }
        Options::default().set(key, &v, false).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        native::pdfkit,
        paper::Paper,
        source::{MM, NAVY},
    };

    #[test]
    fn sharing_preserves_inheritance_local_overrides_and_cached_reflow() {
        let src = include_str!("../../tests/fixtures/SharedValues.layout");
        let original = Paper::layout(src);
        assert!(original.issues.is_empty(), "{:?}", original.issues);
        let next = src
            .replace("$brand: teal", "$brand: blue")
            .replace("$title: 20", "$title: 28")
            .replace("$spacing: 5", "$spacing: 8");
        let cached = Paper::layout_at(&next, None, Some(&original));
        assert!(cached.issues.is_empty(), "{:?}", cached.issues);
        let [first, second, band, _] = cached.blocks.as_slice() else {
            panic!()
        };
        assert_eq!(first.frame.body.name, "Avenir Next");
        assert_eq!(first.frame.sizes.headings[1], Some(28.));
        assert_eq!(first.frame.ink, swatch("blue"));
        assert_eq!(first.frame.decoration.border, first.frame.ink);
        assert_eq!(second.frame.ink, Some(NAVY));
        assert_eq!(band.frame.fill, first.frame.ink);
        assert_eq!(band.frame.pad, 8. * MM);
        assert!(band.frame.rect.y > original.blocks[2].frame.rect.y);
        assert_eq!(
            cached.preview(500).pixels(),
            Paper::layout(&next).preview(500).pixels()
        );
        let pdf = cached.pdf("Shared values").unwrap();
        assert!(pdfkit::pdf_page_text(&pdf, 0).contains("Friday"));
        assert_eq!(structure::format_document(src), src);
    }

    #[test]
    fn forward_references_and_mixed_case_leave_markdown_and_files_literal() {
        let src = "Defaults\n  ink: $Brand\n  $brand: TEAL\n  $big-1: 21,5\nBox\n  h2: $BIG-1\n\n## $brand\n~~~\n  $brand: red\n~~~\n";
        let page = Paper::layout(src);
        assert!(page.issues.is_empty(), "{:?}", page.issues);
        let f = &page.blocks[0].frame;
        assert_eq!(f.ink, swatch("teal"));
        assert_eq!(f.sizes.headings[1], Some(21.5));
        assert!(f.text.contains("## $brand"));
        assert!(f.text.contains("  $brand: red"));
        assert!(super::super::parse("Box\n  image: $photo.jpg").1.is_empty());
    }

    #[test]
    fn invalid_declarations_and_references_block_export_on_their_source_line() {
        for (src, line) in [
            ("Defaults\n  $a: teal\n  $A: blue", 3),
            ("Defaults\n  $9: 12", 2),
            ("Defaults\n  $bad name: blue", 2),
            ("Defaults\n  $x: ", 2),
            ("Defaults\n  $a: $b\n  $b: $a", 2),
            ("Style Card\n  $name: navy", 2),
            ("Box\n  $name: navy", 2),
            ("Box\n  fill: $missing", 2),
            ("Defaults\n  $x: teal\nBox\n  pad: $x", 4),
            (
                "Defaults\n  $x: 10\nRow\n  widths: $x\n  Box\n    Text\nEnd Row",
                4,
            ),
        ] {
            let page = Paper::layout(&format!("{src}\n\nExample"));
            assert_eq!(page.issues[0].line, line, "{src}");
            assert!(page.pdf("Invalid").is_err(), "{src}");
        }
    }
}
