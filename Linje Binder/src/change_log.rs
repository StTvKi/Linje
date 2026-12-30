use crate::locale::{pick as tr, tr_format};
use crate::{
    batch::{Field, next_revision},
    library::date,
    update::Changes,
};
use ark_core::sheet::{LIMIT, Sheet};
use eframe::egui::{self, TextEdit, Ui};
use std::{collections::HashSet, io};

#[derive(Default, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Entry {
    pub revision: String,
    pub date: String,
    pub description: String,
}

impl Entry {
    pub fn empty(&self) -> bool {
        self.revision.trim().is_empty()
            && self.date.trim().is_empty()
            && self.description.trim().is_empty()
    }
}

#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Edit {
    pub original: Vec<String>,
    pub row: Option<Entry>,
}

pub fn validate(entries: &[Entry]) -> io::Result<()> {
    for (index, row) in entries.iter().enumerate() {
        if !row.empty() {
            validate_row(index, row)?;
        }
    }
    Ok(())
}

pub fn validate_row(index: usize, row: &Entry) -> io::Result<()> {
    let n = index + 1;
    if row.description.trim().is_empty() {
        return Err(io::Error::other(tr_format!(
            "Change log · Add a description to row {n}.",
            "Endringslogg · Legg til en beskrivelse på rad {n}."
        )));
    }
    if date(&row.date).is_none() {
        return Err(io::Error::other(tr_format!(
            "Change log · Check the date in row {n}. Use {}.",
            "Endringslogg · Sjekk datoen på rad {n}. Bruk {}.",
            crate::locale::dates().hint()
        )));
    }
    Ok(())
}

// Reuse Linje Writer's spreadsheet parser for quoted fields and clipboard limits.
// Never drop an extra column or overwrite an entry the user already typed.
pub fn paste(entries: &mut Vec<Entry>, text: &str) -> Result<(), &'static str> {
    let mut sheet = Sheet {
        rows: vec![],
        align: vec![],
    };
    // Quoted spreadsheet cells are encoded for Markdown by Sheet. Keep
    // literal markup distinct when converting those breaks back to plain text.
    let quoted = text.contains('\t') && text.contains('"');
    if quoted {
        let protected = text.replace('&', "&amp;").replace('<', "&lt;");
        sheet
            .paste((0, 0), &protected)
            .map_err(crate::locale::table_message)?;
        for cell in sheet.rows.iter_mut().flatten() {
            *cell = cell
                .replace("<br>", "\n")
                .replace("&#9;", "\t")
                .replace("&lt;", "<")
                .replace("&amp;", "&");
        }
    } else {
        sheet
            .paste((0, 0), text)
            .map_err(crate::locale::table_message)?;
    }
    let mut added = vec![];
    for mut cells in sheet.rows {
        if cells.iter().all(|s| s.trim().is_empty()) {
            continue;
        }
        if cells.len() > 3 {
            return Err(tr(
                "Copy at most three columns in the order Revision, Date, Description.",
                "Kopier høyst tre kolonner i rekkefølgen revisjon, dato og beskrivelse.",
            ));
        }
        let description = cells.pop().unwrap_or_default();
        let date = if cells.len() == 2 {
            cells.pop().unwrap_or_default()
        } else {
            String::new()
        };
        let revision = cells.pop().unwrap_or_default();
        added.push(Entry {
            revision,
            date,
            description,
        });
    }
    if added.is_empty() {
        return Err(tr(
            "Copy one or more entries first.",
            "Kopier én eller flere oppføringer først.",
        ));
    }
    if entries.len() + added.len() >= LIMIT / 2 {
        return Err(tr(
            "A change log can contain up to 9,999 entries.",
            "En endringslogg kan inneholde opptil 9 999 oppføringer.",
        ));
    }
    entries.extend(added);
    Ok(())
}

