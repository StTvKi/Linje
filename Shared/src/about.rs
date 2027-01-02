use crate::locale::{pick as tr, tr_format};
use std::sync::OnceLock;

use eframe::egui;

use crate::{chrome, dialog, guide, markdown};

const LICENSE: &str = include_str!("../../LICENSE");
const NOTICE_SEPARATOR: &str = "\n==========\n";

// The suite's release candidate and each app's Cargo version are independent.
fn suite_release() -> &'static str {
    let label = include_str!("../../RELEASE_NOTES.md")
        .lines()
        .next()
        .and_then(|heading| heading.strip_prefix("# "))
        .unwrap_or("Linje");
    match label {
        "Linje development build" => tr(label, "Linje utviklingsversjon"),
        _ => label,
    }
}

#[derive(Clone, Copy, Default, PartialEq, Hash, Debug)]
enum Page {
    #[default]
    Overview,
    License,
    ThirdParty,
}

pub struct About {
    title: &'static str,
    version: &'static str,
    overview: Vec<markdown::Block>,
    page: Page,
    notice: usize,
    filter: String,
}

impl About {
    pub fn new(product: crate::native::Product, version: &'static str, description: &str) -> Self {
        let name = product.name();
        let description = tr(
            description,
            match product {
                crate::native::Product::Linje => "Skriv i Markdown og publiser som PDF.",
                crate::native::Product::Studio => "Organiser dokumenter og gi dem ut som en bok.",
                crate::native::Product::Folio => "Utform forsider, plakater og dokumenter.",
                crate::native::Product::Tall => "Gjør beregninger mens du skriver notater.",
            },
        );
        let credit = LICENSE
            .lines()
            .find(|line| line.starts_with("Copyright "))
            .unwrap_or_default()
            .replace("Copyright (c)", "©");
        let license = LICENSE.lines().next().unwrap_or_default();
        let overview = format!("# {name}\n\n{description}\n\n{credit} · {license}");
        Self {
            title: match product {
                crate::native::Product::Linje => tr("About Linje Writer", "Om Linje Writer"),
                crate::native::Product::Studio => tr("About Linje Binder", "Om Linje Binder"),
                crate::native::Product::Folio => tr("About Linje Layout", "Om Linje Layout"),
                crate::native::Product::Tall => tr("About Linje Solve", "Om Linje Solve"),
            },
            version,
            overview: crate::platform::pool(|| markdown::parse(&overview, None)),
            page: Page::Overview,
            notice: 0,
            filter: String::new(),
        }
    }
}
impl About {
    pub fn show(&mut self, ctx: &egui::Context) -> bool {
        let page = self.page;
        let mut selected = page;
        let modal = dialog::show(
            ctx,
            ("about-ark", self.title),
            dialog::Size::Small,
            |ui| {
                for (value, label) in [
                    (Page::Overview, tr("About", "Om")),
                    (Page::License, tr("License", "Lisens")),
                    (
                        Page::ThirdParty,
                        tr("Third-Party Licenses", "Tredjepartslisenser"),
                    ),
                ] {
                    if chrome::control(ui, page == value, label).clicked() {
                        selected = value;
                    }
                }
            },
            (page, self.notice),
            |ui| match page {
                Page::Overview => {
                    dialog::body_frame().show(ui, |ui| self.version(ui));
                    guide::document(ui, &self.overview);
                }
                Page::License => {
                    dialog::body_frame().show(ui, |ui| license_text(ui, LICENSE));
                }
                Page::ThirdParty => {
                    dialog::body_frame().show(ui, |ui| self.third_party(ui));
                }
            },
            |ui, ()| ui.add(chrome::primary(tr("Done", "Ferdig"))).clicked(),
        );
        if page != selected {
            self.page = selected;
            ctx.request_repaint();
        }
        modal.inner || modal.should_close()
    }

