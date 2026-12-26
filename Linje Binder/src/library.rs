use crate::locale::{pick as tr, tr_format};
use crate::project::{Project, Values};
use ark_desktop::{
    document::{Document, DocumentStyle, MarginFields, PageLayout, PaperSize},
    file_io::{self, Revision},
    native::MARKDOWN_EXTENSIONS,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::sync::Arc;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DocumentLanguage {
    #[serde(rename = "en")]
    English,
    #[serde(rename = "nb")]
    Bokmal,
}
impl DocumentLanguage {
    pub const ALL: [Self; 2] = [Self::English, Self::Bokmal];
    pub fn label(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Bokmal => "Norsk bokmål",
        }
    }
    pub fn current() -> Self {
        if crate::locale::bokmal() {
            Self::Bokmal
        } else {
            Self::English
        }
    }
    pub fn status(self, i: usize) -> &'static str {
        match self {
            Self::English => STATUS_LABELS[i],
            Self::Bokmal => StatusNames::norwegian(i),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DocumentDates {
    #[serde(rename = "DD.MM.YYYY")]
    Norwegian,
    #[serde(rename = "MM/DD/YYYY")]
    American,
    #[serde(rename = "YYYY-MM-DD")]
    Iso,
}
impl DocumentDates {
    pub const ALL: [Self; 3] = [Self::Norwegian, Self::American, Self::Iso];
    pub fn format(self) -> crate::locale::DateFormat {
        use crate::locale::DateFormat;
        match self {
            Self::Norwegian => DateFormat::Norwegian,
            Self::American => DateFormat::American,
            Self::Iso => DateFormat::Iso,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Norwegian => "18.12.2026",
            Self::American => "12/18/2026",
            Self::Iso => "2026-12-18",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stage {
    #[default]
    Draft,
    Review,
    Approved,
    Archived,
}
impl Stage {
    pub const ALL: [Self; 4] = [Self::Draft, Self::Review, Self::Approved, Self::Archived];
    pub fn norwegian(self) -> &'static str {
        ["Utkast", "Til gjennomgang", "Godkjent", "Arkivert"][self as usize]
    }
    pub fn display(self) -> &'static str {
        tr(self.label(), self.norwegian())
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Draft => "Draft",
            Self::Review => "In review",
            Self::Approved => "Approved",
            Self::Archived => "Archived",
        }
    }
}

// Only the printed names are configurable. Approval and publication rules
// always use the underlying stage, never user-supplied text.
pub const STATUS_LABELS: [&str; 5] = [
    "Draft",
    "In review",
    "Approved",
    "Archived",
    "Needs approval",
];

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct StatusNames(pub [String; 5]);
impl Default for StatusNames {
    fn default() -> Self {
        Self(STATUS_LABELS.map(String::from))
    }
}
impl StatusNames {
    fn norwegian(i: usize) -> &'static str {
        Stage::ALL
            .get(i)
            .map_or("Krever godkjenning", |stage| stage.norwegian())
    }

    pub fn for_output(language: DocumentLanguage) -> Self {
        Self(std::array::from_fn(|i| language.status(i).into()))
    }
    pub fn display(&self, i: usize) -> &str {
        self.0[i].trim()
    }

    pub fn localized() -> Self {
        Self(std::array::from_fn(|i| {
            tr(STATUS_LABELS[i], Self::norwegian(i)).into()
        }))
    }

    pub fn validate(&self) -> io::Result<()> {
        let mut seen = std::collections::BTreeSet::new();
        for name in &self.0 {
            if name.trim().is_empty()
                || name.chars().any(char::is_control)
                || !seen.insert(name.trim().to_lowercase())
            {
                return Err(io::Error::other(tr(
                    "Give each status a distinct name on one line.",
                    "Gi hver status et eget navn på én linje.",
                )));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Properties {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub document_language: Option<crate::library::DocumentLanguage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date_format: Option<crate::library::DocumentDates>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub override_language: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub override_dates: bool,
    pub status: Stage,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_names: Option<StatusNames>,
    pub name: String,
    #[serde(skip)]
    pub heading: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<Values>,
    pub author: String,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub project_variables: ark_desktop::mcp::fields::Fields,
    pub custom_header: bool,
    pub layout_overrides: [bool; 5],
    // Keep the fixed-length array readable by earlier Binder versions.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub custom_contents_depth: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub control_labels: Option<crate::control::Labels>,
    #[serde(skip)]
    pub existing_labels: Option<Box<crate::control::Labels>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_control: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_log: Option<bool>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub log_at_end: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub document_control: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden_control: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden_log: Option<String>,
    #[serde(skip)]
    pub log_rows: Option<Arc<Vec<Vec<String>>>>,
    #[serde(skip)]
    pub tables_pending: bool,
    #[serde(skip)]
    pub log_last: bool,
    #[serde(skip)]
    pub log_first: bool,
    // Keep the last applied project default when opening a standalone copy.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub project_control_off: bool,
    #[serde(skip)]
    pub project_footer: bool,
    pub custom_footer: bool,
    pub number: String,
    pub revision_date: String,
    pub approved_by: String,
    pub approval_date: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub header_template: Option<MarginFields>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub footer_template: Option<MarginFields>,
    pub owner: String,
    pub revision: String,
    pub tags: String,
    pub review_date: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub valid_from: String,
    pub approved_hash: Option<String>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

impl Properties {
    pub fn managed(&self) -> bool {
        self.document_control.unwrap_or(!self.project_control_off)
    }

    pub fn log_target(&self, project: Option<&Project>) -> Option<bool> {
        if let Some(show) = self.show_log {
            return show.then_some(self.log_at_end);
        }
        let rules = &project?.rules;
        rules.show_log?.then_some(rules.log_at_end)
    }

    pub fn log_visible(&self) -> bool {
        self.log_rows.is_some() && self.hidden_log.is_none()
    }

    pub fn tables(&self, project: Option<&Project>) -> [bool; 2] {
        [false, true].map(|log| crate::control::Table::Keep.visible(self, project, log, false))
    }

    pub fn has_layout_overrides(&self) -> bool {
        self.custom_contents_depth || self.layout_overrides.contains(&true)
    }

    pub fn read(doc: &Document) -> io::Result<Self> {
        let mut fields: Self = match doc.metadata_field("studio") {
            Some(value) => {
                let mut value = value.clone();
                let move_date = value
                    .get_mut("control_labels")
                    .is_some_and(crate::control::upgrade_labels)
                    && value.get("valid_from").is_none();
                let mut fields: Self = serde_json::from_value(value)?;
                if move_date {
                    fields.valid_from = std::mem::take(&mut fields.review_date);
                }
                fields
            }
            None => Self::default(),
        };
        if let Some(names) = &fields.status_names {
            names.validate()?;
        }
        crate::control::read(&doc.text, &mut fields)?;
        for v in [
            &mut fields.revision_date,
            &mut fields.review_date,
            &mut fields.valid_from,
            &mut fields.approval_date,
        ] {
            *v = saved_date(v, None);
        }
        Ok(fields)
    }

    pub fn display_title(&self) -> &str {
        if self.name.is_empty() {
            &self.heading
        } else {
            &self.name
        }
    }
    pub fn revision_label(&self) -> String {
        let v = self.revision.trim();
        let prefix = v
            .split(|c: char| !c.is_alphabetic())
            .next()
            .unwrap_or_default();
        if v.is_empty()
            || ["rev", "revision", "revisjon"]
                .iter()
                .any(|word| prefix.eq_ignore_ascii_case(word))
        {
            v.to_owned()
        } else {
            format!("Rev. {v}")
        }
    }
    pub fn author_name(&self) -> &str {
        if self.author.is_empty() {
            self.project.as_ref().map_or("", |p| p.author.as_str())
        } else {
            &self.author
        }
    }
    pub fn status_name(&self, changed: bool) -> &str {
        if !self.managed() {
            return "";
        }
        let i = if changed { 4 } else { self.status as usize };
        self.status_names.as_ref().map_or_else(
            || tr(STATUS_LABELS[i], StatusNames::norwegian(i)),
            |names| names.display(i),
        )
    }
    pub fn status_index(&self) -> usize {
        if self.status == Stage::Approved && self.approved_hash.is_none() {
            4
        } else {
            self.status as usize
        }
    }
    pub fn output_language(&self) -> DocumentLanguage {
        self.document_language
            .or_else(|| crate::control::language_of(self))
            .unwrap_or(DocumentLanguage::English)
    }

    pub fn printed_status(&self) -> &str {
        if !self.managed() {
            return "";
        }
        let i = self.status_index();
        self.status_names.as_ref().map_or_else(
            || self.output_language().status(i),
            |names| names.display(i),
        )
    }
    // Approval digests and matching an existing linked header must remain locale independent.
    pub fn stored_status(&self) -> &str {
        if !self.managed() {
            return "";
        }
        let i = self.status_index();
        self.status_names.as_ref().map_or_else(
            || {
                self.document_language
                    .map_or(STATUS_LABELS[i], |l| l.status(i))
            },
            |names| names.0[i].trim(),
        )
    }

    pub fn automatic_date(&self, value: &str) -> String {
        let format = self
            .date_format
            .unwrap_or_else(|| match self.output_language() {
                DocumentLanguage::English => DocumentDates::American,
                DocumentLanguage::Bokmal => DocumentDates::Norwegian,
            });
        if valid_date(value) {
            format.format().display(value)
        } else {
            value.to_owned()
        }
    }

    pub fn output_date(&self, iso: &str) -> String {
        if self.document_language.is_some() || self.date_format.is_some() {
            self.automatic_date(iso)
        } else if valid_date(iso) {
            crate::locale::dates().display(iso)
        } else {
            iso.to_owned()
        }
    }

    pub fn clear_approval(&mut self) {
        self.approved_hash = None;
        self.approved_by.clear();
        self.approval_date.clear();
    }

    // Keep the library, register, editable margin templates and rendered pages in
    // sync. Always verify the original words before substituting the pending status.
    fn resolve_approval(&mut self, doc: &mut Document, source: &Source) -> io::Result<bool> {
        if !self.managed() {
            return Ok(false);
        }
        let changed = self.changed(doc, source);
        if changed && self.approved_hash.is_some() {
            let before = self.clone();
            self.clear_approval();
            crate::update::Changes::default().layout(
                &mut doc.settings,
                &before,
                self,
                &mut vec![],
            )?;
        } else if changed || self.status != Stage::Approved {
            self.clear_approval();
        }
        Ok(changed)
    }

    pub fn can_publish(&self, changed: bool, drafts: bool) -> bool {
        if !self.managed() {
            return self.status != Stage::Archived;
        }
        !changed
            && match self.status {
                Stage::Approved => true,
                Stage::Review | Stage::Draft => drafts,
                Stage::Archived => false,
            }
    }

    pub fn changed(&self, doc: &Document, source: &Source) -> bool {
        if !self.managed() || self.status != Stage::Approved {
            return false;
        }
        // An old checksum alone is not a dated approval of this version.
        if doc
            .settings
            .active_covers(&doc.text)
            .any(|p| p.verify(doc.path.as_deref()).is_err())
            || self.tables_pending
            || !valid_approver(&self.approved_by)
            || self.approval_date.is_empty()
            || !valid_date(&self.approval_date)
        {
            return true;
        }
        match self.approved_hash.as_deref() {
            Some(hash) if hash.starts_with("v5:") => {
                self.approval_digest(doc, source).as_deref().ok() != Some(hash)
            }
            Some(hash) if hash.starts_with("v4:") => hash != self.v4_digest(doc),
            Some(hash) if hash.starts_with("v3:") => hash != self.v3_digest(doc),
            Some(hash) if hash.starts_with("v2:") => hash != self.legacy_digest(doc),
            // Binder 0.1 recorded the body and settings only.
            Some(hash) => hash != fingerprint(doc),
            None => true,
        }
    }

    pub fn approval_digest(&self, doc: &Document, source: &Source) -> io::Result<String> {
        let base = self.v4_digest(doc);
        let Some(images) = crate::images::approval_images(doc, source)? else {
            return Ok(base);
        };
        let digest = Sha256::new()
            .chain_update(base)
            .chain_update(images)
            .finalize();
        Ok(format!("v5:{digest:x}"))
    }

    fn v4_digest(&self, doc: &Document) -> String {
        let bytes = serde_json::to_vec(&(self.v3_digest(doc), &self.valid_from))
            .expect("strings are serializable");
        format!("v4:{:x}", Sha256::digest(bytes))
    }

    fn v3_digest(&self, doc: &Document) -> String {
        let mut bytes =
            serde_json::to_vec(&(self.legacy_digest(doc), self.author_name(), &self.project))
                .expect("strings are serializable");
        if self
            .control_labels
            .as_ref()
            .is_some_and(|l| l.status.is_some())
        {
            bytes.extend(self.stored_status().as_bytes());
        }
        format!("v3:{:x}", Sha256::digest(bytes))
    }
    fn legacy_digest(&self, doc: &Document) -> String {
        let values = [
            fingerprint(doc),
            self.name.clone(),
            self.number.clone(),
            self.revision.clone(),
            self.revision_date.clone(),
            self.approved_by.clone(),
            self.approval_date.clone(),
        ];
        let bytes = serde_json::to_vec(&values).expect("strings are serializable");
        format!("v2:{:x}", Sha256::digest(bytes))
    }
}

pub fn valid_approver(name: &str) -> bool {
    !name.trim().is_empty() && !name.chars().any(char::is_control)
}

fn fingerprint(doc: &Document) -> String {
    let mut hash = Sha256::new();
    hash.update(serde_json::to_vec(&doc.settings).expect("serializable page settings"));
    hash.update([0]);
    hash.update(doc.text.as_bytes());
    format!("{:x}", hash.finalize())
}

// Input in Binder uses the format shown in the field. Reading an existing
// document needs stricter rules, see saved_date below.
pub fn date(value: &str) -> Option<String> {
    let s = value.trim();
    if s.is_empty() {
        return Some(String::new());
    }
    let separator = s.chars().find(|c| matches!(c, '.' | '-' | '/'))?;
    let parts: Vec<_> = s.split(separator).collect();
    let [a, m, b] = parts.as_slice() else {
        return None;
    };
    // Interpret separators independently of the display setting. A slash is
    // US month/day, with support for unambiguous legacy day/month values.
    let (y, m, d) = if a.len() == 4 {
        (a, m, b)
    } else if separator == '/' && a.parse::<u8>().is_ok_and(|v| v <= 12) {
        (b, a, m)
    } else {
        (b, m, a)
    };
    if y.len() != 4 || !(1..=2).contains(&m.len()) || !(1..=2).contains(&d.len()) {
        return None;
    }
    let iso = format!("{y}-{m:0>2}-{d:0>2}");
    valid_date(&iso).then_some(iso)
}

pub fn ambiguous_date(value: &str) -> bool {
    let mut parts = value.trim().split(['/', '-']);
    let (Some(a), Some(b), Some(y)) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    y.len() == 4
        && a.len() <= 2
        && b.len() <= 2
        && a.parse::<u8>().is_ok_and(|v| (1..=12).contains(&v))
        && b.parse::<u8>().is_ok_and(|v| (1..=12).contains(&v))
        && a.parse::<u8>() != b.parse::<u8>()
}

// A portable table can carry an ISO counterpart in the metadata. Only use
// it if the day, month and year actually match this cell.
pub fn saved_date(value: &str, backing: Option<&str>) -> String {
    if ambiguous_date(value) {
        if let Some(iso) = backing.filter(|v| !v.is_empty() && valid_date(v)) {
            let mut parts = value.trim().split(['/', '-']);
            let a = parts.next().unwrap().parse::<u8>().unwrap();
            let b = parts.next().unwrap().parse::<u8>().unwrap();
            let year = parts.next().unwrap();
            if iso == format!("{year}-{a:02}-{b:02}") || iso == format!("{year}-{b:02}-{a:02}") {
                return iso.to_owned();
            }
        }
        return value.to_owned();
    }
    date(value).unwrap_or_else(|| value.to_owned())
}

pub fn display_date(value: &str) -> String {
    let iso = saved_date(value, None);
    if valid_date(&iso) {
        crate::locale::dates().display(&iso)
    } else {
        value.to_owned()
    }
}

pub fn today() -> String {
    display_date(&crate::native::local_date())
}

pub fn valid_date(s: &str) -> bool {
    if s.is_empty() {
        return true;
    }
    if s.len() != 10
        || !s.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 4 | 7) {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
    {
        return false;
    }
    let year: u32 = s[..4].parse().unwrap();
    let month: u32 = s[5..7].parse().unwrap();
    let day: u32 = s[8..].parse().unwrap();
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let end = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        _ => 0,
    };
    year > 0 && (1..=end).contains(&day)
}

#[derive(Clone)]
pub struct Source {
    pub reviewed_approval: Option<String>,
    pub images: ark_desktop::remote_images::ImageSet,
    pub path: PathBuf,
    pub relative: PathBuf,
    pub stamp: Revision,
    pub project: Option<Arc<Project>>,
}
impl Source {
    pub fn resolve(&self, doc: &mut Document) -> io::Result<Properties> {
        doc.path = Some(self.path.clone());
        let mut fields = Properties::read(doc)?;
        fields.heading = title(doc, &self.path);
        if let Some(project) = &self.project {
            project.resolve(doc, &mut fields)?;
        }
        let [control, log] = fields.tables(self.project.as_deref());
        fields.tables_pending = control != fields.existing_labels.is_some()
            || log != fields.log_visible()
            || (log
                && fields
                    .log_target(self.project.as_deref())
                    .is_some_and(|end| {
                        if end {
                            !fields.log_last
                        } else {
                            !fields.log_first
                        }
                    }));
        Ok(fields)
    }
    // Check approval against the resolved source before substituting any
    // pending label. This copy is for preview, print and export only.
    pub fn output(&self, doc: &mut Document) -> io::Result<Properties> {
        let mut fields = self.resolve(doc)?;
        fields.resolve_approval(doc, self)?;
        if fields.tables_pending {
            let before = fields.clone();
            crate::control::output(&mut doc.text, &mut fields, self.project.as_deref())?;
            crate::update::Changes::default().layout(
                &mut doc.settings,
                &before,
                &mut fields,
                &mut vec![],
            )?;
        } else {
            crate::control::output(&mut doc.text, &mut fields, self.project.as_deref())?;
        }
        crate::control::render_status(&mut doc.text, &fields)?;
        // Format linked dates only in the output copy, after verifying approval.
        for (literal, pattern) in [
            (&mut doc.settings.header, fields.header_template.as_ref()),
            (&mut doc.settings.footer, fields.footer_template.as_ref()),
        ] {
            if let Some(pattern) = pattern
                && crate::template::render(pattern, &fields).as_ref().ok() == Some(literal)
            {
                *literal = crate::template::for_output(pattern, &fields)?;
            }
        }
        // Binder resolves project inheritance before preparing this output copy.
        // Otherwise preserve the language saved by Linje Writer.
        if let Some(language) = fields.document_language {
            use ark_desktop::preferences::ProofingLanguage;
            doc.proofing_language = Some(match language {
                DocumentLanguage::English => ProofingLanguage::English,
                DocumentLanguage::Bokmal => ProofingLanguage::Norwegian,
            });
        }
        if doc.settings.contents_title.is_empty() {
            doc.settings.contents_title = match fields.output_language() {
                DocumentLanguage::English => "TABLE OF CONTENTS",
                DocumentLanguage::Bokmal => "INNHOLDSFORTEGNELSE",
            }
            .into();
        }
        crate::template::page_dates(doc, &fields);
        let meta = &mut doc.settings.pdf_metadata;
        for (dest, value) in [
            (&mut meta.title, fields.name.as_str()),
            (&mut meta.author, fields.author_name()),
            (
                &mut meta.organization,
                fields.project.as_ref().map_or("", |p| p.company.as_str()),
            ),
            (&mut meta.keywords, fields.tags.as_str()),
        ] {
            if dest.trim().is_empty() {
                *dest = value.trim().to_owned();
            }
        }
        if fields.managed() {
            // A linked “Written by” row uses the project author when the
            // document author is empty. Keep the PDF and the row together.
            let linked_author = fields
                .control_labels
                .as_ref()
                .is_some_and(|l| l.written_by.is_some())
                && fields.hidden_control.is_none()
                && fields.show_control != Some(false);
            meta.apply_control(
                &fields.name,
                if linked_author {
                    fields.author_name()
                } else {
                    &fields.author
                },
                &fields.number,
                &fields.revision,
            );
        }
        Ok(fields)
    }

    pub fn verify_project(&self) -> io::Result<()> {
        if let Some(project) = &self.project {
            if project.rules.document_list.is_some()
                && (self.relative.is_absolute()
                    || self.path.canonicalize()? != self.path
                    || project
                        .path
                        .parent()
                        .is_none_or(|r| r.join(&self.relative) != self.path))
            {
                return Err(file_io::changed());
            }
            project.verify()?
        }
        Ok(())
    }
    pub fn read(&self) -> io::Result<String> {
        let (text, stamp) = file_io::read(&self.path)?;
        if stamp != self.stamp {
            return Err(file_io::changed());
        }
        Ok(text)
    }

    pub fn verify(&self) -> io::Result<()> {
        self.verify_project()?;
        if file_io::revision(&self.path)? != self.stamp {
            return Err(file_io::changed());
        }
        Ok(())
    }
}

pub struct Entry {
    pub urls: Vec<String>,
    pub source: Source,
    pub title: String,
    pub fields: Properties,
    pub changed: bool,
    pub style: DocumentStyle,
    pub size: PaperSize,
    pub layout: PageLayout,
    pub numbered: bool,
    pub front: crate::publication::Publication,
    pub header: MarginFields,
    pub footer: MarginFields,
    category: Option<String>,
    search: String,
    pub body: Arc<String>,
}
impl Entry {
    pub fn attach_images(&mut self, images: &ark_desktop::remote_images::ImageSet) {
        self.source.images = images.clone();
        // The initial scan never fetches remote resources. Recheck the saved
        // approval once the user has loaded all referenced pictures.
        if self.changed
            && !self.urls.is_empty()
            && self.urls.iter().all(|u| images.contains(u))
            && let Ok(text) = self.source.read()
        {
            let mut doc = Document::from_markdown(&text);
            if let Ok(mut fields) = self.source.resolve(&mut doc)
                && fields.resolve_approval(&mut doc, &self.source).ok() == Some(false)
            {
                self.changed = false;
                self.fields = fields;
                self.body = Arc::new(doc.text);
            }
        }
    }

    pub fn category(&self) -> Option<&str> {
        self.category.as_deref()
    }

    pub fn has_overrides(&self) -> bool {
        let f = &self.fields;
        f.custom_header || f.custom_footer || f.has_layout_overrides()
    }
    pub fn has_different_labels(&self) -> bool {
        let Some(labels) = self
            .source
            .project
            .as_ref()
            .and_then(|p| p.rules.labels.as_ref())
        else {
            return false;
        };
        let current = self
            .fields
            .control_labels
            .as_ref()
            .or(self.fields.existing_labels.as_deref());
        if self.fields.existing_labels.is_some() || self.fields.hidden_control.is_some() {
            return current != Some(labels);
        }
        self.fields.log_rows.as_ref().is_some_and(|rows| {
            crate::control::unescape(&rows[0][0]) != labels.history
                || current.is_some_and(|l| l.change != labels.change || l.rows[2] != labels.rows[2])
        })
    }

    pub fn status(&self) -> &str {
        self.fields.status_name(self.changed)
    }
    pub fn due(&self, today: &str) -> bool {
        let date = self.fields.review_date.as_str();
        self.fields.status != Stage::Archived
            && !date.is_empty()
            && valid_date(date)
            && date <= today
    }
    pub fn metadata_matches(&self, query: &str) -> bool {
        self.search.contains(query)
    }

    pub fn matches(&self, query: &str) -> bool {
        let mut folded = None;
        query.split_whitespace().all(|term| {
            self.search.contains(term)
                || folded
                    .get_or_insert_with(|| self.body.to_lowercase())
                    .contains(term)
        })
    }
    pub fn folder(&self) -> &Path {
        self.source.relative.parent().unwrap_or(Path::new(""))
    }

    fn load(
        path: PathBuf,
        relative: PathBuf,
        project: Option<Arc<Project>>,
    ) -> io::Result<Option<Self>> {
        if path
            .file_name()
            .is_some_and(crate::project::is_project_file)
        {
            return Ok(None);
        }
        let (text, stamp) = file_io::read(&path)?;
        if text.starts_with(INDEX_MARKER)
            || text.starts_with("<!-- Linje Studio publication index -->")
        {
            return Ok(None);
        }
        if text.contains('\0') {
            return Err(io::Error::other(tr("Binary file", "Binærfil")));
        }
        let source = Source {
            reviewed_approval: None,
            images: Default::default(),
            path,
            relative,
            stamp,
            project,
        };
        let mut doc = Document::from_markdown(&text);
        let mut fields = source.resolve(&mut doc)?;
        let changed = fields.resolve_approval(&mut doc, &source)?;
        let style = doc.settings.style_id();
        let title = fields.display_title().to_owned();
        let search = format!(
            "{}\n{}\n{}\n{}\n{}\n{}\n{}",
            format_args!(
                "{} {} {} {}",
                source.relative.display(),
                fields.name,
                fields.number,
                fields.author_name()
            ),
            title,
            fields.owner,
            fields.revision,
            fields.tags,
            format_args!(
                "{} {} {} {} {} {}",
                fields.valid_from,
                fields.review_date,
                crate::locale::DateFormat::Norwegian.display(&fields.valid_from),
                crate::locale::DateFormat::Norwegian.display(&fields.review_date),
                crate::locale::DateFormat::American.display(&fields.valid_from),
                crate::locale::DateFormat::American.display(&fields.review_date)
            ),
            style.label()
        )
        .to_lowercase();
        Ok(Some(Self {
            category: source
                .project
                .as_ref()
                .and_then(|p| p.rules.categories.effective(&source.relative)),
            urls: crate::images::addresses(&doc, &source.path),
            source,
            title,
            fields,
            changed,
            style,
            size: doc.settings.layout.paper,
            front: crate::publication::Publication::from_settings(&doc.settings),
            layout: doc.settings.layout,
            numbered: doc.settings.numbered_headings,
            header: doc.settings.header,
            footer: doc.settings.footer,
            search,
            body: Arc::new(doc.text),
        }))
    }
}

pub const INDEX_MARKER: &str = "<!-- Linje Binder publication index -->";
#[derive(Default)]
pub struct Library {
    pub inventory: crate::inventory::Inventory,
    pub project: Option<Arc<Project>>,
    pub entries: Vec<Entry>,
    pub errors: Vec<String>,
}

pub fn markdown(path: &Path) -> bool {
    path.extension().is_some_and(|e| {
        MARKDOWN_EXTENSIONS
            .iter()
            .any(|ext| e.eq_ignore_ascii_case(ext))
    })
}

impl Library {
    // Walk actual directories only. A link must never widen a batch operation.
    pub fn scan(root: &Path, progress: impl FnMut(usize) -> bool) -> io::Result<Self> {
        Self::scan_with_project(root, true, progress)
    }
    pub fn scan_with_project(
        root: &Path,
        inherit: bool,
        progress: impl FnMut(usize) -> bool,
    ) -> io::Result<Self> {
        let mut library = Self::default();
        if inherit && root.is_dir() {
            match Project::open(root) {
                Ok(project) if project.saved() => library.project = Some(Arc::new(project)),
                Ok(_) => (),
                Err(e) => {
                    library.inventory.unsafe_project = true;
                    library.errors.push(tr_format!(
                        "Project details unavailable · {e}",
                        "Prosjektdetaljer utilgjengelige · {e}"
                    ))
                }
            }
        }
        library.scan_entries(root, progress)
    }

    pub fn scan_entries(
        mut self,
        root: &Path,
        mut progress: impl FnMut(usize) -> bool,
    ) -> io::Result<Self> {
        if root.is_file() {
            if !markdown(root) {
                return Err(io::Error::other(tr(
                    "Choose a Markdown file or a folder.",
                    "Velg en Markdown-fil eller en mappe.",
                )));
            }
            if let Some(entry) = Entry::load(root.into(), root.file_name().unwrap().into(), None)? {
                self.entries.push(entry);
            }
            return Ok(self);
        }
        let mut todo = vec![root.to_owned()];
        let mut count = 0;
        while let Some(dir) = todo.pop() {
            if !progress(count) {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let items = match fs::read_dir(&dir) {
                Ok(items) => items,
                Err(e) if dir == root => return Err(e),
                Err(e) => {
                    self.inventory
                        .failed
                        .insert(dir.strip_prefix(root).unwrap().to_owned());
                    self.errors.push(format!("{} · {e}", dir.display()));
                    continue;
                }
            };
            self.inventory
                .read
                .insert(dir.strip_prefix(root).unwrap().to_owned());
            for item in items {
                let item = match item {
                    Ok(item) => item,
                    Err(e) => {
                        self.inventory
                            .failed
                            .insert(dir.strip_prefix(root).unwrap().to_owned());
                        self.errors.push(format!("{} · {e}", dir.display()));
                        continue;
                    }
                };
                if item.file_name().to_string_lossy().starts_with('.') {
                    continue;
                }
                let path = item.path();
                let rel = path.strip_prefix(root).unwrap().to_owned();
                let kind = match item.file_type() {
                    Ok(kind) => kind,
                    Err(e) => {
                        self.inventory.failed.insert(rel.clone());
                        self.errors.push(format!("{} · {e}", rel.display()));
                        continue;
                    }
                };
                if kind.is_symlink() {
                    self.inventory.excluded.insert(rel);
                    continue;
                }
                // Junctions can point back to an ancestor without being symlinks.
                #[cfg(windows)]
                if kind.is_dir() && fs::read_link(&path).is_ok() {
                    self.inventory.excluded.insert(rel);
                    continue;
                }
                if kind.is_dir() {
                    if !path
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("app"))
                    {
                        todo.push(path)
                    }
                } else if kind.is_file() && markdown(&path) {
                    count += 1;
                    if !progress(count) {
                        return Err(io::ErrorKind::Interrupted.into());
                    }
                    match Entry::load(path, rel.clone(), self.project.clone()) {
                        Ok(Some(entry)) => self.entries.push(entry),
                        Ok(None) => (),
                        Err(e) => {
                            self.inventory.failed.insert(rel.clone());
                            self.errors.push(format!("{} · {e}", rel.display()))
                        }
                    }
                }
            }
        }
        self.entries
            .sort_by_cached_key(|e| e.source.relative.to_string_lossy().to_lowercase());
        self.organize();
        Ok(self)
    }
}

pub fn examples(parent: &Path) -> io::Result<PathBuf> {
    let folder = parent.join(tr("Linje Binder Examples", "Linje Binder-eksempler"));
    fs::create_dir(&folder).map_err(|e| {
        io::Error::other(tr_format!(
            "Cannot create {} · {e}",
            "Kan ikke opprette {} · {e}",
            folder.display()
        ))
    })?;
    for (name, text) in [
        (
            "01 - Document control.md",
            include_str!("../examples/01 - Document control.md"),
        ),
        (
            "02 - Team onboarding.md",
            include_str!("../examples/02 - Team onboarding.md"),
        ),
        (
            "03 - Workshop schedule.md",
            include_str!("../examples/03 - Workshop schedule.md"),
        ),
        (
            "04 - Handover.md",
            include_str!("../examples/04 - Handover.md"),
        ),
    ] {
        file_io::write_checked(&folder.join(name), text.as_bytes(), None)?;
    }
    Ok(folder)
}

pub fn title(doc: &Document, path: &Path) -> String {
    title_from_body(doc, path, &doc.text)
}

pub fn title_from_body(doc: &Document, path: &Path, body: &str) -> String {
    let cover = &doc.settings.title_page;
    let heading = body
        .lines()
        .find_map(|line| line.strip_prefix("# "))
        .map(|s| {
            let mut title = s.trim();
            while let Some(prefix) = title
                .strip_suffix(" {-}")
                .or_else(|| title.strip_suffix(" {-toc}"))
            {
                title = prefix.trim_end();
            }
            title
        })
        .filter(|s| !s.is_empty());
    if cover.enabled && !cover.title.trim().is_empty() {
        cover.title.trim().to_owned()
    } else if let Some(title) = heading {
        title.into()
    } else {
        path.file_stem().unwrap().to_string_lossy().into_owned()
    }
}

pub fn create_markdown(path: &Path, project: Option<&Project>) -> io::Result<()> {
    let filename = path.file_name().and_then(|n| n.to_str()).ok_or_else(|| {
        io::Error::other(tr(
            "Choose a Markdown filename.",
            "Velg et Markdown-filnavn.",
        ))
    })?;
    if !markdown(path) || filename.starts_with('.') {
        return Err(io::Error::other(tr(
            "Choose a visible Markdown filename ending in .md.",
            "Velg et synlig Markdown-filnavn som slutter på .md.",
        )));
    }
    crate::template::safe_name(filename)?;
    if path.symlink_metadata().is_ok() {
        return Err(io::Error::other(tr(
            "This name is already in use. Choose a new filename.",
            "Navnet er i bruk. Velg et nytt filnavn.",
        )));
    }
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let mut text = format!("# {}\n\n", crate::publish::escape(&name));
    let mut document = Document::from_template(Default::default(), text.clone());
    if let Some(project) = project {
        project.verify()?;
        let mut fields = Properties {
            heading: title(&document, path),
            ..Default::default()
        };
        project.resolve(&mut document, &mut fields)?;
        if fields.tables(Some(project)).contains(&true) {
            let before = fields.clone();
            crate::control::update(
                &mut text,
                &mut fields,
                &before,
                Some(project),
                &crate::update::Changes::default(),
                &mut vec![],
            )?;
            crate::update::Changes::default().layout(
                &mut document.settings,
                &before,
                &mut fields,
                &mut vec![],
            )?;
        }
        if fields.project.is_some()
            || fields.control_labels.is_some()
            || fields.document_language.is_some()
            || fields.date_format.is_some()
        {
            text = Document::with_metadata_field(&text, "studio", serde_json::to_value(&fields)?)?;
        }
    }
    text =
        Document::settings_update(&text, |settings| *settings = document.settings)?.unwrap_or(text);
    file_io::write_checked(path, text.as_bytes(), None)?;
    Ok(())
}
impl Library {
    pub fn reading_order(&self, indices: &mut [usize]) {
        let entries = &self.entries;
        let paths = self
            .project
            .as_ref()
            .map_or(&[][..], |p| p.rules.reading_order.as_slice());
        let positions: std::collections::HashMap<_, _> = paths
            .iter()
            .enumerate()
            .map(|(i, path)| (path.as_str(), i))
            .collect();
        indices.sort_by_cached_key(|&i| {
            let rank = crate::categories::key(&entries[i].source.relative)
                .ok()
                .and_then(|path| positions.get(path.as_str()).copied());
            (rank.unwrap_or(usize::MAX), i)
        });
    }
}
