use super::*;
use ark_desktop::{
    chrome::Theme,
    locale::{Language, Locale},
    preferences,
};

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Preferences {
    pub locale: Locale,
    pub word_count: bool,
    pub theme: Theme,
    pub editor_size: u8,
    pub auto_save: bool,
    pub sync_paused: bool,
    pub numbers: bool,
    pub indents: bool,
    pub paper: &'static str,
    pub landscape: bool,
    pub flow: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            locale: Locale::default(),
            word_count: true,
            theme: Theme::System,
            editor_size: 14,
            auto_save: true,
            sync_paused: false,
            numbers: true,
            indents: true,
            paper: source::Page::default().name,
            landscape: false,
            flow: false,
        }
    }
}

impl Preferences {
    pub fn load() -> Self {
        let size = native::preference("FolioEditorSize");
        let appearance = native::preference("FolioAppearance");
        Self {
            locale: Locale {
                language: if native::preference("FolioLanguage") == 1 {
                    Language::Bokmal
                } else {
                    Language::English
                },
                ..Default::default()
            },
            word_count: native::preference("FolioHideWordCount") == 0,
            theme: Theme::ALL
                .into_iter()
                .find(|theme| *theme as isize == appearance)
                .unwrap_or(Theme::System),
            editor_size: if (11..=22).contains(&size) {
                size as u8
            } else {
                14
            },
            auto_save: native::preference("FolioDisableAutoSave") == 0,
            sync_paused: native::preference("FolioPausePreviewSync") != 0,
            numbers: native::preference("FolioHideNumbers") == 0,
            indents: native::preference("FolioHideIndents") == 0,
            paper: native::preferred_paper(),
            landscape: native::preference("FolioNewLandscape") != 0,
            flow: native::preference("FolioNewFlow") != 0,
        }
    }
    pub fn new_document(self) -> Document {
        let orientation = if self.landscape {
            "landscape"
        } else {
            "portrait"
        };
        let mode = if self.flow { "flow" } else { "single" };
        // Store the design in ordinary Linje Layout source. An existing file without
        // Defaults must keep the metrics it was written for.
        let mut text = String::from("Defaults\n");
        if self.paper != source::Page::default().name || self.landscape || self.flow {
            text.push_str(&format!(
                "  paper: {}\n  orientation: {orientation}\n  mode: {mode}\n",
                self.paper
            ));
        }
        text.push_str("  margin: 25\n  body: Georgia\n  h1: 19\n  h2: 14\n  h3: 11.5\n\n");
        Document {
            saved: text.clone(),
            text,
            ..Default::default()
        }
    }
}

impl Preferences {
    pub(super) fn apply_theme(self, ctx: &Context) {
        #[cfg(target_os = "macos")]
        if objc2::MainThreadMarker::new().is_some() {
            unsafe extern "C" {
                fn FolioAppearance(theme: isize);
            }
            // AppKit panels follow the same preference as the main window.
            let native = match self.theme {
                Theme::System => 0,
                theme if theme.dark() => 2,
                _ => 1,
            };
            unsafe { FolioAppearance(native) }
        }
        self.theme.apply(ctx);
    }
    fn save(self, before: Self) {
        for (key, old, new) in [
            (
                "FolioDisableAutoSave",
                (!before.auto_save) as isize,
                (!self.auto_save) as isize,
            ),
            (
                "FolioPausePreviewSync",
                before.sync_paused as isize,
                self.sync_paused as isize,
            ),
            (
                "FolioLanguage",
                (before.locale.language == Language::Bokmal) as isize,
                (self.locale.language == Language::Bokmal) as isize,
            ),
            (
                "FolioHideWordCount",
                (!before.word_count) as isize,
                (!self.word_count) as isize,
            ),
            (
                "FolioAppearance",
                before.theme as isize,
                self.theme as isize,
            ),
            (
                "FolioEditorSize",
                before.editor_size as isize,
                self.editor_size as isize,
            ),
            (
                "FolioHideNumbers",
                (!before.numbers) as isize,
                (!self.numbers) as isize,
            ),
            (
                "FolioHideIndents",
                (!before.indents) as isize,
                (!self.indents) as isize,
            ),
            (
                "FolioNewLandscape",
                before.landscape as isize,
                self.landscape as isize,
            ),
            ("FolioNewFlow", before.flow as isize, self.flow as isize),
        ] {
            if old != new {
                native::store(key, new);
            }
        }
        if self.paper != before.paper {
            native::store_paper(self.paper);
        }
    }
}

