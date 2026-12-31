use super::*;
use crate::locale::{pick as tr, tr_format};
use std::sync::Arc;

pub struct ProjectEditor {
    pub data: project::Project,
    pub tab: options::ProjectTab,
    sections: options::Sections,
    margins: [options::MarginEditor; 2],
    first: Option<usize>,
    book: Option<Box<ReviewPages>>,
    pub(crate) organizer: Option<crate::inserts::Organizer>,
    pub(super) error: String,
    pub plan: Option<SavePlan>,
}

// Never persist permission to replace overrides or write files in a draft.
#[derive(Default)]
pub struct SavePlan {
    summary: Vec<String>,
    affected: [bool; 6],
    overrides: Vec<String>,
    authors: usize,
    header: bool,
    footer: bool,
    tables: bool,
    allow_insert: bool,
    allow_log: bool,
    terminology: bool,
    controlled_approvals: bool,
    terminology_only: bool,
    pub sync: bool,
    pub replace: bool,
    pub replace_authors: bool,
    pub relabel: bool,
    pub insert: bool,
    pub insert_log: bool,
    pub terms: bool,
}

impl SavePlan {
    fn new(p: &project::Project, library: &Library) -> Self {
        let old = library.project.as_deref();
        let empty = project::Rules::default();
        let prev = old.map_or(&empty, |p| &p.rules);
        let r = &p.rules;
        let mut plan = Self {
            affected: [
                r.style != prev.style || r.measures != prev.measures,
                r.paper != prev.paper,
                r.landscape != prev.landscape,
                r.numbered != prev.numbered,
                r.contents != prev.contents,
                r.contents_depth != prev.contents_depth,
            ],
            header: r.header != prev.header,
            footer: r.footer != prev.footer,
            controlled_approvals: library.entries.iter().any(|e| {
                e.fields
                    .document_control
                    .or(r.document_control)
                    .unwrap_or(true)
                    && e.fields.status == Stage::Approved
            }),
            tables: r.labels != prev.labels,
            allow_insert: r.show_control.is_none(),
            allow_log: r.show_log.is_none(),
            terminology: r.terms != prev.terms && !r.terms.is_empty(),
            ..Default::default()
        };
        let values = project::Values::default();
        let before = old.map_or(&values, |p| &p.values);
        for ((name, value), prior) in p.values.clone().fields_mut().zip(before.fields()) {
            if value != prior {
                plan.summary.push(format!(
                    "{name} · {}",
                    if value.is_empty() {
                        tr("Cleared", "Tømt")
                    } else {
                        value
                    }
                ));
            }
        }
        let names = [
            tr("Style & spacing", "Stil og avstand"),
            tr("Paper", "Papir"),
            tr("Orientation", "Retning"),
            tr("Heading numbers", "Overskriftsnummerering"),
            tr("Table of contents", "Innholdsfortegnelse"),
            tr("Contents depth", "Nivå i innholdsfortegnelsen"),
        ];
        let on_off = |v| if v { tr("On", "På") } else { tr("Off", "Av") };
        let values = [
            r.style.map(|v| v.label()),
            r.paper.map(|v| v.label()),
            r.landscape.map(|v| {
                if v {
                    tr("Landscape", "Liggende")
                } else {
                    tr("Portrait", "Stående")
                }
            }),
            r.numbered.map(on_off),
            r.contents.map(on_off),
            r.contents_depth.map(|v| v.label()),
        ];
        for ((changed, name), value) in plan.affected.into_iter().zip(names).zip(values) {
            if changed {
                plan.summary
                    .push(value.map_or_else(|| name.to_owned(), |v| format!("{name} · {v}")));
            }
        }
        for (changed, name) in [
            (
                r.document_language != prev.document_language,
                tr("Document language", "Dokumentspråk"),
            ),
            (
                r.date_format != prev.date_format,
                tr("Document dates", "Datoformat i dokumentene"),
            ),
            (plan.header, tr("Header", "Topptekst")),
            (plan.footer, tr("Footer", "Bunntekst")),
            (plan.tables, tr("Table labels & rows", "Rader og etiketter")),
            (
                r.status_names != prev.status_names,
                tr("Status names", "Statusnavn"),
            ),
            (r.terms != prev.terms, tr("Terminology", "Terminologi")),
            (
                p.values.on_pages != before.on_pages,
                tr("Automatic fields", "Automatiske felt"),
            ),
        ] {
            if changed {
                plan.summary.push(name.to_owned());
            }
        }
        if r.document_control.unwrap_or(true) != prev.document_control.unwrap_or(true) {
            plan.summary.push(format!(
                "{} · {}",
                tr("Document control", "Dokumentstyring"),
                on_off(r.document_control.unwrap_or(true))
            ));
        }
        let placement =
            |rules: &project::Rules| control::Table::placement(rules.show_log, rules.log_at_end);
        if placement(r) != placement(prev) {
            plan.summary.push(format!(
                "{} · {}",
                tr("Change log", "Endringslogg"),
                placement(r).unwrap_or_default().placement_label()
            ));
        }
        if r.show_control != prev.show_control {
            plan.summary.push(format!(
                "{} · {}",
                tr("Control table", "Dokumentstyringstabell"),
                r.show_control.map_or(
                    tr("As in file", "Som i filen"),
                    control::Table::visibility_label
                )
            ));
        }
        if plan.summary.is_empty() || library.entries.is_empty() {
            return Self::default();
        }
        plan.terminology_only = plan.summary.len() == 1 && r.terms != prev.terms;
        for (changed, name) in [
            (
                r.publication != prev.publication,
                tr("Combined PDF", "Samlet PDF"),
            ),
            (
                r.categories != prev.categories,
                tr("Categories", "Kategorier"),
            ),
        ] {
            if changed {
                plan.summary.push(name.to_owned());
            }
        }
        for e in &library.entries {
            let f = &e.fields;
            if before.author != p.values.author && !f.author.is_empty() {
                plan.authors += 1;
            }
            let exceptions = f
                .layout_overrides
                .into_iter()
                .chain([f.custom_contents_depth])
                .zip(plan.affected)
                .zip(names)
                .filter_map(|((local, changed), name)| (local && changed).then_some(name))
                .chain((plan.header && f.custom_header).then_some(tr("Header", "Topptekst")))
                .chain((plan.footer && f.custom_footer).then_some(tr("Footer", "Bunntekst")))
                .collect::<Vec<_>>();
            if !exceptions.is_empty() {
                plan.overrides.push(format!(
                    "{} · {}",
                    e.source.relative.display(),
                    exceptions.join(", ")
                ));
            }
        }
        plan
    }

