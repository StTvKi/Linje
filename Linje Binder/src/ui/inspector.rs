use super::*;
use crate::locale::{pick as tr, tr_format};
use crate::{batch::Field, options::common, panels::Task, update::Changes};
use ark_desktop::document::{ContentsDepth, DocumentStyle, PaperSize};

fn source(custom: bool, shared: bool) -> &'static str {
    if custom {
        tr("Custom", "Eget valg")
    } else if shared {
        tr("Project", "Prosjekt")
    } else {
        tr("Document", "Dokument")
    }
}

fn field(
    ui: &mut Ui,
    entries: &[&Entry],
    key: Field,
    changes: &mut Changes,
    read: fn(&Entry) -> &str,
) {
    let label = match key {
        Field::Title => tr("Document name", "Dokumentnavn"),
        Field::Owner => tr("Document owner", "Dokumenteier"),
        _ => key.label(),
    };
    let cells = changes
        .batch
        .rows
        .values()
        .any(|row| row.contains_key(&key));
    let slot = key.slot(changes);
    let value = read(entries[0]);
    let same = entries.iter().all(|e| read(e) == value);
    let author = key == Field::Author;
    let origin = if slot.is_some() {
        tr("Edited", "Redigert")
    } else if cells {
        tr("By file", "Per fil")
    } else if !same {
        tr("Varies", "Varierer")
    } else if author && value.is_empty() && !entries[0].fields.author_name().is_empty() {
        tr("Project", "Prosjekt")
    } else if author
        && entries[0]
            .fields
            .project
            .as_ref()
            .is_some_and(|p| !p.author.is_empty())
    {
        tr("Custom", "Eget valg")
    } else {
        tr("Document", "Dokument")
    };
    let displayed = if key.is_date() {
        crate::library::display_date(value)
    } else {
        value.to_owned()
    };
    let mut buffer = slot.clone().unwrap_or_else(|| {
        if same {
            displayed.clone()
        } else {
            String::new()
        }
    });
    let placeholder = if !same || (entries.len() > 1 && key == Field::Title && value.is_empty()) {
        tr("Multiple values", "Flere verdier")
    } else if author {
        entries[0].fields.author_name()
    } else if key == Field::Title && entries.len() == 1 {
        &entries[0].fields.heading
    } else if key.is_date() {
        crate::locale::dates().hint()
    } else if key == Field::Tags {
        tr("Separate tags with commas", "Skill stikkord med komma")
    } else {
        ""
    };
    ui.push_id(label, |ui| {
        ui.spacing_mut().item_spacing.y = 3.;
        if key != Field::Tags || !same {
            ui.horizontal(|ui| {
                ui.spacing_mut().interact_size.y = 18.;
                ui.label(label);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if !same
                        && ui
                            .add(egui::Button::new(tr("Clear", "Tøm")).frame(false))
                            .on_hover_text(tr(
                                "Clear for all selected files",
                                "Tøm for alle valgte filer",
                            ))
                            .clicked()
                    {
                        *slot = Some(String::new());
                        buffer.clear();
                    }
                    if origin != tr("Document", "Dokument") && slot.is_none() && same {
                        ui.label(RichText::new(origin).small().color(secondary_ink(ui)));
                    }
                });
            });
        }
        let input = egui::TextEdit::singleline(&mut buffer)
            .desired_width(f32::INFINITY)
            .hint_text(if slot.is_some() && !key.is_date() {
                tr("Clear value", "Tøm verdi")
            } else {
                placeholder
            });
        let (edited, today) = if key.is_date() {
            ui.horizontal(|ui| {
                let width = (ui.available_width() - ui.spacing().item_spacing.x - 58.).max(72.);
                let edited = ui.add_sized([width, 22.], input).changed();
                (
                    edited,
                    ui.add_sized([58., 24.], Button::new(tr("Today", "I dag")))
                        .clicked(),
                )
            })
            .inner
        } else {
            let response = ui.add(input);
            let mut edited = response.changed();
            if key == Field::Number
                && let Some(stem) = entries[0].source.path.file_stem()
            {
                let stem = stem.to_string_lossy();
                response
                    .on_hover_text(tr(
                        "Right-click to use the filename.",
                        "Høyreklikk for å bruke filnavnet.",
                    ))
                    .context_menu(|ui| {
                        if ui
                            .button(crate::locale::tr_format!(
                                "Use filename · {stem}",
                                "Bruk filnavn · {stem}"
                            ))
                            .clicked()
                        {
                            buffer = stem.into_owned();
                            edited = true;
                            ui.close();
                        }
                    });
            }
            (edited, false)
        };
        if key.is_date() && same && slot.is_none() && library::ambiguous_date(value) {
            ui.weak(tr(
                "Ambiguous date. Enter YYYY-MM-DD to confirm.",
                "Tvetydig dato. Skriv ÅÅÅÅ-MM-DD for å avklare.",
            ));
        }
        if today {
            buffer = library::today();
        }
        if edited || today {
            *slot = (!same || buffer != displayed).then_some(buffer);
        }
    });
}