// The last row shares the two document fields in Properties. Keep the
// previous overrides so removing the new row undoes its defaults as well.
#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct NewRevision {
    previous_number: Option<String>,
    previous_date: Option<String>,
    pub appended: Vec<Entry>,
}

#[derive(Default)]
pub struct Numbers(HashSet<String>);

impl Numbers {
    pub fn keep(&mut self, revision: &str) {
        self.0.insert(revision.trim().to_lowercase());
    }

    pub fn insert(&mut self, revision: &str) -> io::Result<()> {
        let revision = revision.trim();
        if !revision.is_empty() && !self.0.insert(revision.to_lowercase()) {
            return Err(io::Error::other(tr_format!(
                "Revision {revision} is already in the log.",
                "Revisjon {revision} finnes allerede i loggen."
            )));
        }
        Ok(())
    }
}

fn saved_entries<'a>(
    changes: &'a Changes,
    file: &'a crate::Entry,
) -> impl Iterator<Item = (Entry, bool)> + 'a {
    file.fields
        .log_rows
        .iter()
        .flat_map(|r| r.iter().skip(1))
        .enumerate()
        .filter_map(move |(i, cells)| {
            let original = crate::control::log_entry(cells, file.fields.control_labels.as_ref());
            if let Some(edit) = changes.log_edits.get(&i) {
                let row = edit.row.as_ref()?;
                Some((row.clone(), row.revision != original.revision))
            } else {
                Some((original, false))
            }
        })
}

pub fn check_document(changes: &Changes, e: &crate::Entry) -> io::Result<()> {
    let mut numbers = Numbers::default();
    let mut changed = vec![];
    // A legacy duplicate must not prevent an unrelated correction. Check
    // changed numbers after removals, allowing two numbers to swap places.
    for (row, edited) in saved_entries(changes, e) {
        if edited {
            changed.push(row.revision);
        } else {
            numbers.keep(&row.revision);
        }
    }
    for revision in changed {
        numbers.insert(&revision)?;
    }
    for row in changes
        .history
        .iter()
        .chain(changes.new_revision.iter().flat_map(|n| &n.appended))
    {
        numbers.insert(&row.revision)?;
    }
    if changes.new_revision.is_some() || !changes.note.trim().is_empty() {
        let revision = changes
            .batch
            .rows
            .get(&e.source.path)
            .and_then(|row| row.get(&Field::Revision))
            .or(changes.revision.as_ref())
            .unwrap_or(&e.fields.revision);
        numbers.insert(revision)?;
    }
    Ok(())
}

fn current(c: &Changes, files: &[&crate::Entry]) -> Entry {
    Entry {
        revision: c
            .revision
            .clone()
            .or_else(|| crate::options::common(files, |e| e.fields.revision.clone()))
            .unwrap_or_default(),
        date: c
            .revision_date
            .clone()
            .or_else(|| {
                crate::options::common(files, |e| {
                    crate::library::display_date(&e.fields.revision_date)
                })
            })
            .unwrap_or_default(),
        description: c.note.clone(),
    }
}