impl Editor {
    pub(super) fn apply_preferences(&mut self, ctx: &Context, before: Preferences) {
        if before.auto_save != self.prefs.auto_save {
            self.saves.set_enabled(self.prefs.auto_save, &self.doc);
        }
        if before.theme != self.prefs.theme {
            self.prefs.apply_theme(ctx);
        }
        if before.locale != self.prefs.locale {
            self.prefs.locale.install();
            if !self.paper.issues.is_empty() {
                // Only refresh diagnostics. This is not an edit or a save checkpoint.
                self.paper.issues = self
                    .layout_editing(&self.doc.text, self.paper.pending)
                    .issues;
            }
            #[cfg(target_os = "macos")]
            if let Some(menu) = &mut self.menu {
                menu.relocalize(ctx);
            }
            self.present_type();
        }
        if before != self.prefs {
            if self.menu.is_some() {
                self.prefs.save(before);
            }
            ctx.request_repaint();
        }
    }
    pub(super) fn show_settings(&mut self, ctx: &Context) {
        use ark_desktop::{chrome, dialog};
        let before = self.prefs;
        let prefs = &mut self.prefs;
        let modal = dialog::show(
            ctx,
            (
                "folio-settings",
                tr("Linje Layout Settings", "Innstillinger for Linje Layout"),
            ),
            dialog::Size::Large,
            |_| {},
            "settings",
            |ui| {
                dialog::body_frame().show(ui, |ui| {
                    preferences::appearance(ui, &mut prefs.theme);
                    preferences::editor_options(
                        ui,
                        &mut prefs.editor_size,
                        &mut prefs.auto_save,
                        &mut prefs.numbers,
                        Some(&mut prefs.word_count),
                    );
                    ui.checkbox(
                        &mut prefs.indents,
                        tr("Show indent guides", "Vis innrykkslinjer"),
                    );
                    #[cfg(target_os = "macos")]
                    if ui
                        .button(tr("Keyboard Shortcuts…", "Tastatursnarveier…"))
                        .clicked()
                        && let Some(menu) = &self.menu
                    {
                        menu.show_shortcuts();
                    }
                    preferences::language_and_sharing(
                        ui,
                        &mut prefs.locale,
                        &mut self.live,
                        ark_desktop::native::Product::Folio,
                        self.doc.path.as_deref(),
                    );
                    preferences::section(ui, tr("New Documents", "Nye dokumenter"));
                    ui.horizontal(|ui| {
                        ui.label(tr("Paper size", "Papirstørrelse"));
                        egui::ComboBox::from_id_salt("folio-paper")
                            .selected_text(prefs.paper)
                            .show_ui(ui, |ui| {
                                for paper in source::PAPERS {
                                    ui.selectable_value(
                                        &mut prefs.paper,
                                        paper.name,
                                        format!(
                                            "{}   {}",
                                            paper.name,
                                            paper.oriented(Some(prefs.landscape)).dimensions()
                                        ),
                                    );
                                }
                            });
                    });
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut prefs.landscape, false, tr("Portrait", "Stående"));
                        ui.selectable_value(
                            &mut prefs.landscape,
                            true,
                            tr("Landscape", "Liggende"),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut prefs.flow, false, tr("Single page", "Én side"));
                        ui.selectable_value(&mut prefs.flow, true, tr("Flow", "Flyt"));
                    });
                    dialog::status(
                        ui,
                        tr(
                            "Change the paper of an open document in Defaults.",
                            "Velg Standard for å endre papirformatet i et åpent dokument.",
                        ),
                    );
                });
            },
            |ui, ()| {
                let done = ui.add(chrome::primary(tr("Done", "Ferdig"))).clicked();
                dialog::footer_status(ui, "", false);
                done
            },
        );
        self.apply_preferences(ctx, before);
        if modal.inner || modal.should_close() {
            self.settings_open = false;
        }
    }
}
