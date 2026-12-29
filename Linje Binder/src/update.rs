use crate::locale::{pick as tr, tr_format};
mod proposal;
use crate::library::{Properties, Source, Stage, date, title};
use crate::{
    control::{self, Table},
    template,
};
use ark_desktop::{
    document::{
        ContentsDepth, Document, DocumentStyle, MarginFields, PageLayout, PaperSize, Settings,
    },
    file_io::{self, Revision},
};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Setting<T> {
    Inherit,
    Value(T),
}

#[derive(Debug, Clone, Hash, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum CoverChange {
    Pdf(ark_desktop::document::PdfCover),
    Generated,
    Off,
}

#[derive(Default, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Changes {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<CoverChange>,
    #[serde(default)]
    pub document_language: Option<Setting<crate::library::DocumentLanguage>>,
    #[serde(default)]
    pub date_format: Option<Setting<crate::library::DocumentDates>>,
    #[serde(default)]
    pub document_control: Option<Setting<bool>>,
    pub status: Option<Stage>,
    // Renew only approvals invalidated by the reviewed result. Never promote
    // drafts or documents in review when updating a mixed selection.
    #[serde(skip)]
    pub renew: Option<(String, String)>,
    pub owner: Option<String>,
    pub author: Option<String>,
    pub batch: Box<crate::batch::Editor>,
    pub revision: Option<String>,
    pub tags: Option<String>,
    pub review_date: Option<String>,
    pub valid_from: Option<String>,
    pub style: Option<DocumentStyle>,
    pub measures: Option<PageLayout>,
    // None leaves this chapter alone. Inherit removes only that local measurement.
    #[serde(default)]
    pub measure_edits: [Option<Setting<f64>>; 7],
    pub paper: Option<PaperSize>,
    pub name: Option<String>,
    pub number: Option<String>,
    pub revision_date: Option<String>,
    pub approval_date: Option<String>,
    pub approved_by: Option<String>,
    pub table: Table,
    #[serde(default)]
    pub log: Table,
    #[serde(default)]
    pub log_edits: std::collections::BTreeMap<usize, crate::change_log::Edit>,
    pub labels: Option<control::Labels>,
    // For a mixed selection, apply only the differences from the form's initial values.
    #[serde(default)]
    pub label_base: Option<Box<control::Labels>>,
    // Explicit choices can match the first file while changing the others.
    #[serde(default)]
    pub label_edits: control::LabelEdits,
    // Reset wording across a selection without copying one document's row visibility.
    #[serde(default)]
    pub reset_label_text: bool,
    pub project_labels: bool,
    // Review-only choices. Draft recovery must never authorize a file update.
    #[serde(skip)]
    pub project_update: bool,
    #[serde(skip)]
    pub sync_all: bool,
    #[serde(skip)]
    pub reset_layout: [bool; 6],
    pub follow_layout: bool,
    pub follow_header: bool,
    pub follow_footer: bool,
    pub note: String,
    #[serde(default)]
    pub new_revision: Option<crate::change_log::NewRevision>,
    #[serde(default)]
    pub history: Vec<crate::change_log::Entry>,
    pub landscape: Option<bool>,
    pub numbered: Option<bool>,
    pub contents: Option<bool>,
    pub contents_depth: Option<ContentsDepth>,
    pub header_patch: bool,
    pub footer_patch: bool,
    pub header: Option<MarginFields>,
    pub footer: Option<MarginFields>,
    pub find: String,
    #[serde(default)]
    pub ignore_case: bool,
    pub replacement: String,
    pub terms: Vec<crate::terms::Term>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Approval {
    Unchanged,
    Needed,
    Granted,
}

pub struct Proposal {
    pub reviewed_approval: Option<String>,
    pub approval: Approval,
    pub text: String,
    pub details: Vec<String>,
}

fn settings_differ(a: &Settings, b: &Settings) -> bool {
    a.document_style != b.document_style
        || a.layout != b.layout
        || a.numbered_headings != b.numbered_headings
        || a.contents != b.contents
}
fn label_value(value: &str) -> &str {
    if value.is_empty() {
        tr("(empty)", "(tom)")
    } else {
        value
    }
}

