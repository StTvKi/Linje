//! Header rules used by the document parser and the editing tools.
use super::*;

pub const PROPERTIES: &[&str] = &[
    "anchor",
    "offset",
    "opacity",
    "mode",
    "paper",
    "orientation",
    "pdf title",
    "pdf author",
    "pdf organization",
    "pdf subject",
    "pdf keywords",
    "pdf copyright",
    "pdf number",
    "pdf revision",
    "pdf language",
    "image",
    "image alt",
    "image decorative",
    "image height",
    "fill",
    "line style",
    "fit",
    "ink",
    "path",
    "gradient",
    "repeat",
    "shape",
    "rotation",
    "text rotation",
    "text direction",
    "radius",
    "pad",
    "font",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "body",
    "headings",
    "align",
    "valign",
    "width",
    "height",
    "size",
    "at",
    "x",
    "y",
    "margin",
    "space",
    "columns",
    "gap",
    "widths",
    "weight",
    "border",
    "border width",
    "border style",
    "accent",
    "accent width",
    "accent side",
];

pub const TYPE_KEYS: [&str; 7] = ["font", "h1", "h2", "h3", "h4", "h5", "h6"];

// Shared by group validation and context-sensitive editor suggestions.
pub fn dimensions(key: &str) -> &'static [&'static str] {
    match key {
        "size" => &["width", "height"],
        "width" | "weight" => &["width"],
        "height" => &["height"],
        "at" => &["x", "y"],
        "x" => &["x"],
        "y" => &["y"],
        "anchor" => &["anchor"],
        "offset" => &["offset"],
        "gap" => &["gap"],
        _ => &[],
    }
}

pub fn style_key(key: &str) -> bool {
    TYPE_KEYS.contains(&key)
        || matches!(
            key,
            "opacity"
                | "fill"
                | "ink"
                | "body"
                | "headings"
                | "pad"
                | "path"
                | "gradient"
                | "repeat"
                | "shape"
                | "rotation"
                | "text rotation"
                | "text direction"
                | "radius"
                | "align"
                | "valign"
                | "border"
                | "border width"
                | "border style"
                | "accent"
                | "accent width"
                | "accent side"
        )
}

pub fn image_property(key: &str) -> bool {
    matches!(
        key,
        "image" | "image alt" | "image decorative" | "image height" | "fit"
    )
}

/// Check a property in its enclosing header, independently of the order or
/// completeness of its value. Both typing and loading a file use these rules.
pub fn check_property(header: Kind, group: Option<Kind>, key: &str) -> Result<(), String> {
    use Kind::{Box, Defaults, Layers, Row, Style};
    use ark_desktop::locale::pick as tr;
    let member = header == Box && group.is_some();
    match key {
        _ if key.starts_with("pdf ") && header != Defaults => Err(tr(
            "Set PDF metadata in Defaults.",
            "Angi PDF-metadata i Defaults.",
        )
        .into()),
        _ if key.starts_with('$') && header != Defaults => Err(tr(
            "Define shared values in Defaults.",
            "Definer delte verdier i Defaults.",
        )
        .into()),
        "line style" if header != Box || group == Some(Row) => Err(tr(
            "Set line style on an empty standalone Box or a Box in Layers.",
            "Bruk line style på en tom frittstående Box eller en Box i Layers.",
        )
        .into()),
        _ if image_property(key) && header != Box => Err(tr(
            "Set images on an individual Box.",
            "Angi bilder i én enkelt Box.",
        )
        .into()),
        _ if header == Style && !style_key(key) => Err(ark_desktop::tr_format!(
            "Set '{key}' outside Style. Use only text and appearance settings here.",
            "Angi «{key}» utenfor Style. Bruk bare valg for tekst og utseende her."
        )),
        "paper" | "orientation" | "mode" if header != Defaults => Err(ark_desktop::tr_format!(
            "Set '{key}' in Defaults at the start of the document.",
            "Angi «{key}» i Defaults i starten av dokumentet."
        )),
        "at" | "x" | "y" if header == Defaults => Err(tr(
            "Set position on a Box, Row or Layers. Use margin in Defaults.",
            "Angi plassering på Box, Row eller Layers. Bruk margin i Defaults.",
        )
        .into()),
        "anchor" | "offset" if !member || group != Some(Layers) => Err(ark_desktop::tr_format!(
            "Set '{key}' on a Box inside Layers.",
            "Angi «{key}» på en Box i Layers."
        )),
        "weight" | "at" | "x" | "y" | "margin" | "space" if member && group == Some(Layers) => {
            Err(ark_desktop::tr_format!(
                "Use width, anchor and offset instead of '{key}' inside Layers.",
                "Bruk width, anchor og offset i stedet for «{key}» i Layers."
            ))
        }
        "at" | "x" | "y" | "margin" | "space" if member => Err(ark_desktop::tr_format!(
            "Set '{key}' on the Row. It positions its boxes.",
            "Angi «{key}» på Row for å plassere boksene."
        )),
        "weight" if !member => Err(tr(
            "Set weight on a Box inside a Row.",
            "Angi weight på en Box i en Row.",
        )
        .into()),
        "widths" | "gap" if header == Layers => Err(ark_desktop::tr_format!(
            "Use '{key}' on a Row instead of Layers.",
            "Bruk «{key}» på Row i stedet for Layers."
        )),
        "widths" if header != Row => {
            Err(tr("Set widths on a Row.", "Angi widths på en Row.").into())
        }
        "columns" if matches!(header, Row | Layers) => Err(tr(
            "Use columns inside a Box. Add another Box for an independent story.",
            "Bruk columns inne i en Box. Legg til en ny Box for en separat tekst.",
        )
        .into()),
        _ => Ok(()),
    }
}

