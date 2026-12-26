// The visible control table is ordinary Markdown. Use Linje Writer's editor bounds so
// an example inside a code fence or a nested table cannot be rewritten.
use crate::locale::{pick as tr, tr_format};
use crate::{
    change_log::Entry,
    library::{DocumentLanguage, Properties, date, saved_date},
    project::Project,
    publish::escape,
    update::Changes,
};
use ark_core::sheet::{self, Sheet};
use ark_desktop::markdown::{self, BlockKind};
use serde::{Deserialize, Serialize};
use std::{io, ops::Range};

const CONTROL: [&str; 2] = ["Dokumentstyring", "Document control"];
const HISTORY: [&str; 2] = ["Endringslogg", "Change log"];
pub const APPROVER: usize = 5;
pub const APPROVAL_DATE: usize = 6;
// Keep the original Norwegian spelling below for imported Markdown.
const BOKMAL_ROWS: [&str; 9] = [
    "Dokumentnavn",
    "Dokumentnummer",
    "Revisjon",
    "Revisjonsdato",
    "Dokumenteier",
    "Godkjent av",
    "Godkjenningsdato",
    "Neste gjennomgang",
    "Gyldig fra",
];
const LABELS: [[&str; 2]; 9] = [
    ["Dokumentnavn", "Document name"],
    ["Dok.nr", "Document number"],
    ["Rev.nr", "Revision"],
    ["Rev.dato", "Revision date"],
    ["Dokumenteier", "Document owner"],
    ["Godkjent av", "Approved by"],
    ["Godkjent dato", "Approval date"],
    ["Neste gjennomgang", "Next review"],
    ["Gyldig fra", "Valid from"],
];

// The nine stored rows keep their historical order. Status and author
// are linked outputs with optional labels, independent of that array.
pub const STATUS_ROW: usize = LABELS.len();
pub const AUTHOR_ROW: usize = STATUS_ROW + 1;
pub const HEADING: usize = AUTHOR_ROW + 1;
#[derive(Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct LabelEdits {
    pub text: [bool; HEADING + 3],
    pub checked: [bool; HEADING],
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Labels {
    pub title: String,
    pub rows: [String; LABELS.len()],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    // Wording only. The value always comes from Properties::author_name().
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub written_by: Option<String>,
    // Without an explicit selection, include extra date rows only when filled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<[bool; LABELS.len()]>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hide_empty: bool,
    pub history: String,
    pub change: String,
}

// Binder through 0.7 stored eight labels and an optional matching visibility mask.
// Some projects explicitly used the review slot for the effective date instead.
pub fn upgrade_labels(labels: &mut serde_json::Value) -> bool {
    const REVIEW: usize = 7;
    let Some(rows) = labels.get_mut("rows").and_then(|v| v.as_array_mut()) else {
        return false;
    };
    if rows.len() != 8 {
        return false;
    }
    let name = rows[REVIEW]
        .as_str()
        .unwrap_or_default()
        .trim()
        .trim_end_matches(':')
        .trim();
    let validity = ["Gyldig fra", "Valid from", "Effective date"]
        .iter()
        .any(|s| name.eq_ignore_ascii_case(s));
    let lang = usize::from(
        !name.eq_ignore_ascii_case("Gyldig fra") && !name.eq_ignore_ascii_case("Neste gjennomgang"),
    );
    let added = if validity {
        std::mem::replace(&mut rows[REVIEW], LABELS[REVIEW][lang].into())
    } else {
        LABELS[8][lang].into()
    };
    rows.push(added);
    if let Some(mask) = labels.get_mut("visible").and_then(|v| v.as_array_mut())
        && mask.len() == 8
    {
        mask.push(false.into());
        if validity {
            mask.swap(REVIEW, 8);
        }
    }
    validity
}

impl Default for Labels {
    fn default() -> Self {
        // Missing fields in older serialized labels retain the old selection.
        Self {
            status: Some("Status".into()),
            visible: Some([true; LABELS.len()]),
            ..Self::for_language(1)
        }
    }
}
impl Labels {
    fn for_language(lang: usize) -> Self {
        Self {
            title: CONTROL[lang].into(),
            visible: None,
            status: None,
            written_by: None,
            hide_empty: false,
            rows: LABELS.map(|n| n[lang].to_owned()),
            history: HISTORY[lang].into(),
            change: "Change".into(),
        }
    }
    pub fn visible_rows(&self) -> [bool; LABELS.len()] {
        self.visible.unwrap_or([true; LABELS.len()])
    }

    pub fn for_document(p: &Properties, defaults: Option<&Self>) -> Self {
        let mut labels = p
            .control_labels
            .as_ref()
            .or(p.existing_labels.as_deref())
            .or(defaults)
            .cloned()
            .unwrap_or_else(|| {
                Self::for_output(
                    p.document_language
                        .or_else(|| language_of(p))
                        .unwrap_or_else(DocumentLanguage::current),
                )
            });
        if let Some(rows) = &p.log_rows {
            labels.history = unescape(&rows[0][0]);
        }
        labels
    }

    pub fn wording(&self, i: usize) -> &str {
        match i {
            STATUS_ROW => self.status.as_deref().unwrap_or("Status"),
            AUTHOR_ROW => self
                .written_by
                .as_deref()
                .unwrap_or_else(|| tr("Written by", "Skrevet av")),
            HEADING => &self.title,
            i if i == HEADING + 1 => &self.history,
            i if i == HEADING + 2 => &self.change,
            _ => &self.rows[i],
        }
    }

    pub fn differences(&self, other: &Self, mixed: &mut LabelEdits) {
        for (i, (a, b)) in self.rows.iter().zip(&other.rows).enumerate() {
            mixed.text[i] |= a != b;
            mixed.checked[i] |= self.visible_rows()[i] != other.visible_rows()[i];
        }
        for (i, a, b) in [
            (STATUS_ROW, &self.status, &other.status),
            (AUTHOR_ROW, &self.written_by, &other.written_by),
        ] {
            mixed.checked[i] |= a.is_some() != b.is_some();
            mixed.text[i] |= a != b;
        }
        mixed.text[HEADING] |= self.title != other.title;
        mixed.text[HEADING + 1] |= self.history != other.history;
        mixed.text[HEADING + 2] |= self.change != other.change;
    }

