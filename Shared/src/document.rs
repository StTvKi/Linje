use crate::locale::pick as tr;
mod measures;
pub use measures::LayoutMeasure;
mod recovery;
pub use recovery::Recovery;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::borrow::Cow;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

pub use crate::document_style::{DocumentStyle, Family, Style};
pub use crate::file_io::write_atomic;
use crate::file_io::{self, Revision};

pub const NOTEBOOK_STYLES: [DocumentStyle; DocumentStyle::ALL.len()] = DocumentStyle::ALL;

pub(crate) fn default_contents_title() -> &'static str {
    tr("TABLE OF CONTENTS", "INNHOLDSFORTEGNELSE")
}

/// Inclusive Markdown heading level. Omit the default from saved settings
/// so existing documents keep their Binder approval fingerprints.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "usize")]
pub struct ContentsDepth(usize);

impl ContentsDepth {
    pub const ALL: [Self; 6] = [Self(1), Self(2), Self(3), Self(4), Self(5), Self(6)];

    pub fn label(self) -> &'static str {
        [
            tr("Heading 1", "Overskrift 1"),
            tr("Heading 2", "Overskrift 2"),
            tr("Heading 3", "Overskrift 3"),
            tr("Heading 4", "Overskrift 4"),
            tr("Heading 5", "Overskrift 5"),
            tr("Heading 6", "Overskrift 6"),
        ][self.0 - 1]
    }

    pub fn level(self) -> usize {
        self.0
    }

    pub fn includes(self, level: usize) -> bool {
        level <= self.0
    }

    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

impl Default for ContentsDepth {
    fn default() -> Self {
        Self(6)
    }
}

impl TryFrom<usize> for ContentsDepth {
    type Error = &'static str;

    fn try_from(level: usize) -> Result<Self, Self::Error> {
        match level {
            1..=6 => Ok(Self(level)),
            _ => Err(tr(
                "Choose a heading level from 1 to 6.",
                "Velg et overskriftsnivå fra 1 til 6.",
            )),
        }
    }
}

const SETTINGS_START: &str = "<!-- linje:document\n";
const SETTINGS_END: &str = "\n-->\n\n";

#[derive(Clone, Debug, Default, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TitlePage {
    pub enabled: bool,
    pub title: String,
    pub subtitle: String,
    pub details: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pdf: Option<PdfCover>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub struct PdfCover {
    pub path: String,
    pub sha256: String,
}

impl TitlePage {
    /// The automatic front page never consumes a positive Markdown number.
    pub const FRONT: u32 = 0;

    pub fn imported(&self) -> Option<&PdfCover> {
        self.pdf.as_ref().filter(|_| self.enabled)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FieldPosition {
    Left,
    Center,
    Right,
}

impl FieldPosition {
    pub const ALL: [Self; 3] = [Self::Left, Self::Center, Self::Right];

    pub fn label(self) -> &'static str {
        match self {
            Self::Left => tr("Left", "Venstre"),
            Self::Center => tr("Center", "Midtstilt"),
            Self::Right => tr("Right", "Høyre"),
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MarginFields {
    pub left: String,
    pub center: String,
    pub right: String,
    pub show_on_title_page: bool,
    pub show_on_contents: bool,
}

impl MarginFields {
    pub fn evaluate(&self, date: &str, page: &str, pages: &str, filename: &str) -> [String; 3] {
        self.evaluate_with(date, page, pages, filename, None)
    }

    pub(crate) fn evaluate_with(
        &self,
        date: &str,
        page: &str,
        pages: &str,
        filename: &str,
        metadata: Option<&crate::pdf::Metadata>,
    ) -> [String; 3] {
        [&self.left, &self.center, &self.right].map(|template| {
            ark_core::fields::evaluate_field_with(template, date, page, pages, filename, |key| {
                metadata?.value(key.strip_prefix("pdf.")?)
            })
        })
    }

    pub fn values_mut(&mut self) -> [&mut String; 3] {
        [&mut self.left, &mut self.center, &mut self.right]
    }
}

pub use ark_core::fields::{AutomaticValue, evaluate_field};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaperSize {
    #[default]
    A4,
    Letter,
    A5,
}

impl PaperSize {
    pub const ALL: [Self; 3] = [Self::A4, Self::Letter, Self::A5];

    pub fn label(self) -> &'static str {
        match self {
            Self::A4 => "A4",
            Self::Letter => "US Letter",
            Self::A5 => "A5",
        }
    }

    pub fn dimensions(self) -> (f64, f64) {
        match self {
            Self::A4 => (595.276, 841.89),
            Self::Letter => (612.0, 792.0),
            Self::A5 => (419.528, 595.276),
        }
    }
}

/// Page starts for top-level chapter headings. Omit the default so plain
/// Markdown and existing approval fingerprints stay unchanged.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Heading1Break {
    #[default]
    Automatic,
    Prefer,
    Always,
}

impl Heading1Break {
    fn is_automatic(&self) -> bool {
        *self == Self::Automatic
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Automatic => tr("Automatic", "Automatisk"),
            Self::Prefer => tr("Prefer new page", "Foretrekk ny side"),
            Self::Always => tr("Always new page", "Alltid ny side"),
        }
    }
}

/// Absent measurements follow the current style. Stored measurements are explicit.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PageLayout {
    pub paper: PaperSize,
    pub landscape: bool,
    #[serde(skip_serializing_if = "Heading1Break::is_automatic")]
    pub heading1_break: Heading1Break,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bottom: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub left: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub right: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body_size: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leading_percent: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paragraph_gap: Option<f64>,
    /// Zero follows the selected style. Tracking is in thousandths of an em.
    #[serde(skip_serializing_if = "is_zero")]
    pub pagination_balance: i16,
    /// Preserve the original off switch for older readers. Enabled levels
    /// are relative to the style. Actual adjustments never enter the source.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub disable_fine_tuning: bool,
    #[serde(skip_serializing_if = "is_zero")]
    pub fine_tuning_strength: i16,
    #[serde(skip_serializing_if = "is_zero")]
    pub body_tracking: i16,
    #[serde(skip_serializing_if = "is_zero")]
    pub heading_tracking: i16,
}