impl Changes {
    pub fn managed(&self, p: &Properties) -> bool {
        match self.document_control {
            Some(Setting::Value(on)) => on,
            Some(Setting::Inherit) => !p.project_control_off,
            None => p.managed(),
        }
    }

    pub fn output_language(&self, e: &crate::Entry) -> crate::library::DocumentLanguage {
        match self.document_language {
            Some(Setting::Value(v)) => Some(v),
            Some(Setting::Inherit) => e
                .source
                .project
                .as_ref()
                .and_then(|p| p.rules.document_language)
                .or(e.fields.document_language),
            None => e.fields.document_language,
        }
        .or_else(|| control::language_of(&e.fields))
        .unwrap_or_else(crate::library::DocumentLanguage::current)
    }
    // Edits are keyed by source path. A local proposal shares the normal validation,
    // preview and write path without copying every other file's edits.
    pub fn shared(&self) -> Self {
        let mut shared = Self {
            batch: Default::default(),
            ..self.clone()
        };
        // Choosing a partial edit alone must never pin inherited values.
        for (value, partial) in [
            (&mut shared.header, &mut shared.header_patch),
            (&mut shared.footer, &mut shared.footer_patch),
        ] {
            if *partial
                && value
                    .as_ref()
                    .is_none_or(|v| v.left.is_empty() && v.center.is_empty() && v.right.is_empty())
            {
                *value = None;
                *partial = false;
            }
        }
        if shared.find.is_empty() {
            shared.ignore_case = false;
        }
        // An unused row must not widen a per-file edit to the whole selection.
        if !shared.has_log_edits() {
            shared.history.clear();
            shared.note.clear();
        }
        shared
    }

    pub fn has_log_edits(&self) -> bool {
        !self.log_edits.is_empty()
            || self.new_revision.is_some()
            || !self.note.trim().is_empty()
            || self.history.iter().any(|e| !e.empty())
    }

    pub fn validate(&self) -> io::Result<()> {
        crate::terms::validate(&self.terms)?;
        if let Some((day, name)) = &self.renew
            && (!crate::library::valid_approver(name) || !date(day).is_some_and(|d| !d.is_empty()))
        {
            return Err(io::Error::other(tr(
                "Renewal requires an approver and date.",
                "Ny godkjenning krever navn og dato.",
            )));
        }
        if self.status == Some(Stage::Approved) {
            if self.batch.rows.is_empty()
                && !self
                    .approved_by
                    .as_deref()
                    .is_some_and(crate::library::valid_approver)
            {
                return Err(io::Error::other(tr(
                    "Enter the approver’s name.",
                    "Oppgi navnet på den som godkjenner.",
                )));
            }
            if self.batch.rows.is_empty()
                && self
                    .approval_date
                    .as_deref()
                    .is_none_or(|d| d.trim().is_empty())
            {
                return Err(io::Error::other(tr(
                    "Enter an approval date or choose Today.",
                    "Skriv en godkjenningsdato eller velg I dag.",
                )));
            }
        } else if self.approval_date.is_some()
            || self.approved_by.is_some()
            || self.batch.has_unassigned_approvals()
        {
            return Err(io::Error::other(tr(
                "Choose Approved to edit approval details.",
                "Velg Godkjent for å endre godkjenningsdetaljer.",
            )));
        }
        for (name, value) in [
            (tr("Revision date", "Revisjonsdato"), &self.revision_date),
            (tr("Approval date", "Godkjenningsdato"), &self.approval_date),
            (tr("Valid from", "Gyldig fra"), &self.valid_from),
            (tr("Next review", "Neste gjennomgang"), &self.review_date),
        ] {
            if let Some(value) = value
                && date(value).is_none()
            {
                return Err(io::Error::other(tr_format!(
                    "{name} · Use a valid date in {} format.",
                    "{name} · Bruk en gyldig dato i formatet {}.",
                    crate::locale::dates().hint()
                )));
            }
        }
        if let Some(labels) = &self.labels {
            labels.validate()?
        }
        crate::change_log::validate(&self.history)?;
        if let Some(new) = &self.new_revision {
            for (index, row) in new.appended.iter().enumerate() {
                crate::change_log::validate_row(index, row)?;
            }
            if self.note.trim().is_empty() {
                return Err(io::Error::other(tr(
                    "Add a description to the new revision.",
                    "Legg til en beskrivelse av den nye revisjonen.",
                )));
            }
        }
        for (i, edit) in &self.log_edits {
            if let Some(row) = &edit.row {
                crate::change_log::validate_row(*i, row)?;
            }
        }
        if (!self.find.is_empty() || !self.replacement.is_empty())
            && (self.find.is_empty()
                || self.find == self.replacement
                || [&self.find, &self.replacement]
                    .iter()
                    .any(|s| s.contains(['\r', '\n', '\0'])))
        {
            return Err(io::Error::other(tr(
                "Enter a search term and a different replacement on one line.",
                "Skriv søkeord og en annen erstatning på én linje.",
            )));
        }
        Ok(())
    }

