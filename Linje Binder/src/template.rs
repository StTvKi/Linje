use crate::library::Properties;
use crate::locale::{pick as tr, tr_format};
use ark_desktop::document::MarginFields;
use std::{io, path::Path};

pub fn fields() -> [(&'static str, &'static str); 11] {
    [
        (tr("Project Name", "Prosjektnavn"), "{project}"),
        (tr("Company", "Firma"), "{company}"),
        (tr("Author", "Forfatter"), "{author}"),
        (tr("Client", "Kunde"), "{client}"),
        (tr("Website", "Nettsted"), "{website}"),
        (tr("Document Title", "Dokumenttittel"), "{title}"),
        (tr("Document Number", "Dokumentnummer"), "{document_number}"),
        (tr("Revision Number", "Revisjonsnummer"), "{revision}"),
        ("Status", "{status}"),
        (tr("Valid From", "Gyldig fra"), "{valid_from}"),
        (tr("Next Review", "Neste gjennomgang"), "{next_review}"),
    ]
}

fn missing(token: &str, name: &str) -> String {
    let location = match token {
        "{project}" | "{company}" | "{client}" | "{website}" => tr(
            "Project Settings → General", "Prosjektinnstillinger → Generelt"),
        "{author}" => tr(
            "Properties → Document control → Author or Project Settings → General → Author",
            "Egenskaper → Dokumentstyring → Forfatter eller Prosjektinnstillinger → Generelt → Forfatter"),
        "{title}" => tr("Properties → Document control → Document name", "Egenskaper → Dokumentstyring → Dokumentnavn"),
        "{document_number}" => tr(
            "Properties → Document control → Document number (for multiple files, Edit by file → Numbers)",
            "Egenskaper → Dokumentstyring → Dokumentnummer (for flere filer, Rediger per fil → Numre)"),
        "{revision}" => tr("Properties → Document control → Revision", "Egenskaper → Dokumentstyring → Revisjon"),
        "{status}" => return tr(
            "Status requires formal approval. Check Properties → Document control → Formal approval or use plain text.",
            "Status krever formell godkjenning. Sjekk Egenskaper → Dokumentstyring → Formell godkjenning eller bruk fritekst."
        ).into(),
        "{valid_from}" => tr("Properties → Document control → Valid from", "Egenskaper → Dokumentstyring → Gyldig fra"),
        "{next_review}" => tr("Properties → Document control → Next review", "Egenskaper → Dokumentstyring → Neste gjennomgang"),
        "{project.number}" | "{project.revision}" | "{project.owner}" | "{project.valid_from}" | "{project.review_date}" =>
            tr("Project Settings → General → Publication fields", "Prosjektinnstillinger → Generelt → Publiseringsfelt"),
        _ => return tr_format!("Unknown project field {name}. Check the field name or use plain text.",
            "Ukjent prosjektfelt {name}. Sjekk feltnavnet eller bruk fritekst."),
    };
    tr_format!(
        "Missing {name}. Enter the value in {location} or use plain text.",
        "Mangler {name}. Fyll inn verdien under {location} eller bruk fritekst."
    )
}

// Saved projects may intentionally have empty optional fields. Offer help
// while editing without making those documents unreadable.
pub fn empty_project_field(
    margin: &MarginFields,
    changes: &crate::update::Changes,
    entries: &[&crate::Entry],
    temporary: bool,
) -> Option<String> {
    let hint = |token: &str, name: &str| {
        if temporary && token == "{author}" {
            tr("Missing Author. Enter it in Properties → Document control → Author.",
               "Mangler Forfatter. Fyll inn verdien under Egenskaper → Dokumentstyring → Forfatter.").into()
        } else if temporary {
            tr_format!(
                "Missing {name}. For temporary files, enter text directly or open the project folder.",
                "Mangler {name}. For midlertidige filer kan du skrive inn tekst direkte eller åpne prosjektmappen."
            )
        } else {
            missing(token, name)
        }
    };
    let mut empty = None;
    for slot in [&margin.left, &margin.center, &margin.right] {
        ark_core::fields::visit_fields(slot, |token, key| {
            if empty.is_some() {
                return;
            }
            if let Some((index, (name, _))) = fields()
                .into_iter()
                .take(5)
                .enumerate()
                .find(|(_, (_, t))| *t == token)
            {
                if entries.iter().any(|e| {
                    if key == Some("author") {
                        let author = changes
                            .batch
                            .rows
                            .get(&e.source.path)
                            .and_then(|row| row.get(&crate::batch::Field::Author))
                            .or(changes.author.as_ref())
                            .unwrap_or(&e.fields.author);
                        if !author.trim().is_empty() {
                            return false;
                        }
                    }
                    e.fields
                        .project
                        .as_ref()
                        .is_none_or(|p| p.fields()[index].trim().is_empty())
                }) {
                    empty = Some(hint(token, name));
                }
            } else if let Some(key) = key.and_then(|k| k.strip_prefix("project."))
                && matches!(
                    key,
                    "number" | "revision" | "owner" | "valid_from" | "review_date"
                )
                && entries
                    .iter()
                    .any(|e| !e.fields.project_variables.contains_key(key))
            {
                empty = Some(hint(token, key));
            }
        });
    }
    empty
}