    fn updates(&self) -> bool {
        self.sync
            || self.replace
            || self.replace_authors
            || self.relabel
            || self.insert
            || self.insert_log
            || self.terms
    }

    fn show(&mut self, ui: &mut Ui, library: &Library) {
        let total = library.entries.len();
        chrome::section(ui, tr("Project changes", "Endringer i prosjektet"));
        for line in &self.summary {
            ui.label(line);
        }
        if !self.terminology_only {
            ui.weak(tr("Previews and exports follow the new settings. Individual overrides are kept by default.", "Forhåndsvisning og eksport følger nye innstillinger. Egne valg beholdes som standard."));
        }
        if self.controlled_approvals && !self.terminology_only {
            ui.label(tr("Changes to approved versions can require renewed approval even if you save only the project.", "Endringer i godkjente versjoner kan kreve ny godkjenning selv om du bare lagrer prosjektet."));
        }
        ui.separator();
        chrome::section(
            ui,
            tr(
                "Update Markdown files (optional)",
                "Oppdater Markdown-filer (valgfritt)",
            ),
        );
        if !self.overrides.is_empty() {
            ui.checkbox(
                &mut self.replace,
                tr_format!(
                    "Replace matching layout overrides · {}",
                    "Erstatt tilsvarende egne sideoppsett · {}",
                    self.overrides.len()
                ),
            );
            ui.collapsing(
                tr("Show affected documents", "Vis berørte dokumenter"),
                |ui| {
                    for line in &self.overrides {
                        ui.label(line);
                    }
                },
            );
        }
        if self.authors > 0 {
            ui.checkbox(
                &mut self.replace_authors,
                tr_format!(
                    "Replace individual authors · {}",
                    "Erstatt individuelle forfattere · {}",
                    self.authors
                ),
            );
        }
        if self.tables {
            let existing = library
                .entries
                .iter()
                .filter(|e| {
                    e.fields.existing_labels.is_some()
                        || e.fields.log_rows.is_some()
                        || e.fields.hidden_control.is_some()
                })
                .count();
            if existing > 0 {
                ui.checkbox(
                    &mut self.relabel,
                    tr_format!(
                        "Replace labels and row choices in existing tables · {existing}",
                        "Erstatt etiketter og radvalg i eksisterende tabeller · {existing}"
                    ),
                );
            }
            let missing = library
                .entries
                .iter()
                .filter(|e| e.fields.existing_labels.is_none() && e.fields.show_control.is_none())
                .count();
            if missing > 0 && self.allow_insert {
                ui.checkbox(
                    &mut self.insert,
                    tr_format!(
                        "Add missing control tables · {missing}",
                        "Legg til manglende dokumentstyringstabeller · {missing}"
                    ),
                );
            }
            let missing_logs = library
                .entries
                .iter()
                .filter(|e| !e.fields.log_visible() && e.fields.show_log.is_none())
                .count();
            if missing_logs > 0 && self.allow_log {
                ui.checkbox(
                    &mut self.insert_log,
                    tr_format!(
                        "Add missing change logs · {missing_logs}",
                        "Legg til manglende endringslogger · {missing_logs}"
                    ),
                );
            }
        }
        if self.terminology {
            ui.checkbox(
                &mut self.terms,
                tr(
                    "Review terminology replacements in headings and paragraphs",
                    "Se gjennom erstatninger i overskrifter og avsnitt",
                ),
            );
        }
        ui.checkbox(
            &mut self.sync,
            tr_format!(
                "Write current settings to all documents · {total}",
                "Skriv gjeldende innstillinger til alle dokumenter · {total}"
            ),
        );
        if self.updates() {
            ui.weak(tr("Updated files also store their resolved settings. Review each proposed change before writing.", "Innstillingene lagres også i filene du oppdaterer. Se gjennom endringene før du lagrer."));
        }
        if !library.errors.is_empty() {
            ui.label(tr_format!(
                "Skipped during scan · {}",
                "Hoppet over ved søk · {}",
                library.errors.len()
            ));
        }
    }
}