    fn patch(&mut self, base: &Self, edited: &Self, edits: &LabelEdits) {
        for (i, ((slot, old), new)) in self
            .rows
            .iter_mut()
            .chain([&mut self.title, &mut self.history, &mut self.change])
            .zip(
                base.rows
                    .iter()
                    .chain([&base.title, &base.history, &base.change]),
            )
            .zip(
                edited
                    .rows
                    .iter()
                    .chain([&edited.title, &edited.history, &edited.change]),
            )
            .enumerate()
        {
            let index = if i < LABELS.len() { i } else { i + 2 };
            if new != old || edits.text[index] {
                slot.clone_from(new);
            }
        }
        if base.status != edited.status || edits.checked[STATUS_ROW] || edits.text[STATUS_ROW] {
            self.status.clone_from(&edited.status);
        }
        if base.written_by != edited.written_by
            || edits.checked[AUTHOR_ROW]
            || edits.text[AUTHOR_ROW]
        {
            self.written_by.clone_from(&edited.written_by);
        }
        if base.visible != edited.visible || edits.checked[..LABELS.len()].contains(&true) {
            let mut rows = self.visible_rows();
            for (i, ((slot, old), new)) in rows
                .iter_mut()
                .zip(base.visible_rows())
                .zip(edited.visible_rows())
                .enumerate()
            {
                if old != new || edits.checked[i] {
                    *slot = new;
                }
            }
            self.visible = Some(rows);
            self.hide_empty = edited.hide_empty;
        }
    }

    // Deserializing old files must not depend on the current display language.
    #[cfg(test)]
    pub fn localized() -> Self {
        Self::for_output(DocumentLanguage::current())
    }
    pub fn for_output(language: DocumentLanguage) -> Self {
        if language == DocumentLanguage::English {
            return Self::default();
        }
        Self {
            title: CONTROL[0].into(),
            rows: BOKMAL_ROWS.map(String::from),
            history: HISTORY[0].into(),
            change: "Endring".into(),
            ..Self::default()
        }
    }

    #[cfg(test)]
    pub fn reset(&self) -> Self {
        self.reset_for(DocumentLanguage::current())
    }
    pub fn reset_for(&self, language: DocumentLanguage) -> Self {
        let mut words = Self::for_output(language);
        if self.written_by.is_some() {
            words.written_by = Some(
                if language == DocumentLanguage::Bokmal {
                    "Skrevet av"
                } else {
                    "Written by"
                }
                .into(),
            );
        }
        self.with_wording(words)
    }

    fn with_wording(&self, mut words: Self) -> Self {
        words.visible = self.visible;
        words.written_by = self.written_by.as_ref().map(|_| {
            words
                .written_by
                .take()
                .unwrap_or_else(|| tr("Written by", "Skrevet av").into())
        });
        words.hide_empty = self.hide_empty;
        words.status = self
            .status
            .as_ref()
            .map(|_| words.status.take().unwrap_or_else(|| "Status".into()));
        words
    }

    pub fn validate(&self) -> io::Result<()> {
        if self.visible == Some([false; LABELS.len()])
            && self.status.is_none()
            && self.written_by.is_none()
        {
            return Err(io::Error::other(tr(
                "Select at least one table field.",
                "Velg minst ett tabellfelt.",
            )));
        }
        let mut seen = std::collections::BTreeSet::new();
        for item in [&self.title, &self.history, &self.change]
            .into_iter()
            .chain(&self.rows)
            .chain(&self.status)
            .chain(&self.written_by)
        {
            if item.trim().trim_end_matches(':').trim().is_empty()
                || item.contains(['\n', '\r', '\0'])
            {
                return Err(io::Error::other(tr(
                    "Give each table label a name on a single line.",
                    "Skriv hver etikett på én linje.",
                )));
            }
        }
        for item in self.rows.iter().chain(&self.status).chain(&self.written_by) {
            if !seen.insert(item.trim().trim_end_matches(':').trim().to_lowercase()) {
                return Err(io::Error::other(tr(
                    "Use a different label for each table row.",
                    "Bruk ulike etiketter for tabellradene.",
                )));
            }
        }
        if self.title.trim().eq_ignore_ascii_case(self.history.trim()) {
            return Err(io::Error::other(tr(
                "Give the table and change log different headings.",
                "Bruk ulike overskrifter for tabellen og endringsloggen.",
            )));
        }
        Ok(())
    }
    pub fn row_inputs(&mut self) -> impl Iterator<Item = (&'static str, &mut String)> {
        LABELS
            .iter()
            .zip(BOKMAL_ROWS)
            .map(|(pair, nb)| tr(pair[1], nb))
            .zip(self.rows.iter_mut())
    }
}

#[derive(Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub enum Table {
    #[default]
    Keep,
    Insert,
    End,
    Off,
    Project,
}
struct Located {
    range: Range<usize>,
    sheet: Sheet,
    language: usize,
}

fn locate(text: &str, names: [&str; 2], custom: Option<&str>) -> io::Result<Option<Located>> {
    let matches = |name: &str| -> Option<usize> {
        let name = unescape(name);
        if let Some(custom) = custom {
            return name
                .eq_ignore_ascii_case(custom.trim())
                .then_some(usize::from(!name.eq_ignore_ascii_case(names[0])));
        }
        if names == CONTROL && name.eq_ignore_ascii_case("Dokumentkontroll") {
            return Some(0);
        }
        names.iter().position(|n| name.eq_ignore_ascii_case(n))
    };
    if !text.contains('|')
        || !text
            .lines()
            .filter(|line| line.contains('|'))
            .any(|line| matches(&sheet::fields(line)[0]).is_some())
    {
        return Ok(None);
    }
    let blocks = markdown::parse_shared(text, None);
    let mut found = None;
    let mut chars = text.char_indices().enumerate().peekable();
    for block in blocks.iter() {
        if !matches!(block.kind, BlockKind::TableRow { header: true, .. })
            || block.indent != 0
            || block.quote_depth != 0
            || block.item
        {
            continue;
        }
        let Some(start) = block.source_start else {
            continue;
        };
        while chars.peek().is_some_and(|(i, _)| *i < start) {
            chars.next();
        }
        let Some(&(_, (byte, _))) = chars.peek() else {
            continue;
        };
        let cells = sheet::fields(text[byte..].lines().next().unwrap_or_default());
        let Some(language) = matches(&cells[0]) else {
            continue;
        };
        if cells.len() != 2 || !cells[1].is_empty() {
            continue;
        }
        if found.is_some() {
            return Err(io::Error::other(tr_format!(
                "Check the {} table. Expected one two-column table with a blank second heading.",
                "Sjekk tabellen {}. Forventet én tabell med to kolonner og tom andre overskrift.",
                tr(names[1], names[0])
            )));
        }
        let (range, sheet) = markdown::table_at(text, &blocks, start)
            .map_err(io::Error::other)?
            .ok_or_else(|| {
                io::Error::other(tr(
                    "Cannot safely update this table.",
                    "Kan ikke oppdatere tabellen på en trygg måte.",
                ))
            })?;
        found = Some(Located {
            range,
            sheet,
            language,
        });
    }
    Ok(found)
}

