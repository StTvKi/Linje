//! Per-file overrides for one reviewed edit. The file list stays in the user's
//! sort order, but edits follow paths, never row numbers or display titles.
use crate::locale::{pick as tr, tr_format};
mod series;
pub(crate) use series::next_revision;

use super::{
    Entry, Source, Stage, Studio, chrome, egui, library, native, options, update::Changes,
};
use egui::{
    Key, Modifiers, Ui,
    text::{CCursor, CCursorRange},
    text_edit::TextEditState,
};
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Scope {
    #[default]
    Selection,
    Current,
    Pending,
    Search,
    Visible,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Tab {
    #[default]
    #[serde(alias = "Shared")] // Legacy drafts opened on the former shared tab.
    Numbers,
    Details,
    Review,
    Dates,
}

impl Tab {
    fn columns(self) -> &'static [Field] {
        use Field::*;
        match self {
            Tab::Numbers => &[Number, Revision, RevisionDate],
            Tab::Details => &[Title, Author, Owner, Tags],
            Tab::Dates => &[ReviewDate, ValidFrom],
            Tab::Review => &[Status, Approver, ApprovalDate, ReviewDate, ValidFrom],
        }
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Field {
    Number,
    Revision,
    RevisionDate,
    Title,
    Author,
    Owner,
    Tags,
    Status,
    Approver,
    ApprovalDate,
    ReviewDate,
    ValidFrom,
}
impl Field {
    pub fn label(self) -> &'static str {
        match self {
            Self::Number => tr("Document number", "Dokumentnummer"),
            Self::Revision => tr("Revision", "Revisjon"),
            Self::RevisionDate => tr("Revision date", "Revisjonsdato"),
            Self::Title => tr("Display title", "Visningstittel"),
            Self::Author => tr("Author", "Forfatter"),
            Self::Owner => tr("Owner", "Eier"),
            Self::Tags => tr("Tags", "Stikkord"),
            Self::Status => "Status",
            Self::Approver => tr("Approved by", "Godkjent av"),
            Self::ApprovalDate => tr("Approval date", "Godkjenningsdato"),
            Self::ReviewDate => tr("Next review", "Neste gjennomgang"),
            Self::ValidFrom => tr("Valid from", "Gyldig fra"),
        }
    }

    pub fn slot(self, c: &mut Changes) -> &mut Option<String> {
        match self {
            Self::Number => &mut c.number,
            Self::Revision => &mut c.revision,
            Self::RevisionDate => &mut c.revision_date,
            Self::Title => &mut c.name,
            Self::Author => &mut c.author,
            Self::Owner => &mut c.owner,
            Self::Tags => &mut c.tags,
            Self::Status => unreachable!("Status uses a typed stage"),
            Self::Approver => &mut c.approved_by,
            Self::ApprovalDate => &mut c.approval_date,
            Self::ReviewDate => &mut c.review_date,
            Self::ValidFrom => &mut c.valid_from,
        }
    }

    fn base<'a>(self, e: &'a Entry, shared: &'a mut Changes) -> &'a str {
        let f = &e.fields;
        let saved = match self {
            Self::Number => &f.number,
            Self::Revision => &f.revision,
            Self::RevisionDate => &f.revision_date,
            Self::Title => &f.name,
            Self::Author => &f.author,
            Self::Owner => &f.owner,
            Self::Tags => &f.tags,
            Self::Status => {
                return shared
                    .status
                    .map(Stage::display)
                    .unwrap_or_else(|| e.status());
            }
            Self::Approver => &f.approved_by,
            Self::ApprovalDate => &f.approval_date,
            Self::ReviewDate => &f.review_date,
            Self::ValidFrom => &f.valid_from,
        };
        self.slot(shared).as_deref().unwrap_or(saved)
    }

    pub fn approval(self) -> bool {
        matches!(self, Self::ApprovalDate | Self::Approver)
    }

    fn controlled(self) -> bool {
        self == Self::Status || self.approval()
    }

    fn editable(self, status: Option<Stage>) -> bool {
        !self.approval() || status == Some(Stage::Approved)
    }

    pub fn is_date(self) -> bool {
        matches!(
            self,
            Self::RevisionDate | Self::ReviewDate | Self::ApprovalDate | Self::ValidFrom
        )
    }

    fn valid(self, value: &str) -> bool {
        if self == Self::Approver {
            return library::valid_approver(value);
        }
        !self.is_date()
            || library::date(value)
                .is_some_and(|date| self != Self::ApprovalDate || !date.is_empty())
    }
}

type Row = BTreeMap<Field, String>;
type Rows = Arc<BTreeMap<PathBuf, Row>>;

// Only the four workflow choices are actionable. Printed project labels and
// “Needs approval” can never grant approval through a pasted cell.
fn parse_status(value: &str) -> Option<Stage> {
    Stage::ALL.into_iter().find(|s| {
        s.label().eq_ignore_ascii_case(value) || s.norwegian().eq_ignore_ascii_case(value)
    })
}

fn row_status(row: &Row) -> Option<Stage> {
    row.get(&Field::Status).and_then(|s| parse_status(s))
}

#[derive(Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Editor {
    pub scope: Scope,
    pub tab: Tab,
    pub rows: Rows,
    #[serde(skip)]
    series: Option<series::Series>,
    #[serde(skip)]
    active: (usize, usize),
    #[serde(skip)]
    error: String,
}