    pub fn apply_measure_edits(&self, m: &mut PageLayout) {
        for (slot, edit) in [
            &mut m.top,
            &mut m.bottom,
            &mut m.left,
            &mut m.right,
            &mut m.body_size,
            &mut m.leading_percent,
            &mut m.paragraph_gap,
        ]
        .into_iter()
        .zip(self.measure_edits)
        {
            match edit {
                Some(Setting::Inherit) => *slot = None,
                Some(Setting::Value(v)) => *slot = Some(v),
                None => {}
            }
        }
    }

    pub fn layout(
        &self,
        settings: &mut Settings,
        before: &Properties,
        fields: &mut Properties,
        details: &mut Vec<String>,
    ) -> io::Result<()> {
        if let Some(style) = self.style
            && settings.document_style != Some(style)
        {
            details.push(tr_format!(
                "Style · {} → {}",
                "Stil · {} → {}",
                settings.style_id().label(),
                style.label()
            ));
            settings.document_style = Some(style)
        }
        if self.measures.is_some() || self.measure_edits.iter().any(Option::is_some) {
            let mut measures = self
                .measures
                .clone()
                .unwrap_or_else(|| settings.layout.clone());
            self.apply_measure_edits(&mut measures);
            let layout = PageLayout {
                paper: settings.layout.paper,
                landscape: settings.layout.landscape,
                // These Writer choices are not part of Binder's measurement controls.
                heading1_break: settings.layout.heading1_break,
                pagination_balance: settings.layout.pagination_balance,
                disable_fine_tuning: settings.layout.disable_fine_tuning,
                fine_tuning_strength: settings.layout.fine_tuning_strength,
                body_tracking: settings.layout.body_tracking,
                heading_tracking: settings.layout.heading_tracking,
                ..measures
            };
            if settings.layout != layout {
                details.push(
                    tr(
                        "Match margins, text size and spacing",
                        "Bruk samme marger, tekststørrelse og avstand",
                    )
                    .into(),
                );
                settings.layout = layout;
            }
        }
        if let Some(paper) = self.paper
            && settings.layout.paper != paper
        {
            details.push(tr_format!(
                "Paper · {} → {}",
                "Papir · {} → {}",
                settings.layout.paper.label(),
                paper.label()
            ));
            settings.layout.paper = paper;
        }
        for (label, value, target) in [
            (
                tr("Landscape", "Liggende"),
                self.landscape,
                &mut settings.layout.landscape,
            ),
            (
                tr("Numbered headings", "Nummererte overskrifter"),
                self.numbered,
                &mut settings.numbered_headings,
            ),
            (
                tr("Table of contents", "Innholdsfortegnelse"),
                self.contents,
                &mut settings.contents,
            ),
        ] {
            if let Some(v) = value
                && v != *target
            {
                details.push(format!(
                    "{label} · {}",
                    if v { tr("On", "På") } else { tr("Off", "Av") }
                ));
                *target = v;
            }
        }
        if let Some(depth) = self.contents_depth
            && depth != settings.contents_depth
        {
            details.push(tr_format!(
                "Contents depth · {} → {}",
                "Innholdsdybde · {} → {}",
                settings.contents_depth.label(),
                depth.label()
            ));
            settings.contents_depth = depth;
        }
        let values = fields.clone();
        let mut auto_footer = None;
        if self.author.is_some()
            && !fields.custom_footer
            && !fields.project_footer
            && fields.project.as_ref().is_some_and(|p| p.on_pages)
        {
            let mut base =
                template::editable(&settings.footer, before.footer_template.as_ref(), before)
                    .clone();
            if base.left.is_empty() || base.left == "{author}" {
                base.left = if fields.author_name().is_empty() {
                    String::new()
                } else {
                    "{author}".into()
                };
                auto_footer = Some(base);
            }
        }
        let footer = self.footer.as_ref().or(auto_footer.as_ref());
        for (label, requested, patch, actual, prior, slot) in [
            (
                tr("Header", "Topptekst"),
                self.header.as_ref(),
                self.header_patch,
                &mut settings.header,
                &before.header_template,
                &mut fields.header_template,
            ),
            (
                tr("Footer", "Bunntekst"),
                footer,
                self.footer_patch,
                &mut settings.footer,
                &before.footer_template,
                &mut fields.footer_template,
            ),
        ] {
            let mut merged;
            let pattern = if let Some(t) = requested {
                if patch {
                    merged = template::editable(actual, prior.as_ref(), before).clone();
                    for (slot, value) in merged
                        .values_mut()
                        .into_iter()
                        .zip([&t.left, &t.center, &t.right])
                    {
                        if !value.is_empty() {
                            slot.clone_from(value)
                        }
                    }
                    &merged
                } else {
                    t
                }
            } else if let Some(t) = prior
                && template::render(t, before).as_ref().ok() == Some(actual)
            {
                t
            } else {
                continue;
            };
            let result = template::render(pattern, &values)?;
            let saved = (pattern != &result).then(|| pattern.clone());
            if *actual != result || *slot != saved {
                details.push(format!(
                    "{label} · {}  |  {}  |  {}",
                    label_value(&result.left),
                    label_value(&result.center),
                    label_value(&result.right)
                ));
                *actual = result;
                *slot = saved;
            }
        }
        Ok(())
    }