fn key_field(raw: &str, custom: Option<&Labels>) -> Option<usize> {
    let name = unescape(raw);
    let label = name.trim_end_matches(':').trim();
    if let Some(custom) = custom {
        return custom.rows.iter().position(|n| {
            n.trim()
                .trim_end_matches(':')
                .trim()
                .eq_ignore_ascii_case(label)
        });
    }
    if label.eq_ignore_ascii_case("Review date") {
        return Some(7);
    }
    LABELS
        .iter()
        .position(|names| names.iter().any(|n| label.eq_ignore_ascii_case(n)))
        .or_else(|| {
            BOKMAL_ROWS
                .iter()
                .position(|n| label.eq_ignore_ascii_case(n))
        })
}
pub fn unescape(raw: &str) -> String {
    let mut value = String::new();
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.peek().is_some_and(char::is_ascii_punctuation) {
            value.push(chars.next().unwrap());
        } else {
            value.push(c)
        }
    }
    value
}

impl Located {
    fn positions(&self, custom: Option<&Labels>) -> io::Result<[Option<usize>; LABELS.len()]> {
        let mut positions = [None; LABELS.len()];
        for (i, row) in self.sheet.rows.iter().enumerate().skip(1) {
            if let Some(k) = key_field(&row[0], custom)
                && positions[k].replace(i).is_some()
            {
                return Err(io::Error::other(tr_format!(
                    "Duplicate control field · {}",
                    "Duplisert kontrollfelt · {}",
                    tr(LABELS[k][1], LABELS[k][0])
                )));
            }
        }
        Ok(positions)
    }
}

// Language of a recognized imported table supplies defaults for additional
// generated rows only. Never infer that its existing text may be translated.
pub fn language_of(p: &Properties) -> Option<DocumentLanguage> {
    let title = p
        .control_labels
        .as_ref()
        .or(p.existing_labels.as_deref())
        .map(|l| l.title.as_str());
    let history = p.log_rows.as_ref().and_then(|r| r.first()?.first());
    match (title, history.map(String::as_str)) {
        (Some("Dokumentkontroll" | "Dokumentstyring"), _) | (None, Some("Endringslogg")) => {
            Some(DocumentLanguage::Bokmal)
        }
        (Some("Document control"), _) | (None, Some("Change log")) => {
            Some(DocumentLanguage::English)
        }
        _ => None,
    }
}

pub fn read(text: &str, p: &mut Properties) -> io::Result<()> {
    p.existing_labels = None;
    let log = locate(
        text,
        HISTORY,
        p.control_labels.as_ref().map(|l| l.history.as_str()),
    )?;
    if log.is_some() && p.hidden_log.is_some() {
        return Err(io::Error::other(tr(
            "Both a visible and a hidden change log exist. Check the file in Linje Writer.",
            "Det finnes både en synlig og en skjult endringslogg. Sjekk filen i Linje Writer.",
        )));
    }
    let hidden = |raw: &str, names, title| -> io::Result<Sheet> {
        let h = locate(raw, names, title)?
            .filter(|h| h.range == (0..raw.len()))
            .ok_or_else(|| {
                io::Error::other(tr(
                    "Check the hidden table in the document settings.",
                    "Sjekk den skjulte tabellen i dokumentinnstillingene.",
                ))
            })?;
        Ok(h.sheet)
    };
    p.log_last = log
        .as_ref()
        .is_some_and(|h| text[h.range.end..].trim().is_empty());
    p.log_first = if let Some(h) = &log {
        let prefix = &text[..h.range.start];
        log_position(prefix, p.control_labels.as_ref())
            .is_ok_and(|pos| prefix[pos..].trim().is_empty())
    } else {
        false
    };
    p.log_rows = match &p.hidden_log {
        Some(raw) => Some(
            hidden(
                raw,
                HISTORY,
                p.control_labels.as_ref().map(|l| l.history.as_str()),
            )?
            .rows
            .into(),
        ),
        None => log.map(|h| h.sheet.rows.into()),
    };
    if let Some(raw) = &p.hidden_control {
        hidden(
            raw,
            CONTROL,
            p.control_labels.as_ref().map(|l| l.title.as_str()),
        )?;
    }
    let Some(table) = locate(
        text,
        CONTROL,
        p.control_labels.as_ref().map(|l| l.title.as_str()),
    )?
    else {
        return Ok(());
    };
    if p.hidden_control.is_some() {
        return Err(io::Error::other(tr(
            "Both a visible and a hidden control table exist. Check the file in Linje Writer.",
            "Det finnes både en synlig og en skjult kontrolltabell. Sjekk filen i Linje Writer.",
        )));
    }
    let positions = table.positions(p.control_labels.as_ref())?;
    {
        let mut labels = p
            .control_labels
            .clone()
            .unwrap_or_else(|| Labels::for_language(table.language));
        labels.title = unescape(&table.sheet.rows[0][0]);
        for (label, row) in labels.rows.iter_mut().zip(positions) {
            if let Some(index) = row {
                *label = unescape(&table.sheet.rows[index][0])
                    .trim_end_matches(':')
                    .trim()
                    .to_owned();
            }
        }
        p.existing_labels = Some(Box::new(labels));
    }
    for (i, field) in [
        &mut p.name,
        &mut p.number,
        &mut p.revision,
        &mut p.revision_date,
        &mut p.owner,
        &mut p.approved_by,
        &mut p.approval_date,
        &mut p.review_date,
        &mut p.valid_from,
    ]
    .into_iter()
    .enumerate()
    {
        if let Some(row) = positions[i] {
            let value = unescape(&table.sheet.rows[row][1]);
            *field = if matches!(i, 3 | 6..=8) {
                saved_date(&value, Some(field))
            } else {
                value
            };
        }
    }
    Ok(())
}