impl Studio {
    pub fn edit_entries(&self, scope: Scope) -> Vec<&Entry> {
        match scope {
            Scope::Selection => self.target_entries(),
            Scope::Current => self.selected().into_iter().collect(),
            Scope::Pending => self
                .target_entries()
                .into_iter()
                .filter(|e| e.changed)
                .collect(),
            Scope::Search => self
                .search
                .targets
                .iter()
                .map(|&i| &self.library.entries[i])
                .collect(),
            Scope::Visible => self
                .visible
                .iter()
                .map(|&i| &self.library.entries[i])
                .collect(),
        }
    }

    pub fn edit_targets(&self, c: &Changes) -> Vec<Source> {
        let only_rows = c.batch.only_rows(&c.shared());
        self.edit_entries(c.batch.scope)
            .into_iter()
            .filter(|e| {
                c.batch.scope != Scope::Search || !c.terms.is_empty() || c.has_match(&e.body)
            })
            .filter(|e| !only_rows || c.batch.rows.contains_key(&e.source.path))
            .map(|e| e.source.clone())
            .collect()
    }
}

impl Editor {
    pub fn status(&self, path: &Path, shared: &Changes) -> Option<Stage> {
        self.rows.get(path).and_then(row_status).or(shared.status)
    }

    pub fn apply_row(&self, path: &Path, local: &mut Changes) -> io::Result<()> {
        if let Some(row) = self.rows.get(path) {
            if let Some(value) = row.get(&Field::Status) {
                let stage = parse_status(value)
                    .ok_or_else(|| io::Error::other(tr("Invalid status.", "Ugyldig status.")))?;
                local.status = Some(stage);
                if stage != Stage::Approved {
                    local.approved_by = None;
                    local.approval_date = None;
                }
            }
            for (&field, value) in row {
                if field != Field::Status {
                    *field.slot(local) = Some(value.clone());
                }
            }
        }
        Ok(())
    }

    pub fn has_inactive_status(&self, entries: &[&Entry], changes: &Changes) -> bool {
        !self.rows.is_empty()
            && entries.iter().any(|e| {
                !changes.managed(&e.fields)
                    && self
                        .rows
                        .get(&e.source.path)
                        .is_some_and(|row| row.keys().any(|f| f.controlled()))
            })
    }
    pub fn discard_inactive_status(&mut self, entries: &[&Entry], changes: &Changes) {
        let rows = Arc::make_mut(&mut self.rows);
        for e in entries {
            if !changes.managed(&e.fields)
                && let Some(row) = rows.get_mut(&e.source.path)
            {
                row.retain(|field, _| !field.controlled());
            }
        }
        rows.retain(|_, row| !row.is_empty());
    }

