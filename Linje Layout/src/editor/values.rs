//! Values and box styles share the document's source and undo history.
mod panel;
use super::*;
use source::{
    Kind,
    structure::scan,
    values::{Values, swatch},
};
use std::collections::BTreeMap;

pub(super) use panel::Form;

#[derive(Default)]
pub(super) struct Catalog {
    values: Values,
    references: BTreeMap<String, Vec<usize>>,
    styles: Vec<(usize, String, Fields)>,
    repeats: BTreeMap<(String, String), Vec<usize>>,
}

fn property(raw: &str) -> Option<(String, &str)> {
    let (key, value) = raw.split_once(':')?;
    Some((key.trim().to_ascii_lowercase(), value.trim()))
}

impl Catalog {
    fn read(text: &str) -> Self {
        let mut result = Self {
            values: Values::read(text),
            ..Default::default()
        };
        for (i, line) in scan(text).enumerate() {
            if matches!(line.kind, Kind::Style | Kind::Box)
                && let Some(name) = line.content.split_whitespace().nth(1)
            {
                if line.kind == Kind::Style {
                    result.styles.push((i + 1, name.into(), vec![]));
                } else {
                    result
                        .references
                        .entry(name.to_lowercase())
                        .or_default()
                        .push(i + 1);
                }
            }
            if line.kind != Kind::Property {
                continue;
            }
            let Some((key, value)) = property(line.raw) else {
                continue;
            };
            if let Some((header, _, fields)) = result.styles.last_mut()
                && line.owner == *header
                && source::style_key(&key)
            {
                fields.push((key.clone(), value.into()));
            }
            if !source::values::supported(&key) {
                continue;
            }
            if value.starts_with('$') {
                result
                    .references
                    .entry(value.to_ascii_lowercase())
                    .or_default()
                    .push(i + 1);
                continue;
            }
            // A font size and a margin have different units. Only group
            // matching colors across different property names.
            let role = match key.as_str() {
                "fill" | "ink" | "border" | "accent" if swatch(value).is_some() => "color",
                "body" | "headings" | "pad" | "radius" | "gap" | "space" | "margin"
                | "border width" | "accent width" | "opacity" => &key,
                _ if source::TYPE_KEYS.contains(&key.as_str()) => &key,
                _ => continue,
            };
            if !value.is_empty() && !value.eq_ignore_ascii_case("auto") {
                result
                    .repeats
                    .entry((role.into(), value.into()))
                    .or_default()
                    .push(i + 1);
            }
        }
        result.repeats.retain(|_, lines| lines.len() > 1);
        result
    }

    fn uses(&self, name: &str) -> &[usize] {
        self.references
            .get(&name.to_lowercase())
            .map_or(&[], Vec::as_slice)
    }
}

// Keep the original indent, separators, trailing spaces, BOM and line endings.
fn replace_values(text: &str, lines: &[usize], value: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut targets = lines.iter().copied().peekable();
    for (i, raw) in text.split_inclusive('\n').enumerate() {
        if targets.next_if_eq(&(i + 1)).is_some() {
            let (_, old) = raw.split_once(':').unwrap();
            let end = raw.trim_end().len();
            out.push_str(&raw[..end - old.trim().len()]);
            out.push_str(value);
            out.push_str(&raw[end..]);
        } else {
            out.push_str(raw);
        }
    }
    out
}

fn newline(text: &str) -> &'static str {
    if text
        .split_once('\n')
        .is_some_and(|(s, _)| s.ends_with('\r'))
    {
        "\r\n"
    } else {
        "\n"
    }
}

fn insert_after(text: &str, line: usize, block: &str) -> String {
    let pos = if line == 0 {
        text.len() - text.trim_start_matches('\u{feff}').len()
    } else {
        text.split_inclusive('\n').take(line).map(str::len).sum()
    };
    let mut next = text[..pos].to_string();
    if line > 0 && !next.ends_with('\n') {
        next.push_str(newline(text));
    }
    next.push_str(block);
    next.push_str(&text[pos..]);
    next
}

