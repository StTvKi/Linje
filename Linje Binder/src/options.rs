use crate::locale::{pick as tr, tr_format};
use crate::{
    Entry, Stage, chrome,
    control::{Labels, Table},
    template,
    update::Changes,
};
use ark_desktop::{
    document::{ContentsDepth, DocumentStyle, MarginFields, PageLayout, PaperSize},
    page_layout::{self, DisclosureGroup},
};
use eframe::egui::{self, Ui};

pub(super) fn column<R>(ui: &mut Ui, width: f32, body: impl FnOnce(&mut Ui) -> R) -> R {
    ui.allocate_ui_with_layout(
        egui::vec2(width.max(35.), 24.),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_width(width.max(35.));
            body(ui)
        },
    )
    .inner
}

pub type Sections = DisclosureGroup<u8>;

pub fn common<T: PartialEq>(entries: &[&Entry], value: impl Fn(&Entry) -> T) -> Option<T> {
    let first = value(entries.first()?);
    entries
        .iter()
        .skip(1)
        .all(|e| value(e) == first)
        .then_some(first)
}

pub fn picker<T: PartialEq + Copy>(
    ui: &mut Ui,
    name: &str,
    slot: &mut Option<T>,
    values: &[T],
    label: fn(T) -> &'static str,
    current: Option<T>,
) {
    let text = slot.or(current).map_or(tr("Varies", "Varierer"), label);
    value_picker(ui, name, slot, values, label, current, text);
}

fn value_picker<T: PartialEq + Copy>(
    ui: &mut Ui,
    name: &str,
    slot: &mut Option<T>,
    values: &[T],
    label: fn(T) -> &'static str,
    current: Option<T>,
    text: &str,
) {
    let selected = slot.or(current);
    chrome::setting_row(ui, name, |ui| {
        let combo = egui::ComboBox::from_id_salt(name)
            .width(if ui.available_width() < 350. {
                119.
            } else {
                168.
            })
            .truncate()
            .selected_text(text)
            .show_ui(ui, |ui| {
                for &value in values {
                    if ui
                        .selectable_label(selected == Some(value), label(value))
                        .clicked()
                    {
                        *slot = Some(value);
                    }
                }
            });
        (combo.response.on_hover_text(text), false)
    });
}

pub fn title(label: &str, active: bool) -> String {
    if active {
        format!("{label}  •")
    } else {
        label.into()
    }
}

pub fn approval_inputs(ui: &mut Ui, c: &mut Changes, multiple: bool) {
    let narrow = ui.available_width() < 400.;
    if narrow {
        ui.label(tr("Approved by", "Godkjent av"));
    }
    ui.horizontal(|ui| {
        if !narrow {
            column(ui, 90., |ui| ui.label(tr("Approved by", "Godkjent av")));
        }
        let mut name = c.approved_by.clone().unwrap_or_default();
        if ui
            .add(
                egui::TextEdit::singleline(&mut name)
                    .desired_width(ui.available_width())
                    .hint_text(if multiple {
                        tr("One name or edit by file", "Ett navn eller rediger per fil")
                    } else {
                        tr(
                            "Approver’s name (required)",
                            "Navn på den som godkjenner (påkrevd)",
                        )
                    }),
            )
            .changed()
        {
            c.approved_by = (!name.is_empty()).then_some(name);
        }
    });
    if narrow {
        ui.label(tr("Approval date", "Godkjenningsdato"));
    }
    ui.horizontal(|ui| {
        if !narrow {
            column(ui, 90., |ui| {
                ui.label(tr("Approval date", "Godkjenningsdato"))
            });
        }
        let day = c.approval_date.get_or_insert_default();
        // Place the button first so the field, including its margins, fits
        // the remaining space without widening the dialog on each frame.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(tr("Today", "I dag")).clicked() {
                *day = crate::library::today();
            }
            ui.add(
                egui::TextEdit::singleline(day)
                    .desired_width(f32::INFINITY)
                    .hint_text(crate::locale::dates().hint()),
            );
        });
    });
}

