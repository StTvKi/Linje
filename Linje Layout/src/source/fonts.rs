#[cfg(target_os = "macos")]
mod system;
#[cfg(windows)]
#[path = "fonts/windows.rs"]
mod system;
use std::{collections::BTreeMap, sync::LazyLock};
struct Face {
    pub family: String,
    pub label: String,
    pub postscript: String,
    pub italic: bool,
    pub bold: bool,
    pub weight: f64,
    pub width: f64,
}

static FACES: LazyLock<Vec<Face>> = LazyLock::new(system::available);
static CATALOG: LazyLock<BTreeMap<String, Family>> = LazyLock::new(|| {
    let mut groups = BTreeMap::<&str, Vec<&Face>>::new();
    for face in FACES.iter() {
        groups.entry(&face.family).or_default().push(face);
    }
    let mut catalog = BTreeMap::new();
    for (name, group) in groups {
        // Keep the two original short names unambiguous in existing sources.
        let name = match name {
            "Helvetica" => "Helvetica Regular",
            "Times" => "Times Regular",
            _ => name,
        };
        let faces = std::array::from_fn(|i| {
            let (bold, italic) = (i & 1 != 0, i & 2 != 0);
            let weight = if bold { 0.4 } else { 0. };
            let best = group
                .iter()
                .min_by_key(|face| {
                    (
                        face.italic != italic,
                        face.bold != bold,
                        (face.width.abs() * 1000.) as u32,
                        ((face.weight - weight).abs() * 1000.) as u32,
                        !face.label.ends_with(" Regular") && !face.label.ends_with(" Roman"),
                        &face.postscript,
                    )
                })
                .unwrap();
            best.postscript.as_str()
        });
        let family = LEGACY
            .iter()
            .find(|f| {
                f.name == name
                    && f.faces
                        .iter()
                        .all(|ps| group.iter().any(|face| face.postscript == *ps))
            })
            .copied()
            .unwrap_or(Family { name, faces });
        catalog.insert(name.to_lowercase(), family);
    }
    // A specific cut can also be used for a heading without forcing bold.
    for face in FACES.iter() {
        let mut name = face.label.as_str();
        if catalog.contains_key(&name.to_lowercase()) {
            name = &face.postscript;
        }
        if !matches!(name.to_lowercase().as_str(), "times" | "helvetica" | "auto") {
            catalog.entry(name.to_lowercase()).or_insert(Family {
                name,
                faces: [face.postscript.as_str(); 4],
            });
        }
    }
    #[cfg(windows)]
    for (name, base) in [
        ("Helvetica Neue", "Arial"),
        ("Avenir Next", "Arial"),
        ("Menlo", "Consolas"),
        ("Gill Sans", "Georgia"),
        ("Avenir Next Demi Bold", "Arial BoldMT"),
        ("Baskerville", "Georgia"),
        ("Palatino", "Palatino Linotype"),
    ] {
        if let Some(&family) = catalog.get(&base.to_lowercase()) {
            catalog
                .entry(name.to_lowercase())
                .or_insert(Family { name, ..family });
        }
    }
    catalog
});

#[cfg(windows)]
pub(crate) fn svg_face(name: &str) -> (&str, bool, bool) {
    FACES
        .iter()
        .find(|f| f.postscript == name)
        .map_or((name, false, false), |f| {
            (f.family.as_str(), f.bold, f.italic)
        })
}

pub fn entries() -> impl ExactSizeIterator<Item = (&'static str, &'static str)> {
    CATALOG
        .iter()
        .map(|(key, family)| (key.as_str(), family.name))
}

pub fn names() -> impl ExactSizeIterator<Item = &'static str> {
    CATALOG.values().map(|f| f.name)
}

#[derive(Clone, Copy, Debug)]
pub struct Family {
    pub name: &'static str,
    faces: [&'static str; 4],
}

impl Family {
    pub fn face(self, bold: bool, italic: bool) -> &'static str {
        let i = usize::from(bold) + 2 * usize::from(italic);
        #[cfg(windows)]
        if let Some(f) = CATALOG.get(&self.name.to_lowercase()) {
            return f.faces[i];
        }
        self.faces[i]
    }

