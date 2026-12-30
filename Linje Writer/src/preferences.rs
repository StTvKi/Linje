use crate::dialog;
use crate::locale::pick as tr;
pub use ark_desktop::preferences::*;
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub locale: crate::locale::Locale,
    #[serde(flatten, with = "ark_desktop::preferences::theme")]
    pub theme: ark_desktop::chrome::Theme,
    pub editor_size: u8,
    pub auto_save: bool,
    pub open_in_tabs: bool,
    pub open_pdf: bool,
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
            theme: Default::default(),
            editor_size: 14,
            auto_save: true,
            open_in_tabs: false,
            open_pdf: false,
            suggested_name: SuggestedName::default(),
            default_folder: None,
            line_numbers: false,
            scroll_sync_paused: false,
            outline: false,
            proofing_language: ProofingLanguage::default(),
        }
    }
}

impl Preferences {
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
        document_settings(
            ctx,
            tr("Linje Writer Settings", "Innstillinger for Linje Writer"),
            save_error,
            |ui| {
                appearance(ui, &mut self.theme);
                document_editor(ui, &mut self.editor_size, &mut self.line_numbers);
                let choose = document_files(
                    ui,
                    &mut self.auto_save,
                    Some(&mut self.open_in_tabs),
                    &mut self.suggested_name,
                    &mut self.default_folder,
                    "md",
                );
                ui.checkbox(
                    &mut self.open_pdf,
                    tr(
                        "Open PDF automatically after export",
                        "Åpne PDF automatisk etter eksport",
                    ),
                );
                self.languages(ui);
                sharing(ui, live, ark_desktop::native::Product::Linje, path);
                choose
            },
        )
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
        let name = |s| FirstHeading.filename(s, "", "md");
        assert_eq!(name(" ../Årsmøte: på / Øya?  *  "), "Årsmøte på Øya.md");
        assert_eq!(name("Min fil.MD"), "Min fil.md");
        assert_eq!(name("NUL.foo"), "_NUL.foo.md");
        assert_eq!(name("lPt1"), "_lPt1.md");
        assert_eq!(name(".. / <>:*"), Untitled.label("md"));
        assert_eq!(name(""), Untitled.label("md"));
        assert_eq!(Untitled.filename("Tittel", "", "md"), Untitled.label("md"));
        assert_eq!(
            DateAndHeading.filename("Referat", "25.12.2026", "md"),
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
            theme: crate::chrome::Theme::Dark,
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
    fn theme_overrides_legacy_flags_and_survives_reopening() {
        use crate::chrome::Theme;
        let dir = std::env::temp_dir().join(format!("Linje tema ø {}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Settings.json");
        fs::write(
            &path,
            r#"{"system_theme":true,"dark":true,"editor_size":19,"future":42}"#,
        )
        .unwrap();
        let mut prefs = load::<Preferences>(&dir).unwrap();
        assert_eq!(prefs.theme, Theme::System);
        for theme in Theme::ALL.into_iter().rev() {
            prefs.theme = theme;
            save(&path, &prefs).unwrap();
            let restored = load::<Preferences>(&dir).unwrap();
            assert_eq!(restored, prefs);
            assert_eq!(restored.editor_size, 19);
            let raw: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            assert_eq!(raw["future"], 42);
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn auto_save_defaults_on_and_survives_reopening_settings() {
        let mut p: Preferences = serde_json::from_str(r#"{"line_numbers":true}"#).unwrap();
        assert!(p.auto_save && p.line_numbers);
        assert_eq!(p.suggested_name, SuggestedName::Untitled);
        assert!(p.default_folder.is_none());
        p.suggested_name = SuggestedName::DateAndHeading;
        p.default_folder = Some("Møter og øvelser".into());
        assert!(p.theme == crate::chrome::Theme::Light && p.editor_size == 14);
        p.theme = crate::chrome::Theme::System;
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
                ("linje-settings", super::dialog::Size::Large.points()),
                ("about-ark", super::dialog::Size::Small.points()),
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
    assert!(prefs.theme == crate::chrome::Theme::Dark && !prefs.auto_save);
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