pub fn status_picker(ui: &mut Ui, c: &mut Changes, entries: &[&Entry]) {
    let entry = entries.first().filter(|_| entries.len() == 1).copied();
    let previous = c.status;
    // A file awaiting renewed approval must never appear as approved.
    let current = common(entries, |e| {
        (!e.changed && e.fields.managed()).then_some(e.fields.status)
    })
    .flatten();
    let text = c.status.map(Stage::display).unwrap_or_else(|| {
        if entries.iter().any(|e| !e.fields.managed()) {
            return tr("Check on review", "Sjekkes ved gjennomgang");
        }
        entries
            .first()
            .filter(|first| entries.iter().all(|e| e.status() == first.status()))
            .map_or(tr("Varies", "Varierer"), |e| e.status())
    });
    value_picker(
        ui,
        "Status",
        &mut c.status,
        &Stage::ALL,
        Stage::display,
        current,
        text,
    );
    if previous != c.status {
        if c.status == Some(Stage::Approved) {
            c.approval_date.get_or_insert_with(crate::library::today);
        } else if c.approval_date.as_deref() == Some(&crate::library::today()) {
            c.approval_date = None;
        }
    }
    if let Some(stage) = c.status
        && let Some(value) = common(entries, |e| {
            let i = stage as usize;
            e.fields
                .status_names
                .as_ref()
                .map_or_else(|| c.output_language(e).status(i), |n| n.display(i))
                .to_owned()
        })
        && value != stage.display()
    {
        ui.weak(tr_format!(
            "In document · {value}",
            "I dokumentet · {value}"
        ));
    }
    if c.status != Some(Stage::Approved)
        && (c.approved_by.is_some()
            || c.approval_date.is_some()
            || c.batch.has_unassigned_approvals())
    {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr(
                "Choose Approved to use the remaining approval details.",
                "Velg Godkjent for å bruke resten av godkjenningsdetaljene.",
            ));
            if ui
                .button(tr(
                    "Clear unused approval details",
                    "Fjern ubrukte godkjenningsdetaljer",
                ))
                .clicked()
            {
                c.approval_date = None;
                c.approved_by = None;
                c.batch.clear_unassigned_approvals();
            }
        });
    }
    match c.status {
        Some(Stage::Approved) => {
            approval_inputs(ui, c, entry.is_none());
            if entry.is_some() {
                ui.weak(tr(
                    "Check the finished pages before approving.",
                    "Sjekk de ferdige sidene før godkjenning.",
                ));
            } else {
                let count = entries
                    .iter()
                    .filter(|e| c.batch.status(&e.source.path, c) == Some(Stage::Approved))
                    .count();
                ui.weak(tr_format!(
                    "Approval selected for {count} of {} files.",
                    "Godkjenning valgt for {count} av {} filer.",
                    entries.len()
                ));
            }
        }
        Some(Stage::Archived) => {
            ui.weak(tr("Removes approval. Archived files stay out of project packages and review reminders.", "Fjerner godkjenning. Arkiverte filer utelates fra prosjektpakker og påminnelser om gjennomgang."));
        }
        Some(Stage::Draft | Stage::Review) => {
            ui.weak(tr(
                "Removes approval. Check the draft option in Project Package before publishing.",
                "Fjerner godkjenning. Sjekk valget for utkast i Prosjektpakke før publisering.",
            ));
        }
        None => (),
    }
}

pub fn table_choice(ui: &mut Ui, name: &str, c: &mut Changes, entries: &[&Entry], log: bool) {
    let editing = log && c.has_log_edits();
    let choice = if log { &mut c.log } else { &mut c.table };
    let local = |e: &Entry| {
        if log {
            Table::placement(e.fields.show_log, e.fields.log_at_end)
        } else {
            Table::placement(e.fields.show_control, false)
        }
    };
    let project = entries.iter().all(|e| e.source.project.is_some());
    let label = |v: Table| {
        if log {
            v.placement_label()
        } else {
            Table::visibility_label(v != Table::Off)
        }
    };
    let inherited = common(entries, |e| {
        let p = e.source.project.as_deref();
        let visible = if editing && e.fields.show_log.is_none() {
            Table::Keep.visible(&e.fields, p, log, true)
        } else {
            Table::Project.visible(&e.fields, p, log, false)
        };
        let end = log
            && p.and_then(|p| p.rules.show_log.map(|_| p.rules.log_at_end))
                .unwrap_or(e.fields.log_last && !e.fields.log_first);
        Table::placement(Some(visible), end).unwrap()
    });
    let rule = entries[0].source.project.as_ref().is_some_and(|p| {
        if log {
            p.rules.show_log.is_some()
        } else {
            p.rules.show_control.is_some()
        }
    });
    let origin = if rule {
        tr("Project", "Prosjekt")
    } else {
        tr("As in file", "Som i filen")
    };
    let mixed = tr("Multiple values", "Flere verdier");
    let follow = format!("{origin} · {}", inherited.map_or(mixed, label));
    let current = common(entries, local);
    let active = match *choice {
        Table::Keep => current,
        Table::Project => Some(None),
        v => Some(Some(v)),
    };
    let text = match active {
        Some(Some(v)) => label(v),
        Some(None) if project => &follow,
        Some(None) => inherited.map_or(mixed, label),
        None => mixed,
    };
    ui.label(name);
    egui::ComboBox::from_id_salt(name)
        .width(ui.available_width().min(252.))
        .selected_text(text)
        .show_ui(ui, |ui| {
            if project && ui.selectable_label(active == Some(None), &follow).clicked() {
                *choice = if current == Some(None) {
                    Table::Keep
                } else {
                    Table::Project
                };
            }
            for v in Table::PLACEMENTS {
                if !log && v == Table::End {
                    continue;
                }
                if ui.selectable_label(text == label(v), label(v)).clicked() {
                    *choice = if current == Some(Some(v)) {
                        Table::Keep
                    } else {
                        v
                    };
                }
            }
        });
}