impl ImageOptions {
    fn set(&mut self, line: usize, key: &str, value: &str) -> Result<(), String> {
        let value = value.trim();
        match key {
            "image" if value.is_empty() => {
                return Err(ark_desktop::locale::pick(
                    "Give the image a relative file name.",
                    "Angi en relativ filsti for bildet.",
                )
                .into());
            }
            "image" if self.file.is_some() => {
                return Err(ark_desktop::locale::pick(
                    "Use one image per box.",
                    "Bruk ett bilde per boks.",
                )
                .into());
            }
            "image" => self.file = Some((line, value.to_owned())),
            "image alt" | "image decorative" if self.alt.is_some() => {
                return Err(ark_desktop::locale::pick(
                    "Use either image alt or image decorative once per box.",
                    "Bruk enten image alt eller image decorative én gang per boks.",
                )
                .into());
            }
            "image alt" if value.is_empty() || value.contains(['\r', '\0']) => {
                return Err(ark_desktop::locale::pick(
                    "Describe the image on one line or use image decorative: yes.",
                    "Beskriv bildet på én linje eller bruk image decorative: yes.",
                )
                .into());
            }
            "image alt" => self.alt = Some(value.to_owned()),
            "image decorative" if value == "yes" => self.alt = Some(String::new()),
            "image decorative" => {
                return Err(ark_desktop::locale::pick(
                    "Use image decorative: yes or remove this property.",
                    "Bruk image decorative: yes eller fjern egenskapen.",
                )
                .into());
            }
            "image height" => self.height = length(value)?,
            _ => {
                self.cover = match value {
                    "cover" => true,
                    "contain" => false,
                    _ => {
                        return Err(ark_desktop::locale::pick(
                            "Choose fit: contain or fit: cover.",
                            "Velg fit: contain eller fit: cover.",
                        )
                        .into());
                    }
                }
            }
        }
        self.first_setting.get_or_insert(line);
        Ok(())
    }

    pub(super) fn validate(&self, divider: bool) -> Result<(), Issue> {
        let Some(line) = self.first_setting else {
            return Ok(());
        };
        let message = if divider {
            ark_desktop::locale::pick(
                "A line needs an empty Box. Move image settings to another box or remove line style.",
                "En linje krever en tom Box. Flytt bildeinnstillingene til en annen boks eller fjern line style.",
            )
        } else if self.file.is_none() {
            ark_desktop::locale::pick(
                "Add image: photo.jpg to this box before setting image properties.",
                "Legg til image: photo.jpg i boksen før du velger bildeegenskaper.",
            )
        } else {
            return Ok(());
        };
        Err(Issue {
            line,
            message: message.into(),
        })
    }
}

impl Parser {
    pub(super) fn property(&mut self, line: usize, text: &str) -> Result<(), String> {
        let (key, value) = text.split_once(':').ok_or(ark_desktop::locale::pick(
            "Use an indented property such as fill: navy.",
            "Bruk en egenskap med innrykk, for eksempel fill: navy.",
        ))?;
        let key = key.trim().to_ascii_lowercase();
        let group = self
            .group
            .as_ref()
            .map(|g| if g.layers { Kind::Layers } else { Kind::Row });
        let header = if self.defining.is_some() {
            Kind::Style
        } else if self.story == Story::Box {
            Kind::Box
        } else {
            group.unwrap_or(Kind::Defaults)
        };
        check_property(header, group, &key)?;
        if let Some(field) = key.strip_prefix("pdf ") {
            return self.pdf_field(field, value);
        }
        if key.starts_with('$') {
            return self.values.check(line, &key, value.trim());
        }
        if image_property(&key) {
            return Self::active_box(&mut self.group, &mut self.items)
                .options
                .image
                .set(line, &key, value);
        }
        let value = value.trim();
        let value = if value.starts_with('$') {
            if !values::supported(&key) {
                return Err(ark_desktop::tr_format!(
                    "Use a literal value for '{key}'.",
                    "Angi verdien for «{key}» direkte."
                ));
            }
            self.values.resolve(value)?
        } else {
            value
        };
        let value = if matches!(key.as_str(), "body" | "headings") {
            value.to_owned()
        } else {
            value.to_ascii_lowercase()
        };
        if self.defining.is_some() {
            self.style_property(key, value)
        } else if self.group.is_some() {
            self.group_property(line, &key, &value)
        } else if header == Kind::Box {
            Self::active_box(&mut self.group, &mut self.items)
                .options
                .set(&key, &value)
        } else {
            self.default_property(line, &key, &value)
        }
    }

