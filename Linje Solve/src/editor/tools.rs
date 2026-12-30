use crate::locale::pick as tr;
use crate::writing::cursors;
use ark_desktop::sidebar::{self, Icon, Mark};
use eframe::egui::{self, text::CCursorRange};

#[derive(Clone, Copy)]
pub enum Tool {
    Convert,
    Columns,
    Text,
    Name,
    Sum,
    Total,
    Footnote,
    Insert(&'static str),
    Function(&'static str),
    Chart(&'static str),
    Reference,
}
pub fn rail(
    root: &mut eframe::egui::Ui,
    active: super::visual::Active,
    navigator: bool,
) -> Option<Tool> {
    let mut choice = None;
    sidebar::resizable_rail(root, "tools", if navigator { 375. } else { 275. }, |ui| {
        let calculations = [
            (
                Tool::Name,
                Icon::Name,
                tr("Name", "Navn"),
                tr(
                    "Name this value or select its current name",
                    "Gi verdien et navn eller merk navnet den har",
                ),
            ),
            (
                Tool::Sum,
                Icon::Sum,
                "Sum",
                tr(
                    "Insert sum() to add the values above",
                    "Sett inn sum() for å summere verdiene over",
                ),
            ),
            (
                Tool::Total,
                Icon::Total,
                tr("Emphasis", "Utheving"),
                tr(
                    "Toggle emphasis on this result",
                    "Slå utheving av resultatet av eller på",
                ),
            ),
            (
                Tool::Function(""),
                Icon::Function,
                tr("Functions", "Funksjoner"),
                tr(
                    "Choose a function and its values",
                    "Velg funksjon og verdier",
                ),
            ),
        ];
        let formatting = [
            (
                Tool::Convert,
                Icon::Convert,
                tr("Convert", "Regn om"),
                tr(
                    "Choose units and insert a conversion",
                    "Velg enheter og sett inn en omregning",
                ),
            ),
            (
                Tool::Text,
                Icon::Type,
                tr("Plain text", "Ren tekst"),
                tr(
                    "Toggle plain text for the current or selected lines",
                    "Slå ren tekst av eller på for gjeldende eller merkede linjer",
                ),
            ),
            (
                Tool::Columns,
                Icon::ColumnNames,
                tr("Column names", "Kolonnenavn"),
                tr(
                    "Edit the column names for this table or notebook",
                    "Rediger kolonnenavnene for tabellen eller notatboken",
                ),
            ),
            (
                Tool::Footnote,
                Icon::Footnote,
                tr("Footnote", "Fotnote"),
                tr("Insert a footnote", "Sett inn en fotnote"),
            ),
            (
                Tool::Chart("chart"),
                Icon::Diagram,
                tr("Charts", "Diagrammer"),
                tr(
                    "Choose results for a chart",
                    "Velg resultater for diagrammet",
                ),
            ),
        ];
        let menus = [
            (
                Icon::Power,
                tr("Symbols", "Symboler"),
                tr(
                    "Insert a power, symbol, constant or previous result",
                    "Sett inn en potens, et symbol, en konstant eller forrige resultat",
                ),
                &["^", "²", "³", "√", "π", "e", "ans", "×", "÷", "−", "%"][..],
            ),
            (
                Icon::Unit,
                tr("Units", "Enheter"),
                tr("Insert a unit", "Sett inn en enhet"),
                crate::editor::units::UNITS,
            ),
            (
                Icon::Currency,
                tr("Currencies", "Valutaer"),
                tr("Insert a currency code", "Sett inn en valutakode"),
                crate::editor::units::CODES,
            ),
        ];
        let size = sidebar::rail_buttons(ui, calculations.len() + menus.len() + formatting.len());
        let button = || egui::Button::new("").frame(false).min_size(size);
        let direct = |ui: &mut egui::Ui,
                      tools: &[(Tool, Icon, &str, &str)],
                      choice: &mut Option<Tool>| {
            for &(tool, icon, caption, help) in tools {
                let enabled = !matches!(tool, Tool::Total) || active.result;
                let response = ui.add_enabled(enabled, button());
                response
                    .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, help));
                let editing = match tool {
                    Tool::Function(_) => active.function,
                    Tool::Convert => active.convert,
                    Tool::Footnote => active.note,
                    Tool::Chart(_) => active.chart,
                    _ => false,
                };
                let mark = if editing {
                    Mark::Edit
                } else if matches!(
                    tool,
                    Tool::Footnote | Tool::Function(_) | Tool::Convert | Tool::Chart(_)
                ) {
                    Mark::Add
                } else {
                    Mark::None
                };
                sidebar::paint_button(ui, &response, icon, mark, caption);
                if response.on_hover_text(help).clicked() {
                    *choice = Some(tool);
                }
            }
        };
        direct(ui, &calculations, &mut choice);
        sidebar::group(ui);
        for (icon, caption, help, entries) in menus {
            let response = ark_desktop::toolbar::menu_button(ui, button(), |ui| {
                egui::ScrollArea::vertical()
                    .max_height(ui.ctx().content_rect().height() * 0.62)
                    .show(ui, |ui| {
                        for &entry in entries {
                            if crate::editor::units::CODES.contains(&entry) {
                                if ui
                                    .button(format!(
                                        "{}   {entry}",
                                        crate::editor::units::currency_name(entry)
                                    ))
                                    .clicked()
                                {
                                    choice = Some(Tool::Insert(entry));
                                    ui.close();
                                }
                                continue;
                            }
                            let caption = match entry {
                                "^" => tr("Power   xⁿ", "Potens   xⁿ"),
                                "²" => tr("Square   x²", "Kvadrat   x²"),
                                "³" => tr("Cube   x³", "Kubikk   x³"),
                                "√" => tr("Square root   √", "Kvadratrot   √"),
                                "e" => tr("Euler’s number   e", "Eulers tall   e"),
                                "ans" => tr("Previous result   ans", "Forrige resultat   ans"),
                                "π" => tr("Pi   π", "Pi   π"),
                                "×" => tr("Multiply   ×", "Gange   ×"),
                                "÷" => tr("Divide   ÷", "Dele   ÷"),
                                "−" => "Minus   −",
                                "%" => tr("Percent   %", "Prosent   %"),
                                "m" => tr("Metres   m", "Meter   m"),
                                "m²" => tr("Square metres   m²", "Kvadratmeter   m²"),
                                "m³" => tr("Cubic metres   m³", "Kubikkmeter   m³"),
                                _ => entry,
                            };
                            let response = ui.button(caption);
                            let tool = Tool::Insert(entry);
                            if response.clicked() {
                                choice = Some(tool);
                                ui.close();
                            }
                        }
                    });
            })
            .response;
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, help));
            sidebar::paint_button(ui, &response, icon, Mark::None, caption);
            response.on_hover_text(help);
        }
        sidebar::group(ui);
        direct(ui, &formatting, &mut choice);
    });
    choice
}