pub fn panel_action(ui: &mut Ui, title: &str) -> egui::Response {
    ui.add_sized([ui.available_width(), 26.], egui::Button::new(title).wrap())
}

pub fn table_labels(ui: &mut Ui, c: &mut Changes, entries: &[&Entry]) {
    use crate::control::LabelEdits;
    let project = entries[0].source.project.as_deref();
    let defaults = project.and_then(|p| p.rules.labels.as_ref());
    let language = c.output_language(entries[0]);
    let labels_for = |e: &Entry| {
        let mut p = e.fields.clone();
        p.document_language = Some(c.output_language(e));
        Labels::for_document(&p, defaults)
    };
    let first = labels_for(entries[0]);
    let generated = || Labels::for_output(language);
    let mut mix = LabelEdits::default();
    for entry in &entries[1..] {
        first.differences(&labels_for(entry), &mut mix);
    }
    let different_languages = entries.iter().any(|e| c.output_language(e) != language);
    let mixed = mix != LabelEdits::default() || different_languages;
    ui.horizontal_wrapped(|ui| {
        if project.is_some()
            && ui
                .checkbox(
                    &mut c.project_labels,
                    tr(
                        "Use project rows and labels",
                        "Bruk prosjektets rader og etiketter",
                    ),
                )
                .changed()
        {
            c.labels = None;
            c.label_base = None;
            c.label_edits = LabelEdits::default();
            c.reset_label_text = false;
        }
        if project.is_none() {
            ui.strong(tr("Table wording", "Tekst i tabellen"));
        }
        let mut labels = c.labels.clone().unwrap_or_else(|| {
            if c.project_labels {
                defaults.cloned().unwrap_or_else(generated)
            } else {
                first.clone()
            }
        });
        if reset_labels(ui, &mut labels, mixed && !c.reset_label_text, language) {
            c.reset_label_text = mixed && !c.project_labels;
            c.label_edits.text.fill(false);
            c.label_base = c
                .reset_label_text
                .then(|| Box::new(first.reset_for(language)));
            c.labels = Some(labels);
            c.project_labels = false;
        }
    });
    let mut labels = c.labels.clone().unwrap_or_else(|| {
        if c.project_labels {
            defaults.cloned().unwrap_or_else(generated)
        } else {
            first.clone()
        }
    });
    let patch = mixed && !c.project_labels && (c.labels.is_none() || c.label_base.is_some());
    if patch {
        ui.weak(tr(
            "Only edited fields change across the selection.",
            "Bare feltene du endrer, blir felles for utvalget.",
        ));
        if c.reset_label_text {
            mix.text.fill(false);
            if different_languages {
                for e in &entries[1..] {
                    labels
                        .reset_for(language)
                        .differences(&labels.reset_for(c.output_language(e)), &mut mix);
                }
            }
        }
    } else {
        mix = LabelEdits::default();
    }
    let mut edits = c.label_edits.clone();
    let managed = entries.iter().any(|e| c.managed(&e.fields));
    if label_inputs(ui, &mut labels, &first, language, &mix, &mut edits, managed) {
        if patch {
            c.label_base.get_or_insert_with(|| Box::new(first));
            c.label_edits = edits;
        }
        c.labels = Some(labels);
        c.project_labels = false;
    }
}