    fn pdf_field(&mut self, field: &str, value: &str) -> Result<(), String> {
        let value = value.trim();
        let target = if field == "language" {
            if !matches!(value, "en" | "nb") {
                return Err(ark_desktop::locale::pick(
                    "Use en or nb for the PDF language.",
                    "Bruk en eller nb for PDF-språk.",
                )
                .into());
            }
            &mut self.metadata.language
        } else {
            self.metadata
                .fields()
                .into_iter()
                .find(|(k, _, _)| *k == field)
                .map(|(_, _, v)| v)
                .ok_or_else(|| {
                    ark_desktop::locale::pick("Unknown PDF field.", "Ukjent PDF-felt.").to_owned()
                })?
        };
        if !target.is_empty() || value.is_empty() {
            return Err(ark_desktop::locale::pick(
                "Give each PDF field one value.",
                "Angi én verdi for hvert PDF-felt.",
            )
            .into());
        }
        *target = value.into();
        Ok(())
    }

    fn style_property(&mut self, key: String, value: String) -> Result<(), String> {
        let name = self.defining.as_ref().expect("active style");
        Options::default().set(&key, &value)?;
        let style = self.styles.get_mut(name).unwrap();
        if style.iter().any(|(field, _)| field == &key) {
            return Err(ark_desktop::tr_format!(
                "Set '{key}' once in this style.",
                "Angi «{key}» bare én gang i stilen."
            ));
        }
        style.push((key, value));
        Ok(())
    }

    fn group_property(&mut self, line: usize, key: &str, value: &str) -> Result<(), String> {
        let group = self.group.as_mut().expect("active group");
        // Reject two declarations of the same dimension in one
        // header. Inheritance and local overrides use distinct headers.
        let fields = dimensions(key);
        if let Some((field, first)) = self.dimensions.iter().find(|(f, _)| fields.contains(f)) {
            return Err(ark_desktop::tr_format!(
                "The {field} is already set on line {first}. Use one value per header.",
                "{field} er allerede angitt på linje {first}. Bruk én verdi per oppsettslinje."
            ));
        }
        group.property(line, key, value)?;
        self.dimensions
            .extend(fields.iter().map(|&field| (field, line)));
        Ok(())
    }

    fn default_property(&mut self, line: usize, key: &str, value: &str) -> Result<(), String> {
        if key == "paper" {
            if self.page.is_some() {
                return Err(ark_desktop::locale::pick(
                    "Set paper only once in Defaults.",
                    "Angi paper bare én gang i Defaults.",
                )
                .into());
            }
            self.page = Some(Page::parse(value)?);
        } else if key == "orientation" {
            if self.landscape.is_some() {
                return Err(ark_desktop::locale::pick(
                    "Set orientation only once in Defaults.",
                    "Angi orientation bare én gang i Defaults.",
                )
                .into());
            }
            self.landscape = Some(match value {
                "landscape" => true,
                "portrait" => false,
                _ => {
                    return Err(ark_desktop::locale::pick(
                        "Choose orientation: portrait or orientation: landscape.",
                        "Velg orientation: portrait eller orientation: landscape.",
                    )
                    .into());
                }
            });
        } else if key == "mode" {
            if self.flow.is_some() {
                return Err(ark_desktop::locale::pick(
                    "Set mode only once in Defaults.",
                    "Angi mode bare én gang i Defaults.",
                )
                .into());
            }
            self.flow = Some(match value {
                "single" => false,
                "flow" => true,
                _ => {
                    return Err(ark_desktop::locale::pick(
                        "Choose mode: single or mode: flow in Defaults.",
                        "Velg mode: single eller mode: flow i Defaults.",
                    )
                    .into());
                }
            });
        } else {
            self.defaults.set(key, value)?;
            if key == "margin" {
                self.margin_line = Some(line);
            }
        }
        Ok(())
    }
}