fn display(value: &str, i: usize, p: &Properties) -> String {
    if matches!(i, 3 | 6..=8) {
        escape(&p.output_date(value))
    } else {
        escape(value)
    }
}

fn insertion(text: &str) -> io::Result<usize> {
    let offset = text.len() - text.trim_start().len();
    let first = &text[offset..];
    if first.starts_with("# ") {
        return Ok(offset + first.find('\n').unwrap_or(first.len()));
    }
    if first.starts_with("---\n") {
        let mut end = offset + 4;
        for line in text[end..].split_inclusive('\n') {
            end += line.len();
            if matches!(line.trim(), "---" | "...") {
                return Ok(end);
            }
        }
        return Err(io::Error::other(tr(
            "Check the opening Markdown front matter.",
            "Sjekk metadataene i starten av Markdown-filen.",
        )));
    }
    Ok(0)
}

// Linked rows are output only. Never treat printed text as an approval
// or as a document override of the project author.
#[derive(Clone, Copy, PartialEq)]
enum LinkedRow {
    Author,
    Status,
}
impl LinkedRow {
    fn label(self, labels: Option<&Labels>) -> Option<&str> {
        labels.and_then(|l| match self {
            Self::Author => l.written_by.as_deref(),
            Self::Status => l.status.as_deref(),
        })
    }
    fn update(self, sheet: &mut Sheet, prior: Option<&Labels>, p: &Properties) -> io::Result<bool> {
        let old = self.label(prior);
        let new = self
            .label(p.control_labels.as_ref())
            .filter(|_| self != Self::Status || p.managed());
        if old.is_none() && new.is_none() {
            return Ok(false);
        }
        let key = |s: &str| s.trim().trim_end_matches(':').trim().to_lowercase();
        let mut index = None;
        for (i, row) in sheet.rows.iter().enumerate().skip(1) {
            let name = key(&unescape(&row[0]));
            if old.is_some_and(|s| key(s) == name) {
                if index.replace(i).is_some() {
                    return Err(io::Error::other(tr(
                        "Duplicate linked rows. Check the table in Linje Writer.",
                        "Flere rader har samme navn. Sjekk tabellen i Linje Writer.",
                    )));
                }
            } else if new.is_some_and(|s| key(s) == name) {
                return Err(io::Error::other(tr(
                    "This row name is already in use. Choose another name.",
                    "Radnavnet er allerede i bruk. Velg et annet navn.",
                )));
            }
        }
        if let Some(label) = new {
            let row = vec![
                format!(
                    "{}:",
                    crate::publish::escape(label.trim().trim_end_matches(':').trim())
                ),
                escape(match self {
                    Self::Author => p.author_name(),
                    Self::Status => p.printed_status(),
                }),
            ];
            if let Some(i) = index {
                if sheet.rows[i] == row {
                    return Ok(false);
                }
                sheet.rows[i] = row;
            } else {
                let after = if self == Self::Author { 4 } else { APPROVER };
                let at = sheet
                    .rows
                    .iter()
                    .position(|r| {
                        key_field(&r[0], p.control_labels.as_ref()).is_some_and(|i| i >= after)
                    })
                    .unwrap_or(sheet.rows.len());
                sheet.rows.insert(at.max(1), row);
            }
        } else if let Some(i) = index {
            sheet.rows.remove(i);
        } else {
            return Ok(false);
        }
        Ok(true)
    }
}

pub fn render_status(text: &mut String, p: &Properties) -> io::Result<()> {
    let labels = p.control_labels.as_ref();
    let pending = p.status != crate::Stage::Approved || p.approved_hash.is_none();
    if p.existing_labels.is_none() {
        return Ok(());
    }
    if let Some(mut table) = locate(text, CONTROL, labels.map(|l| l.title.as_str()))? {
        let mut changed = LinkedRow::Author.update(&mut table.sheet, labels, p)?;
        changed |= LinkedRow::Status.update(&mut table.sheet, labels, p)?;
        let positions = table.positions(labels)?;
        if p.date_format.is_some() {
            for (i, value) in [
                (3, &p.revision_date),
                (6, &p.approval_date),
                (7, &p.review_date),
                (8, &p.valid_from),
            ] {
                if let Some(row) = positions[i]
                    && crate::library::valid_date(value)
                {
                    let cell = &mut table.sheet.rows[row][1];
                    let formatted = p.output_date(value);
                    changed |= *cell != formatted;
                    *cell = formatted;
                }
            }
        }
        if !p.managed() {
            let mut remove = [positions[APPROVER], positions[APPROVAL_DATE]];
            remove.sort_unstable();
            for row in remove.into_iter().rev().flatten() {
                table.sheet.rows.remove(row);
                changed = true;
            }
        } else if pending {
            // Imported tables and externally edited files can still contain a
            // previous approval. Mask only the recognized cells in this output.
            for &row in [positions[APPROVER], positions[APPROVAL_DATE]]
                .iter()
                .flatten()
            {
                let cell = &mut table.sheet.rows[row][1];
                changed |= !cell.is_empty();
                cell.clear();
            }
        }
        if changed {
            text.replace_range(table.range, &table.sheet.markdown());
        }
    }
    Ok(())
}