fn reset_labels(
    ui: &mut Ui,
    labels: &mut Labels,
    mixed: bool,
    language: crate::library::DocumentLanguage,
) -> bool {
    let reset = labels.reset_for(language);
    if ui
        .add_enabled(
            mixed || reset != *labels,
            egui::Button::new(tr("Reset", "Tilbakestill")).frame(false),
        )
        .on_hover_text(tr(
            "Restore default wording. Keep the selected rows.",
            "Gjenopprett standardtekstene og behold valgte rader.",
        ))
        .clicked()
    {
        *labels = reset;
        ui.ctx().request_repaint();
        return true;
    }
    false
}
pub fn edit_margin(
    ui: &mut Ui,
    c: &mut Changes,
    entries: &[&Entry],
    header: bool,
    project: bool,
    combined: bool,
) {
    let (slot, patch, follow) = if header {
        (&mut c.header, &mut c.header_patch, &mut c.follow_header)
    } else {
        (&mut c.footer, &mut c.footer_patch, &mut c.follow_footer)
    };
    let current = entries.first().filter(|_| entries.len() == 1).map(|e| {
        if header {
            template::editable(&e.header, e.fields.header_template.as_ref(), &e.fields)
        } else {
            template::editable(&e.footer, e.fields.footer_template.as_ref(), &e.fields)
        }
    });
    let custom = |e: &&Entry| {
        if header {
            e.fields.custom_header
        } else {
            e.fields.custom_footer
        }
    };
    let any_custom = entries.iter().any(custom);
    let inherited = project && (*follow || (slot.is_none() && !any_custom));
    let multiple = current.is_none();
    let partial = multiple && (slot.is_none() || *patch);
    let mut fields = slot.as_ref().or(current).cloned().unwrap_or_default();
    if project || multiple {
        #[derive(Clone, Copy, PartialEq)]
        enum Mode {
            Inherit,
            Replace,
            Patch,
        }
        let prev = if inherited {
            Mode::Inherit
        } else if partial {
            Mode::Patch
        } else {
            Mode::Replace
        };
        let mut mode = prev;
        let label = |mode| match mode {
            Mode::Inherit => tr("Follow project", "Følg prosjektet"),
            Mode::Replace if multiple => tr("Replace all positions", "Erstatt alle felt"),
            Mode::Replace => tr("Custom", "Egen tekst"),
            Mode::Patch => tr("Update filled positions only", "Endre bare utfylte felt"),
        };
        egui::ComboBox::from_id_salt(("margin-source", header))
            .width(225.)
            .selected_text(label(mode))
            .show_ui(ui, |ui| {
                for choice in [Mode::Inherit, Mode::Replace, Mode::Patch] {
                    if choice == Mode::Inherit && !project || choice == Mode::Patch && !multiple {
                        continue;
                    }
                    ui.selectable_value(&mut mode, choice, label(choice));
                }
            });
        if prev != mode {
            *follow = mode == Mode::Inherit && any_custom;
            *patch = mode == Mode::Patch;
            *slot = match mode {
                Mode::Inherit => None,
                Mode::Patch if slot.is_none() && !project => None,
                _ => Some(fields.clone()),
            };
            ui.ctx().request_repaint();
        }
        if mode == Mode::Inherit {
            if let Some(p) = entries.first().and_then(|e| e.source.project.as_ref()) {
                let rule = if header {
                    &p.rules.header
                } else {
                    &p.rules.footer
                };
                let inherited = rule.as_ref().or(if !any_custom { current } else { None });
                if let Some(m) = inherited {
                    let resolved = entries
                        .first()
                        .filter(|_| !multiple)
                        .and_then(|e| template::for_output(m, &e.fields).ok());
                    let m = resolved.as_ref().unwrap_or(m);
                    let mut any = false;
                    for (where_, value) in [
                        (tr("Left", "Venstre"), &m.left),
                        (tr("Center", "Midtstilt"), &m.center),
                        (tr("Right", "Høyre"), &m.right),
                    ] {
                        if !value.is_empty() {
                            any = true;
                            ui.horizontal_wrapped(|ui| {
                                ui.weak(where_);
                                ui.label(value);
                            });
                        }
                    }
                    if !any {
                        ui.weak(tr("Empty", "Tom"));
                    }
                } else {
                    ui.weak(if p.values.on_pages {
                        tr("Automatic project fields", "Automatiske prosjektfelt")
                    } else {
                        tr("As in file", "Som i filen")
                    });
                }
            }
            return;
        }
    }
    let partial = multiple && (slot.is_none() || *patch);
    let choices = template::fields();
    let changed = if partial || combined {
        page_layout::margin_rows(ui, fields.values_mut(), &choices)
    } else {
        page_layout::margin_settings_with_fields(ui, &mut fields, &[], &choices)
    };
    if changed {
        *follow = false;
        *slot = Some(fields);
        *patch = partial;
    }
}

