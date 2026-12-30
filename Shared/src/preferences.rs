use crate::locale::{pick as tr, tr_format};
use std::{fs, io, path::Path};

use eframe::egui;
use serde::{Deserialize, Serialize};

use crate::chrome;
mod document;
pub use document::*;
mod storage;
pub use storage::Snapshot;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProofingLanguage {
    #[default]
    Automatic,
    Norwegian,
    English,
}

impl ProofingLanguage {
    pub fn label(self) -> &'static str {
        match self {
            Self::Automatic => tr("System Default", "Systemstandard"),
            Self::Norwegian => "Norsk bokmål",
            Self::English => "English",
        }
    }

    pub fn identifier(self) -> Option<&'static str> {
        match self {
            Self::Automatic => None,
            Self::Norwegian => Some("nb"),
            Self::English => Some("en"),
        }
    }
}

pub fn language_picker(
    ui: &mut egui::Ui,
    language: &mut Option<ProofingLanguage>,
    default: Option<ProofingLanguage>,
) -> egui::Response {
    let effective = language.or(default).unwrap_or_default();
    egui::ComboBox::from_id_salt("proofing-language")
        .selected_text(effective.label())
        .width(if default.is_none() { 172. } else { 110. })
        .show_ui(ui, |ui| {
            if let Some(default) = default {
                ui.selectable_value(
                    language,
                    None,
                    tr_format!("Use Default ({})", "Bruk standard ({})", default.label()),
                );
                ui.separator();
            }
            for choice in [
                ProofingLanguage::Automatic,
                ProofingLanguage::Norwegian,
                ProofingLanguage::English,
            ] {
                ui.selectable_value(language, Some(choice), choice.label());
            }
        })
        .response
}

pub fn load<T: serde::de::DeserializeOwned + Default>(directory: &Path) -> io::Result<T> {
    match fs::read(directory.join("Settings.json")) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(T::default()),
        Err(error) => Err(error),
    }
}

pub fn auto_save_hint() -> &'static str {
    tr(
        "Automatically update the file after your first save. Recovery works independently of this setting.",
        "Oppdater filen automatisk etter første lagring. Gjenoppretting er uavhengig av denne innstillingen.",
    )
}

pub fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(6.);
    ui.separator();
    ui.add_space(6.);
    chrome::section(ui, title);
}

// Read the two legacy flags, but merge future appearance changes as one setting.
// Keep unknown keys in Settings.json under Snapshot's normal merge rules.
pub mod theme {
    use crate::chrome::Theme;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct Stored {
        theme: Option<Theme>,
        dark: bool,
        system_theme: bool,
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Theme, D::Error> {
        let saved = Stored::deserialize(d)?;
        Ok(saved.theme.unwrap_or_else(|| {
            if saved.system_theme {
                Theme::System
            } else {
                Theme::from(saved.dark)
            }
        }))
    }

    pub fn serialize<S: Serializer>(theme: &Theme, s: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Stored {
            theme: Theme,
        }
        Stored { theme: *theme }.serialize(s)
    }
}

pub fn appearance(ui: &mut egui::Ui, theme: &mut chrome::Theme) {
    use chrome::Theme;
    chrome::section(ui, tr("Appearance", "Utseende"));
    ui.horizontal_wrapped(|ui| {
        for choice in Theme::ALL {
            let label = match choice {
                Theme::System => "System",
                Theme::Light => tr("Light", "Lys"),
                Theme::Dark => tr("Dark", "Mørk"),
                Theme::HighContrast => tr("High contrast", "Høy kontrast"),
                Theme::Midnight => tr("Midnight", "Midnatt"),
                Theme::Office => tr("Office", "Kontor"),
            };
            if chrome::control(ui, *theme == choice, label).clicked() {
                *theme = choice;
            }
        }
    });
}

pub fn editor_text_size(ui: &mut egui::Ui, size: &mut u8) {
    ui.horizontal(|ui| {
        let label = ui.label(tr("Text size", "Tekststørrelse"));
        chrome::slider(ui, egui::Slider::new(size, 11..=22).suffix(" pt")).labelled_by(label.id);
    });
}

pub fn editor_options(
    ui: &mut egui::Ui,
    size: &mut u8,
    auto_save: &mut bool,
    line_numbers: &mut bool,
    word_count: Option<&mut bool>,
) {
    section(ui, tr("Editor", "Redigering"));
    editor_text_size(ui, size);
    ui.checkbox(auto_save, tr("Auto Save", "Autolagring"))
        .on_hover_text(auto_save_hint());
    if let Some(count) = word_count {
        ui.checkbox(count, tr("Show word count", "Vis antall ord"));
    }
    ui.checkbox(line_numbers, tr("Show line numbers", "Vis linjenumre"));
}

pub fn language_and_sharing(
    ui: &mut egui::Ui,
    locale: &mut crate::locale::Locale,
    live: &mut crate::mcp::live::Live,
    product: crate::native::Product,
    path: Option<&Path>,
) {
    locale.options(ui, product != crate::native::Product::Folio, |_| {});
    section(ui, tr("Sharing", "Deling"));
    live.settings(ui, product, path);
}