fn write(
    text: &mut String,
    p: &Properties,
    before: &Properties,
    format_dates: bool,
    mode: Table,
    details: &mut Vec<String>,
) -> io::Result<()> {
    let values = |p: &Properties| {
        [
            p.name.clone(),
            p.number.clone(),
            p.revision.clone(),
            p.revision_date.clone(),
            p.owner.clone(),
            p.approved_by.clone(),
            p.approval_date.clone(),
            p.review_date.clone(),
            p.valid_from.clone(),
        ]
    };
    let old = values(before);
    let restoring = before.hidden_control.is_some() && mode == Table::Insert;
    let mut new = values(p);
    let relabel = before.control_labels != p.control_labels;
    let prior = before.control_labels.as_ref();
    let existing = locate(text, CONTROL, prior.map(|l| l.title.as_str()))?;
    if existing.is_none() && mode == Table::Keep {
        return Ok(());
    }
    let insert = existing.is_none();
    let mut table = if let Some(t) = existing {
        t
    } else {
        let language = 1;
        let at = insertion(text)?;
        Located {
            range: at..at,
            language,
            sheet: Sheet::parse(&format!("| {} |  |\n| --- | --- |", CONTROL[language]))
                .map_err(io::Error::other)?,
        }
    };
    let lang = table.language;
    if new[0].is_empty() && (mode != Table::Keep || relabel) {
        new[0].clone_from(&p.heading)
    }
    let rows = table.positions(prior)?;
    let defaults = Labels::for_language(lang);
    let labels = p.control_labels.as_ref().unwrap_or(&defaults);
    labels.validate()?;
    let mut changed = insert;
    if insert || relabel {
        table.sheet.rows[0][0] = crate::publish::escape(labels.title.trim());
        changed = true;
    }
    let row_label = |i: usize| {
        format!(
            "{}:",
            crate::publish::escape(labels.rows[i].trim().trim_end_matches(':').trim())
        )
    };
    let visible = labels.visible_rows();
    let mut remove = vec![];
    let mut additions = vec![];
    for (i, value) in new.iter().enumerate() {
        if (!p.managed() && matches!(i, APPROVER | APPROVAL_DATE))
            || !visible[i]
            || (labels.hide_empty && value.trim().is_empty())
        {
            if let Some(row) = rows[i] {
                remove.push(row);
            }
            continue;
        }
        // Approval rows may have been omitted while control was disabled.
        // An explicit row choice still applies when the same signer returns.
        let restore_signer = matches!(i, APPROVER | APPROVAL_DATE)
            && rows[i].is_none()
            && labels.visible.is_some()
            && !value.is_empty();
        if mode == Table::Keep
            && !restore_signer
            && old[i] == *value
            && !relabel
            && !(format_dates
                && matches!(i, 3 | 6..=8)
                && rows[i].is_some()
                && date(value).is_some())
        {
            continue;
        }
        let cell = display(value, i, p);
        if let Some(row) = rows[i] {
            if relabel {
                table.sheet.rows[row][0] = row_label(i);
            }
            if old[i] != *value
                || ((restoring || format_dates && matches!(i, 3 | 6..=8))
                    && table.sheet.rows[row][1] != cell)
            {
                table.sheet.rows[row][1] = cell;
                changed = true;
            }
        } else if labels.visible.is_some()
            || (mode != Table::Keep && (i < 6 || !value.is_empty()))
            || (old[i] != *value && !value.is_empty())
        {
            additions.push((i, vec![row_label(i), cell]));
        }
    }
    // Only remove recognized rows. The original values remain in Binder metadata.
    if !remove.is_empty() || !additions.is_empty() {
        changed = true;
        remove.sort_unstable();
        for row in remove.into_iter().rev() {
            table.sheet.rows.remove(row);
        }
        // Restore rows in field order, preserving extra rows and their relative order.
        for (i, row) in additions {
            let positions = table.positions(p.control_labels.as_ref())?;
            let at = positions[i + 1..]
                .iter()
                .flatten()
                .next()
                .copied()
                .unwrap_or(table.sheet.rows.len());
            table.sheet.rows.insert(at, row);
        }
    }
    if LinkedRow::Author.update(&mut table.sheet, prior, p)? {
        changed = true;
        details.push(match labels.written_by.as_deref() {
            None => tr("Hide author row", "Skjul forfatterraden").to_owned(),
            Some(label) => {
                let author = if p.author_name().is_empty() {
                    tr("No author specified", "Ingen forfatter angitt")
                } else {
                    p.author_name()
                };
                format!("{label} · {author}")
            }
        });
    }
    if LinkedRow::Status.update(&mut table.sheet, prior, p)? {
        changed = true;
        if labels.status.is_some() && p.managed() {
            details.push(tr_format!(
                "Table status · {}",
                "Tabellstatus · {}",
                p.printed_status()
            ));
        }
    }
    if table.sheet.rows.len() == 1 && p.managed() {
        return Err(io::Error::other(tr(
            "No visible rows. Select a table field with a value.",
            "Ingen synlige rader. Velg et tabellfelt med verdi.",
        )));
    }
    table.positions(p.control_labels.as_ref())?;
    let mut rendered = table.sheet.markdown();
    if insert {
        if table.range.start > 0 {
            rendered.insert_str(0, "\n\n")
        }
        if !text[table.range.end..].starts_with("\n\n") {
            rendered.push_str("\n\n")
        }
    }
    if changed {
        if insert || relabel {
            details.push(crate::locale::tr_format!(
                "{} · {} · {} rows",
                "{} · {} · {} rader",
                if insert {
                    tr("Add table", "Legg til tabell")
                } else {
                    tr("Update table", "Oppdater tabell")
                },
                labels.title,
                table.sheet.rows.len() - 1
            ));
        }
        if !insert && !relabel {
            let mut summary = vec![tr(
                "Update control table",
                "Oppdater dokumentstyringstabell",
            )];
            summary.extend(
                new[..2]
                    .iter()
                    .map(String::as_str)
                    .filter(|s| !s.is_empty()),
            );
            let revision;
            if !new[2].is_empty() {
                revision = tr_format!("Revision {}", "Revisjon {}", new[2]);
                summary.push(&revision);
            }
            details.push(summary.join(" · "));
        }
        text.replace_range(table.range.clone(), &rendered);
    }
    if relabel || insert {
        let check = locate(text, CONTROL, Some(&labels.title))?.ok_or_else(|| {
            io::Error::other(tr("Check the table heading.", "Sjekk tabelloverskriften."))
        })?;
        check.positions(p.control_labels.as_ref())?;
    }
    Ok(())
}

impl Table {
    pub const PLACEMENTS: [Self; 3] = [Self::Insert, Self::End, Self::Off];

    pub fn placement(show: Option<bool>, end: bool) -> Option<Self> {
        show.map(|visible| {
            if !visible {
                Self::Off
            } else if end {
                Self::End
            } else {
                Self::Insert
            }
        })
    }