impl ProjectEditor {
    pub fn previewing(&self) -> bool {
        self.book.is_some() || self.organizer.is_some()
    }
    pub fn reset_margin_editors(&mut self) {
        self.margins = Default::default();
        self.book = None;
    }
    pub fn new(data: project::Project, tab: options::ProjectTab) -> Self {
        Self {
            data,
            tab,
            sections: options::Sections::with_open(0),
            margins: Default::default(),
            first: None,
            book: None,
            organizer: None,
            plan: None,
            error: String::new(),
        }
    }

    fn candidate(&self, library: &Library) -> project::Project {
        let mut next = self.data.clone();
        if library.fixed().is_none()
            && let Some(l) = &next.rules.document_list
        {
            next.rules
                .reading_order
                .retain(|k| l.contains(Path::new(k)));
            next.rules
                .categories
                .documents
                .retain(|k, _| l.contains(Path::new(k)));
        }
        next
    }
    pub fn prepare(&mut self, library: &Library) -> io::Result<()> {
        if library.inventory.unsafe_project
            || (self.data.rules.document_list.as_ref() != library.fixed()
                && !library.inventory.failed.is_empty())
        {
            return Err(io::Error::other(tr(
                "Refresh and resolve scan errors first.",
                "Oppdater og avklar lesefeil først.",
            )));
        }
        let plan = SavePlan::new(&self.candidate(library).for_review()?, library);
        self.plan = (!plan.summary.is_empty()).then_some(plan);
        Ok(())
    }