fn add_revision(c: &mut Changes, files: &[&crate::Entry]) {
    let mut taken = HashSet::new();
    let mut seeds = HashSet::new();
    for file in files {
        let mut last = String::new();
        for (row, _) in saved_entries(c, file) {
            if !row.revision.trim().is_empty() {
                last = row.revision;
                taken.insert(last.trim().to_lowercase());
            }
        }
        let seed = file.fields.revision.trim();
        seeds.insert(if seed.is_empty() {
            last
        } else {
            seed.to_owned()
        });
    }
    for row in &c.history {
        taken.insert(row.revision.trim().to_lowercase());
    }
    let active = c.new_revision.is_some() || !c.note.is_empty();
    let row = current(c, files);
    let mut seed = row.revision.clone();
    // Never choose one file's revision as a shared value for a mixed set.
    let mixed = !active && c.revision.is_none() && seeds.len() > 1;
    if seed.trim().is_empty() && seeds.len() == 1 {
        seed = seeds.into_iter().next().unwrap();
    }
    if seed.trim().is_empty()
        && let Some(earlier) = c
            .history
            .iter()
            .rev()
            .find(|e| !e.revision.trim().is_empty())
    {
        seed.clone_from(&earlier.revision);
    }
    let new = c.new_revision.get_or_insert_with(|| NewRevision {
        previous_number: c.revision.clone(),
        previous_date: c.revision_date.clone(),
        appended: vec![],
    });
    if active {
        new.appended.push(row);
        c.note.clear();
    }
    for row in &new.appended {
        taken.insert(row.revision.trim().to_lowercase());
    }
    // Respect a number already prepared in Document control.
    if !mixed
        && (active
            || c.revision
                .as_ref()
                .is_none_or(|n| n.trim().is_empty() || taken.contains(&n.trim().to_lowercase())))
    {
        let mut next = next_revision(&seed);
        while taken.contains(&next.to_lowercase()) {
            next = next_revision(&next);
        }
        c.revision = Some(next);
    }
    if active || c.revision_date.as_ref().is_none_or(|d| d.trim().is_empty()) {
        c.revision_date = Some(crate::library::today());
    }
}

fn remove_revision(c: &mut Changes) {
    c.note.clear();
    if let Some(new) = &mut c.new_revision {
        if let Some(row) = new.appended.pop() {
            c.revision = Some(row.revision);
            c.revision_date = Some(row.date);
            c.note = row.description;
        } else {
            c.revision = new.previous_number.take();
            c.revision_date = new.previous_date.take();
            c.new_revision = None;
        }
    }
}