pub(super) fn set_property(text: &str, header: usize, key: &str, value: &str) -> String {
    let mut lines = scan(text).enumerate();
    let (_, target) = lines.nth(header - 1).unwrap();
    let existing = lines
        .take_while(|(_, l)| l.kind == Kind::Property)
        .filter(|(_, l)| property(l.raw).is_some_and(|(k, _)| k == key))
        .last();
    if let Some((i, _)) = existing {
        replace_values(text, &[i + 1], value)
    } else {
        let pad = "  ".repeat(target.depth + 1);
        insert_after(
            text,
            header,
            &format!("{pad}{key}: {value}{}", newline(text)),
        )
    }
}

fn save_value(
    text: &str,
    name: &str,
    value: &str,
    definition: Option<usize>,
    uses: &[usize],
) -> Result<String, String> {
    let name = format!("${}", name.trim().strip_prefix('$').unwrap_or(name.trim()));
    if !source::values::valid_name(&name) {
        return Err(tr(
            "Start the name with a letter. Use A–Z, 0–9, - or _.",
            "Start navnet med en bokstav. Bruk A–Z, 0–9, - eller _.",
        )
        .into());
    }
    let values = Values::read(text);
    if values
        .get(&name)
        .is_some_and(|v| Some(v.line) != definition)
    {
        return Err(ark_desktop::tr_format!(
            "{name} already exists. Choose another name.",
            "{name} finnes allerede. Velg et annet navn."
        ));
    }
    let value = value.trim();
    if value.is_empty() || value.starts_with('$') || value.contains(['\n', '\r']) {
        return Err(tr(
            "Enter a single value, such as teal, 12 or Avenir Next.",
            "Skriv én verdi, for eksempel teal, 12 eller Avenir Next.",
        )
        .into());
    }
    if uses.is_empty() {
        let probe = source::values::Definition {
            line: 0,
            name: name.clone(),
            value: value.into(),
        };
        if !source::PROPERTIES.iter().any(|key| probe.fits(key, false))
            && !probe.fits("width", true)
        {
            return Err(
                tr("No property accepts this value. Try a color, number or installed font.", "Ingen egenskaper godtar verdien. Prøv en farge, et tall eller en installert skrift.").into(),
            );
        }
    }
    if let Some(line) = definition {
        let mut next = replace_values(text, &[line], value);
        let raw = next.split_inclusive('\n').nth(line - 1).unwrap();
        let old = raw.split_once(':').unwrap().0.trim();
        if old != name {
            let pos = next
                .split_inclusive('\n')
                .take(line - 1)
                .map(str::len)
                .sum::<usize>()
                + raw.find(old).unwrap();
            next.replace_range(pos..pos + old.len(), &name);
            next = replace_values(&next, uses, &name);
        }
        return Ok(next);
    }
    let linked = replace_values(text, uses, &name);
    let nl = newline(text);
    let declaration = format!("  {name}: {value}{nl}");
    Ok(
        if let Some(i) = scan(text).position(|l| l.kind == Kind::Defaults) {
            insert_after(&linked, i + 1, &declaration)
        } else {
            insert_after(&linked, 0, &format!("Defaults{nl}{declaration}{nl}"))
        },
    )
}

type Fields = Vec<(String, String)>;

fn style_fields(text: &str, line: usize) -> Fields {
    scan(text)
        .skip(line)
        .take_while(|l| l.kind == Kind::Property)
        .filter_map(|l| property(l.raw))
        .filter(|(key, _)| source::style_key(key))
        .map(|(key, value)| (key, value.into()))
        .collect()
}

fn matching_keys(text: &str, target: usize, fields: &Fields) -> Vec<String> {
    style_fields(text, target)
        .into_iter()
        .map(|(key, _)| key)
        .filter(|key| fields.iter().any(|(k, _)| k == key))
        .collect()
}

pub(super) fn named_header(raw: &str, name: &str) -> String {
    let header = raw.trim_end();
    let word = header.split_whitespace().next().unwrap();
    let end = header.find(word).unwrap() + word.len();
    let separator = if name.is_empty() { "" } else { " " };
    format!("{}{separator}{name}{}", &raw[..end], &raw[header.len()..])
}