    pub fn visibility_label(visible: bool) -> &'static str {
        if visible {
            tr("Visible", "Synlig")
        } else {
            tr("Hidden", "Skjult")
        }
    }

    pub fn placement_label(self) -> &'static str {
        match self {
            Self::Insert => tr("At the start", "I starten"),
            Self::End => tr("At the end", "På slutten"),
            Self::Off => tr("Hidden", "Skjult"),
            Self::Keep | Self::Project => tr("As in file", "Som i filen"),
        }
    }

    pub fn visible(
        self,
        fields: &Properties,
        project: Option<&Project>,
        log: bool,
        editing_log: bool,
    ) -> bool {
        let (local, shared, present) = if log {
            (
                fields.show_log,
                project.and_then(|p| p.rules.show_log),
                fields.log_visible(),
            )
        } else {
            (
                fields.show_control,
                project.and_then(|p| p.rules.show_control),
                fields.existing_labels.is_some(),
            )
        };
        match self {
            Self::Insert | Self::End => true,
            Self::Off => false,
            Self::Project => shared.unwrap_or(present),
            Self::Keep => local
                .or(shared)
                .unwrap_or(present || (log && editing_log && fields.hidden_log.is_none())),
        }
    }

    fn apply(self, slot: &mut Option<bool>, name: &str, details: &mut Vec<String>) {
        let (value, action) = match self {
            Self::Keep => return,
            Self::Project => (None, tr("Follow project", "Følg prosjektet")),
            Self::Insert | Self::End => (Some(true), Self::visibility_label(true)),
            Self::Off => (Some(false), Self::visibility_label(false)),
        };
        if *slot != value {
            *slot = value;
            details.push(format!("{name} · {action}"));
        }
    }
}

fn insert_table(text: &mut String, at: usize, table: &str) {
    let prefix = if at == 0 { "" } else { "\n\n" };
    let suffix = if text[at..].starts_with("\n\n") {
        ""
    } else {
        "\n\n"
    };
    text.insert_str(at, &format!("{prefix}{table}{suffix}"));
}

fn log_position(text: &str, labels: Option<&Labels>) -> io::Result<usize> {
    match locate(text, CONTROL, labels.map(|l| l.title.as_str()))? {
        Some(table) => Ok(table.range.end),
        None => insertion(text),
    }
}

// Move the original Markdown verbatim, including any nonstandard cells.
// Keep the document's trailing line endings outside an appended table.
fn remove_table(text: &mut String, mut range: Range<usize>) {
    if text[range.end..].trim().is_empty() && text[..range.start].ends_with("\n\n") {
        range.start -= 2;
    } else if text[range.end..].starts_with("\n\n") {
        range.end += 2;
    }
    text.replace_range(range, "");
}

fn place_log(text: &mut String, labels: Option<&Labels>, end: bool) -> io::Result<bool> {
    let title = labels.map(|l| l.history.as_str());
    let unsafe_move = || {
        io::Error::other(tr(
            "Cannot safely move the change log. Check the Markdown.",
            "Kan ikke flytte endringsloggen trygt. Sjekk Markdown-teksten.",
        ))
    };
    let range = locate(text, HISTORY, title)?.ok_or_else(unsafe_move)?.range;
    let in_place = if end {
        text[range.end..].trim().is_empty()
    } else {
        let prefix = &text[..range.start];
        prefix[log_position(prefix, labels)?..].trim().is_empty()
    };
    if in_place {
        return Ok(false);
    }
    let raw = text[range.clone()].to_owned();
    remove_table(text, range);
    if end {
        let at = text.trim_end_matches('\n').len();
        let prefix = if at == 0 { "" } else { "\n\n" };
        text.insert_str(at, &format!("{prefix}{raw}"));
    } else {
        let at = log_position(text, labels)?;
        insert_table(text, at, &raw);
    }
    if locate(text, HISTORY, title)?.is_none_or(|h| text[h.range] != raw) {
        return Err(unsafe_move());
    }
    Ok(true)
}

fn hide(
    text: &mut String,
    names: [&str; 2],
    title: Option<&str>,
    slot: &mut Option<String>,
    details: &mut Vec<String>,
) -> io::Result<()> {
    if let Some(table) = locate(text, names, title)? {
        let raw = text[table.range.clone()].to_owned();
        remove_table(text, table.range);
        if slot.as_ref() != Some(&raw) {
            details.push(
                if names == CONTROL {
                    tr(
                        "Hide the control table and keep its data in the file",
                        "Skjul dokumentstyringstabellen og behold dataene i filen",
                    )
                } else {
                    tr(
                        "Hide the change log and keep its entries in the file",
                        "Skjul endringsloggen og behold oppføringene i filen",
                    )
                }
                .into(),
            );
            *slot = Some(raw);
        }
    }
    Ok(())
}

// Project-only changes use the same table placement as a reviewed file update.
// Work on a copy here, after evaluating approval against the saved document.
pub fn output(
    text: &mut String,
    fields: &mut Properties,
    project: Option<&Project>,
) -> io::Result<()> {
    if fields.tables_pending {
        let before = fields.clone();
        update(
            text,
            fields,
            &before,
            project,
            &Changes::default(),
            &mut vec![],
        )?;
    }
    if fields.log_visible() {
        write_log(
            text,
            fields,
            fields.control_labels.as_ref(),
            false,
            &Changes::default(),
            &mut vec![],
        )?;
    }
    Ok(())
}

