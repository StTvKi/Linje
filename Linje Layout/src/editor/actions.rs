//! Box commands splice the affected lines only. No editable shadow document.
use super::*;
use source::{Kind::*, structure::scan};

#[derive(Clone, Copy)]
pub(super) enum Edit {
    Typography,
    Beside,
    Overlay,
    LineLayer,
    Below,
    Duplicate,
    Move(isize),
    Delete,
    Resize(f64),
    Set(&'static str, &'static str),
}

pub(super) const OPACITIES: &[&str] = &[
    "100%", "90%", "80%", "70%", "60%", "50%", "40%", "30%", "20%", "10%", "0%",
];
pub(super) const OFFSETS: &[&str] = &["0, 0", "-4, 4", "4, 4", "-4, -4", "4, -4", "0, 5", "0, -5"];
pub(super) const NEW_LAYER: &str = "  Box\n    width: 35%\n    anchor: bottom right\n    fill: gold\n    opacity: 80%\n    pad: 3\n\n    New layer";
pub(super) const ROTATIONS: &[&str] = &["0", "15", "-15", "45", "-45", "90", "-90", "180"];
pub(super) const SIDES: &[&str] = &["left", "top", "right", "bottom"];
pub(super) const EDGE_WIDTHS: &[&str] = &[
    "auto", "0.1", "0.25", "0.5", "0.75", "1", "1.5", "2", "3", "4", "5",
];
pub(super) const DIRECTIONS: &[&str] = &["horizontal", "vertical"];
pub(super) const PADDING: &[&str] = &["auto", "0", "2", "4", "5", "6", "8", "10", "12"];

pub(super) const STROKES: &[&str] = &["solid", "dashed", "dotted"];
pub(super) const THICKNESSES: &[&str] = &["0.1", "0.25", "0.5", "0.75", "1", "1.5", "2", "3", "5"];

/// Translate menu choices only. Commands always write the original token.
pub(super) fn choice(value: &str) -> &str {
    if !ark_desktop::locale::bokmal() {
        return value;
    }
    match value {
        "contain" => "Tilpass",
        "cover" => "Fyll",
        "horizontal" => "Vannrett",
        "vertical" => "Loddrett",
        "solid" => "Heltrukket",
        "dashed" => "Stiplet",
        "dotted" => "Prikket",
        "upright" => "Oppreist",
        "rectangle" => "Rektangel",
        "circle" => "Sirkel",
        "ellipse" => "Ellipse",
        "triangle" => "Trekant",
        "diamond" => "Rombe",
        "arrow" => "Pil",
        "star" => "Stjerne",
        "none" => "Ingen",
        "auto" => "Automatisk",
        "top" => "Øverst",
        "middle" => "Midtstilt",
        "bottom" => "Nederst",
        "left" => "Venstre",
        "center" => "Midtstilt",
        "right" => "Høyre",
        "top left" => "Øverst til venstre",
        "top center" => "Øverst i midten",
        "top right" => "Øverst til høyre",
        "middle left" => "Midt på til venstre",
        "middle right" => "Midt på til høyre",
        "bottom left" => "Nederst til venstre",
        "bottom center" => "Nederst i midten",
        "bottom right" => "Nederst til høyre",
        "navy" => "Marineblå",
        "black" => "Svart",
        "white" => "Hvit",
        "charcoal" => "Koksgrå",
        "slate" => "Skifergrå",
        "mist" => "Tåkeblå",
        "blue" => "Blå",
        "teal" => "Blågrønn",
        "mint" => "Mintgrønn",
        "sand" => "Sand",
        "gold" => "Gull",
        "coral" => "Korall",
        "single" => "Én side",
        "flow" => "Flyt",
        "portrait" => "Stående",
        "landscape" => "Liggende",
        _ => value,
    }
}