pub fn layout(
    ui: &mut Ui,
    c: &mut Changes,
    sections: &mut Sections,
    entries: &[&Entry],
    first_chapter: Option<&Entry>,
) {
    let combined = first_chapter.is_some();
    let active = c.measures.is_some()
        || c.style.is_some()
        || c.paper.is_some()
        || c.landscape.is_some()
        || c.numbered.is_some()
        || c.contents.is_some()
        || c.contents_depth.is_some();
    sections.section(
        ui,
        3,
        &title(tr("Page layout", "Sideoppsett"), active),
        true,
        |ui| {
            match_layout(ui, entries, c, combined);
            // The combined PDF uses the first chapter in the chosen reading order.
            let current = if combined {
                first_chapter.as_slice()
            } else {
                entries
            };
            page_options(ui, current, c, combined);
        },
    );
    for (id, name, edited) in [
        (4, tr("Header", "Topptekst"), c.header.is_some()),
        (5, tr("Footer", "Bunntekst"), c.footer.is_some()),
    ] {
        sections.section(ui, id, &title(name, edited), true, |ui| {
            edit_margin(ui, c, entries, id == 4, false, combined)
        });
    }
}

pub fn filename_preview(
    ui: &mut Ui,
    pattern: &mut String,
    entries: &[&Entry],
    ext: &str,
    day: &str,
    beside: bool,
) {
    let n = entries.len();
    ui.collapsing(
        tr_format!(
            "Build names & check files · {n}",
            "Bygg filnavn og sjekk filer · {n}"
        ),
        |ui| {
            let date = crate::locale::dates().filename(day);
            ui.horizontal_wrapped(|ui| {
                for (title, field) in [
                    (tr("Number", "Nummer"), "{document_number}"),
                    (tr("Title", "Tittel"), "{title}"),
                    (tr("Date", "Dato"), date.as_str()),
                    (tr("Filename", "Filnavn"), "{filename}"),
                    (" – ", " - "),
                    ("_", "_"),
                    (tr("Space", "Mellomrom"), " "),
                ] {
                    if ui.button(title).clicked() {
                        pattern.push_str(field);
                    }
                }
                if ui.button(tr("Clear", "Tøm")).clicked() {
                    pattern.clear();
                }
            });
            let mut seen = std::collections::HashSet::new();
            let pending = crate::panels::editing(ui, false);
            egui::ScrollArea::vertical()
                .max_height(140.)
                .show(ui, |ui| {
                    for e in entries {
                        let path = &e.source.path;
                        let src = e.source.relative.display();
                        match template::filename(pattern, path, &e.fields, ext) {
                            Ok(name) => {
                                let key = (
                                    if beside { path.parent() } else { None },
                                    name.to_lowercase(),
                                );
                                if !pending && !seen.insert(key) {
                                    ui.colored_label(
                                        ui.visuals().error_fg_color,
                                        tr_format!(
                                            "Duplicate · {src} → {name}",
                                            "Duplikat · {src} → {name}"
                                        ),
                                    );
                                } else {
                                    ui.label(format!("{src} → {name}"));
                                }
                            }
                            Err(_) if pending => {
                                ui.label(format!("{src} → —"));
                            }
                            Err(err) => {
                                ui.colored_label(
                                    ui.visuals().error_fg_color,
                                    format!("{src} · {err}"),
                                );
                            }
                        }
                    }
                });
        },
    );
}

pub fn filename(
    ui: &mut Ui,
    pattern: &mut String,
    entry: Option<&Entry>,
    extension: &str,
    day: &str,
    combined: bool,
) {
    let (label, original, example) = if combined {
        (
            tr("Combined filename", "Samlet filnavn"),
            tr("First Chapter Filename", "Filnavn på første kapittel"),
            tr("Output", "Resultat"),
        )
    } else {
        (
            tr("Filename", "Filnavn"),
            tr("Original Filename", "Opprinnelig filnavn"),
            tr("First file", "Første fil"),
        )
    };
    let filename_date = crate::locale::dates().filename(day);
    let mut choices = vec![
        (original, "{filename}"),
        (tr("Today's Date", "Dagens dato"), filename_date.as_str()),
    ];
    choices.extend(template::fields());
    let changed = page_layout::template_input(ui, label, pattern, &choices);
    let pending = crate::panels::editing(ui, changed);
    if let Some(e) = entry {
        let name = match template::filename(pattern, &e.source.path, &e.fields, extension) {
            Ok(name) => name,
            Err(error) => {
                if !pending {
                    ark_desktop::dialog::report_error(ui, &error.to_string());
                }
                "—".into()
            }
        };
        ui.add(
            egui::Label::new(egui::RichText::new(format!("{example}  ·  {name}")).weak())
                .truncate(),
        )
        .on_hover_text(name);
    }
}