// Return conflicts to the fixed footer, visible even in a long log.
pub fn show(ui: &mut Ui, changes: &mut Changes, files: &[&crate::Entry]) -> Option<String> {
    let count = files.len();
    if count == 0 {
        return None;
    }
    let fields = &files[0].fields;
    if !changes.log_edits.is_empty()
        && files.iter().any(|f| {
            changes.log_edits.iter().any(|(i, edit)| {
                f.fields
                    .log_rows
                    .as_ref()
                    .and_then(|rows| rows.get(i.saturating_add(1)))
                    != Some(&edit.original)
            })
        })
    {
        ui.label(tr(
            "Saved entries changed on disk. Check the file before editing those rows again.",
            "Lagrede oppføringer er endret på disken. Sjekk filen før du redigerer radene igjen.",
        ));
        if ui
            .button(tr(
                "Discard saved entry edits",
                "Forkast endringer i lagrede oppføringer",
            ))
            .clicked()
        {
            changes.log_edits.clear();
        }
        return None;
    }
    if files.iter().any(|f| {
        !changes
            .log
            .visible(&f.fields, f.source.project.as_deref(), true, true)
    }) {
        ui.weak(tr(
            "The change log is hidden in the document.",
            "Endringsloggen er skjult i dokumentet.",
        ));
    }
    // Differences in document-control labels do not affect log editing.
    fn words(labels: &crate::control::Labels) -> (&str, &str) {
        (&labels.rows[2], &labels.change)
    }
    let same = files.iter().skip(1).all(|f| {
        let current = &f.fields;
        current.log_rows.as_ref().map(|r| &r[1..]) == fields.log_rows.as_ref().map(|r| &r[1..])
            && current.control_labels.as_ref().map(words)
                == fields.control_labels.as_ref().map(words)
    });
    let has_saved = files
        .iter()
        .any(|f| f.fields.log_rows.as_ref().is_some_and(|r| r.len() > 1));
    let id = ui.scope_id().with(("log", &files[0].source.path, count));
    let focus_new = ui
        .data_mut(|d| d.remove_temp::<bool>(id))
        .unwrap_or_default();
    let add = ui
        .button(tr("Add earlier revision", "Legg til tidligere revisjon"))
        .clicked();
    if add {
        changes.history.insert(0, Entry::default());
    }
    let mut error = ui
        .data_mut(|d| d.remove_temp::<String>(id))
        .unwrap_or_default();
    let plain = !ui.ctx().egui_wants_keyboard_input();
    let pasted = ui.input_mut(|input| {
        let i = input.events.iter().position(|event|
            matches!(event, egui::Event::Paste(text) if plain || text.contains(['\t','\n','\r'])))?;
        let egui::Event::Paste(text) = input.events.remove(i) else {
            unreachable!()
        };
        Some(text)
    });
    if let Some(text) = pasted {
        let mut rows = vec![];
        match paste(&mut rows, &text) {
            Ok(())
                if rows.len() + changes.history.iter().filter(|e| !e.empty()).count()
                    < LIMIT / 2 =>
            {
                changes.history.retain(|e| !e.empty());
                changes.history.splice(..0, rows);
                error.clear();
            }
            Ok(()) => {
                error = tr(
                    "A change log can contain up to 9,999 entries.",
                    "En endringslogg kan inneholde opptil 9 999 oppføringer.",
                )
                .into()
            }
            Err(reason) => error = reason.into(),
        }
    }
    if !error.is_empty() {
        ark_desktop::dialog::report_error(ui, &error);
        ui.data_mut(|d| d.insert_temp(id, error));
    }
    ui.add_space(4.);
    let width = ui.available_width();
    let number = (width * 0.16).clamp(79., 118.);
    let date = (width * 0.2).clamp(100., 135.);
    let columns = [number, date];
    ui.horizontal(|ui| {
        for (w, label) in [
            (number, tr("Revision", "Revisjon")),
            (date, tr("Date", "Dato")),
        ] {
            ui.allocate_ui_with_layout(
                egui::vec2(w, 18.),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_min_width(w);
                    ui.label(label);
                },
            );
        }
        if width >= 375. {
            ui.label(tr("Description", "Beskrivelse"));
        }
    });
    ui.separator();
    ui.push_id("earlier", |ui| {
        pending(ui, &mut changes.history, columns, add, true);
    });
    if has_saved && same {
        if let Some(rows) = &fields.log_rows {
            saved(ui, changes, rows, fields.control_labels.as_ref(), columns);
        }
    } else if has_saved {
        ui.weak(tr(
            "Select one document to edit its saved entries.",
            "Velg ett dokument for å redigere lagrede oppføringer.",
        ));
        for file in files {
            if file.fields.log_rows.as_ref().is_some_and(|r| r.len() > 1) {
                ui.collapsing(file.source.relative.display().to_string(), |ui| {
                    for (row, _) in saved_entries(changes, file) {
                        ui.label(format!(
                            "{}   {}   {}",
                            row.revision, row.date, row.description
                        ));
                    }
                });
            }
        }
    }

    let overrides =
        changes.batch.rows.values().any(|row| {
            row.contains_key(&Field::Revision) || row.contains_key(&Field::RevisionDate)
        });
    let active = changes.new_revision.is_some() || !changes.note.is_empty();
    let mut can_append = !active;
    if let Some(new) = &mut changes.new_revision {
        ui.push_id("appended", |ui| {
            pending(ui, &mut new.appended, columns, false, false)
        });
    }
    if active {
        let mut row = current(changes, files);
        let old = row.clone();
        let index = changes
            .new_revision
            .as_ref()
            .map_or(0, |n| n.appended.len());
        let mixed = count > 1
            && changes.revision.is_none()
            && crate::options::common(files, |e| e.fields.revision.clone()).is_none();
        let remove = ui
            .push_id(("current", index), |ui| {
                inputs(ui, &mut row, columns, false, focus_new, mixed)
            })
            .inner;
        if remove {
            remove_revision(changes);
        } else {
            can_append =
                !overrides && !row.revision.trim().is_empty() && !row.description.trim().is_empty();
            if old.revision != row.revision {
                changes.revision = Some(row.revision);
            }
            if old.date != row.date {
                changes.revision_date = Some(row.date);
            }
            changes.note = row.description;
        }
        if overrides {
            ui.weak(tr(
                "Values set in Edit by file take priority.",
                "Verdier fra Rediger per fil har prioritet.",
            ));
        }
    }
    let warning = files.iter().find_map(|e| {
        check_document(changes, e).err().map(|err| {
            if count > 1 {
                format!("{err} · {}", e.source.relative.display())
            } else {
                err.to_string()
            }
        })
    });
    ui.add_space(4.);
    if ui
        .add_enabled(
            can_append && warning.is_none(),
            egui::Button::new(tr("New revision", "Ny revisjon")),
        )
        .clicked()
    {
        add_revision(changes, files);
        ui.data_mut(|d| d.insert_temp(id, true));
    }
    warning.filter(|_| !crate::panels::editing(ui, false))
}