pub fn edit(text: &mut String, range: CCursorRange, tool: Tool, reference: &str) -> CCursorRange {
    let [a, b] = range.sorted_cursors();
    let byte = |pos| text.char_indices().nth(pos).map_or(text.len(), |p| p.0);
    let mut start = byte(a.index.0);
    let mut end = byte(b.index.0);
    let selected = &text[start..end];
    let line_start = text[..start].rfind('\n').map_or(0, |n| n + 1);
    let line_end = text[start..].find('\n').map_or(text.len(), |n| start + n);
    let line = &text[line_start..line_end];
    let mut highlight = None;
    let insert = match tool {
        Tool::Columns | Tool::Convert => return range,
        Tool::Text => {
            start = line_start;
            if end == start || !text[..end].ends_with('\n') {
                end = text[end..].find('\n').map_or(text.len(), |n| end + n);
            } else {
                end -= 1;
            }
            let lines = &text[start..end];
            let off = lines.split('\n').all(|l| {
                l.starts_with("//") && !l.starts_with(crate::editor::notebook::COLUMN_TAG)
            });
            let value = lines
                .split('\n')
                .map(|s| {
                    if off {
                        s.strip_prefix("// ").unwrap_or(&s[2..]).to_owned()
                    } else {
                        format!("// {s}")
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");
            highlight = Some(0..value.chars().count());
            value
        }
        Tool::Name => {
            let prefix = line.len() - line.trim_start_matches(['!', ' ', '\t']).len();
            start = line_start + prefix;
            if let Some((label, _)) = line[prefix..].split_once('=')
                && !label.trim().is_empty()
            {
                let pos = text[..start].chars().count();
                return cursors(pos..pos + label.trim().chars().count());
            }
            end = start;
            highlight = Some(0..4);
            if line[prefix..].starts_with('=') {
                tr("Name ", "Navn ").into()
            } else {
                tr("Name = ", "Navn = ").into()
            }
        }
        Tool::Total => {
            start = line_start;
            if line.trim_start().starts_with('#') {
                return range;
            }
            let old = if line.starts_with("! ") { "! " } else { "" };
            let new = if old == "! " { "" } else { "! " };
            end = start + old.len();
            let shift = |n: usize| n.saturating_sub(text[..end].chars().count()) + new.len();
            highlight = Some(shift(a.index.0)..shift(b.index.0));
            new.to_string()
        }
        Tool::Sum => {
            start = line_end;
            end = start;
            if line.trim().is_empty() || line.trim_end().ends_with('=') {
                "sum()".into()
            } else {
                "\nsum()".into()
            }
        }
        Tool::Footnote => {
            let n = (1..).find(|n| !text.contains(&format!("[^{n}]"))).unwrap();
            text.insert_str(end, &format!("[^{n}]"));
            if !text.ends_with('\n') {
                text.push('\n');
            }
            if !text.ends_with("\n\n") {
                text.push('\n');
            }
            text.push_str(&format!("[^{n}]: "));
            let pos = text.chars().count();
            return cursors(pos..pos);
        }
        Tool::Chart(kind) => {
            start = text.len();
            end = start;
            let separator = if text.ends_with('\n') { "" } else { "\n" };
            format!("{separator}// @{kind} {reference}")
        }
        Tool::Reference => reference.into(),
        Tool::Insert(symbol) | Tool::Function(symbol) => {
            if selected.contains('\n') {
                return range;
            }
            match symbol {
                "×" | "÷" | "−" => {
                    start = end;
                    format!(" {symbol} ")
                }
                "π" | "e" | "ans" => symbol.into(),
                _ if matches!(symbol, "²" | "³" | "%" | "^")
                    || crate::editor::units::CODES.contains(&symbol)
                    || (matches!(tool, Tool::Insert(_))
                        && crate::editor::units::UNITS.contains(&symbol)) =>
                {
                    let unit = !matches!(symbol, "²" | "³" | "%" | "^");
                    let base = if !selected.is_empty() {
                        if selected.replace(',', ".").parse::<f64>().is_ok()
                            && !selected.starts_with('-')
                        {
                            selected.into()
                        } else {
                            format!("({selected})")
                        }
                    } else if text[line_start..start]
                        .trim_end()
                        .chars()
                        .next_back()
                        .is_none_or(|c| "=+-*/×÷(−;".contains(c))
                    {
                        highlight = Some(0..1);
                        "1".to_string()
                    } else {
                        String::new()
                    };
                    let space = if unit
                        && (!base.is_empty() || !text[..start].ends_with(char::is_whitespace))
                    {
                        " "
                    } else {
                        ""
                    };
                    let value =
                        format!("{base}{space}{}", if symbol == "^" { "^2" } else { symbol });
                    if symbol == "^" && highlight.is_none() {
                        let len = value.chars().count();
                        highlight = Some(len - 1..len);
                    }
                    value
                }
                _ => {
                    let pos = symbol.chars().count() + 1;
                    highlight = Some(pos..pos + selected.chars().count());
                    format!(
                        "{symbol}({selected}{})",
                        if symbol == "round" { "; 2" } else { "" }
                    )
                }
            }
        }
    };
    let offset = text[..start].chars().count();
    text.replace_range(start..end, &insert);
    let n = insert.chars().count();
    let h = highlight.unwrap_or(n..n);
    cursors(offset + h.start..offset + h.end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidebar_keeps_direct_actions_reachable_around_the_four_menus() {
        for (width, height, x, center, step) in
            [(1100., 750., 24., 29., 42.), (690., 350., 19., 25., 27.)]
        {
            for (row, expected) in [
                (0, Tool::Name),
                (1, Tool::Sum),
                (2, Tool::Total),
                (7, Tool::Convert),
                (8, Tool::Text),
                (9, Tool::Columns),
                (10, Tool::Footnote),
                (11, Tool::Chart("chart")),
                (3, Tool::Function("")),
            ] {
                let ctx = egui::Context::default();
                let pos = egui::pos2(x, center + row as f32 * step);
                let mut action = None;
                for pressed in [None, Some(true), Some(false)] {
                    let mut input = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(width, height),
                        )),
                        ..Default::default()
                    };
                    input.events.push(egui::Event::PointerMoved(pos));
                    if let Some(pressed) = pressed {
                        input.events.push(egui::Event::PointerButton {
                            pos,
                            pressed,
                            button: egui::PointerButton::Primary,
                            modifiers: Default::default(),
                        });
                    }
                    let _ = ark_desktop::desktop::test_frame(&ctx, input, |root| {
                        action = rail(
                            root,
                            super::super::visual::Active {
                                result: true,
                                ..Default::default()
                            },
                            false,
                        )
                    });
                }
                assert_eq!(
                    action.as_ref().map(std::mem::discriminant),
                    Some(std::mem::discriminant(&expected)),
                    "row {row} at {height} pt"
                );
            }
        }
    }

    #[test]
    fn chart_appends_after_the_calculations_even_with_a_selection() {
        let mut s = "Øst = 2\nVest = 4".to_string();
        edit(&mut s, cursors(0..5), Tool::Chart("chart"), "Øst, Vest");
        assert_eq!(s, "Øst = 2\nVest = 4\n// @chart Øst, Vest");
    }
    #[test]
    fn toggling_selected_lines_preserves_unicode_and_boundaries() {
        let mut s = "År\n- Cost\n10 + 5\nNext".to_owned();
        let original = s.clone();
        let pos = edit(&mut s, cursors(3..17), Tool::Text, "");
        assert_eq!(s, "År\n// - Cost\n// 10 + 5\nNext");
        edit(&mut s, pos, Tool::Text, "");
        assert_eq!(s, original);
    }
    #[test]
    fn minimum_and_minutes_insert_different_expressions() {
        for (tool, expected) in [
            (Tool::Function("min"), "min(5)"),
            (Tool::Insert("min"), "5 min"),
        ] {
            let mut text = String::from("5");
            edit(&mut text, cursors(0..1), tool, "");
            assert_eq!(text, expected);
            assert!(
                super::super::notebook::calculate(&text, Some(2))[0]
                    .problem
                    .is_empty()
            );
        }
    }
    #[test]
    fn insertion_uses_character_positions() {
        let mut s = "💡\n2 + 3".to_owned();
        let pos = edit(&mut s, cursors(2..7), Tool::Insert("²"), "");
        assert_eq!(s, "💡\n(2 + 3)²");
        edit(&mut s, pos, Tool::Footnote, "");
        assert_eq!(s, "💡\n(2 + 3)²[^1]\n\n[^1]: ");
    }
}

#[test]
fn emphasis_preserves_heading_markers() {
    for line in ["# Overskrift", "## Gruppe", "  # Kapittel"] {
        let mut text = line.to_owned();
        edit(&mut text, cursors(1..1), Tool::Total, "");
        assert_eq!(text, line);
    }
}