pub fn match_layout(ui: &mut Ui, entries: &[&Entry], c: &mut Changes, combined: bool) {
    if entries.len() > 1 {
        egui::ComboBox::from_id_salt("match-layout")
            .width(ui.available_width())
            .truncate()
            .selected_text(tr(
                "Match page layout from a document",
                "Hent sideoppsett fra et dokument",
            ))
            .show_ui(ui, |ui| {
                for e in entries {
                    let label = format!(
                        "{}  ·  {}  ·  {}",
                        e.source.relative.display(),
                        e.style.label(),
                        e.size.label()
                    );
                    if ui
                        .selectable_label(false, &label)
                        .on_hover_text(&label)
                        .clicked()
                    {
                        c.style = Some(e.style);
                        c.measures = Some(dimensions(&e.layout));
                        c.paper = Some(e.size);
                        c.landscape = Some(e.layout.landscape);
                        c.numbered = Some(e.numbered);
                        if !combined {
                            c.contents = Some(e.front.contents);
                            c.contents_depth = e.front.contents.then_some(e.front.contents_depth);
                        }
                    }
                }
            });
    }
}

fn page_options(ui: &mut Ui, entries: &[&Entry], c: &mut Changes, combined: bool) {
    let Changes {
        style,
        measures,
        paper,
        landscape,
        numbered,
        contents,
        contents_depth,
        ..
    } = c;
    let mut contents = (!combined).then_some(contents);
    let contents_depth = (!combined).then_some(contents_depth);
    let previous = *style;
    picker(
        ui,
        tr("Style", "Stil"),
        style,
        &DocumentStyle::ALL,
        DocumentStyle::label,
        common(entries, |e| e.style),
    );
    if previous != *style {
        *measures = style.map(|_| PageLayout::default());
    }
    spacing(ui, measures, entries);
    picker(
        ui,
        tr("Paper", "Papir"),
        paper,
        &PaperSize::ALL,
        PaperSize::label,
        common(entries, |e| e.size),
    );
    picker(
        ui,
        tr("Orientation", "Retning"),
        landscape,
        &[false, true],
        |v| {
            if v {
                tr("Landscape", "Liggende")
            } else {
                tr("Portrait", "Stående")
            }
        },
        common(entries, |e| e.layout.landscape),
    );
    let previous_contents = contents.as_deref().copied();
    for (name, slot, numbered_field) in [
        (
            tr("Heading numbers", "Overskriftsnummerering"),
            Some(numbered),
            true,
        ),
        (
            tr("Table of contents", "Innholdsfortegnelse"),
            contents.as_deref_mut(),
            false,
        ),
    ] {
        let Some(slot) = slot else {
            continue;
        };
        picker(
            ui,
            name,
            slot,
            &[true, false],
            |v| if v { tr("On", "På") } else { tr("Off", "Av") },
            common(entries, |e| {
                if numbered_field {
                    e.numbered
                } else {
                    e.front.contents
                }
            }),
        );
    }
    if let Some(depth) = contents_depth {
        if !contents
            .as_deref()
            .copied()
            .flatten()
            .unwrap_or_else(|| entries.iter().any(|e| e.front.contents))
        {
            if previous_contents != contents.as_deref().copied() {
                *depth = None;
            }
            return;
        }
        picker(
            ui,
            tr("Include through", "Ta med til og med"),
            depth,
            &ContentsDepth::ALL,
            ContentsDepth::label,
            common(entries, |e| e.front.contents_depth),
        );
    }
}