pub(super) fn palette(ui: &mut Ui) -> Option<&'static str> {
    for &(name, [r, g, b]) in source::COLORS {
        if ui
            .button(
                RichText::new(format!("  {}  ", choice(name)))
                    .background_color(Color32::from_rgb(r, g, b))
                    .color(if r as u16 + g as u16 + b as u16 > 400 {
                        Color32::BLACK
                    } else {
                        Color32::WHITE
                    }),
            )
            .clicked()
        {
            return Some(name);
        }
    }
    None
}

pub(super) fn menu(ui: &mut Ui, group: Option<source::Kind>, divider: bool) -> Option<Edit> {
    let cell = group == Some(Row);
    let layer = group == Some(Layers);
    use Edit::*;
    let mut chosen = None;
    for (label, action) in [
        (tr("Typography…", "Typografi…"), Typography),
        (tr("Add beside", "Legg til ved siden av"), Beside),
        (tr("Add layer", "Legg til lag"), Overlay),
        (tr("Add below", "Legg til nedenfor"), Below),
        (tr("Duplicate", "Dupliser"), Duplicate),
        (
            if layer {
                tr("Send backward", "Flytt bakover")
            } else if cell {
                tr("Move left", "Flytt til venstre")
            } else {
                tr("Move up", "Flytt opp")
            },
            Move(-1),
        ),
        (
            if layer {
                tr("Bring forward", "Flytt fremover")
            } else if cell {
                tr("Move right", "Flytt til høyre")
            } else {
                tr("Move down", "Flytt ned")
            },
            Move(1),
        ),
    ] {
        if divider && matches!(action, Typography | Beside | Below)
            || layer && matches!(action, Beside)
            || cell && matches!(action, Overlay)
        {
            continue;
        }
        if ui.button(label).clicked() {
            chosen = Some(action)
        }
    }
    if cell {
        for (label, scale) in [
            (tr("Make wider", "Gjør bredere"), 1.5),
            (tr("Make narrower", "Gjør smalere"), 1. / 1.5),
        ] {
            if ui.button(label).clicked() {
                chosen = Some(Resize(scale))
            }
        }
    }
    ui.separator();
    for (label, key, choices) in [
        (
            tr("Layer width", "Lagbredde"),
            "width",
            &[
                "auto", "20%", "25%", "30%", "35%", "40%", "50%", "60%", "75%",
            ][..],
        ),
        (tr("Opacity", "Dekkevne"), "opacity", OPACITIES),
        (tr("Anchor", "Forankring"), "anchor", source::ANCHORS),
        (tr("Offset (mm)", "Forskyvning (mm)"), "offset", OFFSETS),
    ] {
        if key == "opacity" || layer {
            ui.menu_button(label, |ui| {
                for &value in choices {
                    if ui.button(choice(value)).clicked() {
                        chosen = Some(Set(key, value));
                    }
                }
            });
        }
    }
    let properties: &[(&str, &str)] = if divider {
        &[
            (tr("Color", "Farge"), "fill"),
            (tr("Thickness (mm)", "Tykkelse (mm)"), "height"),
            (tr("Line style", "Linjestil"), "line style"),
        ]
    } else {
        &[
            (tr("Shape", "Form"), "shape"),
            (tr("Rotation", "Rotasjon"), "rotation"),
            (tr("Text rotation", "Tekstrotasjon"), "text rotation"),
            (tr("Text direction", "Tekstretning"), "text direction"),
            (tr("Fill", "Fyll"), "fill"),
            (tr("Border", "Ramme"), "border"),
            (tr("Accent color", "Aksentfarge"), "accent"),
            (tr("Align", "Justering"), "align"),
            (tr("Padding", "Innvendig marg"), "pad"),
        ]
    };
    for &(label, key) in properties {
        ui.menu_button(label, |ui| {
            let values: &[&str] = match key {
                "shape" => {
                    for &(name, _) in source::SHAPES {
                        if ui.button(choice(name)).clicked() {
                            chosen = Some(Set(key, name));
                        }
                    }
                    return;
                }
                "height" => THICKNESSES,
                "line style" => STROKES,
                "rotation" => ROTATIONS,
                "text rotation" => {
                    if ui.button(choice("upright")).clicked() {
                        chosen = Some(Set(key, "upright"));
                    }
                    ROTATIONS
                }
                "text direction" => DIRECTIONS,
                "align" => &["left", "center", "right"],
                "pad" => PADDING,
                _ => {
                    if let Some(name) = palette(ui) {
                        chosen = Some(Set(key, name));
                    }
                    if divider { &[] } else { &["none"] }
                }
            };
            for &value in values {
                if ui.button(choice(value)).clicked() {
                    chosen = Some(Set(key, value))
                }
            }
        });
    }
    ui.separator();
    if ui
        .button(if divider {
            tr("Delete line", "Slett linje")
        } else {
            tr("Delete box", "Slett boks")
        })
        .clicked()
    {
        chosen = Some(Delete)
    }
    if chosen.is_some() {
        ui.close();
    }
    chosen
}