    fn version(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            crate::desktop::show_logo(ui, 41.0);
            dialog::status(ui, &tr_format!("Version {}", "Versjon {}", self.version));
            ui.label(suite_release());
        });
    }

    fn third_party(&mut self, ui: &mut egui::Ui) {
        static LICENSES: OnceLock<Vec<(String, String)>> = OnceLock::new();
        let licenses = LICENSES.get_or_init(|| {
            let source = std::env::current_exe()
                .ok()
                .and_then(|path| {
                    let dir = path.parent()?;
                    #[cfg(target_os = "macos")]
                    let dir = dir.join("../Resources");
                    std::fs::read_to_string(dir.join("THIRD-PARTY.txt")).ok()
                })
                // Unpackaged Cargo executables have no Resources folder.
                .unwrap_or_else(|| include_str!("../../legal/THIRD-PARTY.txt").to_owned());
            entries(&source)
        });
        egui::ComboBox::from_id_salt("third-party-components")
            .selected_text(licenses.get(self.notice).map_or(
                tr("Rust standard library", "Standardbiblioteket i Rust"),
                |entry| entry.0.as_str(),
            ))
            .width(ui.available_width().min(290.0))
            .height(210.0)
            .show_ui(ui, |ui| {
                chrome::search_field(
                    ui,
                    &mut self.filter,
                    tr("Search components", "Søk i komponenter"),
                );
                let query = self.filter.trim().to_lowercase();
                let rust = tr("Rust standard library", "Standardbiblioteket i Rust");
                let components = std::iter::once((licenses.len(), rust)).chain(
                    licenses
                        .iter()
                        .enumerate()
                        .map(|(i, (name, _))| (i, name.as_str())),
                );
                let mut found = false;
                for (index, name) in components {
                    if name.to_lowercase().contains(&query) {
                        found = true;
                        if ui.selectable_value(&mut self.notice, index, name).clicked() {
                            self.filter.clear();
                        }
                    }
                }
                if !found {
                    ui.label(tr("No matches", "Ingen treff"));
                }
            });
        ui.add_space(10.0);
        if let Some((_, license)) = licenses.get(self.notice) {
            license_text(ui, license);
        } else {
            license_text(
                ui,
                tr(
                    "Rust’s standard library is available under the MIT and Apache 2.0 licenses and includes separately licensed components.",
                    "Standardbiblioteket i Rust er tilgjengelig under MIT- og Apache 2.0-lisensene og inneholder komponenter med egne lisenser.",
                ),
            );
            if let Some(url) = crate::native::rust_notices_url()
                && ui
                    .button(tr("Open Rust Notices…", "Åpne lisensmerknader for Rust…"))
                    .clicked()
            {
                crate::native::open_url(&url);
            }
        }
    }
}

fn license_text(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(text.trim()).selectable(true).wrap());
}

fn entries(source: &str) -> Vec<(String, String)> {
    source
        .replace("\r\n", "\n")
        .split(NOTICE_SEPARATOR)
        .skip(1)
        .filter_map(|entry| entry.trim().split_once('\n'))
        .map(|(name, text)| (name.to_owned(), text.trim().to_owned()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overview_identifies_each_product_and_credits_the_workspace_license() {
        use crate::native::Product;
        for product in [
            Product::Linje,
            Product::Studio,
            Product::Tall,
            Product::Folio,
        ] {
            let about = About::new(product, "1.2.3", "Product description.");
            assert_eq!(about.title, format!("About {}", product.name()));
            assert_eq!(about.version, "1.2.3");
            let text: Vec<String> = about
                .overview
                .iter()
                .map(|block| block.spans.iter().map(|span| span.text.as_str()).collect())
                .collect();
            assert_eq!(text.len(), 3);
            assert_eq!(text[0], product.name());
            assert_eq!(text[1], "Product description.");
            assert_eq!(text[2], "© 2026 StTvKi · Linje Community License 1.0");
            assert!(suite_release().starts_with("Linje "));
        }
    }

    #[test]
    fn inventory_is_selectable_by_unique_component_name() {
        let notices = entries(include_str!("../../legal/THIRD-PARTY.txt"));
        let mut names = std::collections::BTreeSet::new();
        for (name, text) in &notices {
            assert!(!text.is_empty() && names.insert(name.as_str()), "{name}");
        }
        for component in [
            "Hack (font)",
            "Noto Emoji (font)",
            "Ubuntu Light (font)",
            "emoji-icon-font (font)",
            "Chromium (via AccessKit)",
        ] {
            assert!(names.contains(component), "Missing {component}");
        }
    }

    #[test]
    fn reads_full_notices_with_either_line_ending() {
        let input = "Intro\n==========\nOne 0.1\n\nMIT\ntext\n==========\nTwo 0.2\nsecond";
        let expected = vec![
            ("One 0.1".into(), "MIT\ntext".into()),
            ("Two 0.2".into(), "second".into()),
        ];
        assert_eq!(entries(input), expected);
        assert_eq!(entries(&input.replace('\n', "\r\n")), expected);
    }
}