fn label_inputs(
    ui: &mut Ui,
    labels: &mut Labels,
    original: &Labels,
    language: crate::library::DocumentLanguage,
    mixed: &crate::control::LabelEdits,
    edits: &mut crate::control::LabelEdits,
    managed: bool,
) -> bool {
    use crate::control::{AUTHOR_ROW, HEADING, STATUS_ROW};
    // Hidden approval labels must be reachable for repair. Hold their
    // visibility steady while a label is being erased and retyped.
    let key = ui.scope_id().with("approval-labels");
    let approval_rows = managed
        || if crate::panels::editing(ui, false) {
            ui.data(|d| d.get_temp::<bool>(key)).unwrap_or(false)
        } else {
            let invalid = labels.validate().is_err();
            ui.data_mut(|d| d.insert_temp(key, invalid));
            invalid
        };
    let mut visible = labels.visible_rows();
    let mut changed = false;
    let mut input =
        |ui: &mut Ui, i: usize, label: &str, value: &mut String, flag: Option<&mut bool>| {
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    let enabled = column(ui, 157_f32.min(ui.available_width() * 0.48), |ui| {
                        if let Some(on) = flag {
                            let varies = mixed.checked[i] && !edits.checked[i];
                            if varies {
                                *on = false;
                            }
                            if ui
                                .add(egui::Checkbox::new(on, label).indeterminate(varies))
                                .changed()
                            {
                                edits.checked[i] = true;
                                changed = true;
                                if value.trim().trim_end_matches(':').trim().is_empty() {
                                    *value = label.to_owned();
                                }
                            } else if varies {
                                return None;
                            }
                            Some(*on)
                        } else {
                            ui.label(label);
                            Some(true)
                        }
                    });
                    let varies = mixed.text[i]
                        && !edits.text[i]
                        && !((STATUS_ROW..HEADING).contains(&i)
                            && edits.checked[i]
                            && mixed.checked[i]);
                    let mut blank = String::new();
                    let hint = if varies {
                        tr("Multiple values", "Flere verdier")
                    } else {
                        ""
                    };
                    let edit =
                        egui::TextEdit::singleline(if varies { &mut blank } else { &mut *value })
                            .id_salt("word")
                            .hint_text(hint)
                            .desired_width(ui.available_width().min(320.));
                    let response = ui.add_enabled(enabled == Some(true), edit);
                    if response.changed() {
                        crate::panels::editing(ui, true);
                        if varies {
                            *value = blank;
                        }
                        edits.text[i] = true;
                        changed = true;
                    }
                    let prior = original.wording(i);
                    if !varies && (value != prior || mixed.text[i] && edits.text[i]) {
                        ui.painter().circle_filled(
                            response.rect.left_center() - egui::vec2(5., 0.),
                            2.,
                            ui.visuals().strong_text_color(),
                        );
                        let old = if mixed.text[i] {
                            tr("Multiple values", "Flere verdier")
                        } else {
                            prior
                        };
                        response.on_hover_text(tr_format!("Previously · {old}", "Før · {old}"));
                    }
                    enabled
                })
                .inner
            })
        };
    input(
        ui,
        HEADING,
        tr("Table heading", "Tabelloverskrift"),
        &mut labels.title,
        None,
    );
    let mut show_status = labels.status.is_some();
    let mut show_author = labels.written_by.is_some();
    let by = tr("Written by", "Skrevet av");
    let author_default = if language == crate::library::DocumentLanguage::Bokmal {
        "Skrevet av"
    } else {
        "Written by"
    };
    let prior = labels.status.is_some();
    let mut status = labels.status.take();
    let mut author = labels.written_by.take();
    for (i, ((label, value), on)) in labels.row_inputs().zip(&mut visible).enumerate() {
        if i == 4 {
            let mut word = author.clone().unwrap_or_else(|| author_default.into());
            if let Some(on) = input(ui, AUTHOR_ROW, by, &mut word, Some(&mut show_author)).inner {
                author = on.then_some(word);
            }
        }
        if !approval_rows && matches!(i, crate::control::APPROVER | crate::control::APPROVAL_DATE) {
            continue;
        }
        if i == crate::control::APPROVER {
            let mut word = status.clone().unwrap_or_else(|| "Status".into());
            if let Some(on) =
                input(ui, STATUS_ROW, "Status", &mut word, Some(&mut show_status)).inner
            {
                status = on.then_some(word);
            }
        }
        let original = *on;
        if input(ui, i, label, value, Some(on)).inner.is_none() {
            *on = original;
        }
    }
    labels.status = status;
    labels.written_by = author;
    ui.separator();
    chrome::section(ui, tr("Change log", "Endringslogg"));
    input(
        ui,
        HEADING + 1,
        tr("Heading", "Overskrift"),
        &mut labels.history,
        None,
    );
    ui.collapsing(
        tr(
            "Entries without a revision or date",
            "Rader uten revisjon og dato",
        ),
        |ui| {
            input(
                ui,
                HEADING + 2,
                tr("Row label", "Radetikett"),
                &mut labels.change,
                None,
            );
        },
    );
    if visible != labels.visible_rows() || labels.status.is_some() != prior {
        labels.hide_empty = false;
        labels.visible = Some(visible);
    }
    changed
}

mod project;
pub use project::{MarginEditor, ProjectTab};

fn term_inputs(ui: &mut Ui, terms: &mut Vec<crate::terms::Term>) -> bool {
    let mut remove = None;
    let mut edited = false;
    let width = ((ui.available_width() - 114.) * 0.5).clamp(60., 220.);
    let target = ui
        .data_mut(|d| d.remove_temp::<bool>(egui::Id::unique("find-term-error")))
        .and_then(|_| crate::terms::problem(terms).map(|(i, _)| i));
    let mut blank = Default::default();
    let count = terms.len();
    for (i, [old, new]) in terms
        .iter_mut()
        .chain(std::iter::once(&mut blank))
        .enumerate()
    {
        ui.push_id(i, |ui| {
            let row = ui.horizontal(|ui| {
                ui.weak(format!("{}.", i + 1));
                edited |= ui
                    .add(
                        egui::TextEdit::singleline(old)
                            .hint_text(tr("Find term", "Finn uttrykk"))
                            .desired_width(width),
                    )
                    .changed();
                ui.label("→");
                edited |= ui
                    .add(
                        egui::TextEdit::singleline(new)
                            .hint_text(tr("Preferred term", "Foretrukket uttrykk"))
                            .desired_width(width),
                    )
                    .changed();
                if i < count
                    && ui
                        .add(egui::Button::new(tr("Remove", "Fjern")).frame(false))
                        .on_hover_text(tr("Remove term", "Fjern uttrykk"))
                        .clicked()
                {
                    remove = Some(i);
                }
            });
            if target == Some(i) {
                row.response.scroll_to_me(Some(egui::Align::Center));
            }
        });
    }
    if let Some(i) = remove {
        terms.remove(i);
    }
    if blank.iter().any(|s| !s.is_empty()) {
        terms.push(blank);
    }
    edited
}