// Long imports can contain thousands of rows. Cache the measured height of
// wrapped descriptions and only create editors inside the scroll viewport.
fn visible_row(
    ui: &mut Ui,
    key: impl std::hash::Hash + std::fmt::Debug,
    focus: bool,
    draw: impl FnOnce(&mut Ui),
) {
    let id = ui.scope_id().with(&key);
    let height = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(23.);
    let size = egui::vec2(ui.available_width(), height);
    if !focus && !ui.is_rect_visible(egui::Rect::from_min_size(ui.next_widget_position(), size)) {
        ui.allocate_space(size);
        return;
    }
    let response = ui.push_id(key, draw).response;
    ui.data_mut(|d| d.insert_temp(id, response.rect.height()));
}

fn pending(ui: &mut Ui, rows: &mut Vec<Entry>, columns: [f32; 2], focus: bool, earlier: bool) {
    let mut remove = None;
    let total = rows.len();
    for (i, row) in rows.iter_mut().enumerate() {
        // Prepending must not transfer keyboard focus to the row below.
        let key = if earlier { total - i } else { i };
        let first = focus && i == 0;
        visible_row(ui, key, first, |ui| {
            if inputs(ui, row, columns, first, false, false) {
                remove = Some(i);
            }
        });
    }
    if let Some(i) = remove {
        rows.remove(i);
    }
}

fn inputs(
    ui: &mut Ui,
    entry: &mut Entry,
    [number, date]: [f32; 2],
    earlier: bool,
    new: bool,
    mixed: bool,
) -> bool {
    let width = ui.available_width();
    let compact = width < 375.;
    let mut description = |ui: &mut Ui, w| {
        let field = ui.add_sized(
            [w, 23.],
            TextEdit::multiline(&mut entry.description)
                .margin(egui::Margin::symmetric(4, 2))
                .desired_rows(1)
                .hint_text(tr("Description", "Beskrivelse")),
        );
        if field.changed() {
            crate::panels::editing(ui, true);
        }
        if new {
            field.request_focus();
            field.scroll_to_me(Some(egui::Align::Center));
        }
    };
    let remove = ui
        .horizontal(|ui| {
            let revision = ui.add_sized(
                [number, 23.],
                TextEdit::singleline(&mut entry.revision)
                    .margin(egui::Margin::symmetric(4, 2))
                    .hint_text(if mixed { tr("Varies", "Varierer") } else { "" }),
            );
            let date_field = ui.add_sized(
                [date, 23.],
                TextEdit::singleline(&mut entry.date)
                    .margin(egui::Margin::symmetric(4, 2))
                    .hint_text(crate::locale::dates().hint()),
            );
            if revision.changed() || date_field.changed() {
                crate::panels::editing(ui, true);
            }
            if earlier {
                revision.request_focus();
                revision.scroll_to_me(Some(egui::Align::Center));
            }
            if !compact {
                let available = ui.available_width() - 67. - ui.spacing().item_spacing.x;
                description(ui, available.max(90.));
            }
            ui.add(egui::Button::new(tr("Remove", "Fjern")).frame(false))
                .clicked()
        })
        .inner;
    if compact {
        description(ui, width);
        ui.add_space(5.);
    }
    remove
}

