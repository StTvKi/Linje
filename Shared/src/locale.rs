//! Process-local display preferences. Each app loads its own settings file.
//! Publishing workers use the same selection as the window.
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    #[default]
    English,
    Bokmal,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum DateFormat {
    #[default]
    Automatic,
    Norwegian = 1,
    American = 2,
    Iso = 3,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Locale {
    pub language: Language,
    pub dates: DateFormat,
}

static DISPLAY: AtomicU8 = AtomicU8::new(0);
impl Language {
    pub(crate) fn current() -> Self {
        if bokmal() {
            Self::Bokmal
        } else {
            Self::English
        }
    }
}

pub fn bokmal() -> bool {
    DISPLAY.load(Ordering::Relaxed) & 1 != 0
}

pub fn pick<'a>(english: &'a str, norwegian: &'a str) -> &'a str {
    if bokmal() { norwegian } else { english }
}

// The calculation and table engines return stable diagnostics without a UI dependency.
pub fn table_message(message: &'static str) -> &'static str {
    if !bokmal() {
        return message;
    }
    match message {
        "Cell is missing or was deleted." => "Cellen mangler eller er slettet.",
        "A number is required." => "Du må oppgi et tall.",
        "Check the number format, size or decimal places." => {
            "Sjekk tallformat, størrelse eller desimaler."
        }
        "Ambiguous number. Use spaces for thousands." => {
            "Tvetydig tall. Bruk mellomrom som tusenskilletegn."
        }
        "A required value is missing or the range is empty." => {
            "Det mangler en verdi, eller området er tomt."
        }
        "Cannot divide by zero." => "Kan ikke dele på null.",
        "Circular cell reference." => "Sirkulær cellereferanse.",
        "Calculation exceeds the safety limit." => "Beregningen overskrider sikkerhetsgrensen.",
        "Incompatible currencies or units." => "Uforenlige valutaer eller enheter.",
        "Check the formula, function and arguments." => {
            "Sjekk formelen, funksjonen og argumentene."
        }
        "This table has unsupported structure. Edit it in Markdown to keep all content." => {
            "Tabellstrukturen støttes ikke. Rediger i Markdown for å beholde alt innhold."
        }
        "This table exceeds the 20,000-cell limit. Edit it in Markdown." => {
            "Tabellen overskrider grensen på 20 000 celler. Rediger i Markdown."
        }
        "Paste would exceed the 20,000-cell limit." => {
            "Innliming vil overskride grensen på 20 000 celler."
        }
        "Paste is too large." => "For mye data til å lime inn.",
        "Check the quoted cells in the pasted data." => {
            "Sjekk celler med anførselstegn i dataene du limte inn."
        }
        _ => message,
    }
}

impl Locale {
    pub fn format(self) -> DateFormat {
        match self.dates {
            DateFormat::Automatic if self.language == Language::Bokmal => DateFormat::Norwegian,
            DateFormat::Automatic => DateFormat::American,
            other => other,
        }
    }
    pub fn install(self) {
        DISPLAY.store(
            (self.format() as u8) << 1 | (self.language == Language::Bokmal) as u8,
            Ordering::Relaxed,
        );
    }

    pub fn options(
        &mut self,
        ui: &mut eframe::egui::Ui,
        dates: bool,
        additional_language: impl FnOnce(&mut eframe::egui::Ui),
    ) {
        use eframe::egui;
        crate::preferences::section(
            ui,
            if dates {
                pick("Language and dates", "Språk og datoer")
            } else {
                pick("Language", "Språk")
            },
        );
        egui::Grid::new("locale")
            .spacing(egui::vec2(16., 6.))
            .show(ui, |ui| {
                ui.label(pick("Display language", "Visningsspråk"));
                let name = |lang| match lang {
                    Language::English => "English",
                    Language::Bokmal => "Norsk bokmål",
                };
                egui::ComboBox::from_id_salt("language")
                    .width(172.)
                    .selected_text(name(self.language))
                    .show_ui(ui, |ui| {
                        for lang in [Language::Bokmal, Language::English] {
                            ui.selectable_value(&mut self.language, lang, name(lang));
                        }
                    });
                ui.end_row();
                additional_language(ui);
                if !dates {
                    return;
                }
                ui.label(pick("Date format", "Datoformat"));
                let label = |mode| match mode {
                    DateFormat::Automatic => pick("Follow language", "Følg språk"),
                    DateFormat::Norwegian => pick("Norwegian", "Norsk"),
                    DateFormat::American => pick("American", "Amerikansk"),
                    DateFormat::Iso => "ISO 8601",
                };
                egui::ComboBox::from_id_salt("date-format")
                    .width(172.)
                    .selected_text(label(self.dates))
                    .show_ui(ui, |ui| {
                        for mode in [
                            DateFormat::Automatic,
                            DateFormat::Norwegian,
                            DateFormat::American,
                            DateFormat::Iso,
                        ] {
                            ui.selectable_value(&mut self.dates, mode, label(mode));
                        }
                    });
                ui.end_row();
                ui.label(pick("Example", "Eksempel"));
                ui.label(self.format().display("2026-12-18"));
                ui.end_row();
            });
    }
}

pub fn dates() -> DateFormat {
    match DISPLAY.load(Ordering::Relaxed) >> 1 {
        1 => DateFormat::Norwegian,
        3 => DateFormat::Iso,
        _ => DateFormat::American,
    }
}

impl DateFormat {
    pub fn hint(self) -> &'static str {
        match self {
            Self::Norwegian => pick("DD.MM.YYYY", "DD.MM.ÅÅÅÅ"),
            Self::American => pick("MM/DD/YYYY", "MM/DD/ÅÅÅÅ"),
            _ => pick("YYYY-MM-DD", "ÅÅÅÅ-MM-DD"),
        }
    }

    // Callers supply a validated, sortable ISO date, never a date from the UI.
    pub fn display(self, iso: &str) -> String {
        if iso.len() != 10 || !iso.is_ascii() {
            return iso.to_owned();
        }
        match self {
            Self::Norwegian => format!("{}.{}.{}", &iso[8..], &iso[5..7], &iso[..4]),
            Self::American => format!("{}/{}/{}", &iso[5..7], &iso[8..], &iso[..4]),
            _ => iso.to_owned(),
        }
    }

    pub fn filename(self, iso: &str) -> String {
        self.display(iso).replace('/', "-")
    }
}

#[macro_export]
macro_rules! tr_format {
    ($en:literal, $nb:literal $($args:tt)*) => {
        if $crate::locale::bokmal() {
            format!($nb $($args)*)
        } else {
            format!($en $($args)*)
        }
    };
}
pub use crate::tr_format;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn date_override_survives_language_selection() {
        let mut locale = Locale::default();
        assert_eq!(locale.format().display("2026-12-18"), "12/18/2026");
        assert_eq!(locale.format().filename("2026-12-18"), "12-18-2026");
        locale.language = Language::Bokmal;
        assert_eq!(locale.format().display("2026-12-18"), "18.12.2026");
        locale.dates = DateFormat::Iso;
        locale.language = Language::English;
        assert_eq!(locale.format().display("2026-12-18"), "2026-12-18");
    }
}
