//! Fonts used by the Linje interface and Windows page renderer.
use eframe::egui::{self, FontData, FontDefinitions, FontFamily, FontId};
#[cfg(target_os = "macos")]
use std::path::Path;
#[cfg(windows)]
use std::path::PathBuf;
use std::{fs, sync::OnceLock};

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

#[cfg(windows)]
pub fn files() -> &'static [Vec<u8>] {
    static FILES: OnceLock<Vec<Vec<u8>>> = OnceLock::new();
    FILES.get_or_init(|| {
        let (root, names) = (
            PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into()))
                .join("Fonts"),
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
                "meiryo.ttc",
                "msyh.ttc",
                "malgun.ttf",
                "YuGothR.ttc",
                "Nirmala.ttf",
                "tahoma.ttf",
            ] as &[&str],
        );
        names
            .iter()
            .filter_map(|n| fs::read(root.join(n)).ok())
            .collect()
    })
}

pub fn install_fonts(ctx: &egui::Context) {
    ctx.set_fonts(system_fonts());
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
    let files = files();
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