fn saved(
    ui: &mut Ui,
    changes: &mut Changes,
    rows: &[Vec<String>],
    labels: Option<&crate::control::Labels>,
    columns: [f32; 2],
) {
    for (i, cells) in rows.iter().skip(1).enumerate() {
        visible_row(ui, ("saved", i), false, |ui| {
            let original = crate::control::log_entry(cells, labels);
            let edit = changes.log_edits.get(&i);
            let mut row = edit.map_or_else(|| Some(original.clone()), |e| e.row.clone());
            if let Some(entry) = &mut row {
                if crate::library::ambiguous_date(&original.date) && entry.date == original.date {
                    ui.weak(tr(
                        "Original date kept. Enter YYYY-MM-DD to confirm.",
                        "Opprinnelig dato beholdes. Skriv ÅÅÅÅ-MM-DD for å avklare.",
                    ));
                }
                if inputs(ui, entry, columns, false, false, false) {
                    row = None;
                } else if *entry == original {
                    changes.log_edits.remove(&i);
                    return;
                }
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.weak(tr_format!(
                        "{}. Removed · {}",
                        "{}. Fjernet · {}",
                        i + 1,
                        original.description
                    ));
                });
                return;
            }
            changes
                .log_edits
                .entry(i)
                .or_insert_with(|| Edit {
                    original: cells.clone(),
                    row: None,
                })
                .row = row;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_log_only_paints_visible_editors_and_fits_a_narrow_dialog() {
        let ctx = egui::Context::default();
        let mut rows = (0..1000)
            .map(|n| Entry {
                revision: n.to_string(),
                date: "2026-11-02".into(),
                description: format!("Change {n}"),
            })
            .collect::<Vec<_>>();
        for (dark, width) in [(true, 280.), (false, 680.)] {
            ctx.set_visuals(if dark {
                egui::Visuals::dark()
            } else {
                egui::Visuals::light()
            });
            let result = ark_desktop::desktop::test_frame(
                &ctx,
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 380.),
                    )),
                    ..Default::default()
                },
                |root| {
                    egui::CentralPanel::default().show(root, |ui| {
                        let available = ui.available_width();
                        pending(ui, &mut rows, [79., 100.], false, true);
                        assert!(ui.min_rect().width() <= available + 1.);
                    });
                },
            );
            let painted = result.shapes.iter().filter(|s|matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().starts_with("Change "))).count();
            assert!((1..20).contains(&painted));
        }
    }

    #[test]
    fn suggested_revisions_skip_conflicts_and_removal_restores_pending_fields() {
        let mut changes = Changes {
            revision: Some("A.009".into()),
            revision_date: Some("2026-11-03".into()),
            ..Default::default()
        };
        paste(&mut changes.history, "A.010\tEarlier").unwrap();
        let before = changes.clone();
        add_revision(&mut changes, &[]);
        assert_eq!(changes.revision.as_deref(), Some("A.009"));
        assert_eq!(changes.revision_date.as_deref(), Some("2026-11-03"));
        changes.note = "Next".into();
        let first = changes.clone();
        add_revision(&mut changes, &[]);
        assert_eq!(changes.revision.as_deref(), Some("A.011"));
        assert_eq!(changes.revision_date, Some(crate::library::today()));
        remove_revision(&mut changes);
        assert!(changes == first);
        remove_revision(&mut changes);
        assert!(changes == before);
        for (old, next) in [
            ("", "1"),
            ("A", "B"),
            ("1.09", "1.10"),
            ("Ø-099b", "Ø-100b"),
        ] {
            assert_eq!(next_revision(old), next);
        }
    }
}
