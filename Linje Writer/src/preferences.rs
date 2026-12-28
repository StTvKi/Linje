use crate::locale::pick as tr;
use crate::{chrome, dialog};
pub use ark_desktop::preferences::*;
use eframe::egui;
use serde::{Deserialize, Serialize};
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
    fn label(self) -> &'static str {
        match self {
            Self::Untitled => tr("Untitled.md", "Uten navn.md"),
            Self::FirstHeading => tr("First heading", "Første overskrift"),
            Self::DateAndHeading => tr("Date and first heading", "Dato og første overskrift"),
        }
    }

    pub fn filename(self, heading: &str, date: &str) -> String {
        let fallback = Self::Untitled.label();
        if self == Self::Untitled {
            return fallback.into();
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
        if stem.to_ascii_lowercase().ends_with(".md") {
            stem = stem[..stem.len() - 3].trim_end_matches([' ', '.']);
        }
        if stem.is_empty() {
            return fallback.into();
        }
        if self == Self::DateAndHeading {
            return format!("{date} {stem}.md");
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
            format!("_{stem}.md")
        } else {
            format!("{stem}.md")
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub locale: crate::locale::Locale,
    pub dark: bool,
    pub system_theme: bool,
    pub editor_size: u8,
    pub auto_save: bool,
    pub open_in_tabs: bool,
    pub suggested_name: SuggestedName,
    pub default_folder: Option<PathBuf>,
    pub line_numbers: bool,
    pub scroll_sync_paused: bool,
    pub outline: bool,
    pub proofing_language: ProofingLanguage,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            locale: Default::default(),
            dark: false,
            system_theme: false,
            editor_size: 14,
            auto_save: true,
            open_in_tabs: false,
            suggested_name: SuggestedName::default(),
            default_folder: None,
            line_numbers: false,
            scroll_sync_paused: false,
            outline: false,
            proofing_language: ProofingLanguage::default(),
        }
    }
}

#[derive(Default)]
pub struct SettingsAction {
    pub close: bool,
    pub retry: bool,
    pub choose_folder: bool,
}

impl Preferences {
    fn editor(&mut self, ui: &mut egui::Ui) {
        section(ui, tr("Editor", "Redigering"));
        ui.horizontal_wrapped(|ui| {
            editor_text_size(ui, &mut self.editor_size);
            ui.add_space(12.);
            ui.checkbox(
                &mut self.line_numbers,
                tr("Show line numbers", "Vis linjenumre"),
            );
        });
    }