    pub fn review(&self, studio: &Studio) -> io::Result<Work> {
        let plan = self.plan.as_ref().filter(|p| p.updates()).ok_or_else(|| {
            io::Error::other(tr(
                "No file changes requested.",
                "Ingen filendringer er valgt.",
            ))
        })?;
        let project = Arc::new(self.data.for_review()?);
        let changes = Changes {
            project_update: true,
            sync_all: plan.sync,
            reset_layout: if plan.replace {
                plan.affected
            } else {
                [false; 6]
            },
            follow_header: plan.replace && plan.header,
            follow_footer: plan.replace && plan.footer,
            author: plan.replace_authors.then(String::new),
            table: if plan.insert {
                control::Table::Insert
            } else {
                control::Table::Keep
            },
            log: if plan.insert_log {
                control::Table::Insert
            } else {
                control::Table::Keep
            },
            project_labels: plan.relabel,
            terms: if plan.terms {
                project.rules.terms.clone()
            } else {
                vec![]
            },
            ..Default::default()
        };
        let items = studio
            .library
            .entries
            .iter()
            .filter(|e| {
                project
                    .rules
                    .document_list
                    .as_ref()
                    .is_none_or(|l| l.contains(&e.source.relative))
            })
            .map(|entry| Source {
                project: Some(project.clone()),
                ..entry.source.clone()
            })
            .collect();
        Ok(Work::Review(items, changes))
    }

    #[cfg(test)]
    pub fn save_for_update(&mut self, ready: &mut [Source]) -> io::Result<()> {
        self.data.save()?;
        self.adopt(ready)
    }
    pub fn adopt(&self, ready: &mut [Source]) -> io::Result<()> {
        let project = Arc::new(self.data.clone());
        for source in ready {
            source.project = Some(project.clone());
        }
        Ok(())
    }

    // Preview the unsaved project in reading order, independently of the
    // library's filters, checkmarks and the export dialog's one-off options.
    fn preview_book(&self, studio: &Studio) -> io::Result<Preview> {
        let project = Arc::new(self.data.for_review()?);
        let sources = studio
            .reading_indices()
            .into_iter()
            .filter(|&i| {
                project
                    .rules
                    .document_list
                    .as_ref()
                    .is_none_or(|l| l.contains(&studio.library.entries[i].source.relative))
            })
            .map(|i| Source {
                project: Some(project.clone()),
                ..studio.library.entries[i].source.clone()
            })
            .collect::<Vec<_>>();
        let Panel::Export {
            mut options,
            mut beside,
            ..
        } = Panel::export(Some(&project))
        else {
            unreachable!()
        };
        ExportFormat::Combined.select(&mut options, &mut beside);
        options.book(&sources, &studio.date, |_| true)
    }

