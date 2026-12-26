//! Export dialogs store only a choice. Read the printer profile once when
//! starting a job, never when opening a project or recovering a form.
use super::*;
use eframe::egui;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Format {
    #[default]
    Standard,
    PdfA2b,
    PdfX4,
}

impl Format {
    pub fn for_action(action: crate::native::Action) -> Self {
        match action {
            crate::native::Action::ExportArchive => Self::PdfA2b,
            crate::native::Action::ExportPress => Self::PdfX4,
            _ => Self::Standard,
        }
    }
    pub fn resolve(self) -> io::Result<Option<Profile>> {
        Ok(match self {
            Self::Standard => Some(Profile::Standard),
            Self::PdfA2b => Some(Profile::PdfA2b),
            Self::PdfX4 => Press::choose()?.map(Profile::PdfX4),
        })
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| self.choices(ui));
    }
    pub fn choices(&mut self, ui: &mut egui::Ui) {
        ui.selectable_value(self, Self::Standard, "PDF");
        ui.selectable_value(self, Self::PdfA2b, "PDF/A-2b")
            .on_hover_text(tr(
                "Export for long-term archiving",
                "Eksporter for langtidsarkivering",
            ));
        ui.selectable_value(self, Self::PdfX4, "PDF/X-4")
            .on_hover_text(tr(
                "Print copy without interactive links or bleed. Choose the printer’s CMYK profile when exporting.",
                "Trykkopi uten aktive lenker eller utfall. Velg trykkeriets CMYK-profil ved eksport.",
            ));
    }
}