    fn files(&mut self, ui: &mut egui::Ui) -> bool {
        section(ui, tr("Files and tabs", "Filer og faner"));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 18.;
            ui.checkbox(
                &mut self.open_in_tabs,
                tr("Open documents in tabs", "Åpne dokumenter i faner"),
            )
            .on_hover_text(tr(
                "When off, new documents open in separate windows. Existing tabs stay open.",
                "Når valget er av, åpnes nye dokumenter i egne vinduer. Åpne faner beholdes.",
            ));
            ui.checkbox(&mut self.auto_save, tr("Auto Save", "Autolagring"))
                .on_hover_text(auto_save_hint());
        });
        let mut choose = false;
        egui::Grid::new("save-defaults")
            .spacing(egui::vec2(16., 6.))
            .show(ui, |ui| {
                let label = ui.label(tr("Suggested filename", "Foreslått filnavn"));
                egui::ComboBox::from_id_salt("suggested-name")
                    .width(200.)
                    .selected_text(self.suggested_name.label())
                    .show_ui(ui, |ui| {
                        for choice in [
                            SuggestedName::Untitled,
                            SuggestedName::FirstHeading,
                            SuggestedName::DateAndHeading,
                        ] {
                            ui.selectable_value(&mut self.suggested_name, choice, choice.label());
                        }
                    })
                    .response
                    .labelled_by(label.id);
                ui.end_row();
                ui.label(tr("Default folder", "Standardmappe"));
                ui.horizontal(|ui| {
                    if let Some(folder) = &self.default_folder {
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
                    if self.default_folder.is_some()
                        && ui.button(tr("Reset", "Tilbakestill")).clicked()
                    {
                        self.default_folder = None;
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

    fn languages(&mut self, ui: &mut egui::Ui) {
        self.locale.options(ui, true, |ui| {
            let label = ui.label(tr("Document language", "Dokumentspråk"));
            let mut language = Some(self.proofing_language);
            language_picker(ui, &mut language, None)
                .labelled_by(label.id)
                .on_hover_text(tr(
                    "System Default uses system spelling settings and the display language for callout titles.",
                    "Systemstandard bruker systemets stavekontroll og visningsspråket for merknadstitler.",
                ));
            self.proofing_language = language.unwrap_or_default();
            ui.end_row();
        });
        dialog::status(
            ui,
            tr(
                "Document language controls spelling and callout titles. For a single document, use Layout & Export → Advanced Settings.",
                "Dokumentspråket styrer stavekontroll og merknadstitler. Velg språk for ett dokument under Oppsett og eksport → Avanserte innstillinger.",
            ),
        );
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        save_error: Option<&str>,
        live: &mut ark_desktop::mcp::live::Live,
        path: Option<&std::path::Path>,
    ) -> SettingsAction {
        let mut action = SettingsAction::default();
        let modal = dialog::show(
            ctx,
            (
                "linje-settings",
                tr("Linje Writer Settings", "Innstillinger for Linje Writer"),
            ),
            [SETTINGS_SIZE[0], SETTINGS_SIZE[1] + 56.],
            |_| {},
            "settings",
            |ui| {
                dialog::body_frame().show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.;
                    appearance(ui, &mut self.dark, &mut self.system_theme);
                    self.editor(ui);
                    action.choose_folder = self.files(ui);
                    self.languages(ui);
                    section(ui, tr("Sharing", "Deling"));
                    live.settings(ui, ark_desktop::native::Product::Linje, path);
                    if path.is_none() {
                        dialog::status(ui, tr(
                            "Save first. MCP needs the file path to find this document.",
                            "Lagre først. MCP trenger filstien for å finne dokumentet.",
                        ));
                    }
                    dialog::status(ui, tr(
                        "Turn on sharing, close Settings and ask your MCP client to review the text or selection. This includes unsaved edits.",
                        "Slå på deling, lukk innstillingene og be MCP-klienten se gjennom teksten eller markeringen. Ulagrede endringer er med.",
                    ));
                    if let Some(error) = save_error {
                        ui.colored_label(ui.visuals().error_fg_color, error);
                    }
                });
            },
            |ui, ()| {
                let done = ui.add(chrome::primary(tr("Done", "Ferdig"))).clicked();
                let retry = save_error.is_some() && ui.button(tr("Retry", "Prøv igjen")).clicked();
                (done, retry)
            },
        );
        action.close = modal.inner.0 || modal.should_close();
        action.retry = modal.inner.1;
        action
    }
}

// Copy missing settings and templates without replacing newer application data.
// Recovery drafts are moved separately, while both recovery slots are locked.
pub fn import_existing(base: &std::path::Path) -> std::io::Result<()> {
    use std::{fs, io, path::Path};
    let Some(previous) = base.parent() else {
        return Ok(());
    };
    let imported = base.join(".imported");
    if imported.try_exists()? {
        return Ok(());
    }
    let copy = |source: &Path, target: &Path| -> io::Result<()> {
        if target.try_exists()? || !source.try_exists()? {
            return Ok(());
        }
        let (text, _) = crate::file_io::read(source)?;
        if let Some(dir) = target.parent() {
            fs::create_dir_all(dir)?;
        }
        match crate::file_io::write_checked(target, text.as_bytes(), None) {
            Err(error) if error.kind() != io::ErrorKind::AlreadyExists => Err(error),
            _ => Ok(()),
        }
    };
    copy(&previous.join("Settings.json"), &base.join("Settings.json"))?;
    for file in crate::templates::custom(previous)? {
        if let Some(name) = file.file_name() {
            copy(&file, &base.join("Templates").join(name))?;
        }
    }
    fs::create_dir_all(base)?;
    crate::file_io::write_atomic(&imported, b"")
}

#[cfg(test)]
fn save(path: &std::path::Path, prefs: &Preferences) -> std::io::Result<()> {
    Snapshot::new(&load::<Preferences>(path.parent().unwrap())?).save(path, prefs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn filename_suggestions_are_single_portable_markdown_names() {
        use SuggestedName::*;
        let name = |s| FirstHeading.filename(s, "");
        assert_eq!(name(" ../Årsmøte: på / Øya?  *  "), "Årsmøte på Øya.md");
        assert_eq!(name("Min fil.MD"), "Min fil.md");
        assert_eq!(name("NUL.foo"), "_NUL.foo.md");
        assert_eq!(name("lPt1"), "_lPt1.md");
        assert_eq!(name(".. / <>:*"), Untitled.label());
        assert_eq!(name(""), Untitled.label());
        assert_eq!(Untitled.filename("Tittel", ""), Untitled.label());
        assert_eq!(
            DateAndHeading.filename("Referat", "25.12.2026"),
            "25.12.2026 Referat.md"
        );
        let long = name(&"Ø🌻".repeat(100));
        assert!(long.len() <= 203 && long.ends_with(".md"));
    }

    #[test]
    fn settings_are_scoped_to_the_requested_directory() {
        let root = std::env::temp_dir().join(format!("ark-prefs-{}", std::process::id()));
        let ark = root.join("Ark");
        let prefs = Preferences {
            dark: true,
            ..Default::default()
        };
        save(&ark.join("Settings.json"), &prefs).unwrap();
        let linje = ark.join("Linje");
        assert_eq!(load::<Preferences>(&linje).unwrap(), Preferences::default());
        save(&linje.join("Settings.json"), &prefs).unwrap();
        assert_eq!(load::<Preferences>(&linje).unwrap(), prefs);
        assert_eq!(
            load::<Preferences>(&ark.join("Tall")).unwrap(),
            Preferences::default()
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn auto_save_defaults_on_and_survives_reopening_settings() {
        let mut p: Preferences = serde_json::from_str(r#"{"line_numbers":true}"#).unwrap();
        assert!(p.auto_save && p.line_numbers);
        assert_eq!(p.suggested_name, SuggestedName::Untitled);
        assert!(p.default_folder.is_none());
        p.suggested_name = SuggestedName::DateAndHeading;
        p.default_folder = Some("Møter og øvelser".into());
        assert!(!p.system_theme && p.editor_size == 14);
        p.system_theme = true;
        p.editor_size = 21;
        p.auto_save = false;
        assert_eq!(
            p,
            serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap()
        );
    }
}
#[cfg(test)]
mod windows {
    use eframe::egui::{self, Pos2, RawInput, Rect, Vec2, vec2};
    #[test]
    fn settings_and_about_start_larger_and_fit_the_smallest_window() {
        for screen_size in [vec2(1100.0, 750.0), vec2(690.0, 460.0)] {
            let screen = Rect::from_min_size(Pos2::ZERO, screen_size);
            let mut settings = crate::preferences::Preferences::default();
            let mut about = crate::about::About::new(
                crate::PRODUCT,
                env!("CARGO_PKG_VERSION"),
                env!("CARGO_PKG_DESCRIPTION"),
            );
            for (id, min_size) in [
                ("linje-settings", super::SETTINGS_SIZE.into()),
                ("about-ark", vec2(720.0, 520.0)),
            ] {
                let ctx = egui::Context::default();
                crate::chrome::install(&ctx, false);
                crate::fonts::install_fonts(&ctx);
                for _ in 0..2 {
                    let _ = ark_desktop::desktop::test_frame(
                        &ctx,
                        RawInput {
                            screen_rect: Some(screen),
                            ..Default::default()
                        },
                        |root| {
                            let ctx = &root.ctx().clone();
                            if id == "linje-settings" {
                                settings.show(ctx, None, &mut Default::default(), None);
                            } else {
                                about.show(ctx);
                            }
                        },
                    );
                }
                let rect = ctx
                    .memory(|memory| memory.area_rect(egui::Id::unique(id)))
                    .unwrap();
                assert!(screen.contains_rect(rect), "{id}: {rect:?}");
                let minimum = min_size.min(screen_size - Vec2::splat(32.0));
                assert!(
                    rect.width() >= minimum.x && rect.height() >= minimum.y,
                    "{id}: {rect:?}"
                );
            }
        }
    }
}

#[test]
fn import_is_non_destructive_and_claims_only_inactive_drafts() {
    use crate::document::{Document, Recovery};
    use std::fs;
    let root = std::env::temp_dir().join(format!("Linje Writer import {}", std::process::id()));
    let base = root.join("Linje");
    let old = Recovery::for_window(&root.join("Recovery")).unwrap();
    let mut document = Document::default();
    document.text.push_str("Old draft");
    old.checkpoint(&document).unwrap();
    fs::write(
        root.join("Settings.json"),
        r#"{"auto_save":false,"dark":true,"show_example_at_startup":true}"#,
    )
    .unwrap();
    fs::create_dir_all(root.join("Templates")).unwrap();
    fs::write(root.join("Templates/Øvelse.md"), "# Øvelse").unwrap();
    import_existing(&base).unwrap();
    let prefs = load::<Preferences>(&base).unwrap();
    assert!(prefs.dark && !prefs.auto_save);
    assert!(!serde_json::to_string(&prefs).unwrap().contains("example"));
    let template = base.join("Templates/Øvelse.md");
    assert_eq!(fs::read_to_string(&template).unwrap(), "# Øvelse");
    fs::remove_file(template.clone()).unwrap();
    save(&base.join("Settings.json"), &Preferences::default()).unwrap();
    import_existing(&base).unwrap();
    assert!(!template.exists());
    assert_eq!(load::<Preferences>(&base).unwrap(), Preferences::default());
    let slot = Recovery::for_window(&base.join("Recovery")).unwrap();
    slot.adopt(&root.join("Recovery")).unwrap();
    assert!(slot.can_start_fresh());
    drop(old);
    slot.adopt(&root.join("Recovery")).unwrap();
    assert_eq!(slot.restore().unwrap().unwrap().text, "Old draft");
    slot.clear().unwrap();
    slot.adopt(&root.join("Recovery")).unwrap();
    assert!(slot.can_start_fresh());
    drop(slot);
    fs::remove_dir_all(root).unwrap();
}
