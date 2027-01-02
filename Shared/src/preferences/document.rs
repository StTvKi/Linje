use super::*;
use crate::dialog;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuggestedName {
    #[default]
    Untitled,
    FirstHeading,
    DateAndHeading,
}

impl SuggestedName {
    pub const ALL: [Self; 3] = [Self::Untitled, Self::FirstHeading, Self::DateAndHeading];

    pub fn label(self, extension: &str) -> String {
        match self {
            Self::Untitled => format!("{}.{extension}", tr("Untitled", "Uten navn")),
            Self::FirstHeading => tr("First heading", "Første overskrift").into(),
            Self::DateAndHeading => {
                tr("Date and first heading", "Dato og første overskrift").into()
            }
        }
    }

    pub fn filename(self, heading: &str, date: &str, extension: &str) -> String {
        let fallback = Self::Untitled.label(extension);
        if self == Self::Untitled {
            return fallback;
        }
        // A heading is document content, never a path. Leave room for the suffix,
        // a date and the filesystem's encoding of non-ASCII characters.
        let mut name = String::new();
        let mut space = false;
        for c in heading.chars() {
            if c.is_whitespace() || c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                space = !name.is_empty();
                continue;
            }
            if name.is_empty() && c == '.' {
                continue;
            }
            if name.len() + usize::from(space) + c.len_utf8() > 200 {
                break;
            }
            if space {
                name.push(' ');
                space = false;
            }
            name.push(c);
        }
        let mut stem = name.trim_end_matches([' ', '.']);
        if stem
            .to_ascii_lowercase()
            .ends_with(&format!(".{extension}"))
        {
            stem = stem[..stem.len() - extension.len() - 1].trim_end_matches([' ', '.']);
        }
        if stem.is_empty() {
            return fallback;
        }
        if self == Self::DateAndHeading {
            return format!("{date} {stem}.{extension}");
        }
        // Windows device names remain reserved even with an extension.
        let first = stem
            .split('.')
            .next()
            .unwrap_or_default()
            .trim_end()
            .to_ascii_uppercase();
        let device = matches!(
            first.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        ) || first
            .strip_prefix("COM")
            .or_else(|| first.strip_prefix("LPT"))
            .is_some_and(|n| {
                matches!(
                    n,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            });
        if device {
            format!("_{stem}.{extension}")
        } else {
            format!("{stem}.{extension}")
        }
    }
}

#[derive(Default)]
pub struct SettingsAction {
    pub close: bool,
    pub retry: bool,
    pub choose_folder: bool,
}

pub fn document_editor(ui: &mut egui::Ui, size: &mut u8, line_numbers: &mut bool) {
    section(ui, tr("Editor", "Redigering"));
    ui.horizontal_wrapped(|ui| {
        editor_text_size(ui, size);
        ui.add_space(12.);
        ui.checkbox(line_numbers, tr("Show line numbers", "Vis linjenumre"));
    });
}

pub fn document_files(
    ui: &mut egui::Ui,
    auto_save: &mut bool,
    tabs: Option<&mut bool>,
    suggested_name: &mut SuggestedName,
    default_folder: &mut Option<PathBuf>,
    extension: &str,
) -> bool {
    section(ui, tr("Files", "Filer"));
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 18.;
        if let Some(open) = tabs {
            ui.checkbox(
                open,
                tr("Open documents in tabs", "Åpne dokumenter i faner"),
            )
            .on_hover_text(tr(
                "When off, new documents open in separate windows. Existing tabs stay open.",
                "Når valget er av, åpnes nye dokumenter i egne vinduer. Åpne faner beholdes.",
            ));
        }
        ui.checkbox(auto_save, tr("Auto Save", "Autolagring"))
            .on_hover_text(auto_save_hint());
    });
    let mut choose = false;
    egui::Grid::new("save-defaults")
        .spacing(egui::vec2(16., 6.))
        .show(ui, |ui| {
            let label = ui.label(tr("Suggested filename", "Foreslått filnavn"));
            egui::ComboBox::from_id_salt("suggested-name")
                .width(200.)
                .selected_text(suggested_name.label(extension))
                .show_ui(ui, |ui| {
                    for choice in SuggestedName::ALL {
                        ui.selectable_value(suggested_name, choice, choice.label(extension));
                    }
                })
                .response
                .labelled_by(label.id);
            ui.end_row();
            ui.label(tr("Default folder", "Standardmappe"));
            ui.horizontal(|ui| {
                if let Some(folder) = default_folder.as_ref() {
                    let short = folder
                        .file_name()
                        .unwrap_or(folder.as_os_str())
                        .to_string_lossy();
                    ui.add_sized([132., 22.], egui::Label::new(short).truncate())
                        .on_hover_text(folder.display().to_string());
                } else {
                    ui.label(tr("System default", "Systemstandard"));
                }
                choose = ui.button(tr("Choose…", "Velg…")).clicked();
                if default_folder.is_some() && ui.button(tr("Reset", "Tilbakestill")).clicked() {
                    *default_folder = None;
                }
            });
            ui.end_row();
        });
    dialog::status(
        ui,
        tr(
            "You can change both suggestions when saving a new document.",
            "Du kan endre både navn og mappe når du lagrer et nytt dokument.",
        ),
    );
    choose
}

pub fn sharing(
    ui: &mut egui::Ui,
    live: &mut crate::mcp::live::Live,
    product: crate::native::Product,
    path: Option<&Path>,
) {
    section(ui, tr("Sharing", "Deling"));
    live.settings(ui, product, path);
    if path.is_none() {
        dialog::status(
            ui,
            tr(
                "Save first. MCP needs the file path to find this document.",
                "Lagre først. MCP trenger filstien for å finne dokumentet.",
            ),
        );
    }
    dialog::status(
        ui,
        tr(
            "Turn on sharing, close Settings and ask your MCP client to review the text or selection. This includes unsaved edits.",
            "Slå på deling, lukk innstillingene og be MCP-klienten se gjennom teksten eller markeringen. Ulagrede endringer er med.",
        ),
    );
}

pub fn document_settings(
    ctx: &egui::Context,
    title: &str,
    save_error: Option<&str>,
    body: impl FnOnce(&mut egui::Ui) -> bool,
) -> SettingsAction {
    settings_dialog(
        ctx,
        ("linje-settings", title),
        dialog::Size::Large,
        save_error,
        body,
    )
}

pub fn settings_dialog(
    ctx: &egui::Context,
    window: (&'static str, &str),
    size: dialog::Size,
    save_error: Option<&str>,
    body: impl FnOnce(&mut egui::Ui) -> bool,
) -> SettingsAction {
    let mut action = SettingsAction::default();
    let modal = dialog::show(
        ctx,
        window,
        size,
        |_| {},
        "settings",
        |ui| {
            dialog::body_frame().show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.;
                action.choose_folder = body(ui);
            });
        },
        |ui, ()| {
            let done = ui.add(chrome::primary(tr("Done", "Ferdig"))).clicked();
            let retry = save_error.is_some() && ui.button(tr("Retry", "Prøv igjen")).clicked();
            dialog::footer_status(ui, save_error.unwrap_or_default(), save_error.is_some());
            (done, retry)
        },
    );
    action.close = modal.inner.0 || modal.should_close();
    action.retry = modal.inner.1;
    action
}
