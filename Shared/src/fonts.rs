//! Fonts used by the Linje interface and Windows page renderer.
use eframe::egui::{self, FontData, FontDefinitions, FontFamily, FontId};
#[cfg(target_os = "macos")]
use std::path::Path;
#[cfg(windows)]
use std::path::PathBuf;
use std::{
    fs,
    sync::{Arc, OnceLock},
};

use crate::document_style::Family;
use skrifa::{FontRef, MetadataProvider, raw::FileRef, string::StringId};

pub(crate) fn faces(data: &[u8]) -> impl Iterator<Item = (u32, FontRef<'_>)> {
    FileRef::new(data)
        .into_iter()
        .flat_map(|file| file.fonts())
        .enumerate()
        .filter_map(|(index, face)| Some((index as u32, face.ok()?)))
}

pub(crate) fn postscript_name(face: &FontRef<'_>) -> Option<String> {
    face.localized_strings(StringId::POSTSCRIPT_NAME)
        .map(|name| name.to_string())
        .find(|name| !name.is_empty())
}

#[cfg(target_os = "macos")]
type FontBytes = memmap2::Mmap;
#[cfg(windows)]
type FontBytes = Vec<u8>;

// A collection can be tens of megabytes. Share its bytes across contexts
// but open it only when a missing character needs it.
struct FontFile {
    name: &'static str,
    data: OnceLock<Option<FontBytes>>,
}

impl FontFile {
    const fn new(name: &'static str) -> Self {
        Self {
            name,
            data: OnceLock::new(),
        }
    }

    fn bytes(&'static self) -> Option<&'static [u8]> {
        self.data
            .get_or_init(|| {
                #[cfg(target_os = "macos")]
                {
                    let file =
                        fs::File::open(Path::new("/System/Library/Fonts").join(self.name)).ok()?;
                    // SAFETY: Only fixed, built-in fonts on the read-only macOS
                    // system volume. Never map user-installed or document fonts.
                    unsafe { memmap2::Mmap::map(&file) }.ok()
                }
                #[cfg(windows)]
                {
                    fs::read(windows_fonts().join(self.name)).ok()
                }
            })
            .as_deref()
    }
}

#[cfg(target_os = "macos")]
static HAN: [FontFile; 2] = [
    FontFile::new("ヒラギノ角ゴシック W3.ttc"),
    FontFile::new("Hiragino Sans GB.ttc"),
];
#[cfg(target_os = "macos")]
static KOREAN: FontFile = FontFile::new("AppleSDGothicNeo.ttc");

#[cfg(windows)]
static HAN: [FontFile; 2] = [FontFile::new("meiryo.ttc"), FontFile::new("msyh.ttc")];
#[cfg(windows)]
static KOREAN: FontFile = FontFile::new("malgun.ttf");
#[cfg(windows)]
static YU_GOTHIC: FontFile = FontFile::new("YuGothR.ttc");

fn source_fallback(request: &egui::FallbackRequest<'_>) -> Option<egui::FontInsert> {
    if !matches!(
        request.family,
        FontFamily::Monospace | FontFamily::Proportional
    ) {
        return None;
    }
    let ch = request.cluster.chars().next()?;
    // A Hangul syllable should not load both Japanese and Chinese collections.
    let files = match ch as u32 {
        0x1100..=0x11ff | 0x3130..=0x318f | 0xa960..=0xa97f | 0xac00..=0xd7ff | 0xffa0..=0xffdc => {
            std::slice::from_ref(&KOREAN)
        }
        0x2e80..=0x312f
        | 0x3190..=0x9fff
        | 0xf900..=0xfaff
        | 0xfe30..=0xfe4f
        | 0xff01..=0xff9f
        | 0x1b000..=0x1b16f
        | 0x20000..=0x323af => HAN.as_slice(),
        _ => return None,
    };
    let candidates = files.iter();
    #[cfg(windows)]
    let candidates = candidates.chain([&YU_GOTHIC]);
    for data in candidates.filter_map(FontFile::bytes) {
        for (index, face) in faces(data) {
            if face.charmap().map(ch).is_some()
                && let Some(name) = postscript_name(&face)
            {
                let mut font = FontData::from_static(data);
                font.index = index;
                return Some(egui::FontInsert::new(&name, font, Vec::new()));
            }
        }
    }
    None
}

#[cfg(windows)]
fn windows_fonts() -> PathBuf {
    PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts")
}

#[cfg(windows)]
fn interface_files() -> &'static [Vec<u8>] {
    static FILES: OnceLock<Vec<Vec<u8>>> = OnceLock::new();
    FILES.get_or_init(|| {
        let (root, names) = (
            windows_fonts(),
            &[
                "georgia.ttf",
                "georgiab.ttf",
                "georgiai.ttf",
                "georgiaz.ttf",
                "arial.ttf",
                "arialbd.ttf",
                "ariali.ttf",
                "arialbi.ttf",
                "times.ttf",
                "timesbd.ttf",
                "timesi.ttf",
                "timesbi.ttf",
                "pala.ttf",
                "palab.ttf",
                "palai.ttf",
                "palabi.ttf",
                "consola.ttf",
                "cour.ttf",
                "seguisym.ttf",
                "cambria.ttc",
                "segoeui.ttf",
                "seguiemj.ttf",
            ] as &[&str],
        );
        names
            .iter()
            .filter_map(|n| fs::read(root.join(n)).ok())
            .collect()
    })
}