impl Editor {
    pub(super) fn layout_edit(&mut self, ctx: &Context, line: usize, edit: Edit) -> io::Result<()> {
        if matches!(edit, Edit::Typography) {
            self.open_type(line);
            return Ok(());
        }
        let (next, target) = rewrite(&self.doc.text, line, edit).map_err(io::Error::other)?;
        let page = self.layout(&next);
        if let Some(issue) = page.issues.first()
            && self.paper.issues.is_empty()
        {
            return Err(io::Error::other(ark_desktop::tr_format!(
                "Layout unchanged. {issue}",
                "Oppsettet er uendret. {issue}"
            )));
        }
        self.transaction(ctx, next, page, Some(target));
        if matches!(edit, Edit::Beside | Edit::Overlay | Edit::Below) {
            self.select_inserted = Some(target);
        }
        Ok(())
    }
}

fn set_property(
    lines: &mut Vec<String>,
    header: usize,
    depth: usize,
    existing: Option<usize>,
    key: &str,
    value: &str,
) {
    if let Some(j) = existing {
        let prefix = lines[j].split_once(':').unwrap().0;
        lines[j] = format!("{prefix}: {value}");
    } else {
        let pad = "  ".repeat(depth + 1);
        lines.insert(header + 1, format!("{pad}{key}: {value}"));
    }
}

