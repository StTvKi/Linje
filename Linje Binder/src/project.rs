// Project values travel with the folder. Only an explicit Update writes their
// resolved values to a document, so opening a folder never rewrites sources.
use crate::locale::{pick as tr, tr_format};
mod extensions;
use crate::{control, library::Properties, publish, template, update::Changes};
use ark_core::sheet::Sheet;
use ark_desktop::{
    document::{ContentsDepth, Document, DocumentStyle, MarginFields, PageLayout, PaperSize},
    file_io::{self, Revision},
};
use extensions::Extensions;
use serde::{Deserialize, Serialize};
use std::{
    io,
    path::{Path, PathBuf},
};

pub const FILE: &str = ".linje-binder.md";
const LEGACY_FILE: &str = ".linje-studio.md";

pub fn is_project_file(name: &std::ffi::OsStr) -> bool {
    name.eq_ignore_ascii_case(FILE) || name.eq_ignore_ascii_case(LEGACY_FILE)
}

pub fn config_path(root: &Path) -> io::Result<PathBuf> {
    let current = root.join(FILE);
    let legacy = root.join(LEGACY_FILE);
    if !legacy.is_symlink() && !legacy.try_exists()? {
        return Ok(current);
    }
    if current.is_symlink() || current.try_exists()? {
        return Err(io::Error::other(tr(
            "Found both .linje-binder.md and .linje-studio.md. Keep only one project file in this folder.",
            "Fant både .linje-binder.md og .linje-studio.md. Behold bare én prosjektfil i mappen.",
        )));
    }
    Ok(legacy)
}

const LEGACY_HEADING: &str = "# Linje Studio project\n\n";
const HEADING: &str = "# Linje Binder project\n\n";
const KEYS: [&str; 6] = [
    "Project name",
    "Company",
    "Author",
    "Client",
    "Website",
    "Show on pages",
];

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Values {
    pub name: String,
    pub company: String,
    pub author: String,
    pub client: String,
    pub website: String,
    pub on_pages: bool,
}