#[cfg(windows)]
pub fn files() -> impl Iterator<Item = &'static [u8]> {
    // Keep the page renderer's font order independent of UI discovery.
    static OTHER: [FontFile; 2] = [FontFile::new("Nirmala.ttf"), FontFile::new("tahoma.ttf")];
    let additional = HAN.iter().chain([&KOREAN, &YU_GOTHIC]).chain(&OTHER);
    interface_files()
        .iter()
        .map(Vec::as_slice)
        .chain(additional.filter_map(FontFile::bytes))
}

pub fn install_fonts(ctx: &egui::Context) {
    ctx.set_fonts(system_fonts());
    ctx.add_font_provider(Arc::new(source_fallback));
}

fn system_fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let families = [
        Family::Baskerville,
        Family::Helvetica,
        Family::Palatino,
        Family::Times,
        Family::Menlo,
        Family::Georgia,
        Family::Arial,
    ];
    let weights = [(false, false), (true, false), (false, true), (true, true)];
    #[cfg(target_os = "macos")]
    static SYSTEM_FONTS: OnceLock<Vec<Vec<u8>>> = OnceLock::new();
    #[cfg(target_os = "macos")]
    let files = SYSTEM_FONTS.get_or_init(|| {
        [
            "Supplemental/Baskerville.ttc",
            "HelveticaNeue.ttc",
            "Palatino.ttc",
            "Menlo.ttc",
            "Monaco.ttf",
            "Supplemental/Times New Roman.ttf",
            "Supplemental/Times New Roman Bold.ttf",
            "Supplemental/Times New Roman Italic.ttf",
            "Supplemental/Times New Roman Bold Italic.ttf",
            "Supplemental/Georgia.ttf",
            "Supplemental/Georgia Bold.ttf",
            "Supplemental/Georgia Italic.ttf",
            "Supplemental/Georgia Bold Italic.ttf",
            "Supplemental/Arial.ttf",
            "Supplemental/Arial Bold.ttf",
            "Supplemental/Arial Italic.ttf",
            "Supplemental/Arial Bold Italic.ttf",
        ]
        .into_iter()
        .filter_map(|file| fs::read(Path::new("/System/Library/Fonts").join(file)).ok())
        .collect()
    });
    #[cfg(windows)]
    let files = interface_files();
    for data in files {
        for (index, face) in faces(data) {
            let Some(name) = postscript_name(&face) else {
                continue;
            };
            if !families.iter().any(|family| {
                weights
                    .iter()
                    .any(|&(bold, italic)| family.font_names(bold, italic).contains(&name.as_str()))
            }) {
                continue;
            }
            let mut font = FontData::from_static(data);
            font.index = index;
            fonts.font_data.insert(name, font.into());
        }
    }
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    let mono = fonts.families[&FontFamily::Monospace].clone();
    for family in families {
        for (bold, italic) in weights {
            let names = family.font_names(bold, italic);
            let order = names
                .into_iter()
                .filter(|name| fonts.font_data.contains_key(*name))
                .map(str::to_owned)
                .chain(
                    if family == Family::Menlo {
                        &mono
                    } else {
                        &fallback
                    }
                    .iter()
                    .cloned(),
                )
                .collect();
            fonts
                .families
                .insert(FontFamily::Name(names[0].into()), order);
        }
    }
    let arial = Family::Arial.font_names(false, false)[0];
    if fonts.font_data.contains_key(arial) {
        fonts
            .families
            .get_mut(&FontFamily::Proportional)
            .unwrap()
            .insert(0, arial.into());
    }
    fonts
}

pub(crate) fn writing_font(family: Family, size: f32, bold: bool, italic: bool) -> FontId {
    FontId::new(
        size,
        FontFamily::Name(family.font_names(bold, italic)[0].into()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::DocumentStyle;

    #[test]
    fn system_fonts_supply_regular_bold_and_italic_to_all_document_styles() {
        let fonts = system_fonts();
        for style in DocumentStyle::ALL {
            let profile = crate::document_style::Style::for_document(Some(style));
            for family in [profile.body, profile.headings[0].family]
                .into_iter()
                .chain(profile.metadata)
            {
                for (bold, italic) in [(false, false), (true, false), (false, true), (true, true)] {
                    let [preferred, ..] = family.font_names(bold, italic);
                    assert_eq!(
                        fonts.families[&FontFamily::Name(preferred.into())][0],
                        preferred
                    );
                }
            }
        }
    }
}