    pub fn parse(value: &str) -> Result<Self, String> {
        let key = value.to_lowercase();
        let name = match key.as_str() {
            "helvetica" => "helvetica neue",
            "times" => "times new roman",
            _ => &key,
        };
        CATALOG.get(name).copied().ok_or_else(|| {
            ark_desktop::tr_format!("Font '{value}' is unavailable. Choose an installed font or activate it and reopen Linje Layout.", "Skriften «{value}» er utilgjengelig. Velg en installert skrift eller aktiver den og åpne Linje Layout på nytt.")
        })
    }
}

// Core Text names adapted from Linje Writer's shared document styles.
pub const HELVETICA: Family = Family {
    name: "Helvetica Neue",
    faces: [
        "HelveticaNeue",
        "HelveticaNeue-Bold",
        "HelveticaNeue-Italic",
        "HelveticaNeue-BoldItalic",
    ],
};
pub const MENLO: Family = Family {
    name: "Menlo",
    faces: [
        "Menlo-Regular",
        "Menlo-Bold",
        "Menlo-Italic",
        "Menlo-BoldItalic",
    ],
};
pub const LEGACY: &[Family] = &[
    HELVETICA,
    Family {
        name: "Arial",
        faces: [
            "ArialMT",
            "Arial-BoldMT",
            "Arial-ItalicMT",
            "Arial-BoldItalicMT",
        ],
    },
    Family {
        name: "Baskerville",
        faces: [
            "Baskerville",
            "Baskerville-SemiBold",
            "Baskerville-Italic",
            "Baskerville-SemiBoldItalic",
        ],
    },
    Family {
        name: "Georgia",
        faces: [
            "Georgia",
            "Georgia-Bold",
            "Georgia-Italic",
            "Georgia-BoldItalic",
        ],
    },
    MENLO,
    Family {
        name: "Palatino",
        faces: [
            "Palatino-Roman",
            "Palatino-Bold",
            "Palatino-Italic",
            "Palatino-BoldItalic",
        ],
    },
    Family {
        name: "Times New Roman",
        faces: [
            "TimesNewRomanPSMT",
            "TimesNewRomanPS-BoldMT",
            "TimesNewRomanPS-ItalicMT",
            "TimesNewRomanPS-BoldItalicMT",
        ],
    },
];

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn every_installed_face_can_be_selected_and_legacy_names_stay_stable() {
        let available: std::collections::HashSet<_> =
            CATALOG.values().map(|f| f.face(false, false)).collect();
        assert!(available.len() > LEGACY.len());
        for face in FACES.iter() {
            assert!(
                available.contains(face.postscript.as_str()),
                "Missing {}",
                face.postscript
            );
        }
        for name in names() {
            assert_eq!(Family::parse(name).unwrap().name, name);
        }
        for family in LEGACY {
            assert_eq!(Family::parse(family.name).unwrap().faces, family.faces);
        }
        assert_eq!(Family::parse("Helvetica").unwrap().name, "Helvetica Neue");
        assert_eq!(Family::parse("TiMes").unwrap().name, "Times New Roman");
        assert_eq!(
            Family::parse("Helvetica Regular")
                .unwrap()
                .face(false, false),
            "Helvetica"
        );
        assert!(Family::parse("Linje Layout Test Missing Family").is_err());
    }

    #[test]
    fn families_resolve_styles_and_named_faces_keep_their_weight() {
        let family = Family::parse("aVenIr nEXt").unwrap();
        assert_eq!(
            family.faces,
            [
                "AvenirNext-Regular",
                "AvenirNext-Bold",
                "AvenirNext-Italic",
                "AvenirNext-BoldItalic"
            ]
        );
        let cut = Family::parse("Avenir Next Demi Bold").unwrap();
        assert_eq!(cut.faces, ["AvenirNext-DemiBold"; 4]);
        let single = Family::parse("Chalkduster").unwrap();
        assert_eq!(single.faces, ["Chalkduster"; 4]);
    }
}