fn apply_style(text: &str, target: usize, name: &str, replace: &[String]) -> String {
    let mut next = String::new();
    for (i, line) in scan(text).enumerate() {
        if i + 1 == target {
            next.push_str(&named_header(line.raw, name));
        } else if !(line.owner == target
            && line.kind == Kind::Property
            && property(line.raw).is_some_and(|(k, _)| replace.contains(&k)))
        {
            next.push_str(line.raw);
        }
    }
    next
}

fn save_style(
    text: &str,
    name: &str,
    fields: &Fields,
    definition: Option<usize>,
    uses: &[usize],
) -> Result<String, String> {
    let name = name.trim();
    if !name.starts_with(char::is_uppercase)
        || !name.chars().all(|c| c.is_alphanumeric() || c == '-')
        || name.eq_ignore_ascii_case("at")
    {
        return Err(tr("Use a name like Note or Title-2. Start with a capital letter and omit spaces. At is reserved.", "Bruk et navn som Notat eller Tittel-2. Start med stor bokstav og unngå mellomrom. At er reservert.").into());
    }
    if fields.is_empty()
        || fields
            .iter()
            .any(|(_, v)| v.trim().is_empty() || v.contains(['\r', '\n']))
    {
        return Err(tr(
            "Give each property a value and keep at least one property.",
            "Gi hver egenskap en verdi og behold minst én egenskap.",
        )
        .into());
    }
    let nl = newline(text);
    let mut block = format!("Style {name}{nl}");
    for (key, value) in fields {
        block.push_str(&format!("  {key}: {}{nl}", value.trim()));
    }
    if let Some(line) = definition {
        let mut next = String::new();
        for (i, l) in scan(text).enumerate() {
            if i + 1 == line {
                next.push_str(&block);
            } else if uses.binary_search(&(i + 1)).is_ok() {
                next.push_str(&named_header(l.raw, name));
            } else if l.owner != line || l.kind != Kind::Property {
                next.push_str(l.raw);
            }
        }
        if text.starts_with('\u{feff}') && line == 1 {
            next.insert(0, '\u{feff}');
        }
        if !text.ends_with('\n') && next.ends_with(nl) {
            next.truncate(next.len() - nl.len());
        }
        Ok(next)
    } else {
        let start = scan(text)
            .take_while(|l| {
                matches!(l.kind, Kind::Defaults | Kind::Style | Kind::Property)
                    || l.content.trim().is_empty()
            })
            .count();
        block.push_str(nl);
        Ok(insert_after(text, start, &block))
    }
}

#[cfg(test)]
mod tests {
    use super::panel::Command;
    use super::*;
    use crate::editor::history_tests::drive;

    #[test]
    fn link_matches_properties_only_and_preserves_bom_crlf_and_undo() {
        let text = "\u{feff}Box\r\n  fill:   teal  \r\n  pad: 12\r\n\r\nTeal  \r\n~~~\r\nBox\r\n  ink: teal\r\n~~~\r\nBox\r\n  ink: teal\r\n  font: 12\r\n\r\nSecond";
        let ctx = Context::default();
        let mut e = Editor::new(&ctx, None, None);
        e.replace(
            &ctx,
            Document {
                text: text.into(),
                saved: text.into(),
                ..Default::default()
            },
        );
        let initial = e.paper.preview(500);
        let catalog = Catalog::read(text);
        assert_eq!(catalog.repeats.len(), 1);
        let ((role, value), lines) = catalog.repeats.into_iter().next().unwrap();
        assert_eq!(lines, [2, 11]);
        let next = save_value(text, &role, &value, None, &lines).unwrap();
        let page = e.layout(&next);
        e.transaction(&ctx, next, page, None);
        let linked = e.doc.text.clone();
        assert!(linked.starts_with(
            "\u{feff}Defaults\r\n  $color: teal\r\n\r\nBox\r\n  fill:   $color  \r\n"
        ));
        assert!(linked.contains("~~~\r\nBox\r\n  ink: teal\r\n~~~"));
        assert!(linked.ends_with("  ink: $color\r\n  font: 12\r\n\r\nSecond"));
        assert_eq!(e.paper.preview(500).pixels(), initial.pixels());
        e.edit_value(&ctx, Command::Color(2, "blue")).unwrap();
        assert_eq!(e.paper.blocks[0].frame.fill, swatch("blue"));
        assert_eq!(e.paper.blocks[1].frame.ink, swatch("blue"));
        drive(&ctx, &mut e, Action::Undo);
        assert_eq!(e.doc.text, linked);
        drive(&ctx, &mut e, Action::Undo);
        assert_eq!(e.doc.text, text);
        drive(&ctx, &mut e, Action::Redo);
        assert_eq!(e.doc.text, linked);
    }