    // Only approval cells that depended on a shared Approved choice can
    // conflict when the user changes that choice in Properties.
    pub fn has_unassigned_approvals(&self) -> bool {
        self.rows
            .values()
            .any(|row| row_status(row) != Some(Stage::Approved) && row.keys().any(|f| f.approval()))
    }

    pub fn clear_unassigned_approvals(&mut self) {
        Arc::make_mut(&mut self.rows).retain(|_, row| {
            if row_status(row) != Some(Stage::Approved) {
                row.retain(|field, _| !field.approval());
            }
            !row.is_empty()
        });
    }

    pub fn restore_inputs(&mut self, input: &Self) {
        self.rows = input.rows.clone();
        self.series = None;
        self.error.clear();
    }

    pub fn draft(&self) -> Self {
        Self {
            scope: self.scope,
            tab: self.tab,
            rows: self.rows.clone(),
            ..Default::default()
        }
    }

    pub fn only_rows(&self, shared: &Changes) -> bool {
        !self.rows.is_empty() && shared == &Changes::default()
    }

    pub fn set(&mut self, path: &Path, field: Field, value: Option<String>) {
        let rows = Arc::make_mut(&mut self.rows);
        if let Some(value) = value {
            rows.entry(path.to_owned())
                .or_default()
                .insert(field, value);
        } else if let Some(row) = rows.get_mut(path) {
            row.remove(&field);
            if row.is_empty() {
                rows.remove(path);
            }
        }
    }

    fn choose_status(&mut self, e: &Entry, choice: Option<Stage>, shared: &Changes) {
        let path = &e.source.path;
        self.set(path, Field::Status, choice.map(|s| s.label().to_owned()));
        if choice.or(shared.status) == Some(Stage::Approved) {
            if shared.approval_date.is_none()
                && !self
                    .rows
                    .get(path)
                    .is_some_and(|row| row.contains_key(&Field::ApprovalDate))
            {
                self.set(path, Field::ApprovalDate, Some(crate::library::today()));
            }
        } else {
            self.set(path, Field::Approver, None);
            self.set(path, Field::ApprovalDate, None);
        }
    }