fn choice<T: Copy + PartialEq>(
    ui: &mut Ui,
    entries: &[&Entry],
    name: &str,
    slot: &mut Option<T>,
    values: &[T],
    label: fn(T) -> &'static str,
    read: impl Fn(&Entry) -> (T, &'static str),
) {
    let actual = common(entries, |e| read(e).0);
    options::picker(ui, name, slot, values, label, actual);
    let status = if slot.is_some() {
        tr("Document override · Edited", "Eget dokumentvalg · Redigert")
    } else {
        common(entries, |e| read(e).1).unwrap_or(tr("Different sources", "Ulike kilder"))
    };
    if status != tr("Document", "Dokument") {
        ui.label(RichText::new(status).small().color(secondary_ink(ui)));
    }
}

fn layout_source(e: &Entry, i: usize) -> &'static str {
    let project = e.source.project.as_ref().is_some_and(|p| {
        let r = &p.rules;
        [
            r.style.is_some(),
            r.paper.is_some(),
            r.landscape.is_some(),
            r.numbered.is_some(),
            r.contents.is_some(),
            r.contents_depth.is_some(),
        ][i]
    });
    source(
        e.fields
            .layout_overrides
            .get(i)
            .copied()
            .unwrap_or(e.fields.custom_contents_depth),
        project,
    )
}