    pub fn unchanged_message(&self) -> &'static str {
        if self.project_update {
            tr(
                "No matching file changes.",
                "Ingen tilhørende filendringer.",
            )
        } else if !self.find.is_empty() {
            tr(
                "No exact text match. Check spelling and capitalization.",
                "Ingen nøyaktige treff. Sjekk stavemåte og store og små bokstaver.",
            )
        } else if !self.terms.is_empty() {
            tr(
                "No matching terms in headings or paragraphs.",
                "Ingen samsvarende uttrykk i overskrifter eller avsnitt.",
            )
        } else if self.has_log_edits() {
            tr(
                "These change log entries are already present.",
                "Disse loggoppføringene finnes allerede.",
            )
        } else if self.project_labels || self.table != Table::Keep || self.log != Table::Keep {
            tr(
                "No table changes needed. The requested settings already match.",
                "Ingen tabellendringer er nødvendige. Innstillingene stemmer allerede.",
            )
        } else {
            tr(
                "The document already matches the selected settings.",
                "Dokumentet har allerede de valgte innstillingene.",
            )
        }
    }

    pub fn propose(&self, source: &Source) -> io::Result<Option<Proposal>> {
        if !self.batch.rows.is_empty() || self.header_patch || self.footer_patch {
            let mut local = self.shared();
            self.batch.apply_row(&source.path, &mut local)?;
            return local.propose_version(source, false);
        }
        self.propose_version(source, false)
    }
}