fn rewrite(text: &str, line: usize, edit: Edit) -> Result<(String, usize), String> {
    use Edit::*;
    let body = text.trim_start_matches('\u{feff}');
    let info: Vec<_> = scan(body).collect();
    let i = line.saturating_sub(1);
    if line == 0
        || info
            .get(i)
            .is_none_or(|l| !matches!(l.kind, Box | Row | Layers | Defaults))
    {
        return Err(tr(
            "Select an explicit Box first.",
            "Velg en boks med egen Box-linje først.",
        )
        .into());
    }
    let group = info[i].group.map(|v| v - 1);
    if !matches!(edit, Set(..)) && !source::parse(body).1.is_empty() {
        return Err(tr(
            "Finish the layout instructions before rearranging boxes.",
            "Fullfør oppsettet før du flytter på bokser.",
        )
        .into());
    }
    let mut lines: Vec<_> = body.split('\n').map(str::to_owned).collect();
    let end = |start: usize| {
        let mut j = start + 1;
        while j < info.len() && info[j].owner == start + 1 {
            j += 1
        }
        while j > start + 1 && info[j - 1].raw.trim().is_empty() {
            j -= 1
        }
        j
    };
    let stop = end(i);
    let property = |header: usize, key: &str| {
        (header + 1..info.len())
            .take_while(|&j| info[j].kind == Property)
            .filter(|&j| {
                info[j]
                    .raw
                    .split_once(':')
                    .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case(key))
            })
            .last()
    };
    if info[i].kind != Box {
        let mut next = lines;
        let target = match edit {
            Set(key, value) => {
                set_property(&mut next, i, info[i].depth, property(i, key), key, value);
                line
            }
            LineLayer if info[i].kind == Layers => {
                let close = (i + 1..info.len())
                    .find(|&j| info[j].kind == EndLayers)
                    .ok_or(tr(
                        "Close this group first.",
                        "Avslutt denne gruppen først.",
                    ))?;
                next.insert(
                    close,
                    "\n  Box\n    anchor: center\n    line style: solid\n    fill: teal\n\n".into(),
                );
                close + 2
            }
            Duplicate if matches!(info[i].kind, Row | Layers) => {
                if ["at", "y"].iter().any(|k| property(i, k).is_some()) {
                    return Err(tr(
                        "Remove the fixed vertical position before duplicating the group.",
                        "Fjern den faste loddrette posisjonen før du dupliserer gruppen.",
                    )
                    .into());
                }
                let close = (i + 1..info.len())
                    .find(|&j| matches!(info[j].kind, Row | EndRow | Layers | EndLayers))
                    .filter(|&j| matches!(info[j].kind, EndRow | EndLayers))
                    .ok_or(tr(
                        "Close this group first.",
                        "Avslutt denne gruppen først.",
                    ))?;
                let copy = next[i..=close].join("\n");
                next.insert(close + 1, format!("\n{copy}"));
                close + 3
            }
            _ => {
                return Err(tr(
                    "Choose a matching layout header.",
                    "Velg en passende oppsettslinje.",
                )
                .into());
            }
        };
        return Ok((
            format!("{}{}", &text[..text.len() - body.len()], next.join("\n")),
            target,
        ));
    }
    let has_position = |at| ["at", "x", "y"].iter().any(|k| property(at, k).is_some());
    let mut focus = i;
    let siblings: Vec<_> = info
        .iter()
        .enumerate()
        .filter(|(_, l)| l.kind == Box && l.group == info[i].group)
        .map(|(i, _)| i)
        .collect();
    let index = siblings.iter().position(|&j| j == i).unwrap();
    let group_range = || -> Result<std::ops::Range<usize>, String> {
        let Some(r) = group else { return Ok(i..stop) };
        let j = (r + 1..info.len())
            .find(|&j| matches!(info[j].kind, EndRow | EndLayers))
            .ok_or(tr("Close the group first.", "Avslutt gruppen først."))?;
        Ok(r..j + 1)
    };
    let mut widths = group.and_then(|r| property(r, "widths")).map(|idx| {
        let values = lines[idx]
            .split_once(':')
            .unwrap()
            .1
            .split(',')
            .map(|s| s.trim().to_owned())
            .collect::<Vec<_>>();
        (idx, values)
    });
    if widths
        .as_ref()
        .is_some_and(|(_, v)| v.len() != siblings.len())
    {
        return Err(tr(
            "Match the width list to the boxes first.",
            "Tilpass breddelisten til boksene først.",
        )
        .into());
    }
    let mut update_list = false;
    let mut set = None;
    match edit {
        Typography | LineLayer => unreachable!(),
        Set("width", value) if property(i, "size").is_some() => {
            // Size pairs use physical units. Keep the original height when
            // switching a layer to a percentage of its group.
            let j = property(i, "size").unwrap();
            let (_, pair) = lines[j].split_once(':').unwrap();
            let (_, height) = source::measurements(pair)?;
            let height = if height.trim().is_empty() {
                "auto"
            } else {
                height.trim()
            };
            lines[j] = format!("    width: {value}\n    height: {height}");
        }
        Set("height", value) if property(i, "size") > property(i, "height") => {
            let j = property(i, "size").unwrap();
            let (_, pair) = lines[j].split_once(':').unwrap();
            let (width, _) = source::measurements(pair)?;
            set = Some(("size", format!("{}, {value}", width.trim())));
        }
        Set(key, value) => set = Some((key, value.to_owned())),
        Resize(scale) => {
            if group.is_none() || siblings.len() < 2 {
                return Err(tr("Add a neighbor first.", "Legg til en naboboks først.").into());
            }
            if property(i, "size").is_some() || property(i, "width").is_some() {
                return Err(tr(
                    "This box has an explicit width. Use weight instead to resize it by shares.",
                    "Denne boksen har fast bredde. Bruk weight for å angi relativ bredde.",
                )
                .into());
            }
            let value = property(i, "weight")
                .map(|j| lines[j].split_once(':').unwrap().1.trim())
                .or_else(|| widths.as_ref().map(|(_, v)| v[index].as_str()))
                .unwrap_or("auto");
            let weight = if value.eq_ignore_ascii_case("auto") {
                1.
            } else {
                value.replace(',', ".").parse::<f64>().map_err(|_| {
                    tr(
                        "This width is fixed. Choose auto or a weight in the width list first.",
                        "Bredden er fast. Velg auto eller en vekt i breddelisten først.",
                    )
                })?
            };
            let weight = (weight * scale * 1000.).round() / 1000.;
            if !(0.001..=1000.).contains(&weight) {
                return Err(tr(
                    "Choose a weight between 0.001 and 1000.",
                    "Velg en vekt mellom 0.001 og 1000.",
                )
                .into());
            }
            set = Some(("weight", weight.to_string()));
        }
        Below => {
            let at = group_range()?.end;
            lines.insert(
                at,
                "\nBox\n\n## New box\nChange this text.\n\nEnd Box".into(),
            );
            focus = at + 1;
        }
        Overlay if group.is_some() => {
            let at = group_range()?.end - 1;
            lines.insert(at, format!("\n{NEW_LAYER}\n"));
            focus = at + 1;
        }
        Beside if group.is_some() => {
            lines.insert(stop, "\n  Box\n\n    New box".into());
            focus = stop + 1;
            if let Some((_, v)) = &mut widths {
                v.insert(index + 1, "auto".into());
                update_list = true;
            }
        }
        Overlay | Beside => {
            let overlay = matches!(edit, Overlay);
            if has_position(i)
                || ["space", "margin"].iter().any(|k| property(i, k).is_some())
                || !overlay && ["size", "width"].iter().any(|k| property(i, k).is_some())
            {
                return Err(tr(
                    "Use automatic placement and a compatible width before grouping this box.",
                    "Bruk automatisk plassering og en passende bredde før du grupperer boksen.",
                )
                .into());
            }
            // Apply the group's structural prefix before scanning. A literal
            // two-space Box or End Layers in the original story stays prose.
            let member = (i..stop)
                .map(|j| match info[j].kind {
                    Box | EndBox => format!("  {}", lines[j].trim_start()),
                    Property => format!("    {}", lines[j].trim_start()),
                    _ if lines[j].is_empty() => String::new(),
                    _ => format!("    {}", lines[j]),
                })
                .collect::<Vec<_>>()
                .join("\n");
            let group = if overlay {
                format!("Layers\n{member}\n\n{NEW_LAYER}\n\nEnd Layers")
            } else {
                format!("Row\n{member}\n\nBox\n\nNew box\n\nEnd Row")
            };
            let wrapped = source::structure::format_document(&group);
            if scan(&wrapped).filter(|l| l.kind == Box).count() != 2 {
                return Err(tr(
                    "Close the Markdown fence before adding a neighbor.",
                    "Avslutt kodeblokken før du legger til en naboboks.",
                )
                .into());
            }
            focus = i + scan(&wrapped)
                .enumerate()
                .filter(|(_, l)| l.kind == Box)
                .last()
                .unwrap()
                .0;
            lines.splice(i..stop, [wrapped]);
        }
        Duplicate => {
            if has_position(i) {
                return Err(tr(
                    "Remove the fixed position before duplicating this box.",
                    "Fjern den faste posisjonen før du dupliserer boksen.",
                )
                .into());
            }
            let copy = lines[i..stop].join("\n");
            lines.insert(stop, format!("\n{copy}"));
            focus = stop + 1;
            if let Some((_, v)) = &mut widths {
                v.insert(index + 1, v[index].clone());
                update_list = true;
            }
        }
        Move(direction) => {
            let j = index
                .checked_add_signed(direction)
                .and_then(|j| siblings.get(j))
                .copied()
                .ok_or(tr(
                    "There is no box in that direction.",
                    "Det finnes ingen boks i den retningen.",
                ))?;
            let (a, b) = (i.min(j), i.max(j));
            let (ae, be) = (end(a), end(b));
            if has_position(i)
                || has_position(j)
                || lines[ae..b].iter().any(|s| !s.trim().is_empty())
            {
                return Err(tr(
                    "Only adjacent, automatically positioned boxes can swap places.",
                    "Bare nabobokser med automatisk plassering kan bytte plass.",
                )
                .into());
            }
            // An implicit final marker must not capture the next plain story.
            if group.is_none() && info[ae - 1].kind != EndBox && info[be - 1].kind == EndBox {
                lines[ae - 1].push_str("\nEnd Box");
            }
            let mut pair = lines[a..be].to_vec();
            pair.rotate_left(b - a);
            pair[be - b..].rotate_right(b - ae);
            lines.splice(a..be, pair);
            focus = if i == a { a + be - b + b - ae } else { a };
            if let Some((_, v)) = &mut widths {
                v.swap(index, index.checked_add_signed(direction).unwrap());
                update_list = true;
            }
        }
        Delete => {
            let whole_group = group.is_some() && siblings.len() == 1;
            let range = if whole_group { group_range()? } else { i..stop };
            focus = range.start;
            // A removed group or box can be the only separator between an
            // implicit box and the plain story that follows the group.
            if (whole_group || group.is_none())
                && info[range.end..]
                    .iter()
                    .find(|e| !e.raw.trim().is_empty())
                    .is_some_and(|e| matches!(e.kind, Markdown | Fenced))
                && let Some(previous) = info[..range.start]
                    .iter()
                    .rposition(|e| !e.raw.trim().is_empty())
            {
                let owner = info[previous].owner;
                if owner > 0
                    && info[previous].kind != EndBox
                    && matches!(info[owner - 1].kind, Box | Legacy)
                {
                    lines[previous].push_str("\nEnd Box");
                }
            }
            lines.drain(range);
            if !whole_group && let Some((_, v)) = &mut widths {
                v.remove(index);
                update_list = true;
            }
        }
    }
    if let Some((key, value)) = set {
        set_property(&mut lines, i, info[i].depth, property(i, key), key, &value);
    }
    if update_list && let Some((j, v)) = widths {
        let prefix = lines[j].split_once(':').unwrap().0;
        lines[j] = format!("{prefix}: {}", v.join(", "));
    }
    let next = format!("{}{}", &text[..text.len() - body.len()], lines.join("\n"));
    let target = (focus + 1).min(next.lines().count().max(1));
    Ok((next, target))
}