fn checkbox(
    ui: &mut Ui,
    entries: &[&Entry],
    name: &str,
    slot: &mut Option<bool>,
    read: impl Fn(&Entry) -> (bool, &'static str),
) {
    let current = common(entries, |e| read(e).0);
    let effective = slot.or(current);
    let mut checked = effective.unwrap_or(false);
    let status = if slot.is_some() {
        tr("Custom", "Eget valg")
    } else {
        common(entries, |e| read(e).1).unwrap_or(tr("Different sources", "Ulike kilder"))
    };
    ui.horizontal_wrapped(|ui| {
        if ui
            .add(egui::Checkbox::new(&mut checked, name).indeterminate(effective.is_none()))
            .on_hover_text(status)
            .changed()
        {
            *slot = (current != Some(checked)).then_some(checked);
        }
        if effective.is_none() {
            ui.weak(tr("Varies", "Varierer"));
        }
    });
}

impl Changes {
    pub(crate) fn edited_sections(&self) -> [bool; 7] {
        let mut edited = [
            self.follow_layout
                || self.style.is_some()
                || self.measures.is_some()
                || self.measure_edits.iter().any(Option::is_some)
                || self.paper.is_some()
                || self.landscape.is_some(),
            self.follow_layout
                || self.cover.is_some()
                || self.contents.is_some()
                || self.contents_depth.is_some()
                || self.numbered.is_some(),
            self.header.is_some()
                || self.footer.is_some()
                || self.follow_header
                || self.follow_footer,
            self.name.is_some()
                || self.author.is_some()
                || self.owner.is_some()
                || self.number.is_some()
                || self.revision.is_some()
                || self.revision_date.is_some()
                || self.document_control.is_some()
                || self.status.is_some()
                || self.approved_by.is_some()
                || self.approval_date.is_some()
                || self.valid_from.is_some()
                || self.review_date.is_some()
                || self.labels.is_some()
                || self.project_labels
                || self.table != control::Table::Keep,
            self.log != control::Table::Keep || self.has_log_edits(),
            self.document_language.is_some() || self.date_format.is_some(),
            self.tags.is_some(),
        ];
        // Opening a draft and marking the parent must both include its layout subgroups.
        edited[0] |= edited[1] || edited[2];
        for field in self.batch.rows.values().flat_map(|r| r.keys()) {
            let section = match field {
                Field::Tags => 6,
                _ => 3,
            };
            edited[section] = true;
        }
        edited
    }
}

fn output_choice<T: Copy + PartialEq>(
    ui: &mut Ui,
    label: &str,
    draft: &mut Option<crate::update::Setting<T>>,
    inherited_value: Option<(&str, T)>,
    current: Option<(Option<T>, bool)>,
    options: &[T],
    name: fn(T) -> &'static str,
) {
    use crate::update::Setting;
    ui.label(label);
    let inherited = inherited_value.map_or_else(
        || {
            let auto = tr("Automatic", "Automatisk");
            current
                .and_then(|(value, _)| value)
                .map_or_else(|| auto.to_owned(), |v| format!("{auto} · {}", name(v)))
        },
        |(source, value)| format!("{source} · {}", name(value)),
    );
    let shown = match draft {
        Some(Setting::Value(value)) => name(*value).to_owned(),
        Some(Setting::Inherit) => inherited.clone(),
        None => match current {
            None => tr("Multiple values", "Flere verdier").to_owned(),
            Some((Some(value), true)) => name(value).to_owned(),
            _ => inherited.clone(),
        },
    };
    egui::ComboBox::from_id_salt(label)
        .width(ui.available_width().min(252.))
        .selected_text(&shown)
        .show_ui(ui, |ui| {
            if ui
                .selectable_label(shown == inherited, &inherited)
                .clicked()
            {
                *draft = if current.is_some_and(|(_, custom)| !custom) {
                    None
                } else {
                    Some(Setting::Inherit)
                };
            }
            for &value in options {
                if ui
                    .selectable_label(shown == name(value), name(value))
                    .clicked()
                {
                    *draft = if current == Some((Some(value), true)) {
                        None
                    } else {
                        Some(Setting::Value(value))
                    };
                }
            }
        });
}

fn document_cover(ui: &mut Ui, entries: &[&Entry], changes: &mut Changes) {
    use crate::update::CoverChange;
    let first = entries[0];
    let mut layout = first.layout.clone();
    layout.paper = changes.paper.unwrap_or(layout.paper);
    layout.landscape = changes.landscape.unwrap_or(layout.landscape);
    let initial = &first.front.cover;
    let mixed = entries.iter().any(|e| {
        e.front.cover.enabled != initial.enabled || e.front.cover.imported() != initial.imported()
    });
    let label = match &changes.cover {
        Some(CoverChange::Pdf(link)) => &link.path,
        Some(CoverChange::Off) => tr("Off", "Av"),
        Some(CoverChange::Generated) => tr("Generated", "Generert"),
        None if mixed => tr("Varies", "Varierer"),
        None if !initial.enabled => tr("Off", "Av"),
        None => initial
            .pdf
            .as_ref()
            .map_or(tr("Generated", "Generert"), |link| link.path.as_str()),
    };
    ui.add(egui::Label::new(tr_format!("Title page · {label}", "Tittelside · {label}")).truncate())
        .on_hover_text(label);
    ui.horizontal_wrapped(|ui| {
        if ui
            .button(tr("Use PDF cover…", "Bruk PDF-forside…"))
            .clicked()
            && let Some(link) = ark_desktop::page_layout::choose_cover(None, &layout)
        {
            changes.cover = Some(CoverChange::Pdf(link));
        }
        if let Some(link) = ark_desktop::cover::folio::design(
            ui,
            ark_desktop::cover::folio::Target::Studio,
            None,
            &layout,
            changes.style.unwrap_or(first.style),
            entries.iter().map(|e| &e.source.path).collect::<Vec<_>>(),
            (&changes.cover, initial),
        ) {
            changes.cover = Some(CoverChange::Pdf(link));
        }
        if (mixed || initial.pdf.is_some() || matches!(changes.cover, Some(CoverChange::Pdf(_))))
            && ui
                .link(tr("Use generated title", "Bruk generert tittelside"))
                .clicked()
        {
            changes.cover = Some(CoverChange::Generated);
        }
        if (mixed || initial.enabled || changes.cover.is_some())
            && ui.link(tr("No cover", "Ingen forside")).clicked()
        {
            changes.cover = Some(CoverChange::Off);
        }
        if changes.cover.is_some() && ui.link(tr("Reset", "Tilbakestill")).clicked() {
            changes.cover = None;
        }
    });
    ui.separator();
}

fn properties(
    ui: &mut Ui,
    sections: &mut options::Sections,
    entries: &[&Entry],
    c: &mut Changes,
    preview: Option<&Preview>,
) -> Option<Task> {
    let project = entries[0].source.project.as_deref();
    let mut more = None;
    let edited = c.edited_sections();
    sections.section(
        ui,
        0,
        &options::title(tr("Page layout", "Sideoppsett"), edited[0]),
        true,
        |ui| {
            ui.spacing_mut().item_spacing.y = 3.;
            if project.is_some()
                && (c.follow_layout || entries.iter().any(|e| e.fields.has_layout_overrides()))
                && ui
                    .checkbox(
                        &mut c.follow_layout,
                        tr(
                            "Follow project layout and structure",
                            "Følg prosjektets oppsett og struktur",
                        ),
                    )
                    .changed()
                && c.follow_layout
            {
                c.style = None;
                c.measures = None;
                c.measure_edits = Default::default();
                c.paper = None;
                c.landscape = None;
                c.numbered = None;
                c.contents = None;
                c.contents_depth = None;
            }
            if !c.follow_layout {
                options::match_layout(ui, entries, c, false);
                let previous = c.style;
                choice(
                    ui,
                    entries,
                    tr("Document style", "Dokumentstil"),
                    &mut c.style,
                    &DocumentStyle::ALL,
                    DocumentStyle::label,
                    |e| (e.style, layout_source(e, 0)),
                );
                if c.style != previous {
                    c.measures = c.style.map(|_| Default::default());
                }
                choice(
                    ui,
                    entries,
                    tr("Paper size", "Papirstørrelse"),
                    &mut c.paper,
                    &PaperSize::ALL,
                    PaperSize::label,
                    |e| (e.size, layout_source(e, 1)),
                );
                checkbox(
                    ui,
                    entries,
                    tr("Landscape", "Liggende"),
                    &mut c.landscape,
                    |e| (e.layout.landscape, layout_source(e, 2)),
                );
                options::spacing(ui, &mut c.measures, entries);
                options::adjust_measures(ui, c, entries);
            }
            ui.separator();
            egui::CollapsingHeader::new(options::title(
                tr("Document structure", "Dokumentstruktur"),
                edited[1],
            ))
            .id_salt("document-structure")
            .default_open(true)
            .show(ui, |ui| {
                document_cover(ui, entries, c);
                if !c.follow_layout {
                    let previous = c.contents;
                    checkbox(
                        ui,
                        entries,
                        tr("Contents", "Innholdsfortegnelse"),
                        &mut c.contents,
                        |e| (e.front.contents, layout_source(e, 4)),
                    );
                    if c.contents
                        .unwrap_or_else(|| entries.iter().any(|e| e.front.contents))
                    {
                        choice(
                            ui,
                            entries,
                            tr("Include through", "Ta med til og med"),
                            &mut c.contents_depth,
                            &ContentsDepth::ALL,
                            ContentsDepth::label,
                            |e| (e.front.contents_depth, layout_source(e, 5)),
                        );
                    } else if c.contents != previous {
                        c.contents_depth = None;
                    }
                    checkbox(
                        ui,
                        entries,
                        tr("Number headings", "Nummerer overskrifter"),
                        &mut c.numbered,
                        |e| (e.numbered, layout_source(e, 3)),
                    );
                }
            });
            ui.separator();
            for (header, label, section) in [
                (true, tr("Header", "Topptekst"), Task::Header),
                (false, tr("Footer", "Bunntekst"), Task::Footer),
            ] {
                let (value, follow) = if header {
                    (&c.header, c.follow_header)
                } else {
                    (&c.footer, c.follow_footer)
                };
                if !header {
                    ui.separator();
                }
                let origin = if follow {
                    tr("Project", "Prosjekt")
                } else if value.is_some() {
                    tr("Edited", "Redigert")
                } else {
                    common(entries, |e| {
                        let custom = if header {
                            e.fields.custom_header
                        } else {
                            e.fields.custom_footer
                        };
                        let shared = e.source.project.as_ref().is_some_and(|p| {
                            p.values.on_pages
                                || if header {
                                    p.rules.header.is_some()
                                } else {
                                    p.rules.footer.is_some()
                                }
                        });
                        source(custom, shared)
                    })
                    .unwrap_or(tr("Mixed", "Blandet"))
                };
                egui::CollapsingHeader::new(options::title(label, value.is_some() || follow))
                    .id_salt(("page-margin", header))
                    .default_open(true)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if project.is_some() || value.is_some() {
                                ui.label(RichText::new(origin).small().color(secondary_ink(ui)));
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.button(tr("Edit…", "Rediger…")).clicked() {
                                    more = Some(section);
                                }
                            });
                        });
                        // Take linked values from the same resolved output as the page, including unapproved edits.
                        if let Some(p) = preview {
                            let m = &p.margins[usize::from(!header)];
                            let summary = m
                                .evaluate(
                                    tr("Date", "Dato"),
                                    tr("Page number", "Sidetall"),
                                    tr("Page count", "Antall sider"),
                                    tr("Filename", "Filnavn"),
                                )
                                .into_iter()
                                .filter(|t| !t.is_empty())
                                .collect::<Vec<_>>()
                                .join("   ·   ");
                            if summary.is_empty() {
                                ui.weak(tr("Empty", "Tom"));
                            } else {
                                line(ui, &summary).on_hover_text(&summary);
                            }
                        }
                    });
            }
        },
    );
    sections.section(
        ui,
        3,
        &options::title(tr("Document control", "Dokumentstyring"), edited[3]),
        true,
        |ui| {
            output_choice(
                ui,
                tr("Formal approval", "Formell godkjenning"),
                &mut c.document_control,
                common(entries, |e| !e.fields.project_control_off).map(|value| {
                    (
                        if project.is_some() {
                            tr("Project", "Prosjekt")
                        } else {
                            tr("Default", "Standard")
                        },
                        value,
                    )
                }),
                common(entries, |e| {
                    (
                        Some(e.fields.managed()),
                        e.fields.document_control.is_some(),
                    )
                }),
                &[true, false],
                |on| if on { tr("On", "På") } else { tr("Off", "Av") },
            );

            options::table_choice(
                ui,
                tr("Control table", "Dokumentstyringstabell"),
                c,
                entries,
                false,
            );
            ui.separator();
            field(ui, entries, Field::Title, c, |e| &e.fields.name);
            if entries.len() == 1 {
                field(ui, entries, Field::Number, c, |e| &e.fields.number);
            }
            field(ui, entries, Field::Revision, c, |e| &e.fields.revision);
            field(ui, entries, Field::RevisionDate, c, |e| {
                &e.fields.revision_date
            });
            field(ui, entries, Field::Author, c, |e| &e.fields.author);
            field(ui, entries, Field::Owner, c, |e| &e.fields.owner);
            let controlled = entries
                .iter()
                .copied()
                .filter(|e| c.managed(&e.fields))
                .collect::<Vec<_>>();
            if !controlled.is_empty() {
                if controlled.len() < entries.len() {
                    ui.weak(tr_format!(
                        "Status applies to {} of {} files",
                        "Status gjelder {} av {} filer",
                        controlled.len(),
                        entries.len()
                    ));
                }
                let entries = controlled.as_slice();
                if entries.len() > 1
                    && c.batch
                        .rows
                        .values()
                        .any(|row| row.contains_key(&Field::Status))
                {
                    ui.weak(tr("Status set by file", "Status angitt per fil"));
                }
                if entries.iter().any(|e| e.changed) && c.status.is_none() {
                    ui.weak(tr(
                        "Changes need approval.",
                        "Endringer krever godkjenning.",
                    ));
                }
                options::status_picker(ui, c, entries);
            } else if (c.status.is_some() || c.approved_by.is_some() || c.approval_date.is_some())
                && ui
                    .link(tr(
                        "Discard pending status edit",
                        "Forkast påbegynt statusendring",
                    ))
                    .clicked()
            {
                c.status = None;
                c.approved_by = None;
                c.approval_date = None;
            }
            if c.batch.has_inactive_status(entries, c)
                && ui
                    .link(tr(
                        "Discard status edits for uncontrolled files",
                        "Forkast statusendringer for filer uten dokumentstyring",
                    ))
                    .clicked()
            {
                let shared = c.shared();
                c.batch.discard_inactive_status(entries, &shared);
            }
            field(ui, entries, Field::ValidFrom, c, |e| &e.fields.valid_from);
            field(ui, entries, Field::ReviewDate, c, |e| &e.fields.review_date);
            ui.separator();
            if ui
                .link(tr("Rows and labels…", "Rader og etiketter…"))
                .clicked()
            {
                more = Some(Task::Table);
            }
        },
    );
    sections.section(
        ui,
        4,
        &options::title(tr("Change log", "Endringslogg"), edited[4]),
        true,
        |ui| {
            options::table_choice(ui, tr("Placement", "Plassering"), c, entries, true);
            if options::panel_action(ui, tr("Edit entries…", "Rediger oppføringer…")).clicked()
            {
                more = Some(Task::Log);
            }
        },
    );
    sections.section(
        ui,
        5,
        &options::title(tr("Language & dates", "Språk og datoer"), edited[5]),
        true,
        |ui| {
            use crate::library::{DocumentDates, DocumentLanguage};
            output_choice(
                ui,
                tr("Document language", "Dokumentspråk"),
                &mut c.document_language,
                project
                    .and_then(|p| p.rules.document_language)
                    .map(|v| (tr("Project", "Prosjekt"), v)),
                common(entries, |e| {
                    (e.fields.document_language, e.fields.override_language)
                }),
                &DocumentLanguage::ALL,
                DocumentLanguage::label,
            );
            output_choice(
                ui,
                tr("Date format in document", "Datoformat i dokumentet"),
                &mut c.date_format,
                project
                    .and_then(|p| p.rules.date_format)
                    .map(|v| (tr("Project", "Prosjekt"), v)),
                common(entries, |e| (e.fields.date_format, e.fields.override_dates)),
                &DocumentDates::ALL,
                DocumentDates::label,
            );
        },
    );
    sections.section(
        ui,
        6,
        &options::title(tr("Tags", "Stikkord"), edited[6]),
        true,
        |ui| {
            field(ui, entries, Field::Tags, c, |e| &e.fields.tags);
        },
    );

    more
}