impl Values {
    pub fn fields(&self) -> [&str; 5] {
        [
            &self.name,
            &self.company,
            &self.author,
            &self.client,
            &self.website,
        ]
    }
    pub fn fields_mut(&mut self) -> impl Iterator<Item = (&'static str, &mut String)> {
        let names = if crate::locale::bokmal() {
            [
                "Prosjektnavn",
                "Firma",
                "Forfatter",
                "Kunde",
                "Nettsted",
                "Vis på sider",
            ]
        } else {
            KEYS
        };
        names.into_iter().zip([
            &mut self.name,
            &mut self.company,
            &mut self.author,
            &mut self.client,
            &mut self.website,
        ])
    }
    fn markdown(&self, extensions: &Extensions) -> String {
        let mut text = format!("{HEADING}| Field | Value |\n| --- | --- |\n");
        let mut rows = extensions.rows.iter().peekable();
        for (i, (key, value)) in KEYS
            .into_iter()
            .zip(
                self.fields()
                    .into_iter()
                    .chain([if self.on_pages { "Yes" } else { "No" }]),
            )
            .enumerate()
        {
            while let Some((_, raw)) = rows.next_if(|(position, _)| *position == i) {
                text.push_str(raw);
                text.push('\n');
            }
            text.push_str(&format!("| {key} | {} |\n", publish::escape(value.trim())));
        }
        for (_, raw) in rows {
            text.push_str(raw);
            text.push('\n');
        }
        text
    }
    fn parse(text: &str, extensions: &mut Extensions) -> io::Result<Self> {
        let invalid = || {
            io::Error::other(tr(
                "Unrecognized project file. Check the project file before saving.",
                "Ukjent prosjektfil. Sjekk prosjektfilen før lagring.",
            ))
        };
        let text = text.replace("\r\n", "\n");
        let table = text
            .strip_prefix(HEADING)
            .or_else(|| text.strip_prefix(LEGACY_HEADING))
            .ok_or_else(invalid)?;
        let sheet = Sheet::parse(table)
            .map_err(crate::locale::table_message)
            .map_err(io::Error::other)?;
        if sheet.rows[0] != ["Field", "Value"] {
            return Err(invalid());
        }
        let mut known = Vec::new();
        for (raw, row) in table.lines().skip(2).zip(&sheet.rows[1..]) {
            if KEYS.contains(&row[0].as_str()) {
                if KEYS.get(known.len()) != Some(&row[0].as_str()) {
                    return Err(invalid());
                }
                known.push(row);
            } else if !row[0].is_empty() && ark_core::sheet::fields(raw).len() == 2 {
                extensions.rows.push((known.len(), raw.to_owned()));
            } else {
                return Err(invalid());
            }
        }
        if known.len() != KEYS.len() {
            return Err(invalid());
        }
        let mut values = Self::default();
        for ((_, slot), row) in values.fields_mut().zip(&known) {
            *slot = control::unescape(&row[1]);
        }
        values.on_pages = match known[KEYS.len() - 1][1].as_str() {
            "Yes" => true,
            "No" => false,
            _ => return Err(invalid()),
        };
        Ok(values)
    }
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Rules {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::membership::parse"
    )]
    pub document_list: Option<crate::membership::DocumentList>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub document_language: Option<crate::library::DocumentLanguage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date_format: Option<crate::library::DocumentDates>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub variables: ark_desktop::mcp::fields::Fields,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub inserts: Vec<crate::inserts::Insert>,
    pub style: Option<DocumentStyle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub measures: Option<PageLayout>,
    pub paper: Option<PaperSize>,
    pub landscape: Option<bool>,
    pub numbered: Option<bool>,
    pub contents: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contents_depth: Option<ContentsDepth>,
    pub header: Option<MarginFields>,
    pub footer: Option<MarginFields>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_control: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_log: Option<bool>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub log_at_end: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub document_control: Option<bool>,
    pub labels: Option<control::Labels>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_names: Option<crate::library::StatusNames>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub terms: Vec<crate::terms::Term>,
    pub categories: crate::categories::Categories,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub overview_label: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub overview_title: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reading_order: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub publication: Option<crate::publication::Publication>,
    // Organizing an existing collection must preserve details copied from other projects.
    pub categories_only: bool,
}
const OPTIONS: &str = "\n## Publishing settings\n\n```json\n";
impl Rules {
    fn parse(text: &str) -> io::Result<(Values, Self, Extensions)> {
        let mut extensions = Extensions::default();
        let text = text.replace("\r\n", "\n");
        let (details, rules) = if let Some((table, data)) = text.split_once(OPTIONS) {
            let json = data.trim_end().strip_suffix("\n```").ok_or_else(|| {
                io::Error::other(tr(
                    "Incomplete publishing settings.",
                    "Ufullstendige publiseringsinnstillinger.",
                ))
            })?;
            let mut settings = extensions.extract(json)?;
            if let Some(labels) = settings.get_mut("labels") {
                control::upgrade_labels(labels);
            }
            (table, serde_json::from_value::<Self>(settings)?)
        } else {
            (text.as_str(), Self::default())
        };
        ark_desktop::mcp::fields::validate(&rules.variables)?;
        rules.categories.validate()?;
        if let Some(names) = &rules.status_names {
            names.validate()?;
        }
        crate::terms::validate(&rules.terms)?;
        if let Some(labels) = &rules.labels {
            labels.validate()?;
        }
        Ok((Values::parse(details, &mut extensions)?, rules, extensions))
    }
    fn markdown(&self, values: &Values, extensions: &Extensions) -> io::Result<String> {
        let mut text = values.markdown(extensions);
        if self != &Self::default() || extensions.has_settings() {
            text.push_str(OPTIONS);
            text.push_str(&extensions.encode(self)?);
            text.push_str("\n```\n");
        }
        Ok(text)
    }
}