pub fn update(
    text: &mut String,
    p: &mut Properties,
    before: &Properties,
    project: Option<&Project>,
    c: &Changes,
    details: &mut Vec<String>,
) -> io::Result<()> {
    if !c.project_update {
        c.table.apply(
            &mut p.show_control,
            tr("Control table", "Dokumentstyringstabell"),
            details,
        );
        if c.log != Table::Keep {
            let old = (p.show_log, p.log_at_end);
            p.show_log = (c.log != Table::Project).then_some(c.log != Table::Off);
            p.log_at_end = c.log == Table::End;
            if old != (p.show_log, p.log_at_end) {
                let label = if c.log == Table::Project {
                    tr("Follow project", "Følg prosjektet")
                } else {
                    c.log.placement_label()
                };
                details.push(tr_format!("Change log · {label}", "Endringslogg · {label}"));
            }
        }
    }
    let [mut control, mut log] = p.tables(project);
    if c.project_update && c.table == Table::Insert && p.show_control.is_none() {
        control = true;
    }
    if c.project_update && c.log == Table::Insert && p.show_log.is_none() {
        log = true;
    }
    if !log && c.log == Table::Keep && c.log.visible(before, project, true, c.has_log_edits()) {
        Table::Insert.apply(&mut p.show_log, tr(HISTORY[1], HISTORY[0]), details);
        log = true;
    }
    let existing = before.existing_labels.is_some() || before.hidden_control.is_some();
    let history = before.log_rows.is_some();
    let defaults = project.and_then(|p| p.rules.labels.as_ref());
    let language = p
        .document_language
        .or_else(|| language_of(p))
        .unwrap_or_else(DocumentLanguage::current);
    let generated = || Labels::for_output(language);
    if c.project_labels && (existing || history || control || log) {
        p.control_labels = Some(defaults.cloned().unwrap_or_else(generated));
    } else if let Some(labels) = &c.labels {
        let mut resolved = Labels::for_document(before, defaults);
        if let Some(base) = &c.label_base {
            if c.reset_label_text {
                // The draft carries the chosen words, even if the UI language later changes.
                resolved = if let Some(document_language) =
                    p.document_language.or_else(|| language_of(p))
                {
                    resolved.reset_for(document_language)
                } else {
                    resolved.with_wording(labels.clone())
                };
            }
            resolved.patch(base, labels, &c.label_edits);
        } else {
            resolved.clone_from(labels);
        }
        p.control_labels = Some(resolved);
    } else if !existing && !history && (control || log) && p.control_labels.is_none() {
        p.control_labels = defaults
            .cloned()
            .or_else(|| (control || language == DocumentLanguage::Bokmal).then(generated));
    } else if control && !existing && p.control_labels.is_none() {
        // Keep a standalone imported log recognizable after inserting control.
        p.control_labels = Some(Labels::for_document(before, defaults));
    }
    if control
        && !existing
        && p.status_names.is_none()
        && p.document_language.is_none()
        && language == DocumentLanguage::Bokmal
    {
        p.status_names = Some(crate::library::StatusNames::for_output(language));
    }
    let relabel = p.control_labels != before.control_labels;
    if relabel && (c.labels.is_some() || c.project_labels) {
        details.push(
            tr(
                "Update document table labels",
                "Oppdater rader og etiketter",
            )
            .into(),
        );
    }
    let prior = before.control_labels.as_ref();
    let labels = p.control_labels.as_ref();
    if let Some(labels) = labels {
        labels.validate()?;
    }
    if let Some(raw) = &before.hidden_control
        && (control || relabel)
    {
        let at = insertion(text)?;
        insert_table(text, at, raw);
        if control {
            p.hidden_control = None;
            details.push(
                tr(
                    "Restore control table",
                    "Gjenopprett dokumentstyringstabell",
                )
                .into(),
            );
        }
    }
    let add = control
        && (before.existing_labels.is_none() || (!c.project_update && c.table == Table::Insert));
    // Preserve untouched legacy dates. Only an explicit document format
    // may restyle existing cells across both tables.
    let format_dates = p.date_format.is_some();
    if control || relabel {
        write(
            text,
            p,
            before,
            format_dates,
            if add || before.hidden_control.is_some() {
                Table::Insert
            } else {
                Table::Keep
            },
            details,
        )?;
    }
    if !control && existing {
        hide(
            text,
            CONTROL,
            labels.map(|l| l.title.as_str()),
            &mut p.hidden_control,
            details,
        )?;
    }
    if let Some(raw) = &before.hidden_log
        && (log || relabel || c.has_log_edits())
    {
        let at = log_position(text, labels)?;
        insert_table(text, at, raw);
        if log {
            p.hidden_log = None;
            details.push(tr("Restore change log", "Gjenopprett endringslogg").into());
        }
    }
    if (log && (format_dates || !before.log_visible() || c.log == Table::Insert))
        || relabel
        || c.has_log_edits()
    {
        write_log(text, p, prior, log || c.has_log_edits(), c, details)?;
    }
    let moved = if let Some(end) = p.log_target(project).filter(|_| log) {
        place_log(text, labels, end)?
    } else {
        false
    };
    if moved
        && before.log_visible()
        && (p.show_log, p.log_at_end) == (before.show_log, before.log_at_end)
    {
        details.push(
            if p.log_target(project) == Some(true) {
                tr(
                    "Move change log to the end",
                    "Flytt endringsloggen til slutten",
                )
            } else {
                tr(
                    "Move change log to the start",
                    "Flytt endringsloggen til starten",
                )
            }
            .into(),
        );
    }
    if !log && (history || c.has_log_edits()) {
        hide(
            text,
            HISTORY,
            labels.map(|l| l.history.as_str()),
            &mut p.hidden_log,
            details,
        )?;
    }
    if moved
        || control != before.existing_labels.is_some()
        || log != before.log_visible()
        || relabel
    {
        let mut check = p.clone();
        read(text, &mut check)?;
        if control != check.existing_labels.is_some() || log != check.log_visible() {
            return Err(io::Error::other(tr(
                "Check the table headings and rows.",
                "Sjekk overskriftene og radene i tabellen.",
            )));
        }
        p.existing_labels = check.existing_labels;
        p.log_rows = check.log_rows;
        p.log_first = check.log_first;
        p.log_last = check.log_last;
        p.tables_pending = false;
    }
    Ok(())
}

fn log_label(row: &Entry, labels: &Labels, formatted: &str) -> String {
    let mut parts = vec![];
    if !row.revision.trim().is_empty() {
        parts.push(format!(
            "{} {}",
            escape(labels.rows[2].trim().trim_end_matches(':')),
            escape(row.revision.trim())
        ));
    }
    if !row.date.trim().is_empty() {
        parts.push(escape(formatted));
    }
    if parts.is_empty() {
        parts.push(escape(labels.change.trim()));
    }
    parts.join(" - ")
}

pub fn log_entry(cells: &[String], labels: Option<&Labels>) -> Entry {
    let label = unescape(&cells[0]);
    let (first, when) = if let Some((first, when)) = label.rsplit_once(" - ")
        && !when.trim().is_empty()
        && date(when).is_some()
    {
        (first, when)
    } else if date(&label).is_some() {
        ("", label.as_str())
    } else {
        (label.as_str(), "")
    };
    let revision = if first == labels.map_or("Change", |l| l.change.trim())
        || (first == "Endring" && labels.is_none_or(|l| l.change == "Change"))
    {
        ""
    } else {
        let prefix = labels.map_or("Revision", |l| l.rows[2].trim().trim_end_matches(':'));
        first
            .strip_prefix(prefix)
            .and_then(|s| s.strip_prefix(' '))
            .or_else(|| first.strip_prefix("Rev.nr "))
            .or_else(|| first.strip_prefix("Revisjon "))
            .unwrap_or(first)
    };
    Entry {
        revision: revision.into(),
        date: when.to_owned(),
        description: unescape(&cells[1]),
    }
}