impl Studio {
    pub(super) fn update_proposal(&mut self, ctx: &Context) {
        if self.job.is_some() || matches!(self.panel, Some(Panel::Review { .. })) {
            return;
        }
        let mut invalid = None;
        let pending = match (&self.panel, self.current, self.selected()) {
            (Some(Panel::Properties(c) | Panel::Task(c, _)), Some(index), Some(entry))
                if self.batch.is_none() =>
            {
                let selected = !self.has_marks() || self.marked.contains(&index);
                let included = match c.batch.scope {
                    batch::Scope::Search => self.search.targets.contains(&index),
                    batch::Scope::Current | batch::Scope::Visible => true,
                    batch::Scope::Pending => selected && entry.changed,
                    batch::Scope::Selection => selected,
                };
                let affected = c.batch.rows.contains_key(&entry.source.path)
                    || c.shared() != Changes::default();
                if included && affected {
                    if let Err(error) = c
                        .validate()
                        .and_then(|()| c.batch.validate(&self.edit_entries(c.batch.scope), c))
                    {
                        // Keep the last complete page while a date or a required
                        // field is incomplete. Never compose an invalid proposal.
                        invalid = Some(error.to_string());
                        None
                    } else {
                        Some(c)
                    }
                } else {
                    None
                }
            }
            _ => None,
        };
        if let Some(error) = invalid
            && self.preview.is_some()
        {
            self.desk.preview_error = Some(error);
            self.desk.preview_pending = true;
            return;
        }
        if pending != self.desk.proposed.as_ref()
            || (self.desk.preview_error.is_some() && self.desk.preview_pending)
        {
            self.desk.proposed = pending.cloned();
            self.desk.preview_pending = true;
            self.desk.preview_error = None;
            self.layout_at =
                Instant::now() + Duration::from_millis(if pending.is_some() { 180 } else { 0 });
        }
        if self.preview.is_some() && !self.desk.preview_pending {
            return;
        }
        if Instant::now() < self.layout_at {
            ctx.request_repaint_after(self.layout_at.saturating_duration_since(Instant::now()));
            return;
        }
        let Some(entry) = self.selected() else { return };
        let next = match pending {
            Some(changes) => Preview::editing(&entry.source, changes, &self.date),
            None => Preview::load_entry(entry, &self.date),
        };
        self.desk.preview_pending = false;
        if let Err(error) = &next
            && pending.is_some()
            && matches!(self.preview, Some(Ok(_)))
        {
            self.desk.preview_error = Some(error.to_string());
            return;
        }
        // Swap the paper and its page textures in the same frame, preserving scroll and zoom.
        self.view.clear();
        self.preview = Some(next.map_err(|e| e.to_string()));
        ctx.request_repaint();
    }