#[derive(Clone)]
pub struct Project {
    pub values: Values,
    pub rules: Rules,
    extensions: Extensions,
    pub(crate) path: PathBuf,
    pub(super) stamp: Option<Revision>,
}
impl Project {
    pub fn open(root: &Path) -> io::Result<Self> {
        let path = config_path(root)?;
        match file_io::read(&path) {
            Ok((text, stamp)) => {
                let (values, rules, extensions) = Rules::parse(&text)?;
                Ok(Self {
                    path,
                    stamp: Some(stamp),
                    extensions,
                    values,
                    rules,
                })
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self {
                values: Values {
                    name: root
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    on_pages: true,
                    ..Default::default()
                },
                path,
                stamp: None,
                extensions: Extensions::default(),
                rules: Rules::default(),
            }),
            Err(e) => Err(e),
        }
    }
    pub fn for_categories(mut self) -> Self {
        if !self.saved() {
            self.values = Values::default();
            self.rules.categories_only = true;
        }
        self
    }
    pub fn saved(&self) -> bool {
        self.stamp.is_some()
    }
    pub fn verify(&self) -> io::Result<()> {
        if config_path(self.path.parent().ok_or_else(file_io::changed)?)? != self.path
            || file_io::destination(&self.path)? != self.stamp
        {
            let disk = Self::open(self.path.parent().ok_or_else(file_io::changed)?)?;
            let mut diff = vec![
                tr(
                    "Project details changed on disk. Refresh the folder first.",
                    "Prosjektdetaljene er endret på disken. Oppdater mappen først.",
                )
                .to_owned(),
            ];
            if !disk.saved() {
                diff.push(tr("Project file missing", "Prosjektfil mangler").into());
            } else {
                let a = &self.rules;
                let b = &disk.rules;
                if a.document_list != b.document_list {
                    diff.push(tr("Document list differs", "Dokumentlisten er forskjellig").into());
                    match (&a.document_list, &b.document_list) {
                        (Some(local), Some(saved)) => {
                            for k in &saved.files {
                                if !local.contains(Path::new(k)) {
                                    diff.push(tr_format!(
                                        "On disk only · {k}",
                                        "Bare på disk · {k}"
                                    ));
                                }
                            }
                            for k in &local.files {
                                if !saved.contains(Path::new(k)) {
                                    diff.push(tr_format!(
                                        "In proposal only · {k}",
                                        "Bare i forslag · {k}"
                                    ));
                                }
                            }
                        }
                        (_, None) => {
                            diff.push(tr("On disk · Follow folder", "På disk · Følg mappen").into())
                        }
                        _ => diff.push(tr("On disk · Fixed list", "På disk · Fast liste").into()),
                    }
                }
                if a.reading_order != b.reading_order {
                    let pos = a
                        .reading_order
                        .iter()
                        .zip(&b.reading_order)
                        .take_while(|(x, y)| x == y)
                        .count();
                    let saved = b.reading_order.get(pos).map_or("–", String::as_str);
                    let local = a.reading_order.get(pos).map_or("–", String::as_str);
                    diff.push(tr_format!(
                        "Reading order · on disk {saved} · proposed {local}",
                        "Leserekkefølge · på disk {saved} · foreslått {local}"
                    ));
                }
                if a.categories != b.categories {
                    diff.push(
                        tr(
                            "Category assignments differ",
                            "Kategoritildelingene er forskjellige",
                        )
                        .into(),
                    );
                }
                if self.values != disk.values || a != b && diff.len() == 1 {
                    diff.push(
                        tr(
                            "Project settings differ",
                            "Prosjektinnstillingene er forskjellige",
                        )
                        .into(),
                    );
                }
            }
            return Err(io::Error::other(diff.join("\n")));
        }
        Ok(())
    }
    pub fn for_review(&self) -> io::Result<Self> {
        self.verify()?;
        let (values, rules, extensions) =
            Rules::parse(&self.rules.markdown(&self.values, &self.extensions)?)?;
        Ok(Self {
            values,
            rules,
            extensions,
            ..self.clone()
        })
    }
    pub fn save(&mut self) -> io::Result<()> {
        if self.stamp.is_none() {
            return self.save_in(None);
        }
        self.verify()?;
        let mut tx = crate::history::Transaction::prepare(
            self.path.parent().unwrap().to_owned(),
            crate::history::Kind::Project,
            vec![self.path.clone()],
        )?;
        let res = self.save_in(Some(&mut tx));
        // A failed backup stops the transaction. Preserve the underlying
        // storage error instead of masking it with a generic close error.
        res.and(tx.finish())
    }
    pub fn save_in(&mut self, tx: Option<&mut crate::history::Transaction>) -> io::Result<()> {
        self.verify()?;
        let mut text = self.rules.markdown(&self.values, &self.extensions)?;
        if self.path.ends_with(LEGACY_FILE) {
            text.replace_range(..HEADING.len(), LEGACY_HEADING);
        }
        let (parsed, _, _) = Rules::parse(&text)?;
        self.stamp = Some(match &self.stamp {
            Some(stamp) => tx
                .ok_or_else(file_io::changed)?
                .save(0, stamp, &text, || self.verify())?,
            None => file_io::write_checked(&self.path, text.as_bytes(), None)?,
        });
        self.values = parsed;
        Ok(())
    }