// Keep the separator and untouched Markdown cells verbatim. A resumed draft
// must still match the row that was on screen when the edit was made.
fn write_log(
    text: &mut String,
    p: &Properties,
    prior: Option<&Labels>,
    create: bool,
    c: &Changes,
    details: &mut Vec<String>,
) -> io::Result<()> {
    let log = locate(text, HISTORY, prior.map(|l| l.history.as_str()))?;
    if log.is_none() && !create {
        return Ok(());
    }
    let defaults = log.as_ref().map_or_else(
        || {
            Labels::for_output(
                p.document_language
                    .or_else(|| language_of(p))
                    .unwrap_or_else(DocumentLanguage::current),
            )
        },
        |h| Labels::for_language(h.language),
    );
    let names = p.control_labels.as_ref().unwrap_or(&defaults);
    let mut lines = vec![
        format!("| {} |  |", escape(names.history.trim())),
        "| --- | --- |".into(),
    ];
    let mut seen = std::collections::HashSet::new();
    let mut numbers = crate::change_log::Numbers::default();
    let mut renumbered = Vec::new();
    let mut existing = vec![];
    let mut edited = 0;
    if let Some(h) = &log {
        let mut source = text[h.range.clone()].lines();
        let first = source.next().unwrap();
        if prior == p.control_labels.as_ref() {
            lines[0] = first.into();
        } else if lines[0] != first {
            details.push(tr_format!(
                "Change log heading · {}",
                "Overskrift for endringslogg · {}",
                names.history
            ));
        }
        lines[1] = source.next().unwrap().into();
        let old = prior.unwrap_or(&defaults);
        for (i, (cells, raw)) in h.sheet.rows.iter().skip(1).zip(source).enumerate() {
            let original = log_entry(cells, Some(old));
            let mut row = &original;
            if let Some(edit) = c.log_edits.get(&i)
                && edit.original == *cells
            {
                edited += 1;
                let Some(next) = &edit.row else {
                    details.push(tr_format!(
                        "Remove change log entry {} · {}",
                        "Fjern loggoppføring {} · {}",
                        i + 1,
                        original.description
                    ));
                    continue;
                };
                row = next;
            }
            if row.revision == original.revision {
                numbers.keep(&row.revision);
            } else {
                renumbered.push(row.revision.clone());
            }
            let mut result = cells.clone();
            let standard = log_label(&original, old, &original.date) == cells[0];
            let edited_date = row.date != original.date;
            let formatted = if edited_date {
                p.output_date(&date(&row.date).unwrap_or_else(|| row.date.clone()))
            } else if p.date_format.is_some() {
                p.output_date(&saved_date(&original.date, None))
            } else {
                original.date.clone()
            };
            if row.revision != original.revision
                || edited_date
                || (standard && (old.rows[2] != names.rows[2] || old.change != names.change))
            {
                result[0] = log_label(row, names, &formatted);
            } else if formatted != original.date
                && let Some(prefix) = cells[0].strip_suffix(&original.date)
            {
                result[0] = format!("{prefix}{formatted}");
            }
            if original.description != row.description {
                result[1] = escape(row.description.trim());
            }
            if result == *cells {
                existing.push(raw.to_owned());
            } else {
                details.push(tr_format!(
                    "Change log entry {} · {} · {}",
                    "Loggoppføring {} · {} · {}",
                    i + 1,
                    unescape(&result[0]),
                    row.description
                ));
                existing.push(format!("| {} | {} |", result[0], result[1]));
            }
            seen.insert(result);
        }
    } else {
        details.push(tr_format!(
            "Add change log · {}",
            "Legg til endringslogg · {}",
            names.history
        ));
    }
    if edited != c.log_edits.len() {
        return Err(io::Error::other(tr(
            "The change log has changed. Reopen it and check the saved entries.",
            "Endringsloggen er endret. Åpne den på nytt og sjekk lagrede oppføringer.",
        )));
    }
    for revision in renumbered {
        numbers.insert(&revision)?;
    }
    let mut append = |row: &Entry| -> io::Result<Option<String>> {
        let formatted = p.output_date(&date(&row.date).unwrap_or_else(|| row.date.clone()));
        let cells = vec![
            log_label(row, names, &formatted),
            escape(row.description.trim()),
        ];
        // Replaying the very same imported row remains a no-op.
        if !seen.insert(cells.clone()) {
            return Ok(None);
        }
        numbers.insert(&row.revision)?;
        Ok(Some(format!("| {} | {} |", cells[0], cells[1])))
    };
    for row in c.history.iter().filter(|e| !e.empty()) {
        lines.extend(append(row)?);
    }
    if lines.len() > 2 {
        details.push(tr_format!(
            "Earlier change log entries · {}",
            "Tidligere loggoppføringer · {}",
            lines.len() - 2
        ));
    }
    lines.extend(existing);
    if let Some(new) = &c.new_revision {
        for row in &new.appended {
            if let Some(line) = append(row)? {
                lines.push(line);
                details.push(tr_format!(
                    "Change log · {}",
                    "Endringslogg · {}",
                    row.description.trim()
                ));
            }
        }
    }
    if !c.note.trim().is_empty()
        && let Some(line) = append(&Entry {
            revision: p.revision.clone(),
            date: p.revision_date.clone(),
            description: c.note.trim().into(),
        })?
    {
        lines.push(line);
        details.push(tr_format!(
            "Change log · {}",
            "Endringslogg · {}",
            c.note.trim()
        ));
    }
    let count = lines.len() - 1;
    if count > sheet::LIMIT / 2 {
        return Err(io::Error::other(tr(
            "A change log can contain up to 9,999 entries.",
            "En endringslogg kan inneholde opptil 9 999 oppføringer.",
        )));
    }
    let rendered = lines.join("\n");
    if let Some(h) = log {
        if text[h.range.clone()] == rendered {
            return Ok(());
        }
        text.replace_range(h.range, &rendered);
    } else {
        let at = log_position(text, p.control_labels.as_ref())?;
        insert_table(text, at, &rendered);
    }
    if locate(text, HISTORY, Some(&names.history))?.is_none_or(|h| h.sheet.rows.len() != count) {
        return Err(io::Error::other(tr(
            "Check the change log heading and rows.",
            "Sjekk overskriften og radene i endringsloggen.",
        )));
    }
    Ok(())
}