/// Save as a fresh name. A concurrent writer always wins its own filename.
pub fn create_unique(path: &Path, bytes: &[u8]) -> io::Result<(PathBuf, Revision)> {
    for number in 1..=10000 {
        let mut next = path.to_owned();
        if number > 1 {
            let mut name = path.file_stem().unwrap().to_owned();
            name.push(format!(" {number}."));
            name.push(path.extension().unwrap());
            next.set_file_name(name);
        }
        if next.symlink_metadata().is_ok() {
            continue;
        }
        match file_io::write_checked(&next, bytes, None) {
            Ok(rev) => return Ok((next, rev)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && e.raw_os_error().is_some() => {
                continue;
            }
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other(tr(
        "Choose a different destination.",
        "Velg et annet mål.",
    )))
}

use crate::history::{Folder, Transaction};
#[derive(Clone)]
pub struct Receipt {
    pub approval: Approval,
    pub source: Source,
    pub backup: PathBuf,
    pub root: PathBuf,
    original: Revision,
    _lease: std::sync::Arc<fs::File>,
}

#[cfg(test)]
pub fn apply(source: &Source, changes: &Changes) -> io::Result<Receipt> {
    changes.propose(source)?.ok_or_else(file_io::changed)?;
    let mut tx = Transaction::update(std::slice::from_ref(source), changes, None)?;
    let result = apply_in(source, changes, &mut tx, 0);
    tx.finish()?;
    result
}
pub fn apply_in(
    source: &Source,
    changes: &Changes,
    tx: &mut Transaction,
    i: usize,
) -> io::Result<Receipt> {
    let proposed = match changes
        .propose(source)
        .and_then(|p| p.ok_or_else(file_io::changed))
    {
        Ok(p) => p,
        Err(e) => {
            tx.skip(i, &e)?;
            return Err(e);
        }
    };
    let installed = tx.save(i, &source.stamp, &proposed.text, || source.verify_project())?;
    Ok(Receipt {
        source: Source {
            reviewed_approval: None,
            stamp: installed,
            ..source.clone()
        },
        approval: proposed.approval,
        backup: tx.folder.backup(i),
        original: tx.folder.record(i)?.copy,
        _lease: tx.lease.clone(),
        root: tx.folder.header.root.clone(),
    })
}

impl Receipt {
    pub fn reopen(job: &Folder, i: usize) -> io::Result<Self> {
        let lease = job.hold()?;
        let stamp = job.verify(i)?;
        let path = job.header.paths[i].clone();
        let root = job.header.root.clone();
        let relative = path.strip_prefix(&root).unwrap_or(&path).to_owned();
        Ok(Self {
            approval: Approval::Unchanged,
            source: Source {
                reviewed_approval: None,
                path,
                relative,
                stamp,
                images: Default::default(),
                project: None,
            },
            backup: job.backup(i),
            original: job.record(i)?.copy,
            root,
            _lease: lease,
        })
    }
    #[cfg(test)]
    pub fn restore(&self) -> io::Result<()> {
        let mut tx = Transaction::restore(std::slice::from_ref(self))?;
        let result = self.restore_in(&mut tx, 0);
        tx.finish()?;
        result
    }
    pub fn restore_in(&self, tx: &mut Transaction, i: usize) -> io::Result<()> {
        let text = match file_io::read(&self.backup) {
            Ok((s, r)) if r == self.original => s,
            _ => {
                let e = io::Error::other(tr(
                    "The backup changed. Review it manually.",
                    "Sikkerhetskopien er endret. Se gjennom den manuelt.",
                ));
                tx.skip(i, &e)?;
                return Err(e);
            }
        };
        tx.save(i, &self.source.stamp, &text, || {
            if file_io::revision(&self.backup)? != self.original {
                return Err(file_io::changed());
            }
            Ok(())
        })?;
        Ok(())
    }
}

#[test]
fn partial_dimensions_keep_each_chapters_other_overrides() {
    let mut c = Changes::default();
    c.measure_edits[0] = Some(Setting::Value(60.));
    c.measure_edits[2] = Some(Setting::Inherit);
    for (bottom, gap) in [(None, Some(0.)), (Some(73.), Some(8.))] {
        let mut before = PageLayout {
            left: Some(51.),
            bottom,
            paragraph_gap: gap,
            disable_fine_tuning: true,
            heading_tracking: 7,
            ..Default::default()
        };
        let mut expected = before.clone();
        expected.top = Some(60.);
        expected.left = None;
        c.apply_measure_edits(&mut before);
        assert_eq!(before, expected);
    }
}