    pub fn resolve(&self, doc: &mut Document, fields: &mut Properties) -> io::Result<()> {
        fields.project_variables.clone_from(&self.rules.variables);
        fields.project_footer = self.rules.footer.is_some();
        let before = fields.clone();
        let r = &self.rules;
        fields.project_control_off = r.document_control == Some(false);
        if !fields.override_language && r.document_language.is_some() {
            fields.document_language = r.document_language;
        }
        if !fields.override_dates && r.date_format.is_some() {
            fields.date_format = r.date_format;
        }
        if let Some(names) = &r.status_names {
            fields.status_names = Some(names.clone());
        }
        let [style, paper, landscape, numbered, contents] = fields.layout_overrides;
        let mut layout = Changes {
            style: r.style.filter(|_| !style),
            measures: r.measures.clone().filter(|_| !style),
            paper: r.paper.filter(|_| !paper),
            landscape: r.landscape.filter(|_| !landscape),
            numbered: r.numbered.filter(|_| !numbered),
            contents: r.contents.filter(|_| !contents),
            contents_depth: r.contents_depth.filter(|_| !fields.custom_contents_depth),
            ..Default::default()
        };
        if self.values == Values::default()
            && r.header.is_none()
            && r.footer.is_none()
            && (r.categories_only || fields.project.is_none())
        {
            return layout.layout(&mut doc.settings, &before, fields, &mut vec![]);
        }
        fields.project = Some(self.values.clone());
        // A Linje Writer field can already show the value in a different position.
        // Only skip automatic additions. Explicit project templates still win.
        let uses_pdf_field = |token: &str| {
            [&doc.settings.header, &doc.settings.footer]
                .into_iter()
                .flat_map(|m| [&m.left, &m.center, &m.right])
                .any(|slot| slot.split("{{").any(|part| part.contains(token)))
        };
        for (header, literal, prior, patch, custom) in [
            (
                true,
                &doc.settings.header,
                before.header_template.as_ref(),
                &mut layout.header,
                before.custom_header,
            ),
            (
                false,
                &doc.settings.footer,
                before.footer_template.as_ref(),
                &mut layout.footer,
                before.custom_footer,
            ),
        ] {
            let pattern = template::editable(literal, prior, &before);
            let mut next = pattern.clone();
            if !custom {
                if let Some(rule) = if header { &r.header } else { &r.footer } {
                    *patch = Some(rule.clone());
                    continue;
                }
                let default_position = |slot: &mut String, token: &str, filled: bool| {
                    if slot == token || slot.is_empty() {
                        *slot = if self.values.on_pages && filled {
                            token.into()
                        } else {
                            String::new()
                        };
                    }
                };
                if header {
                    default_position(&mut next.left, "{project}", !self.values.name.is_empty());
                    default_position(
                        &mut next.right,
                        "{company}",
                        !self.values.company.is_empty() && !uses_pdf_field("{pdf.organization}"),
                    );
                } else {
                    default_position(
                        &mut next.left,
                        "{author}",
                        !fields.author_name().is_empty() && !uses_pdf_field("{pdf.author}"),
                    );
                }
            }
            if next != *pattern {
                *patch = Some(next)
            }
        }
        layout.layout(&mut doc.settings, &before, fields, &mut vec![])
    }
}
