//! Front matter is composed once, after ordering the chapters. Never write
//! book-level settings to the individual Markdown documents.
use crate::locale::pick as tr;
use crate::{options, project::Values};
use ark_desktop::document::{ContentsDepth, MarginFields, Settings, TitlePage};
use eframe::egui::{TextEdit, Ui};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub enum ContentsGroups {
    #[default]
    None,
    Folders,
    Categories,
}

impl ContentsGroups {
    fn flat(&self) -> bool {
        *self == Self::None
    }
    pub fn path(self, source: &crate::Source) -> Vec<String> {
        let group = match self {
            Self::None => None,
            Self::Folders => source
                .relative
                .parent()
                .and_then(|p| crate::categories::key(p).ok()),
            Self::Categories => source
                .project
                .as_ref()
                .and_then(|p| p.rules.categories.effective(&source.relative)),
        };
        group
            .unwrap_or_default()
            .split('/')
            .filter(|p| !p.is_empty())
            .map(str::to_owned)
            .collect()
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Publication {
    #[serde(default, skip_serializing_if = "ark_desktop::pdf::Metadata::is_empty")]
    pub pdf_metadata: ark_desktop::pdf::Metadata,
    pub cover: TitlePage,
    // Older covers store literal titles, even when equal to the project name.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub project_title: bool,
    pub contents: bool,
    pub contents_title: String,
    #[serde(default, skip_serializing_if = "ContentsDepth::is_default")]
    pub contents_depth: ContentsDepth,
    #[serde(default, skip_serializing_if = "ContentsGroups::flat")]
    pub groups: ContentsGroups,
    // Unspecified flags in existing projects follow the first chapter.
    #[serde(default, skip_serializing_if = "FrontMargins::inherited")]
    pub margins: FrontMargins,
    pub own_page: bool,
    pub add_missing_titles: bool,
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FrontMargins {
    pub title: [Option<bool>; 2],
    pub contents: [Option<bool>; 2],
}

impl FrontMargins {
    fn inherited(&self) -> bool {
        self == &Self::default()
    }
}

pub fn has_text(fields: &MarginFields) -> bool {
    [&fields.left, &fields.center, &fields.right]
        .iter()
        .any(|s| !s.is_empty())
}

fn visibility(ui: &mut Ui, slots: &mut [Option<bool>; 2], fields: [&MarginFields; 2], title: bool) {
    ui.horizontal_wrapped(|ui| {
        if fields.into_iter().any(has_text) {
            options::column(ui, 116., |ui| ui.label(tr("Show", "Vis")));
        }
        for ((slot, field), name) in slots
            .iter_mut()
            .zip(fields)
            .zip([tr("Header", "Topptekst"), tr("Footer", "Bunntekst")])
        {
            if has_text(field) {
                let mut show = slot.unwrap_or(if title {
                    field.show_on_title_page
                } else {
                    field.show_on_contents
                });
                if ui.checkbox(&mut show, name).changed() {
                    *slot = Some(show);
                }
            }
        }
    });
}

impl Publication {
    pub fn from_settings(settings: &Settings) -> Self {
        Self {
            pdf_metadata: Default::default(),
            cover: settings.title_page.clone(),
            project_title: false,
            contents: settings.contents,
            contents_title: settings.contents_title.clone(),
            contents_depth: settings.contents_depth,
            groups: ContentsGroups::None,
            margins: Default::default(),
            own_page: settings.contents_own_page,
            add_missing_titles: false,
        }
    }

    // Once configured, book visibility is independent of later edits to
    // title pages and contents in individual documents.
    pub fn set_margin_defaults(&mut self, fields: [&MarginFields; 2]) {
        for (i, field) in fields.into_iter().enumerate() {
            self.margins.title[i].get_or_insert(field.show_on_title_page);
            self.margins.contents[i].get_or_insert(field.show_on_contents);
        }
    }

    fn cover_title(&self, project: Option<&Values>) -> String {
        if self.project_title
            && let Some(values) = project
        {
            return values.name.clone();
        }
        self.cover.title.clone()
    }

    pub fn apply(&self, settings: &mut Settings, filename: &str, project: Option<&Values>) {
        settings.pdf_metadata = self.pdf_metadata.clone();
        settings.title_page = self.cover.clone();
        settings.title_page.title = self.cover_title(project);
        if self.cover.enabled && settings.title_page.title.trim().is_empty() {
            settings.title_page.title = filename.trim_end_matches(".pdf").to_owned();
        }
        for (i, fields) in [&mut settings.header, &mut settings.footer]
            .into_iter()
            .enumerate()
        {
            if let Some(show) = self.margins.title[i] {
                fields.show_on_title_page = show;
            }
            if let Some(show) = self.margins.contents[i] {
                fields.show_on_contents = show;
            }
        }
        settings.contents = self.contents;
        settings.contents_title.clone_from(&self.contents_title);
        settings.contents_depth = self.contents_depth;
        settings.contents_own_page = self.own_page;
    }

    // An explicit PDF belongs to its document. Never attach a chapter's
    // asset to the book just because it moved to the top of the list.
    pub fn book_defaults(&self) -> Self {
        let mut front = self.clone();
        if !front.contents && front.contents_depth.is_default() {
            front.contents_depth = ContentsDepth::ALL[1];
        }
        if front.cover.pdf.take().is_some() {
            front.cover.enabled = false;
        }
        front
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        project: Option<&Values>,
        margins: [&MarginFields; 2],
        owner: Option<&std::path::Path>,
        layout: &ark_desktop::document::PageLayout,
        style: ark_desktop::document::DocumentStyle,
    ) {
        let toggle = ui
            .checkbox(&mut self.cover.enabled, tr("Title page", "Forside"))
            .changed();
        if toggle
            && self.cover.enabled
            && let Some(values) = project
        {
            if self.cover.title.is_empty() {
                self.project_title = true;
            }
            if self.cover.details.is_empty() {
                self.cover.details.clone_from(&values.author);
            }
        }
        if self.cover.enabled {
            ark_desktop::page_layout::cover_picker(
                ark_desktop::cover::folio::Target::Studio,
                ui,
                &mut self.cover,
                owner,
                layout,
                style,
            );
        }
        if self.cover.enabled && self.cover.pdf.is_none() {
            let mut title = self.cover_title(project);
            if line(
                ui,
                tr("Cover title", "Tittel på forsiden"),
                &mut title,
                tr("Use the PDF filename", "Bruk PDF-filnavnet"),
            ) {
                self.project_title = false;
                self.cover.title = title;
            }
            line(
                ui,
                tr("Subtitle", "Undertittel"),
                &mut self.cover.subtitle,
                tr("Optional", "Valgfritt"),
            );
            ui.horizontal_top(|ui| {
                options::column(ui, 116., |ui| ui.label(tr("Credits", "Medvirkende")));
                ui.add(
                    TextEdit::multiline(&mut self.cover.details)
                        .desired_rows(2)
                        .desired_width(ui.available_width().min(365.))
                        .hint_text(tr(
                            "Author, publisher or edition",
                            "Forfatter, utgiver eller utgave",
                        )),
                );
            });
            visibility(ui, &mut self.margins.title, margins, true);
        }
        ui.separator();
        ui.checkbox(
            &mut self.contents,
            tr("Table of contents", "Innholdsfortegnelse"),
        );
        if self.contents {
            line(
                ui,
                tr("Heading", "Overskrift"),
                &mut self.contents_title,
                tr("TABLE OF CONTENTS", "INNHOLDSFORTEGNELSE"),
            );
            ui.horizontal(|ui| {
                let label = options::column(ui, 116., |ui| {
                    ui.label(tr("Include through", "Ta med til og med"))
                });
                ark_desktop::page_layout::contents_depth_picker(ui, &mut self.contents_depth)
                    .0
                    .labelled_by(label.id);
            });
            ui.horizontal_wrapped(|ui| {
                options::column(ui, 116., |ui| ui.label(tr("Group by", "Grupper etter")));
                ui.selectable_value(&mut self.groups, ContentsGroups::None, tr("None", "Ingen"));
                ui.selectable_value(
                    &mut self.groups,
                    ContentsGroups::Folders,
                    tr("Folders", "Mapper"),
                );
                ui.selectable_value(
                    &mut self.groups,
                    ContentsGroups::Categories,
                    tr("Categories", "Kategorier"),
                );
            });
            ui.checkbox(
                &mut self.own_page,
                tr(
                    "Start the first chapter on a new page",
                    "Start første kapittel på ny side",
                ),
            );
            visibility(ui, &mut self.margins.contents, margins, false);
        }
        ui.separator();
        ui.checkbox(
            &mut self.add_missing_titles,
            tr(
                "Use the document name for chapters without a level 1 heading",
                "Bruk dokumentnavnet når kapittelet mangler overskrift på nivå 1",
            ),
        );
        if self.add_missing_titles {
            ui.weak(tr("If the name is blank, Binder uses the document’s cover title, then the filename without its extension. Only the PDF changes.", "Mangler dokumentnavnet, brukes tittelen på dokumentets forside, deretter filnavnet uten filtype. Bare PDF-en endres."));
        }
        ui.collapsing(tr("PDF metadata", "PDF-metadata"), |ui| {
            ark_desktop::page_layout::pdf_metadata(ui, &mut self.pdf_metadata, false);
        });
    }
}

fn line(ui: &mut Ui, label: &str, field: &mut String, hint: &str) -> bool {
    ui.horizontal(|ui| {
        let label = options::column(ui, 116., |ui| ui.label(label));
        ui.add(
            TextEdit::singleline(field)
                .desired_width(ui.available_width().min(365.))
                .hint_text(hint),
        )
        .labelled_by(label.id)
        .changed()
    })
    .inner
}