    // Properties lists the editing scope. Review lists only the files ready to write.
    pub(crate) fn file_scope_menu<'a>(
        ui: &mut Ui,
        caption: &str,
        len: usize,
        source: impl Fn(usize) -> &'a Source,
    ) -> egui::Response {
        ui.scope(|ui| {
            ui.spacing_mut().button_padding.x = 18.;
            let response = toolbar::menu_button(ui, Button::new(caption), |ui| {
                ui.set_width(350.);
                let height = ui.text_style_height(&egui::TextStyle::Body);
                egui::ScrollArea::vertical().max_height(245.).show_rows(
                    ui,
                    height,
                    len,
                    |ui, rows| {
                        for index in rows {
                            let file = source(index);
                            line(ui, file.relative.display().to_string())
                                .on_hover_text(file.path.display().to_string());
                        }
                    },
                );
            })
            .response;
            let ink = ui.style().interact(&response).text_color();
            Icon::Down.draw(ui, response.rect.right_center() - vec2(10., 0.), ink);
            response
        })
        .inner
    }

    pub(super) fn inspector(&mut self, ui: &mut Ui) {
        let enabled = ui.is_enabled();
        let active = matches!(
            self.panel,
            Some(Panel::Properties(_) | Panel::Task(..) | Panel::Review { project: None, .. })
        );
        let mut changes = match &self.panel {
            Some(
                Panel::Properties(c)
                | Panel::Task(c, _)
                | Panel::Review {
                    changes: c,
                    project: None,
                    ..
                },
            ) => c.clone(),
            _ => Box::default(),
        };
        // A picker or status shortcut can open the panel between frames.
        // Capture the initial scope before any typing or recovery checkpoint.
        if enabled && let Some(panel @ Panel::Properties(_)) = &self.panel {
            self.drafts.start(panel);
        }
        let mut sections = std::mem::take(&mut self.desk.sections);
        let mut review = false;
        let mut cancel = false;
        let mut files = false;
        let mut task = None;
        let scope = changes.batch.scope;
        let pending = scope == batch::Scope::Pending;
        let temporary = self.batch.is_some();
        let entries = self.edit_entries(scope);
        let n = entries.len();
        let omitted = self.gaps(scope, false).len();
        let caption = match scope {
            _ if omitted > 0 => {
                tr_format!(
                    "{n} available · {omitted} omitted",
                    "{n} tilgjengelige · {omitted} utelatt"
                )
            }
            batch::Scope::Pending => {
                tr_format!("Awaiting approval · {n}", "Venter på godkjenning · {n}")
            }
            batch::Scope::Search => tr_format!("Search scope · {n}", "Søkeområde · {n}"),
            batch::Scope::Current => tr("Current document only", "Bare gjeldende dokument").into(),
            batch::Scope::Visible => {
                tr_format!("Visible documents · {n}", "Synlige dokumenter · {n}")
            }
            _ if temporary => tr_format!("Temporary batch · {n}", "Engangsjobb · {n}"),
            _ if !self.has_marks() && !self.group_active() && n == 1 => {
                tr("Current document", "Gjeldende dokument").into()
            }
            _ if self.has_marks() && n > 1 && !changes.batch.rows.is_empty() => {
                tr_format!("Selected files · {n}", "Valgte filer · {n}")
            }
            _ if self.has_marks() && n > 1 => {
                tr_format!(
                    "Changes apply to all {n} selected files.",
                    "Endringene gjelder alle {n} valgte filer."
                )
            }
            _ => self.scope_caption(),
        };
        ui.horizontal(|ui| {
            chrome::section(ui, tr("Properties", "Egenskaper"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let target = if active && self.drafts.dirty() {
                    tr("Markdown · Draft", "Markdown · Utkast")
                } else {
                    "Markdown"
                };
                line(ui, RichText::new(target).small().color(secondary_ink(ui))).on_hover_text(tr(
                    "Review and confirm to update the Markdown files. Project settings stay unchanged.",
                    "Se gjennom og bekreft for å oppdatere Markdown-filene. Prosjektinnstillingene beholdes.",
                ));
            });
        });
        if n == 0 {
            ui.weak(caption);
        } else {
            Self::file_scope_menu(ui, &caption, n, |i| &entries[i].source)
                .on_hover_text(tr("Show files", "Vis filer"));
        }
        if n > 1 && !pending {
            if temporary || self.group_active() || scope == batch::Scope::Visible {
                ui.label(tr(
                    "Shared settings for all listed files",
                    "Felles innstillinger for alle i listen",
                ));
            }
            if options::panel_action(ui, tr("Edit by file…", "Rediger per fil…")).clicked() {
                task = Some(Task::Cells);
            }
            if !changes.batch.rows.is_empty() {
                ui.weak(tr(
                    "Values set by file override shared values.",
                    "Verdier per fil overstyrer felles verdier.",
                ));
            }
        } else if n == 1 {
            line(
                ui,
                RichText::new(entries[0].source.relative.display().to_string()).strong(),
            )
            .on_hover_text(entries[0].source.path.display().to_string());
        }
        ui.separator();
        if n == 0 {
            ui.weak(tr(
                "Select documents to see their properties.",
                "Velg dokumenter for å se egenskapene.",
            ));
            self.desk.sections = sections;
            return;
        }
        ui.spacing_mut().interact_size.y = 24.;
        ui.spacing_mut().indent = 9.;
        ui.spacing_mut().item_spacing.y = 3.;
        ui.visuals_mut().indent_has_left_vline = false;
        let sync = entries[0].source.project.is_some();
        let height = (ui.available_height()
            - if active {
                if temporary { 114. } else { 82. }
            } else if sync {
                45.
            } else {
                8.
            })
        .max(60.);
        egui::ScrollArea::vertical()
            .id_salt("properties")
            .max_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_max_width((ui.available_width() - 6.).max(170.));
                ui.push_id((&entries[0].source.path, n), |ui| {
                    if pending {
                        options::approval_inputs(ui, &mut changes, false);
                        ui.weak(tr(
                            "Check the finished pages before approving.",
                            "Sjekk de ferdige sidene før godkjenning.",
                        ));
                        if n > 1 {
                            ui.separator();
                            for e in &entries {
                                ui.label(e.source.relative.display().to_string());
                            }
                        }
                    } else {
                        let preview = if n == 1
                            && !temporary
                            && !self.desk.preview_pending
                            && self.desk.preview_error.is_none()
                            && self
                                .selected()
                                .is_some_and(|e| e.source.path == entries[0].source.path)
                        {
                            self.preview.as_ref().and_then(|v| v.as_ref().ok())
                        } else {
                            None
                        };
                        task =
                            properties(ui, &mut sections, &entries, &mut changes, preview).or(task);
                    }
                });
            });
        let shared = changes.shared();
        let rows = changes.batch.rows.len();
        let edited = rows > 0 || shared != Changes::default();
        let special = temporary || scope != batch::Scope::Selection;
        if edited || special || sync {
            ui.separator();
            let error = changes
                .validate()
                .and_then(|()| changes.batch.validate(&entries, &changes))
                .err();
            ui.horizontal_wrapped(|ui| {
                if edited {
                    review = ui
                        .add_enabled(
                            error.is_none(),
                            chrome::primary(if pending {
                                tr("Review Pages", "Gjennomgå sider")
                            } else {
                                tr("Review Changes", "Se gjennom endringer")
                            }),
                        )
                        .on_hover_text(tr(
                            "Check the proposed changes before writing to the Markdown files.",
                            "Kontroller endringene før de skrives til Markdown-filene.",
                        ))
                        .clicked();
                } else if sync {
                    review = ui
                        .button(tr(
                            "Review project updates",
                            "Gjennomgå prosjektoppdateringer",
                        ))
                        .on_hover_text(tr(
                            "Compare the selected Markdown files with saved project settings",
                            "Sammenlign valgte Markdown-filer med lagrede prosjektinnstillinger",
                        ))
                        .clicked();
                }
                if special || edited {
                    cancel = ui
                        .button(if !edited && !temporary {
                            tr("Done", "Ferdig")
                        } else {
                            tr("Cancel", "Avbryt")
                        })
                        .clicked();
                }
            });
            if let Some(err) = error {
                line(
                    ui,
                    RichText::new(err.to_string())
                        .small()
                        .color(chrome::ink(ui, "error")),
                )
                .on_hover_text(err.to_string());
            } else if rows > 0 {
                let text = if changes.batch.only_rows(&shared) {
                    tr_format!("{rows} of {n} files edited", "{rows} av {n} filer redigert")
                } else {
                    tr_format!(
                        "All {n} files · {rows} with cell edits",
                        "Alle {n} filer · {rows} med celleendringer"
                    )
                };
                line(ui, text).on_hover_text(tr(
                    "Cell edits take priority over shared values.",
                    "Celleendringer har prioritet over felles verdier.",
                ));
            }
            if temporary {
                files = ui.button(tr("Change Files", "Bytt filer")).clicked();
            }
        }
        self.desk.sections = sections;
        if !enabled {
            return;
        }
        if !edited && !special && task.is_none() && !review {
            if active {
                self.panel = None;
                self.drafts.finish(&mut self.notice);
            }
            return;
        }
        if !active {
            self.drafts.start(&Panel::Properties(Box::default()));
        }
        let panel = match task {
            Some(t) => Panel::Task(changes, t),
            None => Panel::Properties(changes),
        };
        self.checkpoint_form(&panel);
        self.panel = Some(panel);
        if files || cancel || ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            if self.drafts.dirty() {
                self.drafts.prompt = Some(if files {
                    drafts::Prompt::ChangeFiles(false)
                } else {
                    drafts::Prompt::Cancel
                });
            } else {
                self.drafts.finish(&mut self.notice);
                self.panel = files.then_some(Panel::Pick(false));
            }
        } else if review && let Some(Panel::Properties(c)) = &self.panel {
            self.begin(ui.ctx(), Work::Review(self.edit_targets(c), *c.clone()));
        }
    }
}