#[cfg(test)]
mod tests {
    use super::{Edit::*, *};
    #[test]
    fn changing_layer_width_keeps_the_height_and_surrounding_source() {
        let src = "Layers\n  Box\n    size: 45, 19,5\n\n    Front\nEnd Layers";
        let (edited, _) = rewrite(src, 2, Set("width", "25%")).unwrap();
        assert_eq!(
            edited,
            src.replace("size: 45, 19,5", "width: 25%\n    height: 19,5")
        );
        let page = Paper::layout(&edited);
        assert!(page.issues.is_empty());
        assert_eq!(page.blocks[0].frame.rect.h, 19.5 * source::MM);
    }

    #[test]
    fn layer_edits_preserve_markdown_and_group_boundaries() {
        let source = "Before\nBox\n  fill: teal\n\nA  \nB\n  Box\n  End Layers\n~~~\nEnd Layers\n~~~\nEnd Box\nAfter";
        let (group, front) = rewrite(source, 2, Overlay).unwrap();
        assert!(group.starts_with("Before\nLayers\n  Box\n"));
        assert!(group.ends_with("End Layers\nAfter"));
        let p = Paper::layout(&group);
        assert!(p.issues.is_empty(), "{group} {:?}", p.issues);
        assert_eq!(
            p.blocks[1].frame.text.trim(),
            Paper::layout(source).blocks[1].frame.text.trim()
        );
        let (moved, back) = rewrite(&group, front, Move(-1)).unwrap();
        assert_eq!(back, 3);
        assert_eq!(rewrite(&moved, back, Move(1)).unwrap().0, group);
        let (below, _) = rewrite(&group, front, Below).unwrap();
        assert!(below.contains("End Layers\n\nBox"));
        let (one, _) = rewrite(&group, front, Delete).unwrap();
        assert_eq!(rewrite(&one, 3, Delete).unwrap().0, "Before\nAfter");
    }