    fn value<'a>(&'a self, e: &'a Entry, field: Field, shared: &'a mut Changes) -> &'a str {
        if let Some(value) = self
            .rows
            .get(&e.source.path)
            .and_then(|row| row.get(&field))
        {
            return value;
        }
        if field.approval() && self.status(&e.source.path, shared).is_some() {
            return field.slot(shared).as_deref().unwrap_or("");
        }
        field.base(e, shared)
    }

    fn edit(&mut self, e: &Entry, field: Field, value: String, shared: &mut Changes) {
        let base = if field.approval() {
            field.slot(shared).as_deref().unwrap_or("")
        } else {
            field.base(e, shared)
        };
        self.set(&e.source.path, field, (value != base).then_some(value));
    }

    pub fn validate(&self, entries: &[&Entry], changes: &Changes) -> io::Result<()> {
        for (index, e) in entries.iter().enumerate() {
            let row = self.rows.get(&e.source.path);
            let status = self.status(&e.source.path, changes);
            if changes.has_log_edits() {
                crate::change_log::check_document(changes, e).map_err(|err| {
                    io::Error::other(format!("{} · {err}", e.source.relative.display()))
                })?;
            }
            let error = |message: &str| {
                io::Error::other(tr_format!(
                    "Row {} · {message}",
                    "Rad {} · {message}",
                    index + 1
                ))
            };
            if changes.managed(&e.fields) && status == Some(Stage::Approved) {
                let name = row
                    .and_then(|r| r.get(&Field::Approver))
                    .or(changes.approved_by.as_ref());
                if !name.is_some_and(|s| library::valid_approver(s)) {
                    return Err(error(tr(
                        "Enter the approver’s name.",
                        "Oppgi navnet på den som godkjenner.",
                    )));
                }
                let date = row
                    .and_then(|r| r.get(&Field::ApprovalDate))
                    .or(changes.approval_date.as_ref());
                if !date.is_some_and(|s| Field::ApprovalDate.valid(s)) {
                    return Err(error(tr(
                        "Enter a valid approval date.",
                        "Skriv inn en gyldig godkjenningsdato.",
                    )));
                }
            }
            if let Some(row) = row {
                if row.contains_key(&Field::Status) && row_status(row).is_none() {
                    return Err(error(tr("Invalid status.", "Ugyldig status.")));
                }
                for (&field, value) in row {
                    if field.controlled() && !changes.managed(&e.fields) {
                        return Err(error(tr(
                            "Remove the status edit or enable document control.",
                            "Fjern statusendringen eller aktiver dokumentstyring.",
                        )));
                    }
                    if !field.editable(status) {
                        return Err(error(tr(
                            "Choose Approved to edit approval details.",
                            "Velg Godkjent for å endre godkjenningsdetaljer.",
                        )));
                    }
                    if !field.valid(value) {
                        return Err(error(&tr_format!(
                            "{} · Use {}",
                            "{} · Bruk {}",
                            field.label(),
                            crate::locale::dates().hint()
                        )));
                    }
                }
            }
        }
        Ok(())
    }

    // Validate the whole rectangle before modifying anything. Empty cells keep
    // existing values. Clearing a value is an explicit edit in the table.
    pub fn paste(
        &mut self,
        entries: &[&Entry],
        shared: &mut Changes,
        text: &str,
    ) -> Result<(), String> {
        self.series = None;
        let (r, c) = self.active;
        let columns = self.tab.columns();
        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        let mut edits = vec![];
        for (i, line) in normalized.lines().enumerate() {
            let Some(e) = entries.get(r + i) else {
                return Err(tr(
                    "Too many rows. Choose an earlier starting cell.",
                    "For mange rader. Velg en tidligere startcelle.",
                )
                .into());
            };
            let mut status = self.status(&e.source.path, shared);
            for (j, value) in line.split('\t').enumerate() {
                let Some(&field) = columns.get(c + j) else {
                    return Err(tr(
                        "Too many columns. Paste only the visible data columns.",
                        "For mange kolonner. Lim bare inn de synlige datakolonnene.",
                    )
                    .into());
                };
                let value = value.trim();
                // A spreadsheet quotes cells containing line breaks or tabs.
                // Refuse them rather than shifting the rest of the column.
                if value.starts_with('"') && (value.len() < 2 || !value.ends_with('"')) {
                    return Err(tr_format!(
                        "Row {} · Paste one line per cell.",
                        "Rad {} · Lim inn én linje per celle.",
                        r + i + 1
                    ));
                }
                if value.is_empty() {
                    continue;
                }
                if field.controlled() && !shared.managed(&e.fields) {
                    return Err(tr_format!(
                        "Row {} · Document control is off.",
                        "Rad {} · Dokumentstyring er av.",
                        r + i + 1
                    ));
                }
                if field == Field::Status {
                    status = Some(parse_status(value).ok_or_else(|| {
                        tr_format!(
                            "Row {} · Use Draft, In review, Approved or Archived.",
                            "Rad {} · Bruk Utkast, Til gjennomgang, Godkjent eller Arkivert.",
                            r + i + 1
                        )
                    })?);
                }
                if !field.editable(status) {
                    return Err(tr_format!(
                        "Row {} · Choose Approved before pasting approval details.",
                        "Rad {} · Velg Godkjent før du limer inn godkjenningsdetaljer.",
                        r + i + 1
                    ));
                }
                if value.contains('\0') || !field.valid(value) {
                    return Err(tr_format!(
                        "Row {} · Check {} before pasting.",
                        "Rad {} · Sjekk {} før du limer inn.",
                        r + i + 1,
                        field.label()
                    ));
                }
                edits.push((e, field, value));
            }
        }
        if edits.is_empty() {
            return Err(tr("No values to paste.", "Ingen verdier å lime inn.").into());
        }
        for (e, field, value) in edits {
            if field == Field::Status {
                self.choose_status(e, parse_status(value), shared);
            } else {
                self.edit(e, field, value.into(), shared);
            }
        }
        Ok(())
    }

    pub fn tabs(selected: &mut Tab, ui: &mut Ui, managed: bool) {
        for (tab, label) in [
            (Tab::Numbers, tr("Numbers", "Numre")),
            (Tab::Details, tr("Details", "Detaljer")),
            if managed {
                (
                    Tab::Review,
                    tr("Status, approval & dates", "Status, godkjenning og datoer"),
                )
            } else {
                (Tab::Dates, tr("Dates", "Datoer"))
            },
        ] {
            ui.selectable_value(selected, tab, label);
        }
    }

    pub fn switch(&mut self, ctx: &egui::Context, tab: Tab) {
        if self.tab != tab {
            self.tab = tab;
            self.series = None;
            self.active = (0, 0);
            self.error.clear();
            ctx.memory_mut(|m| m.stop_text_input());
        }
    }

    fn fill_down(&mut self, entries: &[&Entry], shared: &mut Changes) -> Result<(), String> {
        let (r, c) = self.active;
        let field = self.tab.columns()[c];
        let status = self.status(&entries[r].source.path, shared);
        let value = self.value(entries[r], field, shared).to_string();
        if value.trim().is_empty() || r + 1 == entries.len() {
            return Err(tr(
                "Choose a filled cell with rows below it.",
                "Velg en utfylt celle med rader under.",
            )
            .into());
        }
        if field.controlled() && entries[r..].iter().any(|e| !shared.managed(&e.fields)) {
            return Err(tr(
                "Document control is off for some rows.",
                "Dokumentstyring er av for enkelte rader.",
            )
            .into());
        }
        if field == Field::Status && status.is_none() {
            return Err(tr(
                "Choose a status before filling down.",
                "Velg status før du fyller nedover.",
            )
            .into());
        }
        if field.approval()
            && entries[r..]
                .iter()
                .any(|e| !field.editable(self.status(&e.source.path, shared)))
        {
            return Err(tr(
                "Choose Approved for all affected rows before filling approval details.",
                "Velg Godkjent for alle berørte rader før du fyller inn godkjenningsdetaljer.",
            )
            .into());
        }
        for e in &entries[r + 1..] {
            if field == Field::Status {
                self.choose_status(e, status, shared);
            } else {
                self.edit(e, field, value.clone(), shared);
            }
        }
        Ok(())
    }

    fn tools(
        &mut self,
        ui: &mut Ui,
        entries: &[&Entry],
        library: &[Entry],
        shared: &mut Changes,
    ) -> BTreeMap<usize, String> {
        let columns = self.tab.columns();
        let (r, c) = self.active;
        let field = columns[c];
        if field != Field::Number {
            self.series = None;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            ui.spacing_mut().interact_size.y = 26.;
            if ui
                .button(tr("Paste cells", "Lim inn celler"))
                .on_hover_text(tr_format!(
                    "Start at row {} · {}",
                    "Start på rad {} · {}",
                    r + 1,
                    field.label()
                ))
                .clicked()
            {
                self.error = native::clipboard()
                    .ok_or_else(|| {
                        tr(
                            "No text on the clipboard.",
                            "Ingen tekst på utklippstavlen.",
                        )
                        .into()
                    })
                    .and_then(|text| self.paste(entries, shared, &text))
                    .err()
                    .unwrap_or_default();
            }
            if ui
                .add_enabled(
                    field.editable(self.status(&entries[r].source.path, shared)),
                    egui::Button::new(tr("Fill down", "Fyll nedover")),
                )
                .on_hover_text(tr_format!(
                    "Copy {} from row {} to all rows below",
                    "Kopier {} fra rad {} til alle radene under",
                    field.label(),
                    r + 1
                ))
                .clicked()
            {
                self.series = None;
                self.error = self.fill_down(entries, shared).err().unwrap_or_default();
            }
            if field.is_date()
                && ui
                    .add_enabled(
                        field.editable(self.status(&entries[r].source.path, shared)),
                        egui::Button::new(tr("Today", "I dag")),
                    )
                    .clicked()
            {
                self.error.clear();
                self.edit(entries[r], field, crate::library::today(), shared);
            }
            if field == Field::Number {
                ui.separator();
            }
            if field == Field::Number
                && ui
                    .add(
                        egui::Button::new(tr("Number series", "Nummerserie"))
                            .selected(self.series.is_some()),
                    )
                    .on_hover_text(tr(
                        "Continue the document number in this row, for example K-001 → K-002",
                        "Fortsett dokumentnummeret i denne raden, for eksempel K-001 → K-002",
                    ))
                    .clicked()
            {
                self.series = self.series.is_none().then(series::Series::default);
                self.error.clear();
            }
            if field == Field::Number
                && ui
                    .add_enabled(entries.iter().any(|e|self.value(e,Field::Number,shared).trim().is_empty()),egui::Button::new(tr("Fill blanks from filenames", "Fyll tomme felt med filnavn")).frame(false))
                    .on_hover_text(tr(
                        "Use filenames without extensions as document numbers. Keep existing numbers.",
                        "Bruk filnavnet uten filtype som dokumentnummer. Behold eksisterende numre.",
                    ))
                    .clicked()
            {
                self.series = None;
                self.error.clear();
                for e in entries {
                    if self.value(e, Field::Number, shared).trim().is_empty()
                        && let Some(stem) = e.source.path.file_stem()
                    {
                        self.edit(
                            e,
                            Field::Number,
                            stem.to_string_lossy().into_owned(),
                            shared,
                        );
                    }
                }
            }
            ui.separator();
            if ui
                .add_enabled(
                    !self.rows.is_empty(),
                    egui::Button::new(tr("Reset cells", "Tilbakestill celler")),
                )
                .on_hover_text(tr(
                    "Remove per-file edits on all tabs",
                    "Fjern endringer per fil på alle faner",
                ))
                .clicked()
            {
                self.series = None;
                self.rows = Default::default();
                self.error.clear();
            }
        });
        if !self.error.is_empty() {
            self.series = None;
            ui.colored_label(chrome::color("error", ui.visuals().dark_mode), &self.error);
        } else if self.series.is_some() {
            return self.series_panel(ui, entries, library, shared);
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.strong(tr_format!(
                    "{}  ·  Row {}",
                    "{}  ·  Rad {}",
                    field.label(),
                    r + 1
                ));
                if self.tab == Tab::Review {
                    ui.weak(tr(
                        "Choose Approved on a row to enter a name and date.",
                        "Velg Godkjent på en rad for å skrive inn navn og dato.",
                    ));
                } else {
                    ui.weak(tr(
                        "Enter moves down. Paste skips blank cells.",
                        "Enter går nedover. Innliming hopper over tomme celler.",
                    ));
                }
            });
        }
        BTreeMap::new()
    }

    fn status_cell(
        &mut self,
        ui: &mut Ui,
        e: &Entry,
        shared: &Changes,
        width: f32,
    ) -> egui::Response {
        let path = &e.source.path;
        let original = self.rows.get(path).and_then(row_status);
        let mut selected = original;
        let current = selected.or(shared.status);
        let text = current.map(Stage::display).unwrap_or_else(|| {
            if e.fields.managed() {
                e.status()
            } else {
                tr("Check on review", "Sjekkes ved gjennomgang")
            }
        });
        let active = current.or_else(|| (!e.changed).then_some(e.fields.status));
        let response = egui::ComboBox::from_id_salt(path)
            .width(width)
            .truncate()
            .selected_text(text)
            .show_ui(ui, |ui| {
                for stage in Stage::ALL {
                    if ui
                        .selectable_label(active == Some(stage), stage.display())
                        .clicked()
                    {
                        selected = Some(stage);
                    }
                }
            })
            .response
            .on_hover_text(text);
        if selected != original {
            self.choose_status(e, selected, shared);
            self.error.clear();
        }
        response
    }

    pub fn table(
        &mut self,
        ui: &mut Ui,
        entries: &[&Entry],
        library: &[Entry],
        shared: &mut Changes,
    ) {
        if entries.is_empty() {
            return;
        }
        let columns = self.tab.columns();
        let id = ui.scope_id().with("file-cells");
        let cell = |r: usize, c: usize| id.with((&entries[r].source.path, columns[c]));
        let (r, c) = self.active;
        let mut jump = None;
        let status_cell = columns[c] == Field::Status;
        if status_cell || ui.memory(|m| m.has_focus(cell(r, c))) {
            let paste = ui.input_mut(|i| {
                let pos = i.events.iter().position(
                    |event| matches!(event,egui::Event::Paste(s) if status_cell || s.contains(['\t','\n','\r'])),
                )?;
                let egui::Event::Paste(text) = i.events.remove(pos) else {
                    unreachable!()
                };
                Some(text)
            });
            if let Some(text) = paste {
                self.error = self.paste(entries, shared, &text).err().unwrap_or_default();
            }
            jump = ui.input_mut(|i| {
                if status_cell {
                    return None;
                }
                if i.consume_key(Modifiers::SHIFT, Key::Enter)
                    || i.consume_key(Modifiers::NONE, Key::ArrowUp)
                {
                    Some(r.saturating_sub(1))
                } else if i.consume_key(Modifiers::NONE, Key::Enter)
                    || i.consume_key(Modifiers::NONE, Key::ArrowDown)
                {
                    Some((r + 1).min(entries.len() - 1))
                } else {
                    None
                }
            });
        }
        let suggestions = self.tools(ui, entries, library, shared);
        let mut titles = BTreeMap::new();
        for e in entries {
            *titles.entry(&e.title).or_insert(0) += 1;
        }
        ui.separator();
        let width = ui.available_width() - 16. - ui.spacing().item_spacing.x * columns.len() as f32;
        let file_width = (width * if self.tab == Tab::Review { 0.22 } else { 0.29 }).max(96.);
        let w = ((width - file_width) / columns.len() as f32).max(60.);
        ui.horizontal(|ui| {
            options::column(ui, file_width, |ui| ui.strong(tr("Document", "Dokument")));
            for &field in columns {
                options::column(ui, w, |ui| ui.strong(field.label()));
            }
        });
        let h = (ui.clip_rect().bottom() - ui.cursor().top() - 18.).max(84.);
        let row_height = if suggestions.is_empty() { 28. } else { 42. };
        let mut area = egui::ScrollArea::vertical()
            .id_salt(id)
            .max_height(h)
            .auto_shrink([false, true]);
        if let Some(next) = jump {
            let stride = row_height + ui.spacing().item_spacing.y;
            let y = next as f32 * stride;
            let old = egui::scroll_area::State::load(
                ui.ctx(),
                ui.make_persistent_id(egui::IdSalt::new(id)),
            )
            .unwrap_or_default()
            .clamped_offset()
            .y;
            area = area.vertical_scroll_offset(old.clamp((y + stride - h).max(0.), y));
            if self.series.is_some() && next != r {
                self.series = Some(Default::default());
            }
            self.active = (next, c);
            let focus = cell(next, c);
            ui.memory_mut(|m| m.request_focus(focus));
            let mut state = TextEditState::load(ui.ctx(), focus).unwrap_or_default();
            let n = self
                .value(entries[next], columns[c], shared)
                .chars()
                .count();
            state
                .cursor
                .set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(n))));
            state.store(ui.ctx(), focus);
        }
        area.show_rows(ui, row_height, entries.len(), |ui, range| {
            for i in range {
                let e = entries[i];
                ui.horizontal(|ui| {
                    ui.set_height(row_height);
                    options::column(ui, file_width, |ui| {
                        ui.weak(format!("{}.", i + 1));
                        let name = if titles[&e.title] > 1 {
                            e.source
                                .relative
                                .file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                        } else {
                            std::borrow::Cow::Borrowed(e.title.as_str())
                        };
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.;
                            ui.add(egui::Label::new(name.as_ref()).truncate())
                                .on_hover_text(format!("{}\n{}", e.title, e.source.path.display()));
                            if let Some(next) = suggestions.get(&i) {
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(format!("→ {next}"))
                                            .small()
                                            .color(chrome::color("value", ui.visuals().dark_mode)),
                                    )
                                    .truncate(),
                                );
                            }
                        });
                    });
                    for (j, &field) in columns.iter().enumerate() {
                        if field.controlled() && !shared.managed(&e.fields) {
                            ui.add_sized([w, 23.], egui::Label::new("—"))
                                .on_hover_text(tr(
                                    "Document control is off",
                                    "Dokumentstyring er av",
                                ));
                            continue;
                        }
                        let mut value = self.value(e, field, shared).to_string();
                        let hint = match field {
                            _ if field.is_date() => crate::locale::dates().hint(),
                            Field::Title => e.fields.heading.as_str(),
                            Field::Author => {
                                e.fields.project.as_ref().map_or("", |p| p.author.as_str())
                            }
                            _ => "",
                        };
                        let status = self.status(&e.source.path, shared);
                        let enabled = field.editable(status);
                        if !enabled && status.is_some() {
                            value.clear();
                        }
                        let invalid = enabled && !field.valid(&value);
                        let edited = self
                            .rows
                            .get(&e.source.path)
                            .is_some_and(|row| row.contains_key(&field));
                        if field.is_date() && !edited && field.slot(shared).is_none() {
                            value = library::display_date(&value);
                        }
                        let response = if field == Field::Status {
                            self.status_cell(ui, e, shared, w)
                        } else {
                            ui.add_enabled_ui(enabled, |ui| {
                                ui.add_sized(
                                    [w, 23.],
                                    egui::TextEdit::singleline(&mut value)
                                        .id(cell(i, j))
                                        .hint_text(hint),
                                )
                            })
                            .inner
                        };
                        if response.has_focus() || response.clicked() {
                            if self.active.0 != i && self.series.is_some() {
                                self.series = Some(Default::default());
                            }
                            self.active = (i, j);
                        }
                        if field != Field::Status && response.changed() {
                            if field == Field::Number && self.series.is_some() {
                                self.series = Some(Default::default());
                            }
                            self.error.clear();
                            self.edit(e, field, value, shared);
                        }
                        if self.active == (i, j) {
                            ui.painter().rect_stroke(
                                response.rect.expand(1.),
                                3.,
                                (1.3, chrome::color("focus", ui.visuals().dark_mode)),
                                egui::StrokeKind::Outside,
                            );
                        }
                        if invalid || edited {
                            let color = chrome::color(
                                if invalid { "error" } else { "accent" },
                                ui.visuals().dark_mode,
                            );
                            ui.painter().hline(
                                response.rect.x_range(),
                                response.rect.bottom(),
                                (1.5, color),
                            );
                        }
                    }
                });
            }
        });
    }
}