    #[test]
    fn add_avoids_name_collisions_and_selection_skips_the_key() {
        let text = "Defaults\n  $Value: mint\n  $teal: teal\n\n$Value";
        assert!(save_value(text, "value", "teal", None, &[]).is_err());
        let edited = save_value(text, "value-2", "teal", None, &[]).unwrap();
        assert_eq!(
            edited,
            text.replace("Defaults", "Defaults\n  $value-2: teal")
        );

        let selection = jump_range(text, 3, true);
        assert_eq!(selection.secondary.index.0, text.find("teal\n").unwrap());
        assert_eq!(selection.primary.index.0 - selection.secondary.index.0, 4);
    }

    #[test]
    fn rename_updates_only_references_and_preserves_layout_and_literal_text() {
        let src = "\u{feff}Defaults\r\n  $Tone :   navy  \r\n  $other: blue\r\nStyle Note\r\n  ink: $tone\r\nBox Note\r\n  border: $TONE  \r\n\r\n$Tone  \r\n~~~\r\n  ink: $tone\r\n~~~";
        let catalog = Catalog::read(src);
        let uses = catalog.uses("$Tone");
        assert_eq!(uses, [5, 7]);
        for name in ["Other", "2nd", ""] {
            assert!(save_value(src, name, "navy", Some(2), uses).is_err());
        }
        let next = save_value(src, "$brand", "navy", Some(2), uses).unwrap();
        assert_eq!(
            next,
            src.replacen("$Tone", "$brand", 1)
                .replacen("$tone", "$brand", 1)
                .replace("$TONE", "$brand")
        );
        let before = Paper::layout(src);
        let page = Paper::layout_at(&next, None, Some(&before));
        assert!(page.issues.is_empty());
        assert_eq!(page.preview(500).pixels(), before.preview(500).pixels());
        assert_eq!(
            page.preview(500).pixels(),
            Paper::layout(&next).preview(500).pixels()
        );
    }

    #[test]
    fn style_choices_and_overrides_keep_local_geometry_and_markdown() {
        for &key in source::PROPERTIES {
            if source::style_key(key) {
                assert!(!completion::Menu::style_choices(key).is_empty(), "{key}");
            }
        }
        let text = "\u{feff}Style Note\r\n  fill: mint\r\nRow\r\n  Box  \r\n    fill: blue\r\n    width: 40%\r\n\r\n    Title  \r\nEnd Row";
        let kept = apply_style(text, 4, "Note", &[]);
        assert_eq!(kept, text.replace("  Box  ", "  Box Note  "));
        assert_eq!(Paper::layout(&kept).blocks[0].frame.fill, swatch("blue"));
        let fields = style_fields(text, 1);
        let replaced = apply_style(text, 4, "Note", &matching_keys(text, 4, &fields));
        assert_eq!(replaced, kept.replace("    fill: blue\r\n", ""));
        assert_eq!(
            Paper::layout(&replaced).blocks[0].frame.fill,
            swatch("mint")
        );
        let renamed = save_style(&replaced, "New-Note", &fields, Some(1), &[4]).unwrap();
        assert_eq!(renamed, replaced.replace("Note", "New-Note"));
    }
}
