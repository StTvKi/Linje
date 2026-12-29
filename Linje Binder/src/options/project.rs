use super::*;
use crate::locale::pick as tr;
use crate::publication::{Publication, has_text};
use ark_desktop::document::Settings;

#[derive(Debug, Clone, Copy, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub enum ProjectTab {
    Details,
    Language,
    Structure,
    #[serde(alias = "Publication", alias = "Headings")]
    Layout,
    #[serde(alias = "Header", alias = "Footer")]
    Margins,
    Labels,
    Book,
    Status,
    Terms,
}

#[derive(Default)]
pub struct MarginEditor {
    paused: Option<MarginFields>,
    editing: bool,
}

impl ProjectTab {
    pub fn navigate(&mut self, ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
        let groups: [(&str, &[(Self, &str)]); 3] = [
            (
                tr("Project", "Prosjekt"),
                &[
                    (Self::Details, tr("General", "Generelt")),
                    (Self::Terms, tr("Terminology", "Terminologi")),
                ],
            ),
            (
                tr("Document defaults", "Dokumentstandarder"),
                &[
                    (Self::Status, tr("Document control", "Dokumentstyring")),
                    (Self::Labels, tr("Rows and labels", "Rader og etiketter")),
                    (Self::Language, tr("Language & dates", "Språk og datoer")),
                    (Self::Structure, tr("Structure", "Dokumentstruktur")),
                    (Self::Layout, tr("Page layout", "Sideoppsett")),
                    (Self::Margins, tr("Header & footer", "Topp- og bunntekst")),
                ],
            ),
            (
                tr("Export", "Eksport"),
                &[(Self::Book, tr("Combined PDF", "Samlet PDF"))],
            ),
        ];
        let current = groups
            .iter()
            .flat_map(|g| g.1)
            .find(|(t, _)| t == self)
            .unwrap()
            .1;
        let active = *self;
        let mut list = |ui: &mut Ui| {
            for (i, (heading, items)) in groups.into_iter().enumerate() {
                if i > 0 {
                    ui.add_space(8.);
                }
                ui.strong(heading);
                for &(tab, title) in items {
                    ui.selectable_value(self, tab, title);
                }
            }
        };
        if ui.available_width() < 566. || ui.clip_rect().bottom() - ui.cursor().top() < 356. {
            egui::ComboBox::from_id_salt("project-nav")
                .selected_text(current)
                .width(195.)
                .show_ui(ui, list);
            ui.separator();
            content(ui);
            return;
        }
        let height = (ui.clip_rect().bottom() - ui.cursor().top() - 12.).max(170.);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(168.);
                list(ui);
            });
            ui.separator();
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::vertical()
                    .id_salt(("options", active))
                    .max_height(height)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.set_max_width((ui.available_width() - 10.).max(150.));
                        content(ui);
                    });
            });
        });
    }

    pub fn show(
        self,
        ui: &mut Ui,
        data: &mut crate::project::Project,
        sections: &mut Sections,
        first: Option<&Entry>,
        margins: &mut [MarginEditor; 2],
        library: &crate::Library,
    ) {
        let r = &mut data.rules;
        let controlled_files = || {
            library
                .entries
                .iter()
                .any(|e| e.fields.document_control == Some(true))
        };
        match self {
            Self::Language => {
                use crate::library::{DocumentDates, DocumentLanguage};
                chrome::section(ui, tr("Language & dates", "Språk og datoer"));
                choice(
                    ui,
                    tr("Document language", "Dokumentspråk"),
                    &mut r.document_language,
                    &DocumentLanguage::ALL,
                    DocumentLanguage::label,
                );
                choice(
                    ui,
                    tr("Date format", "Datoformat"),
                    &mut r.date_format,
                    &DocumentDates::ALL,
                    DocumentDates::label,
                );
            }
            Self::Details => {
                chrome::section(ui, tr("Project details", "Prosjektopplysninger"));
                for (label, value) in data.values.fields_mut() {
                    line(ui, label, value, tr("Optional", "Valgfritt"));
                }
                ui.separator();
                ui.checkbox(
                    &mut r.categories.follow_folders,
                    tr(
                        "Use folders as categories for unassigned documents",
                        "Bruk mapper som kategorier for dokumenter uten kategori",
                    ),
                );
                ui.collapsing(tr("Publication fields", "Publiseringsfelt"), |ui| {
                    let style = r
                        .style
                        .or_else(|| first.map(|e| e.style))
                        .unwrap_or_default();
                    ui.weak(format!(
                        "{} · {} · {}",
                        style.label(),
                        style.publication_fields()["project.accent"],
                        tr(
                            "Style colours for Linje Layout templates",
                            "Stilfarger til Linje Layout-maler"
                        )
                    ));
                    for (key, label) in [
                        ("number", tr("Number", "Nummer")),
                        ("revision", tr("Revision", "Revisjon")),
                        ("owner", tr("Owner", "Eier")),
                        ("valid_from", tr("Valid from", "Gyldig fra")),
                        ("review_date", tr("Next review", "Neste gjennomgang")),
                    ] {
                        let value = r.variables.entry(key.to_owned()).or_default();
                        line(ui, label, value, &format!("{{project.{key}}}"));
                        if value.is_empty() {
                            r.variables.remove(key);
                        }
                    }
                    ui.weak(tr(
                        "Use {project.revision} in headers and footers.",
                        "Bruk {project.revision} i topp- og bunntekst.",
                    ));
                });
                library.settings(ui, r);
            }
            Self::Structure => {
                chrome::section(ui, tr("Document structure", "Dokumentstruktur"));
                choice(
                    ui,
                    tr("Heading numbers", "Overskriftsnummerering"),
                    &mut r.numbered,
                    &[true, false],
                    on_off,
                );

                let old = r.contents;
                let depth = r.contents_depth;
                choice(
                    ui,
                    tr("Table of contents", "Innholdsfortegnelse"),
                    &mut r.contents,
                    &[true, false],
                    on_off,
                );
                if r.contents == Some(true) {
                    choice(
                        ui,
                        tr("Include through", "Ta med til og med"),
                        &mut r.contents_depth,
                        &ContentsDepth::ALL,
                        ContentsDepth::label,
                    );
                }
                // Before separate publication settings existed, the first chapter
                // supplied both values. Keep the book unchanged when editing its chapters.
                if old != r.contents || depth != r.contents_depth {
                    r.publication.get_or_insert_with(|| initial_front(first));
                }
            }
            Self::Layout => {
                chrome::section(ui, tr("Page layout", "Sideoppsett"));
                ui.scope(|ui| {
                    ui.set_max_width(ui.available_width().min(396.));
                    let previous = r.style;
                    choice(
                        ui,
                        tr("Style", "Stil"),
                        &mut r.style,
                        &DocumentStyle::ALL,
                        DocumentStyle::label,
                    );
                    if previous != r.style && r.style.is_some() && r.measures.is_none() {
                        r.measures = Some(PageLayout::default());
                    }
                    choice(
                        ui,
                        tr("Paper", "Papir"),
                        &mut r.paper,
                        &PaperSize::ALL,
                        PaperSize::label,
                    );
                    choice(
                        ui,
                        tr("Orientation", "Retning"),
                        &mut r.landscape,
                        &[false, true],
                        |v| {
                            if v {
                                tr("Landscape", "Liggende")
                            } else {
                                tr("Portrait", "Stående")
                            }
                        },
                    );
                });
                sections.allow_multiple();
                sections.section(
                    ui,
                    1,
                    tr("Margins & spacing", "Marger og avstand"),
                    true,
                    |ui| {
                        ui.set_max_width(ui.available_width().min(396.));
                        measures(ui, r)
                    },
                );
            }
            Self::Book => {
                for item in &r.inserts {
                    ui.label(&item.path);
                }
                chrome::section(ui, tr("Combined PDF", "Samlet PDF"));
                ui.weak(if r.publication.is_some() {
                    tr(
                        "Project defaults for the combined PDF",
                        "Prosjektets standardvalg for samlet PDF",
                    )
                } else {
                    tr(
                        "From the first chapter in reading order",
                        "Fra første kapittel i leserekkefølgen",
                    )
                });
                let mut front = r
                    .publication
                    .clone()
                    .unwrap_or_else(|| initial_front(first));
                let before = front.clone();
                let defaults = Settings::default();
                let header = r
                    .header
                    .as_ref()
                    .or_else(|| first.map(|e| &e.header))
                    .unwrap_or(&defaults.header);
                let footer = r
                    .footer
                    .as_ref()
                    .or_else(|| first.map(|e| &e.footer))
                    .unwrap_or(&defaults.footer);
                let mut layout = first.map(|e| e.layout.clone()).unwrap_or_default();
                if let Some(paper) = r.paper
                    && first.is_none_or(|e| !e.fields.layout_overrides[1])
                {
                    layout.paper = paper;
                }
                if let Some(landscape) = r.landscape
                    && first.is_none_or(|e| !e.fields.layout_overrides[2])
                {
                    layout.landscape = landscape;
                }
                front.show(
                    ui,
                    Some(&data.values),
                    [header, footer],
                    Some(&data.path),
                    &layout,
                    r.style
                        .filter(|_| first.is_none_or(|e| !e.fields.layout_overrides[0]))
                        .or_else(|| first.map(|e| e.style))
                        .unwrap_or_default(),
                );
                if front != before {
                    front.set_margin_defaults([header, footer]);
                    r.publication = Some(front);
                }
            }
            Self::Margins => {
                let individual = [
                    library
                        .entries
                        .iter()
                        .any(|e| e.front.cover.enabled && e.front.cover.pdf.is_none()),
                    library.entries.iter().any(|e| e.front.contents),
                ];
                for (i, (label, slot)) in [
                    (tr("Header", "Topptekst"), &mut r.header),
                    (tr("Footer", "Bunntekst"), &mut r.footer),
                ]
                .into_iter()
                .enumerate()
                {
                    if i > 0 {
                        ui.separator();
                    }
                    ui.push_id(label, |ui| {
                        let preset = if i == 0 {
                            MarginFields {
                                left: "{project}".into(),
                                right: "{company}".into(),
                                ..Default::default()
                            }
                        } else {
                            MarginFields {
                                left: "{author}".into(),
                                ..Settings::default().footer
                            }
                        };
                        let state = &mut margins[i];
                        let auto = slot.is_none() && data.values.on_pages;
                        let on = slot
                            .as_ref()
                            .map(|m| has_text(m) || state.editing)
                            .or(auto.then_some(true));
                        ui.horizontal_wrapped(|ui| {
                            column(ui, 100., |ui| chrome::section(ui, label));
                            let inherited = if data.values.on_pages {
                                tr("Fill empty positions", "Fyll tomme felt")
                            } else {
                                tr("As in file", "Som i filen")
                            };
                            let selected = if slot.is_none() { None } else { on };
                            let mut choice = selected;
                            egui::ComboBox::from_id_salt("use")
                                .selected_text(choice.map_or(inherited, on_off))
                                .width(168.)
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut choice, None, inherited);
                                    ui.selectable_value(&mut choice, Some(true), on_off(true));
                                    ui.selectable_value(&mut choice, Some(false), on_off(false));
                                });
                            if selected != choice {
                                if choice == Some(true) {
                                    *slot =
                                        Some(state.paused.take().unwrap_or_else(|| preset.clone()));
                                } else {
                                    state.editing = false;
                                    if let Some(value) = slot.take().filter(has_text) {
                                        state.paused = Some(value);
                                    }
                                    *slot = choice.map(|_| MarginFields::default());
                                }
                            }
                        });
                        let auto = slot.is_none() && data.values.on_pages;
                        let mut fields = slot.clone().unwrap_or(preset);
                        if (has_text(&fields) || state.editing) && (slot.is_some() || auto) {
                            let before = fields.clone();
                            page_layout::margin_rows(ui, fields.values_mut(), &template::fields());
                            let contents = r.contents.unwrap_or(individual[1]);
                            if individual[0] || contents {
                                ui.horizontal_wrapped(|ui| {
                                    ui.weak(tr("Also show on", "Vis også på"));
                                    if individual[0] {
                                        ui.checkbox(
                                            &mut fields.show_on_title_page,
                                            tr("Title page", "Forside"),
                                        );
                                    }
                                    if contents {
                                        ui.checkbox(
                                            &mut fields.show_on_contents,
                                            tr("Table of contents", "Innholdsfortegnelse"),
                                        );
                                    }
                                });
                            }
                            if before != fields {
                                state.editing = true;
                                *slot = Some(fields);
                            }
                        }
                    });
                }
            }
            Self::Status => {
                chrome::section(ui, tr("Document control", "Dokumentstyring"));
                let mut enabled = r.document_control.unwrap_or(true);
                if ui
                    .checkbox(
                        &mut enabled,
                        tr(
                            "Enable document control and approvals",
                            "Aktiver dokumentstyring og godkjenning",
                        ),
                    )
                    .changed()
                {
                    r.document_control = (!enabled).then_some(false);
                }
                ui.separator();
                chrome::section(ui, tr("In the document", "Visning i dokumentet"));
                choice(
                    ui,
                    tr("Control table", "Dokumentstyringstabell"),
                    &mut r.show_control,
                    &[true, false],
                    Table::visibility_label,
                );
                let mut placement = Table::placement(r.show_log, r.log_at_end);
                choice(
                    ui,
                    tr("Change log", "Endringslogg"),
                    &mut placement,
                    &Table::PLACEMENTS,
                    Table::placement_label,
                );
                if placement != Table::placement(r.show_log, r.log_at_end) {
                    r.show_log = placement.map(|v| v != Table::Off);
                    r.log_at_end = placement == Some(Table::End);
                }
                if !enabled
                    && r.status_names.as_ref().is_none_or(|s| s.validate().is_ok())
                    && !controlled_files()
                {
                    return;
                }
                ui.separator();
                chrome::section(ui, tr("Status names", "Statusnavn"));
                let defaults = r.document_language.map_or_else(
                    crate::library::StatusNames::localized,
                    crate::library::StatusNames::for_output,
                );
                let mut names = r.status_names.as_ref().map_or_else(
                    || defaults.clone(),
                    |stored| {
                        crate::library::StatusNames(std::array::from_fn(|i| {
                            stored.display(i).to_owned()
                        }))
                    },
                );
                let mut changed = false;
                for (label, value) in crate::library::StatusNames::localized()
                    .0
                    .iter()
                    .zip(&mut names.0)
                {
                    ui.horizontal(|ui| {
                        column(ui, (ui.available_width() - 196.).clamp(124., 204.), |ui| {
                            ui.label(label)
                        });
                        changed |= ui
                            .add(
                                egui::TextEdit::singleline(value)
                                    .id_salt(label)
                                    .desired_width(ui.available_width().min(184.)),
                            )
                            .changed();
                    });
                }
                if changed {
                    r.status_names = Some(names);
                }
                if ui
                    .add_enabled(
                        r.status_names.is_some(),
                        egui::Button::new(tr("Reset", "Tilbakestill")).frame(false),
                    )
                    .clicked()
                {
                    // Reset releases the project wording so mixed-language documents
                    // can supply their own names, even when this form looks identical.
                    r.status_names = None;
                }
            }
            Self::Terms => {
                chrome::section(ui, tr("Terminology", "Terminologi"));
                ui.weak(tr("Choose replacements when saving the project or in Search → Replace. Review matches before writing files.", "Velg erstatninger når du lagrer prosjektet eller i Søk → Erstatt. Se gjennom treffene før du endrer filene."));
                ui.add_space(6.);
                chrome::section(
                    ui,
                    tr(
                        "Replace in headings and paragraphs",
                        "Erstatt i overskrifter og avsnitt",
                    ),
                );
                ui.weak(tr(
                    "Whole terms only, case sensitive.",
                    "Bare hele uttrykk. Skiller mellom store og små bokstaver.",
                ));
                term_inputs(ui, &mut r.terms);
            }
            Self::Labels => {
                let language = r
                    .document_language
                    .unwrap_or_else(crate::library::DocumentLanguage::current);
                let mut labels = r
                    .labels
                    .clone()
                    .unwrap_or_else(|| Labels::for_output(language));
                let reset = ui
                    .horizontal(|ui| {
                        chrome::section(ui, tr("Rows and labels", "Rader og etiketter"));
                        reset_labels(ui, &mut labels, false, language)
                    })
                    .inner;
                let original = library
                    .project
                    .as_ref()
                    .and_then(|p| p.rules.labels.as_ref())
                    .cloned()
                    .unwrap_or_else(|| Labels::for_output(language));
                if label_inputs(
                    ui,
                    &mut labels,
                    &original,
                    language,
                    &Default::default(),
                    &mut Default::default(),
                    r.document_control.unwrap_or(true) || controlled_files(),
                ) || reset
                {
                    r.labels = Some(labels);
                }
            }
        }
    }
}