fn is_zero(value: &i16) -> bool {
    *value == 0
}

impl PageLayout {
    pub const BODY_TRACKING: std::ops::RangeInclusive<i16> = -20..=30;
    pub const HEADING_TRACKING: std::ops::RangeInclusive<i16> = -50..=120;

    pub fn body_spacing(&self) -> i16 {
        self.body_tracking
            .clamp(*Self::BODY_TRACKING.start(), *Self::BODY_TRACKING.end())
    }

    pub fn heading_spacing(&self) -> i16 {
        self.heading_tracking.clamp(
            *Self::HEADING_TRACKING.start(),
            *Self::HEADING_TRACKING.end(),
        )
    }

    pub fn fine_tuning_step(&self) -> i16 {
        if self.disable_fine_tuning {
            -2
        } else {
            self.fine_tuning_strength.clamp(-1, 2)
        }
    }

    pub(crate) fn balance(&self) -> i16 {
        self.pagination_balance.clamp(-2, 2)
    }

    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotePlacement {
    #[default]
    Page,
    Chapter,
    Document,
}

impl NotePlacement {
    pub const ALL: [Self; 3] = [Self::Page, Self::Chapter, Self::Document];

    pub fn label(self) -> &'static str {
        match self {
            Self::Page => tr("Page bottom", "Nederst på siden"),
            Self::Chapter => tr("Chapter end", "Kapittelslutt"),
            Self::Document => tr("Document end", "Dokumentslutt"),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteNumbering {
    #[default]
    Continuous,
    Page,
    Chapter,
}

impl NoteNumbering {
    pub fn label(self) -> &'static str {
        match self {
            Self::Continuous => tr("Continuous", "Fortløpende"),
            Self::Page => tr("Per page", "Per side"),
            Self::Chapter => tr("Per chapter", "Per kapittel"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NoteSettings {
    pub placement: NotePlacement,
    pub numbering: NoteNumbering,
    // Keys are the case-folded Markdown labels, never the rendered numbers.
    pub overrides: std::collections::BTreeMap<String, NotePlacement>,
}

impl NoteSettings {
    fn is_default(&self) -> bool {
        self == &Self::default()
    }

    pub fn placement_for(&self, id: &str) -> NotePlacement {
        self.overrides.get(id).copied().unwrap_or(self.placement)
    }

    pub fn set_placement(&mut self, id: &str, placement: NotePlacement) {
        if placement == self.placement {
            self.overrides.remove(id);
        } else {
            self.overrides.insert(id.into(), placement);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "StoredSettings")]
pub struct Settings {
    #[serde(skip_serializing_if = "crate::pdf::Metadata::is_empty")]
    pub pdf_metadata: crate::pdf::Metadata,
    pub header: MarginFields,
    pub footer: MarginFields,
    pub title_page: TitlePage,
    /// Each explicit title marker owns its fields independently of the optional front page.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub title_pages: std::collections::BTreeMap<u32, TitlePage>,
    pub contents: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub contents_title: String,
    #[serde(skip_serializing_if = "ContentsDepth::is_default")]
    pub contents_depth: ContentsDepth,
    pub contents_own_page: bool,
    pub numbered_headings: bool,
    #[serde(skip_serializing_if = "NoteSettings::is_default")]
    pub notes: NoteSettings,
    // Recovery drafts and notebook settings can predate the style field.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub document_style: Option<DocumentStyle>,
    #[serde(skip_serializing_if = "PageLayout::is_default")]
    pub layout: PageLayout,
}

impl Settings {
    // A depth of six is omitted from shared Settings for historical
    // fingerprints. Markdown must record this explicit choice.
    fn markdown_fields(&self) -> io::Result<Map<String, Value>> {
        let Value::Object(mut fields) = serde_json::to_value(self)? else {
            unreachable!("Settings serialize as an object")
        };
        fields.insert(
            "contents_depth".into(),
            serde_json::to_value(self.contents_depth)?,
        );
        Ok(fields)
    }

    /// Settings for Writer inspection, separate from the rendered placements.
    pub fn markdown_settings(&self) -> io::Result<Map<String, Value>> {
        let mut fields = self.markdown_fields()?;
        compact_structure(&mut fields);
        Ok(fields)
    }

    pub fn title(&self, number: u32) -> &TitlePage {
        static EMPTY: std::sync::LazyLock<TitlePage> = std::sync::LazyLock::new(TitlePage::default);
        if number == TitlePage::FRONT {
            &self.title_page
        } else {
            self.title_pages.get(&number).unwrap_or(&EMPTY)
        }
    }

    pub fn title_mut(&mut self, number: u32) -> &mut TitlePage {
        if number == TitlePage::FRONT {
            &mut self.title_page
        } else {
            self.title_pages.entry(number).or_default()
        }
    }

    pub fn titles(&self) -> impl Iterator<Item = &TitlePage> {
        std::iter::once(&self.title_page).chain(self.title_pages.values())
    }

    pub fn linked_pdfs_mut(&mut self) -> impl Iterator<Item = &mut PdfCover> {
        std::iter::once(&mut self.title_page)
            .chain(self.title_pages.values_mut())
            .filter_map(|t| t.pdf.as_mut())
    }

    pub fn contents_label(&self) -> &str {
        match self.contents_title.trim() {
            "" => default_contents_title(),
            label => label,
        }
    }

    pub fn page_metadata(&self, filename: &str) -> crate::pdf::Metadata {
        self.pdf_metadata.for_output(self.automatic_title(filename))
    }

    pub(crate) fn automatic_title<'a>(&'a self, filename: &'a str) -> &'a str {
        match self.title_page.title.trim() {
            title if self.title_page.enabled && !title.is_empty() => title,
            _ => filename,
        }
    }

    pub fn style_id(&self) -> DocumentStyle {
        self.document_style.unwrap_or_default()
    }

    pub fn default_measures(&self) -> [f64; LayoutMeasure::ALL.len()] {
        LayoutMeasure::ALL.map(|field| field.style_value(self.style()))
    }
    /// Body size, minimum line height and paragraph gap, in points.
    pub fn body_metrics(&self) -> (f64, f64, f64) {
        let style = self.style();
        let resolve = |field: LayoutMeasure| {
            let range = field.range();
            field
                .value(&self.layout)
                .unwrap_or_else(|| field.style_value(style))
                .clamp(*range.start(), *range.end())
        };
        let size = resolve(LayoutMeasure::BodySize);
        let leading = resolve(LayoutMeasure::LineSpacing);
        let gap = resolve(LayoutMeasure::ParagraphGap);
        (size, size * leading / 100.0, gap)
    }

    pub fn style(&self) -> &'static Style {
        Style::for_document(self.document_style)
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            pdf_metadata: Default::default(),
            header: MarginFields::default(),
            footer: MarginFields {
                right: AutomaticValue::Page.token().into(),
                ..MarginFields::default()
            },
            title_page: TitlePage::default(),
            title_pages: Default::default(),
            contents: false,
            contents_title: String::new(),
            contents_depth: ContentsDepth::ALL[1],
            contents_own_page: true,
            numbered_headings: false,
            notes: NoteSettings::default(),
            document_style: Some(DocumentStyle::default()),
            layout: PageLayout::default(),
        }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum StoredMargin {
    Fields(MarginFields),
    Text(String),
}

impl StoredMargin {
    fn into_fields(stored: Option<Self>, legacy_page_number: bool) -> MarginFields {
        match stored {
            Some(Self::Fields(fields)) => fields,
            legacy => MarginFields {
                left: match legacy {
                    Some(Self::Text(text)) => text.replace('{', "{{"),
                    _ => String::new(),
                },
                right: if legacy_page_number {
                    AutomaticValue::Page.token().into()
                } else {
                    String::new()
                },
                ..MarginFields::default()
            },
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct StoredSettings {
    pdf_metadata: crate::pdf::Metadata,
    header: Option<StoredMargin>,
    footer: Option<StoredMargin>,
    title_page: Option<TitlePage>,
    title_pages: std::collections::BTreeMap<u32, TitlePage>,
    title_own_page: bool,
    contents: bool,
    contents_title: String,
    contents_depth: ContentsDepth,
    contents_own_page: Option<bool>,
    numbered_headings: bool,
    notes: NoteSettings,
    page_numbers: Option<bool>,
    document_style: Option<DocumentStyle>,
    layout: PageLayout,
}

impl From<StoredSettings> for Settings {
    fn from(stored: StoredSettings) -> Self {
        Self {
            pdf_metadata: stored.pdf_metadata,
            header: StoredMargin::into_fields(stored.header, false),
            footer: StoredMargin::into_fields(stored.footer, stored.page_numbers.unwrap_or(true)),
            title_pages: stored.title_pages,
            title_page: stored.title_page.unwrap_or_else(|| TitlePage {
                enabled: stored.title_own_page,
                ..TitlePage::default()
            }),
            contents: stored.contents,
            contents_title: stored.contents_title,
            contents_depth: stored.contents_depth,
            contents_own_page: stored.contents_own_page.unwrap_or(true),
            numbered_headings: stored.numbered_headings,
            notes: stored.notes,
            document_style: stored.document_style,
            layout: stored.layout,
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct Document {
    pub text: String,
    pub settings: Settings,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proofing_language: Option<crate::preferences::ProofingLanguage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    saved_proofing_language: Option<crate::preferences::ProofingLanguage>,
    #[serde(with = "optional_path")]
    pub path: Option<PathBuf>,
    saved_text: String,
    saved_settings: Settings,
    #[serde(default)]
    revision: Option<Revision>,
    #[serde(default)]
    metadata: Option<Map<String, Value>>,
    #[serde(default)]
    crlf: bool,
    #[serde(default)]
    bom: bool,
}

mod optional_path {
    use super::*;

    pub fn serialize<S: serde::Serializer>(
        path: &Option<PathBuf>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        path.as_deref().map(Path::as_os_str).serialize(serializer)
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<PathBuf>, D::Error> {
        Option::<OsString>::deserialize(deserializer).map(|path| path.map(PathBuf::from))
    }
}

impl crate::autosave::Source for Document {
    fn dirty(&self) -> bool {
        self.dirty()
    }
    fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
    fn save_original(&mut self) -> io::Result<()> {
        let path = self.path.clone().ok_or_else(file_io::changed)?;
        if self
            .external_change()
            .map_err(|e| file_io::save_error(&path, e))?
        {
            return Err(file_io::changed());
        }
        self.save(path)
    }
}

impl Document {
    /// Linje Writer edits placements as source lines. A Binder layout or an older
    /// template can still supply generated front matter. Expose it in the
    /// editor without touching the file or starting autosave on open.
    pub fn with_structure_lines(mut self) -> Self {
        if !self.settings.title_page.enabled && !self.settings.contents {
            return self;
        }
        let clean = !self.dirty();
        let blocks = crate::markdown::parse_shared(&self.text, self.path.as_deref());
        let placement = crate::markdown::FrontPlacement::new(&blocks, &self.settings);
        let mut prefix = String::new();
        if self.settings.title_page.enabled {
            let used: std::collections::BTreeSet<_> = blocks
                .iter()
                .filter_map(crate::markdown::Block::title_number)
                .collect();
            let n = (1..)
                .find(|n| !used.contains(n) && !self.settings.title_pages.contains_key(n))
                .unwrap();
            let mut page = std::mem::take(&mut self.settings.title_page);
            page.enabled = page.pdf.is_some();
            self.settings.title_pages.insert(n, page);
            prefix.push_str(&format!("<!-- linje:title {n} -->\n\n"));
        }
        self.settings.contents = false;
        if placement.automatic_contents {
            let mut list = String::from("<!-- linje:contents -->\n\n");
            if self.settings.contents_own_page {
                list.push_str("<!-- linje:pagebreak -->\n\n");
            }
            if placement.leading_title.is_some() {
                let start = blocks[0].source_start.unwrap_or(0);
                let byte = self.text.char_indices().nth(start).map_or(0, |(at, _)| at);
                let at = self.text[byte..]
                    .find('\n')
                    .map_or(self.text.len(), |n| byte + n);
                self.text
                    .insert_str(at, &format!("\n\n{}", list.trim_end()));
            } else {
                prefix.push_str(&list);
            }
            // The separate page is now represented by an explicit break.
            self.settings.contents_own_page = true;
        }
        self.text.insert_str(0, &prefix);
        if clean && let Ok(metadata) = self.updated_metadata(&self.settings) {
            self.metadata = metadata;
            self.saved_settings.clone_from(&self.settings);
            self.saved_text.clone_from(&self.text);
        }
        self
    }

    pub fn from_template(settings: Settings, text: String) -> Self {
        Self {
            saved_text: text.clone(),
            saved_settings: settings.clone(),
            text,
            settings,
            ..Self::default()
        }
    }

    #[cfg(test)]
    pub fn pagination_sample() -> Self {
        Self::from_markdown(include_str!("../tests/fixtures/pagination.md"))
    }

    pub fn dirty(&self) -> bool {
        self.text != self.saved_text
            || self.settings != self.saved_settings
            || self.proofing_language != self.saved_proofing_language
    }

    pub fn title(&self) -> String {
        self.path
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| tr("Untitled.md", "Uten navn.md").into())
    }

    pub fn load(path: PathBuf) -> io::Result<Self> {
        let path = if path.symlink_metadata()?.file_type().is_symlink() {
            path.canonicalize()?
        } else {
            path
        };
        let (file, revision) = file_io::read(&path)?;
        Ok(Self {
            path: Some(path),
            revision: Some(revision),
            ..Self::from_markdown(&file)
        })
    }

    /// An explicit System Default bypasses the user's preferred language.
    /// Keep the display language for callouts when no specific language is set.
    pub fn callout_language(&self, default: Option<&str>) -> crate::locale::Language {
        use crate::locale::Language;
        match self
            .proofing_language
            .map_or(default, |lang| lang.identifier())
        {
            Some("nb") => Language::Bokmal,
            Some("en") => Language::English,
            _ => Language::current(),
        }
    }

    pub fn from_markdown(file: &str) -> Self {
        let bom = file.starts_with('\u{feff}');
        let file = file.strip_prefix('\u{feff}').unwrap_or(file);
        let crlf = file.contains("\r\n")
            && file
                .match_indices('\n')
                .all(|(i, _)| i > 0 && file.as_bytes()[i - 1] == b'\r');
        let normalized;
        let file = if crlf {
            normalized = file.replace("\r\n", "\n");
            normalized.as_str()
        } else {
            file
        };
        let (text, metadata) = read_metadata(file).unwrap_or((file, None));
        let settings = metadata
            .as_ref()
            .map(settings_from_metadata)
            .unwrap_or_default();
        let proofing_language = metadata
            .as_ref()
            .and_then(|values| values.get("proofing_language"))
            .and_then(|value| serde_json::from_value(value.clone()).ok());
        Self {
            text: text.into(),
            saved_text: text.into(),
            saved_settings: settings.clone(),
            settings,
            proofing_language,
            saved_proofing_language: proofing_language,
            metadata,
            crlf,
            bom,
            ..Self::default()
        }
    }

    fn disk_body<'a>(&self, text: &'a str) -> Cow<'a, str> {
        if self.crlf {
            Cow::Owned(text.replace("\r\n", "\n").replace('\n', "\r\n"))
        } else {
            Cow::Borrowed(text)
        }
    }

    pub fn external_change(&mut self) -> io::Result<bool> {
        file_io::external_change(self.path.as_deref(), &mut self.revision)
    }

    pub fn is_original(&self, path: &Path) -> bool {
        self.path
            .as_deref()
            .is_some_and(|original| file_io::same_path(original, path))
    }

    pub fn save(&mut self, path: PathBuf) -> io::Result<()> {
        let expected = if self.is_original(&path) {
            Some(self.revision.clone().ok_or_else(file_io::changed)?)
        } else {
            None
        };
        self.save_checked(path, expected.as_ref())
    }

    pub fn save_checked(&mut self, path: PathBuf, expected: Option<&Revision>) -> io::Result<()> {
        // A hard link shares the conflict check, but atomic replacement must
        // publish at the specific name selected in Save As.
        let path = if let Some(original) = &self.path
            && file_io::same_name(original, &path)
        {
            original.clone()
        } else {
            file_io::output_path(&path)?
        };
        let settings = self.settings.clone();
        #[cfg(feature = "pdf-covers")]
        let mut settings = settings;
        #[cfg(feature = "pdf-covers")]
        if self.path.as_ref() != Some(&path) {
            for pdf in settings.linked_pdfs_mut() {
                let Ok(original) = pdf.resolve(self.path.as_deref()) else {
                    continue;
                };
                if file_io::same_path(&original, &path) {
                    return Err(io::Error::other(tr(
                        "Choose a name other than the cover PDF.",
                        "Velg et annet navn enn PDF-forsiden.",
                    )));
                }
                pdf.rebase(self.path.as_deref(), Some(&path))?;
            }
        }
        let metadata = self.updated_metadata(&settings)?;
        let file = self.encode(metadata.as_ref())?;
        self.revision = Some(file_io::write_checked(&path, file.as_bytes(), expected)?);
        self.path = Some(path);
        self.metadata = metadata;
        self.settings = settings;
        self.saved_text.clone_from(&self.text);
        self.saved_settings.clone_from(&self.settings);
        self.saved_proofing_language = self.proofing_language;
        Ok(())
    }

    pub fn current_source(&self) -> io::Result<String> {
        self.encode(self.updated_metadata(&self.settings)?.as_ref())
    }

    fn encode(&self, metadata: Option<&Map<String, Value>>) -> io::Result<String> {
        let mut file = String::new();
        if self.bom {
            file.push('\u{feff}');
        }
        if let Some(metadata) = metadata {
            // Double hyphens can end an HTML comment. A lone minus is also
            // part of a JSON number and must stay literal outside strings.
            let settings = serde_json::to_string(metadata)?.replace("--", "\\u002d\\u002d");
            let (start, end) = if self.crlf || self.text.contains("\r\n") {
                ("<!-- linje:document\r\n", "\r\n-->\r\n\r\n")
            } else {
                (SETTINGS_START, SETTINGS_END)
            };
            file.push_str(start);
            file.push_str(&settings);
            file.push_str(end);
        }
        file.push_str(&self.disk_body(&self.text));
        Ok(file)
    }

    // Prepare and validate a settings-only rewrite, without committing it.
    // Use exactly the same metadata merge and on-disk encoding as Save.
    pub fn settings_update(
        original: &str,
        apply: impl FnOnce(&mut Settings),
    ) -> io::Result<Option<String>> {
        let mut document = Self::from_markdown(original);
        let invalid = || {
            io::Error::new(
                io::ErrorKind::InvalidData,
                tr(
                    "Unrecognized document settings. Check this file individually.",
                    "Ukjente dokumentinnstillinger. Kontroller denne filen separat.",
                ),
            )
        };
        if original.contains('\0')
            || (document.metadata.is_none() && document.text.starts_with("<!-- linje:document"))
        {
            return Err(invalid());
        }
        if let Some(metadata) = &document.metadata {
            serde_json::from_value::<StoredSettings>(Value::Object(metadata.clone()))
                .map_err(|_| invalid())?;
        }
        apply(&mut document.settings);
        if document.settings == document.saved_settings {
            return Ok(None);
        }
        let metadata = document.updated_metadata(&document.settings)?;
        let bytes = document.encode(metadata.as_ref())?;
        let check = Self::from_markdown(&bytes);
        if check.settings != document.settings
            || check.proofing_language != document.proofing_language
            || check.text != document.text
            || check.disk_body(&check.text) != document.disk_body(&document.text)
        {
            return Err(invalid());
        }
        Ok(Some(bytes))
    }

    /// Resolve standalone output once for Linje Writer's PDF and Word writers.
    pub fn output_settings(&self) -> std::borrow::Cow<'_, Settings> {
        let control = self.saved_control();
        if control.is_empty() {
            return std::borrow::Cow::Borrowed(&self.settings);
        }
        let mut settings = self.settings.clone();
        settings.pdf_metadata.apply_control(
            &control.title,
            &control.author,
            &control.number,
            &control.revision,
        );
        std::borrow::Cow::Owned(settings)
    }

    /// Linje Writer can use the last reviewed control fields stored in this Markdown
    /// file. Only Binder resolves a live project or reads a control table.
    pub fn saved_control(&self) -> crate::pdf::Metadata {
        let mut values = crate::pdf::Metadata::default();
        if let Some(studio) = self.metadata_field("studio")
            && studio["document_control"]
                .as_bool()
                .unwrap_or(studio["project_control_off"] != true)
        {
            let field = |key: &str| studio[key].as_str().unwrap_or_default();
            let mut author = field("author");
            if author.is_empty()
                && studio["control_labels"]["written_by"].is_string()
                && studio["hidden_control"].is_null()
                && studio["show_control"] != false
            {
                author = studio["project"]["author"].as_str().unwrap_or_default();
            }
            values.apply_control(field("name"), author, field("number"), field("revision"));
        }
        values
    }

    /// A placement stored by another version may not be represented in the
    /// editable settings. Renaming its key would detach it from the note.
    pub fn has_unknown_note_position(&self, id: &str) -> bool {
        self.metadata_field("notes")
            .and_then(|notes| notes.get("overrides"))
            .and_then(Value::as_object)
            .is_some_and(|positions| {
                positions.keys().any(|key| {
                    key.to_lowercase() == id
                        && (key != id || !self.saved_settings.notes.overrides.contains_key(key))
                })
            })
    }

    /// Read an extension in the existing Markdown comment without interpreting it.
    pub fn metadata_field(&self, key: &str) -> Option<&Value> {
        self.metadata.as_ref()?.get(key)
    }

    /// Stage extension data only. Reject any change to the body or built-in settings.
    pub fn with_metadata_field(original: &str, key: &str, value: Value) -> io::Result<String> {
        Self::settings_update(original, |_| {})?;
        let mut doc = Self::from_markdown(original);
        let metadata = doc.metadata.get_or_insert_with(Map::new);
        metadata.insert(key.into(), value);
        record_depth(metadata, doc.settings.contents_depth)?;
        let output = doc.encode(doc.metadata.as_ref())?;
        let check = Self::from_markdown(&output);
        if check.text != doc.text
            || check.settings != doc.settings
            || check.metadata != doc.metadata
            || check.proofing_language != doc.proofing_language
            || check.disk_body(&check.text) != doc.disk_body(&doc.text)
        {
            return Err(io::Error::other(tr(
                "The document could not be preserved.",
                "Kunne ikke bevare dokumentet.",
            )));
        }
        Ok(output)
    }

    pub fn original_revision(&self) -> Option<&Revision> {
        self.revision.as_ref()
    }

    fn updated_metadata(&self, settings: &Settings) -> io::Result<Option<Map<String, Value>>> {
        let plain = self.metadata.is_none() && *settings == Settings::default();
        if plain && self.proofing_language.is_none() {
            return Ok(None);
        }
        let editable_values = |settings: &Settings| -> io::Result<Map<String, Value>> {
            let mut values = settings.markdown_fields()?;
            values.insert("notes".into(), serde_json::to_value(&settings.notes)?);
            values.insert("layout".into(), serde_json::to_value(&settings.layout)?);
            Ok(values)
        };
        let mut metadata = if let Some(mut metadata) = self.metadata.clone() {
            merge_metadata(
                &mut metadata,
                &editable_values(&self.saved_settings)?,
                &editable_values(settings)?,
            );
            metadata
        } else if plain {
            Map::new()
        } else {
            settings.markdown_fields()?
        };
        // Update recognized style aliases only. Future style IDs survive a text edit.
        if let Some(value) = metadata.get_mut("document_style")
            && let Ok(style) = serde_json::from_value::<DocumentStyle>(value.clone())
        {
            *value = serde_json::to_value(style)?;
        }
        compact_structure(&mut metadata);
        record_depth(&mut metadata, settings.contents_depth)?;
        if self.proofing_language != self.saved_proofing_language {
            if let Some(language) = self.proofing_language {
                metadata.insert("proofing_language".into(), serde_json::to_value(language)?);
            } else {
                metadata.remove("proofing_language");
            }
        }
        if metadata.is_empty()
            && self.saved_proofing_language.is_some()
            && self.proofing_language.is_none()
        {
            return Ok(None);
        }
        Ok(Some(metadata))
    }
}

fn read_metadata(file: &str) -> Option<(&str, Option<Map<String, Value>>)> {
    let (first, rest) = file.split_once('\n')?;
    if first.trim_end_matches('\r') != "<!-- linje:document" {
        return None;
    }
    let mut cursor = 0;
    for line in rest.split_inclusive('\n') {
        let end = cursor + line.len();
        if line.trim_end_matches(['\r', '\n']) == "-->" {
            let metadata = serde_json::from_str::<Map<String, Value>>(&rest[..cursor]).ok()?;
            let text = &rest[end..];
            return Some((
                text.strip_prefix("\r\n")
                    .or_else(|| text.strip_prefix('\n'))
                    .unwrap_or(text),
                Some(metadata),
            ));
        }
        cursor = end;
    }
    None
}

// Earlier Writer settings and Binder chapters omitted a six-level depth.
// Keep their lists and approval inputs stable. A bare marker in ordinary
// Markdown uses the same two levels as a new document.
fn implicit_depth(metadata: &Map<String, Value>) -> ContentsDepth {
    if metadata.contains_key("studio")
        || metadata.get("contents") == Some(&Value::Bool(true))
        || (metadata.contains_key("contents_own_page") && metadata.contains_key("title_page"))
    {
        ContentsDepth::default()
    } else {
        ContentsDepth::ALL[1]
    }
}

fn record_depth(metadata: &mut Map<String, Value>, depth: ContentsDepth) -> io::Result<()> {
    if !metadata.contains_key("contents_depth") && depth != implicit_depth(metadata) {
        metadata.insert("contents_depth".into(), serde_json::to_value(depth)?);
    }
    Ok(())
}

fn settings_from_metadata(metadata: &Map<String, Value>) -> Settings {
    let mut valid = Map::new();
    for (key, value) in metadata {
        valid.insert(key.clone(), value.clone());
        if serde_json::from_value::<StoredSettings>(Value::Object(valid.clone())).is_ok() {
            continue;
        }
        valid.remove(key);
        if let Some(fields) = value.as_object() {
            let mut accepted = Map::new();
            for (field, value) in fields {
                accepted.insert(field.clone(), value.clone());
                valid.insert(key.clone(), Value::Object(accepted.clone()));
                if serde_json::from_value::<StoredSettings>(Value::Object(valid.clone())).is_err() {
                    accepted.remove(field);
                }
            }
            valid.insert(key.clone(), Value::Object(accepted));
        }
    }
    // Markdown has the same defaults as a new Writer document. Keep the
    // shared serde representation for notebook layouts and approval records.
    let mut settings: Settings = serde_json::from_value(Value::Object(valid)).unwrap_or_default();
    settings.document_style.get_or_insert_default();
    if !metadata.contains_key("contents_depth") {
        settings.contents_depth = implicit_depth(metadata);
    }
    settings
}

// Compact only the Markdown representation, after merging edits. Never
// discard a dormant title, PDF link, or fields owned by a future version.
fn compact_structure(fields: &mut Map<String, Value>) {
    if fields.get("contents") == Some(&Value::Bool(false)) {
        fields.remove("contents");
    }
    if fields.get("contents_own_page") == Some(&Value::Bool(true)) {
        fields.remove("contents_own_page");
    }
    if fields.get("title_own_page").is_some_and(Value::is_boolean)
        && (fields.get("title_page").is_some_and(Value::is_object)
            || fields["title_own_page"] == false)
    {
        fields.remove("title_own_page");
    }
    if let Some(page) = fields.get("title_page").and_then(Value::as_object)
        && page.iter().all(|(key, value)| match key.as_str() {
            "enabled" => value == false,
            "title" | "subtitle" | "details" => value == "",
            _ => false,
        })
    {
        fields.remove("title_page");
    }
    if let Some(pages) = fields.get_mut("title_pages").and_then(Value::as_object_mut) {
        for page in pages.values_mut().filter_map(Value::as_object_mut) {
            if page.get("enabled") == Some(&Value::Bool(false)) && !page.contains_key("pdf") {
                page.remove("enabled");
            }
        }
    }
}

fn merge_metadata(
    target: &mut Map<String, Value>,
    before: &Map<String, Value>,
    after: &Map<String, Value>,
) {
    for (key, new) in after {
        let old = before.get(key);
        if old == Some(new) {
            continue;
        }
        if let (Some(Value::Object(target)), Some(Value::Object(old)), Value::Object(new)) =
            (target.get_mut(key), old, new)
        {
            merge_metadata(target, old, new);
        } else {
            target.insert(key.clone(), new.clone());
        }
    }
    for key in before.keys().filter(|key| !after.contains_key(*key)) {
        target.remove(key);
    }
}

#[cfg(test)]
mod tests;