fn dimensions(layout: &PageLayout) -> PageLayout {
    PageLayout {
        paper: Default::default(),
        landscape: false,
        heading1_break: Default::default(),
        pagination_balance: 0,
        disable_fine_tuning: false,
        fine_tuning_strength: 0,
        body_tracking: 0,
        heading_tracking: 0,
        ..layout.clone()
    }
}

pub fn spacing(ui: &mut Ui, measures: &mut Option<PageLayout>, entries: &[&Entry]) {
    let current = measures
        .as_ref()
        .map(dimensions)
        .or_else(|| common(entries, |e| dimensions(&e.layout)));
    let defaults = tr("Style defaults", "Standard for stilen");
    let standard = current.as_ref() == Some(&PageLayout::default());
    let text = if standard {
        defaults
    } else if current.is_some() {
        tr("Custom", "Egendefinert")
    } else {
        tr("Varies", "Varierer")
    };
    chrome::setting_row(ui, tr("Margins & spacing", "Marger og avstand"), |ui| {
        (ui.label(text), false)
    });
    if !standard {
        ui.horizontal_wrapped(|ui| {
            if ui
                .link(tr("Use style defaults", "Bruk standard for stilen"))
                .clicked()
            {
                *measures = Some(PageLayout::default());
            }
        });
    }
}

pub fn adjust_measures(ui: &mut Ui, c: &mut Changes, entries: &[&Entry]) {
    use crate::update::Setting;
    egui::CollapsingHeader::new(tr("Adjust individual values", "Juster enkeltverdier")).show(
        ui,
        |ui| {
            let defaults = ark_desktop::document::Settings {
                document_style: c.style.or(Some(entries[0].style)),
                ..Default::default()
            }
            .default_measures();
            ui.weak(tr(
                "Untouched fields keep their values in each file.",
                "Urørte felt beholder verdiene i hver fil.",
            ));
            for (i, (name, range, suffix)) in [
                (tr("Top", "Topp"), 24.0..=134.0, " pt"),
                (tr("Bottom", "Bunn"), 24.0..=134.0, " pt"),
                (tr("Left", "Venstre"), 24.0..=134.0, " pt"),
                (tr("Right", "Høyre"), 24.0..=134.0, " pt"),
                (tr("Body text", "Brødtekst"), 8.0..=28.0, " pt"),
                (tr("Line spacing", "Linjeavstand"), 105.0..=220.0, " %"),
                (
                    tr("Paragraph spacing", "Avsnittsavstand"),
                    0.0..=32.0,
                    " pt",
                ),
            ]
            .into_iter()
            .enumerate()
            {
                let previous = common(entries, |e| {
                    let m = c.measures.as_ref().unwrap_or(&e.layout);
                    [
                        m.top,
                        m.bottom,
                        m.left,
                        m.right,
                        m.body_size,
                        m.leading_percent,
                        m.paragraph_gap,
                    ][i]
                });
                ui.push_id(i, |ui| {
                    let edit = &mut c.measure_edits[i];
                    let mut value = match edit {
                        Some(Setting::Value(n)) => Some(*n),
                        Some(Setting::Inherit) => None,
                        None => previous.flatten(),
                    };
                    if page_layout::layout_measure(ui, name, &mut value, defaults[i], range, suffix)
                    {
                        *edit = value.map(Setting::Value);
                    }
                    ui.horizontal_wrapped(|ui| {
                        if previous.is_none() && edit.is_none() {
                            ui.weak(tr("Varies", "Varierer"));
                        }
                        if ui
                            .selectable_label(
                                matches!(edit, Some(Setting::Inherit)),
                                tr("Style default", "Fra stil"),
                            )
                            .clicked()
                        {
                            *edit = Some(Setting::Inherit);
                        }
                        if edit.is_some()
                            && ui.small_button(tr("Undo change", "Angre valg")).clicked()
                        {
                            *edit = None;
                        }
                    });
                });
            }
        },
    );
}