fn initial_front(first: Option<&Entry>) -> Publication {
    first
        .map(|e| e.front.book_defaults())
        .unwrap_or_else(|| Publication::from_settings(&Settings::default()))
}

fn line(ui: &mut Ui, name: &str, value: &mut String, hint: &str) {
    ui.horizontal(|ui| {
        column(ui, 112., |ui| ui.label(name));
        ui.add(
            egui::TextEdit::singleline(value)
                .id_salt(name)
                .hint_text(hint)
                .desired_width(ui.available_width().min(354.)),
        );
    });
}

fn on_off(on: bool) -> &'static str {
    if on { tr("On", "På") } else { tr("Off", "Av") }
}

// An absent rule in an existing folder must survive unrelated edits.
// Only choosing a concrete value establishes a new project rule.
fn choice<T: PartialEq + Copy>(
    ui: &mut Ui,
    name: &str,
    current: &mut Option<T>,
    values: &[T],
    label: fn(T) -> &'static str,
) {
    let file = tr("As in file", "Som i filen");
    ui.scope(|ui| {
        ui.set_max_width(ui.available_width().min(396.));
        chrome::setting_row(ui, name, |ui| {
            let combo = egui::ComboBox::from_id_salt(name)
                .width(184.)
                .truncate()
                .selected_text(current.map_or(file, label))
                .show_ui(ui, |ui| {
                    ui.selectable_value(current, None, file);
                    for &value in values {
                        ui.selectable_value(current, Some(value), label(value));
                    }
                });
            (combo.response, false)
        });
    });
}