// Expand once, leaving Linje Writer's page fields and escaped braces for its renderer.
fn expand(
    template: &str,
    fields: &Properties,
    stem: Option<&str>,
    for_display: bool,
) -> io::Result<String> {
    let project = fields.project.as_ref().map_or([""; 5], |p| p.fields());
    let values = [
        project[0],
        project[1],
        fields.author_name(),
        project[3],
        project[4],
        fields.display_title(),
        &fields.number,
        &fields.revision,
        if for_display {
            fields.printed_status()
        } else {
            fields.stored_status()
        },
        &fields.valid_from,
        &fields.review_date,
    ];
    let mut text = String::new();
    let mut tail = template;
    while let Some(at) = tail.find('{') {
        text.push_str(&tail[..at]);
        tail = &tail[at..];
        if let Some(rest) = tail.strip_prefix("{{") {
            text.push_str(if stem.is_some() { "{" } else { "{{" });
            tail = rest;
        } else if let Some((key, rest)) = tail
            .strip_prefix("{project.")
            .and_then(|s| s.split_once('}'))
        {
            let value = fields
                .project_variables
                .get(key)
                .ok_or_else(|| io::Error::other(missing(&format!("{{project.{key}}}"), key)))?;
            text.push_str(&value.replace('{', "{{"));
            tail = rest;
        } else if let Some(rest) = tail.strip_prefix("{filename}")
            && let Some(name) = stem
        {
            text.push_str(name);
            tail = rest;
        } else if let Some((rest, name, token, value)) =
            self::fields()
                .iter()
                .zip(values)
                .find_map(|(&(name, token), value)| {
                    tail.strip_prefix(token)
                        .map(|rest| (rest, name, token, value))
                })
        {
            // Optional project details can be cleared later without hiding the
            // containing document. Filenames must be complete.
            let optional_date = matches!(token, "{valid_from}" | "{next_review}");
            if value.trim().is_empty()
                && (stem.is_some()
                    || (fields.project.is_none() && !optional_date && token != "{status}"))
            {
                return Err(io::Error::other(missing(token, name)));
            }
            if optional_date && stem.is_some() {
                text.push_str(&fields.automatic_date(value).replace('/', "-"))
            } else if optional_date && (for_display || fields.date_format.is_some()) {
                text.push_str(&fields.automatic_date(value).replace('{', "{{"))
            } else if stem.is_none() {
                text.push_str(&value.replace('{', "{{"))
            } else {
                text.push_str(value)
            }
            tail = rest;
        } else {
            text.push('{');
            tail = &tail[1..];
        }
    }
    text.push_str(tail);
    Ok(text)
}

pub fn render(pattern: &MarginFields, fields: &Properties) -> io::Result<MarginFields> {
    let mut output = pattern.clone();
    for slot in output.values_mut() {
        *slot = expand(slot, fields, None, false)?;
    }
    Ok(output)
}

pub fn for_output(pattern: &MarginFields, fields: &Properties) -> io::Result<MarginFields> {
    let mut result = pattern.clone();
    for slot in result.values_mut() {
        *slot = expand(slot, fields, None, true)?;
    }
    Ok(result)
}

// A change in Linje Writer supersedes the saved pattern. Never put an old template
// back over a manual edit when Binder changes the revision later.
pub fn editable<'a>(
    literal: &'a MarginFields,
    pattern: Option<&'a MarginFields>,
    fields: &Properties,
) -> &'a MarginFields {
    pattern
        .filter(|t| render(t, fields).as_ref().ok() == Some(literal))
        .unwrap_or(literal)
}

pub fn safe_name(name: &str) -> io::Result<()> {
    let base = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_uppercase();
    if name.is_empty()
        || name.starts_with('.')
        || name.trim() != name
        || name.ends_with('.')
        || name
            .chars()
            .any(|c| c.is_control() || r#"/\:*?"<>|"#.contains(c))
        || matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ["COM", "LPT"].iter().any(|prefix| {
            base.strip_prefix(prefix)
                .is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit())
        })
    {
        return Err(io::Error::other(tr(
            "Choose a valid filename without a path or reserved characters.",
            "Velg et gyldig filnavn uten sti eller reserverte tegn.",
        )));
    }
    Ok(())
}

pub fn filename(
    pattern: &str,
    path: &Path,
    fields: &Properties,
    extension: &str,
) -> io::Result<String> {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let name = expand(pattern, fields, Some(&stem), true)?;
    let ext = format!(".{extension}");
    let name = if name.to_ascii_lowercase().ends_with(&ext)
        && pattern.to_ascii_lowercase().ends_with(&ext)
    {
        &name[..name.len() - ext.len()]
    } else {
        &name
    };
    safe_name(name)?;
    Ok(format!("{name}{ext}"))
}

// Resolve the live date per chapter without expanding escaped or user-provided
// tokens a second time. Leave page numbering and filenames to Linje Writer.
pub fn page_dates(doc: &mut ark_desktop::document::Document, fields: &Properties) {
    if fields.date_format.is_none()
        && fields.document_language.is_none()
        && fields.existing_labels.is_none()
    {
        return;
    }
    for m in [&mut doc.settings.header, &mut doc.settings.footer] {
        for slot in m.values_mut() {
            if !slot.contains("{date}") {
                continue;
            }
            let mut result = String::new();
            let mut tail = slot.as_str();
            while let Some((prefix, rest)) = tail.split_once('{') {
                result.push_str(prefix);
                if let Some(suffix) = rest.strip_prefix('{') {
                    result.push_str("{{");
                    tail = suffix;
                } else if let Some(suffix) = rest.strip_prefix("date}") {
                    result.push_str(&fields.automatic_date(&crate::native::local_date()));
                    tail = suffix;
                } else {
                    result.push('{');
                    tail = rest;
                }
            }
            result.push_str(tail);
            *slot = result;
        }
    }
}