    pub(super) fn show(&mut self, ctx: &Context, studio: &mut Studio) -> (bool, bool) {
        if let Some(mut organizer) = self.organizer.take() {
            let order = studio.reading_indices();
            if !organizer.show(ctx, &mut self.data, studio, &order) {
                self.organizer = Some(organizer);
            }
            return (false, false);
        }
        let active = self.tab;
        let mut tab = active;
        let summary = self.plan.is_some();
        let showing = self.book.is_some();
        let mut toggle = false;
        let mut fix = None;
        let project_path = self.data.path.clone();
        let response = dialog::show(
            ctx,
            (
                "project",
                if self.data.saved() {
                    tr("Project Settings", "Prosjektinnstillinger")
                } else {
                    tr("Create Project from Folder", "Opprett prosjekt fra mappe")
                },
            ),
            dialog::Size::Large,
            |ui| {
                if showing {
                    ui.strong(tr("Combined PDF · Preview", "Samlet PDF · Forhåndsvisning"));
                } else {
                    let n = studio.library.entries.len();
                    ui.horizontal_wrapped(|ui| {
                        ui.set_min_height(25.);
                        let missing = studio.library.inventory.gaps.len();
                        ui.strong(if missing > 0 {
                            tr_format!(
                                "Entire project · {n} available · {missing} to check",
                                "Hele prosjektet · {n} tilgjengelige · {missing} må sjekkes"
                            )
                        } else if n == 1 {
                            tr(
                                "Entire project · 1 document",
                                "Hele prosjektet · 1 dokument",
                            )
                            .into()
                        } else {
                            tr_format!(
                                "Entire project · {n} documents",
                                "Hele prosjektet · {n} dokumenter"
                            )
                        });
                        if let Some(file) = project_path.file_name() {
                            ui.separator();
                            ui.weak(file.to_string_lossy())
                                .on_hover_text(project_path.display().to_string());
                        }
                        if studio.paused_properties.is_some() {
                            ui.weak(tr(
                                "Your Properties edits are kept as a draft.",
                                "Endringene i Egenskaper beholdes som utkast.",
                            ));
                        }
                        if !summary && active == options::ProjectTab::Book && n > 0 {
                            toggle = ui
                                .button(tr("Preview Pages", "Forhåndsvis sider"))
                                .clicked();
                        }
                    });
                }
            },
            (active, summary, showing),
            |ui| {
                let mut edited = false;
                dialog::body_frame().show(ui, |ui| {
                    if let Some(pages) = &mut self.book {
                        if let Some(first) = self.first {
                            pages.show(
                                ui,
                                std::slice::from_ref(&studio.library.entries[first].source),
                                |_| unreachable!(),
                            );
                        }
                    } else if let Some(plan) = &mut self.plan {
                        if studio.library.fixed()!=self.data.rules.document_list.as_ref() {
                            for line in &plan.summary {ui.label(line);}
                            ui.label(tr("Save the document list first. Review file changes with the new selection.","Lagre dokumentlisten først. Gjennomgå filendringer med det nye utvalget."));
                        } else {plan.show(ui, &studio.library);}
                    } else {
                        let entries = &studio.library.entries;
                        if matches!(
                            active,
                            options::ProjectTab::Structure | options::ProjectTab::Book
                        ) && self.first.is_none()
                        {
                            self.first = studio.reading_indices().first().copied();
                        }
                        let first = self.first.and_then(|i| entries.get(i));
                        tab.navigate(ui, |ui| {
                            ui.push_id(active, |ui| {
                                if active==options::ProjectTab::Book && ui.button(tr("Insert pages…","Sett inn sider…")).clicked(){self.organizer=Some(crate::inserts::Organizer::new(&self.data));}
                                edited = active.show(
                                    ui,
                                    &mut self.data,
                                    &mut self.sections,
                                    first,
                                    &mut self.margins,
                                    &studio.library,
                                );
                            });
                        });
                    }
                });
                let pending = editing(ui, edited);
                if edited {
                    self.error.clear();
                } else if !self.error.is_empty() {
                    dialog::report_error(ui, &self.error);
                }
                let rules = &self.data.rules;
                let invalid = rules
                    .labels
                    .as_ref()
                    .and_then(|l| l.validate().err())
                    .map(|e| {
                        (
                            options::ProjectTab::Labels,
                            tr("Rows and labels", "Rader og etiketter").to_owned(),
                            e.to_string(),
                        )
                    })
                    .or_else(|| {
                        rules
                            .status_names
                            .as_ref()
                            .and_then(|v| v.validate().err())
                            .map(|e| {
                                (
                                    options::ProjectTab::Status,
                                    tr("Status names", "Statusnavn").to_owned(),
                                    e.to_string(),
                                )
                            })
                    })
                    .or_else(|| {
                        terms::problem(&rules.terms).map(|(i, reason)| {
                            (
                                options::ProjectTab::Terms,
                                tr_format!("Terminology · Row {}", "Terminologi · Rad {}", i + 1),
                                reason.to_owned(),
                            )
                        })
                    });
                (
                    invalid,
                    pending,
                    self.plan.as_ref().is_some_and(SavePlan::updates),
                )
            },
            |ui, (invalid, pending, update)| {
                if showing {
                    let back = ui.add(chrome::primary(tr("Back", "Tilbake"))).clicked();
                    studio.drafts.footer_status(
                        ui,
                        tr(
                            "Preview of project settings",
                            "Forhåndsvisning av prosjektinnstillinger",
                        ),
                        false,
                    );
                    return (false, back, false, false);
                }
                let label = if update {
                    tr("Review Changes", "Se gjennom endringer")
                } else {
                    tr("Save Project", "Lagre prosjekt")
                };
                let save = ui
                    .add_enabled(invalid.is_none(), chrome::primary(label))
                    .on_hover_text(if update {
                        tr(
                            "Review changes to the Markdown files before saving.",
                            "Se endringer i Markdown-filene før lagring.",
                        )
                    } else {
                        tr(
                            "Save the project file only. Documents stay unchanged.",
                            "Lagre bare prosjektfilen. Dokumentene forblir uendret.",
                        )
                    })
                    .clicked();
                let back = summary && ui.button(tr("Back", "Tilbake")).clicked();
                let cancel = ui.button(tr("Cancel", "Avbryt")).clicked();
                if pending && invalid.is_some() {
                    studio
                        .drafts
                        .footer_status(ui, tr("Editing…", "Redigerer…"), false);
                } else if let Some((target, field, message)) = invalid {
                    let label = if ui.available_width() < 290. {
                        tr("Fix", "Rett").to_owned()
                    } else {
                        tr_format!("Fix · {field}", "Rett · {field}")
                    };
                    if ui
                        .button(label)
                        .on_hover_text(format!("{field}\n{message}"))
                        .clicked()
                    {
                        fix = Some(target);
                    }
                    studio.drafts.footer_status(ui, &message, true);
                } else {
                    let scope = if update {
                        tr(
                            "Review file changes before saving the project.",
                            "Se gjennom filendringene før du lagrer prosjektet.",
                        )
                    } else {
                        tr(
                            "Project file only · Markdown files stay unchanged",
                            "Bare prosjektfilen lagres · Markdown-filene beholdes",
                        )
                    };
                    studio.drafts.footer_status(ui, scope, false);
                }
                (save, back, cancel, update)
            },
        );
        if let Some(target) = fix {
            tab = target;
            if target == options::ProjectTab::Terms {
                ctx.data_mut(|d| d.insert_temp(egui::Id::unique("find-term-error"), true));
            }
            ctx.request_repaint();
        }
        self.tab = tab;
        let (save, back, cancel, update) = response.inner;
        if showing {
            if toggle || back || response.should_close() {
                self.book = None;
            }
            return (false, false);
        }
        if toggle {
            self.book = Some(Box::new(ReviewPages::load(0, self.preview_book(studio))));
            ctx.request_repaint();
            return (false, false);
        }
        if back || (summary && response.should_close()) {
            self.plan = None;
            self.error.clear();
        } else if save {
            self.error.clear();
            if !summary {
                if let Err(err) = self.prepare(&studio.library) {
                    self.error = err.to_string();
                    return (false, false);
                }
                if self.plan.is_some() {
                    return (false, false);
                }
            }
            if update && studio.library.fixed() != self.data.rules.document_list.as_ref() {
                self.error = tr(
                    "Save the document list first. Review file changes with the new selection.",
                    "Lagre dokumentlisten først. Gjennomgå filendringer med det nye utvalget.",
                )
                .into();
                return (false, false);
            }
            if update {
                match self.review(studio) {
                    Ok(work) => {
                        studio.begin(ctx, work);
                        if studio.job.is_none() {
                            self.error.clone_from(&studio.notice);
                        }
                    }
                    Err(e) => self.error = e.to_string(),
                }
            } else {
                match self.candidate(&studio.library).save() {
                    Ok(()) => {
                        studio.refresh(ctx);
                        return (true, false);
                    }
                    Err(e) => self.error = e.to_string(),
                }
            }
        } else if cancel || response.should_close() {
            return (false, true);
        }
        (false, false)
    }
}