    #[test]
    fn box_edits_are_local_and_widths_follow_their_member() {
        let text = "Before ø\nRow\n  widths: 2, 1\nBox\nA\nBox\nB\nEnd Row\nAfter  ";
        let (s, l) = rewrite(text, 4, Move(1)).unwrap();
        assert_eq!(
            s,
            "Before ø\nRow\n  widths: 1, 2\nBox\nB\nBox\nA\nEnd Row\nAfter  "
        );
        assert_eq!(l, 6);
        let (s, l) = rewrite(&s, l, Duplicate).unwrap();
        assert!(s.contains("widths: 1, 2, 2"));
        let (s, l) = rewrite(&s, l, Resize(1.5)).unwrap();
        assert!(s.contains("weight: 3"));
        let (s, l) = rewrite(&s, l, Set("border", "navy")).unwrap();
        let (s, l) = rewrite(&s, l, Set("border", "teal")).unwrap();
        assert_eq!(s.matches("border:").count(), 1);
        assert!(s.contains("border: teal"));
        let (s, _) = rewrite(&s, l, Delete).unwrap();
        assert!(s.starts_with("Before ø\nRow\n  widths: 1, 2\n"));
        assert!(s.ends_with("End Row\nAfter  "));
        assert!(Paper::layout(&s).issues.is_empty());
    }
    #[test]
    fn wrapping_a_box_and_inserting_below_preserves_markdown() {
        let (s, l) = rewrite("Box\n\n~~~\nEnd Box\n~~~\nEnd Box\nOutside", 1, Beside).unwrap();
        assert_eq!(Paper::layout(&s).blocks.len(), 3);
        let (s, _) = rewrite(&s, l, Below).unwrap();
        assert!(s.contains("End Row\n\nBox"));
        assert!(s.ends_with("End Box\nOutside"));
        assert_eq!(Paper::layout(&s).blocks.len(), 4);
        assert!(rewrite("Box\n  at: 20, 12\nA", 1, Beside).is_err());
        assert!(rewrite("Row\nBox\nA", 2, Delete).is_err());
    }
    #[test]
    fn deleting_a_single_member_row_retains_the_boundary() {
        let (s, _) = rewrite("Box\nA\nRow\nBox\nB\nEnd Row\nOutside", 4, Delete).unwrap();
        assert_eq!(s, "Box\nA\nEnd Box\nOutside");
    }
    #[test]
    fn moving_and_deleting_never_swallow_outside_prose() {
        for action in [Move(-1), Delete] {
            let (s, _) = rewrite("Box\nA\nBox\nB\nEnd Box\nOutside", 3, action).unwrap();
            assert_eq!(
                Paper::layout(&s).blocks.last().unwrap().frame.text,
                "Outside\n"
            );
        }
    }
}