fn measures(ui: &mut Ui, rules: &mut crate::project::Rules) {
    let defaults = Settings {
        document_style: Some(rules.style.unwrap_or_default()),
        ..Settings::default()
    }
    .default_measures();
    let mut m = rules.measures.clone().unwrap_or_default();
    let mut changed = false;
    for ((name, field, range, unit), default) in [
        (tr("Top", "Topp"), &mut m.top, 24.0..=134.0, " pt"),
        (tr("Bottom", "Bunn"), &mut m.bottom, 24.0..=134.0, " pt"),
        (tr("Left", "Venstre"), &mut m.left, 24.0..=134.0, " pt"),
        (tr("Right", "Høyre"), &mut m.right, 24.0..=134.0, " pt"),
        (
            tr("Body text", "Brødtekst"),
            &mut m.body_size,
            8.0..=28.0,
            " pt",
        ),
        (
            tr("Line spacing", "Linjeavstand"),
            &mut m.leading_percent,
            105.0..=220.0,
            " %",
        ),
        (
            tr("Paragraph spacing", "Avsnittsavstand"),
            &mut m.paragraph_gap,
            0.0..=32.0,
            " pt",
        ),
    ]
    .into_iter()
    .zip(defaults)
    {
        changed |= page_layout::layout_measure(ui, name, field, default, range, unit);
    }
    if changed {
        rules.measures = Some(m);
    }
    let mut mode = rules
        .measures
        .as_ref()
        .map(|m| dimensions(m) == PageLayout::default());
    let original = mode;
    choice(
        ui,
        tr("Margins & spacing", "Marger og avstand"),
        &mut mode,
        if original == Some(false) {
            &[false, true]
        } else {
            &[true]
        },
        |default| {
            if default {
                tr("Style defaults", "Standard for stilen")
            } else {
                tr("Custom", "Egendefinert")
            }
        },
    );
    if mode != original {
        rules.measures = mode.map(|_| PageLayout::default());
    }
}
