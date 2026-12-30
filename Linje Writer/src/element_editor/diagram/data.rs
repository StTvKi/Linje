//! XY charts store fixed data. Table formulas are evaluated in the parent
//! sheet before copying, even if their inputs are outside the selection.
use super::{tr, tr_format};
use crate::{
    calculation::ChartCells,
    mermaid::xy::{Chart, MAX_POINTS, MAX_SERIES, Series, number},
    sheet::{self, Align, Sheet},
    table_editor::{CellGrid, TableEditor},
};
use eframe::egui::{self, Ui};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Plot {
    Bar,
    Line,
    Skip,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Data {
    title: String,
    y_title: String,
    horizontal: bool,
    bounds: Option<[String; 2]>,
    sheet: Sheet,
    plots: Vec<Plot>,
}

fn decimal(text: &str) -> String {
    text.trim().replace('−', "-").replace(',', ".")
}

impl Data {
    pub(super) fn read(body: &str) -> Option<Self> {
        let chart = Chart::read(body)?;
        // Numeric X ranges have no individual category cells. Keep them verbatim in Source.
        if chart.x_range.is_some() {
            return None;
        }
        let mut rows: Vec<Vec<_>> = std::iter::once(chart.x_title)
            .chain(chart.labels)
            .map(|s| vec![s])
            .collect();
        let mut plots = vec![];
        for series in chart.series {
            plots.push(if series.bars { Plot::Bar } else { Plot::Line });
            for (row, text) in rows
                .iter_mut()
                .zip(std::iter::once(series.name).chain(series.values))
            {
                row.push(text);
            }
        }
        Some(Self {
            title: chart.title,
            y_title: chart.y_title,
            horizontal: chart.horizontal,
            bounds: chart.y_range,
            sheet: Sheet {
                align: vec![Align::Auto; plots.len() + 1],
                rows,
            },
            plots,
        })
    }

    pub(super) fn table(table: &TableEditor) -> Result<Self, &'static str> {
        let (sheet, ((r, c), (end, last))) = table.selection();
        let selected = (r, c) != (end, last);
        let (start, end, first, last) = if selected {
            (r.max(1), end, c, last)
        } else {
            (1, sheet.rows.len() - 1, 0, sheet.align.len() - 1)
        };
        if start > end || end - start >= MAX_POINTS {
            return Err(tr(
                "Select 1–64 data rows in the table.",
                "Merk 1–64 datarader i tabellen.",
            ));
        }
        let mut values = ChartCells::new(sheet);
        // A selection of numeric columns can reuse the original labels in A.
        let external = first > 0
            && (first == last
                || (start..=end).any(|r| {
                    sheet.rows[r][first].trim_start().starts_with('=')
                        || values.value((r, first)).is_ok()
                }));
        let single = first == last && !external;
        let category = if external { 0 } else { first };
        let from = if single || external { first } else { first + 1 };
        if last - from >= MAX_SERIES {
            return Err(tr(
                "Select up to six data columns.",
                "Merk høyst seks datakolonner.",
            ));
        }
        let mut rows = Vec::new();
        for r in std::iter::once(0).chain(start..=end) {
            let name = if single {
                if r == 0 {
                    String::new()
                } else {
                    (r - start + 1).to_string()
                }
            } else if r > 0 && sheet.rows[r][category].trim_start().starts_with('=') {
                values
                    .value((r, category))
                    .map(|(n, u)| format!("{n} {u}").trim().to_owned())
                    .map_err(|_| {
                        tr(
                            "Fix the formula in the category column.",
                            "Rett formelen i kategorikolonnen.",
                        )
                    })?
            } else {
                sheet.rows[r][category].clone()
            };
            let mut row = vec![name];
            for col in from..=last {
                let raw = &sheet.rows[r][col];
                row.push(if r == 0 {
                    raw.clone()
                } else {
                    match values.value((r, col)) {
                        Ok((n, unit)) => format!("{n}{unit}"),
                        Err(code) if raw.trim_start().starts_with('=') || code == "#AMBIG!" => {
                            code.to_owned()
                        }
                        Err(_) => raw.clone(),
                    }
                });
            }
            rows.push(row);
        }
        let mut plots = vec![Plot::Bar; last - from + 1];
        for (c, plot) in plots.iter_mut().enumerate() {
            if rows[1..].iter().all(|row| {
                let s = row[c + 1].trim();
                !s.starts_with('#') && !s.is_empty() && cell(s).is_none()
            }) {
                *plot = Plot::Skip;
            }
        }
        if plots.iter().all(|p| *p == Plot::Skip) {
            plots[0] = Plot::Bar;
        }
        Ok(Self {
            title: String::new(),
            y_title: String::new(),
            horizontal: false,
            bounds: None,
            sheet: Sheet {
                align: vec![Align::Auto; plots.len() + 1],
                rows,
            },
            plots,
        })
    }

    fn chart(&self) -> Result<Chart, String> {
        let rows = &self.sheet.rows;
        let mut chart = Chart {
            title: self.title.trim().to_owned(),
            horizontal: self.horizontal,
            x_title: rows[0][0].trim().to_owned(),
            y_title: self.y_title.trim().to_owned(),
            y_range: self.bounds.as_ref().map(|[a, b]| [decimal(a), decimal(b)]),
            labels: rows[1..].iter().map(|r| r[0].trim().to_owned()).collect(),
            ..Default::default()
        };
        if let Some([a, b]) = &chart.y_range
            && !matches!((number(a),number(b)), (Some(lo),Some(hi)) if lo<hi)
        {
            return Err(tr(
                "Enter a minimum below the maximum.",
                "Angi et minimum under maksimum.",
            )
            .into());
        }
        if chart.labels.iter().any(String::is_empty) {
            return Err(tr(
                "Enter a category in column A for every row.",
                "Skriv en kategori i kolonne A for hver rad.",
            )
            .into());
        }
        let mut unit = None;
        for (i, plot) in self.plots.iter().enumerate() {
            if *plot == Plot::Skip {
                continue;
            }
            let c = i + 1;
            let mut series = Series {
                bars: *plot == Plot::Bar,
                name: rows[0][c].trim().into(),
                values: Vec::new(),
            };
            for (r, row) in rows.iter().enumerate().skip(1) {
                let at = sheet::address((r, c));
                let (value, u) = cell(&row[c]).ok_or_else(|| {
                    tr_format!(
                        "{at} · Enter a number. Calculate formulas in the table first.",
                        "{at} · Angi et tall. Beregn formler i tabellen først."
                    )
                })?;
                if *unit.get_or_insert(u) != u {
                    return Err(tr_format!(
                        "{at} · Use the same unit for all series.",
                        "{at} · Bruk samme enhet i alle dataserier."
                    ));
                }
                series.values.push(value);
            }
            chart.series.push(series);
        }
        if chart.series.is_empty() {
            return Err(tr("Choose at least one series.", "Velg minst én dataserie.").into());
        }
        if let Some(u) = unit
            && !u.is_empty()
            && !chart.y_title.contains(u)
        {
            chart.y_title = if chart.y_title.is_empty() {
                u.into()
            } else {
                format!("{} ({u})", chart.y_title)
            };
        }
        if [&chart.title, &chart.x_title, &chart.y_title]
            .into_iter()
            .chain(&chart.labels)
            .chain(chart.series.iter().map(|s| &s.name))
            .any(|s| s.contains(['"', '\r', '\n']))
        {
            return Err(tr(
                "Remove double quotes and line breaks from labels.",
                "Fjern doble anførselstegn og linjeskift fra etikettene.",
            )
            .into());
        }
        Ok(chart)
    }

    pub(super) fn write(&self) -> String {
        self.chart()
            .map(|c| c.source())
            .unwrap_or_else(|_| "xychart".into())
    }
    pub(super) fn warning(&self) -> Option<String> {
        self.chart().err()
    }
    pub(super) fn set_bars(&mut self, bars: bool) {
        for p in &mut self.plots {
            if *p != Plot::Skip {
                *p = if bars { Plot::Bar } else { Plot::Line };
            }
        }
    }
    pub(super) fn uniform_type(&self) -> Option<bool> {
        let mut series = self.plots.iter().filter(|p| **p != Plot::Skip);
        let first = series.next()?;
        series.all(|p| p == first).then_some(*first == Plot::Bar)
    }

    pub(super) fn show(&mut self, ui: &mut Ui, grid: &mut Option<CellGrid>, height: f32) {
        let default = self
            .plots
            .iter()
            .copied()
            .find(|p| *p != Plot::Skip)
            .unwrap_or(Plot::Bar);
        ui.horizontal(|ui| {
            ui.label(tr("Title", "Tittel"));
            ui.add(egui::TextEdit::singleline(&mut self.title).desired_width(ui.available_width()));
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Y-axis", "Y-akse"));
            ui.add(
                egui::TextEdit::singleline(&mut self.y_title)
                    .desired_width((ui.available_width() - 130.).max(70.)),
            );
            ui.checkbox(&mut self.horizontal, tr("Horizontal", "Liggende"));
        });
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    self.sheet.rows.len() <= MAX_POINTS,
                    egui::Button::new(tr("+ Row", "+ Rad")),
                )
                .clicked()
            {
                self.sheet
                    .rows
                    .push(vec![String::new(); self.sheet.align.len()]);
            }
            if ui
                .add_enabled(
                    self.plots.len() < MAX_SERIES,
                    egui::Button::new(tr("+ Series", "+ Serie")),
                )
                .clicked()
            {
                self.sheet
                    .change(true, sheet::Change::Insert(self.sheet.align.len()));
                self.plots.push(default);
            }
            if ui
                .add_enabled(
                    self.sheet.rows.len() > 2,
                    egui::Button::new(tr("Delete row", "Slett rad")),
                )
                .clicked()
            {
                let at = grid
                    .as_ref()
                    .map_or(1, CellGrid::active_row)
                    .clamp(1, self.sheet.rows.len() - 1);
                self.sheet.change(false, sheet::Change::Delete(at));
            }
        });
        let mut remove = None;
        ui.horizontal_wrapped(|ui| {
            for (i, plot) in self.plots.iter_mut().enumerate() {
                let col = sheet::letter(i + 1);
                let kind = match plot {
                    Plot::Line => tr("Line", "Linje"),
                    Plot::Bar => tr("Bar", "Stolpe"),
                    Plot::Skip => tr("Skip", "Utelat"),
                };
                egui::ComboBox::from_id_salt(("series", i))
                    .width(101.)
                    .selected_text(format!("{col} · {kind}"))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(plot, Plot::Line, tr("Line", "Linje"));
                        ui.selectable_value(plot, Plot::Bar, tr("Bar", "Stolpe"));
                        ui.selectable_value(plot, Plot::Skip, tr("Skip", "Utelat"));
                        if self.sheet.align.len() > 2
                            && ui.button(tr("Delete series", "Slett serie")).clicked()
                        {
                            remove = Some(i);
                            ui.close();
                        }
                    });
            }
        });
        if let Some(i) = remove {
            self.plots.remove(i);
            self.sheet.change(true, sheet::Change::Delete(i + 1));
        }
        let mut manual = self.bounds.is_some();
        ui.horizontal_wrapped(|ui| {
            if ui
                .checkbox(&mut manual, tr("Y-axis range", "Y-aksegrenser"))
                .changed()
            {
                self.bounds = manual.then(|| ["0".into(), "100".into()]);
            }
            if let Some([min, max]) = &mut self.bounds {
                for (hint, s) in [("Min", min), ("Max", max)] {
                    ui.add(
                        egui::TextEdit::singleline(s)
                            .hint_text(hint)
                            .desired_width(62.),
                    );
                }
            }
        });
        ui.weak(tr(
            "A · Categories    H · Axis title and series names",
            "A · Kategorier    H · Aksetittel og serienavn",
        ));
        let grid = grid.get_or_insert_with(|| CellGrid::for_chart(&self.sheet));
        grid.chart_data(ui, &mut self.sheet, (height - 222.).clamp(150., 400.));
        self.plots.resize(self.sheet.align.len() - 1, default);
    }
}

fn cell(input: &str) -> Option<(String, &'static str)> {
    let mut raw = input.trim();
    let mut unit = "";
    for (marker, u) in ark_core::decimal::CURRENCIES
        .into_iter()
        .chain([("%", "%")])
    {
        if let Some(amount) = raw
            .strip_suffix(marker)
            .or_else(|| raw.strip_prefix(marker))
        {
            raw = amount.trim();
            unit = u;
            break;
        }
    }
    let text = decimal(raw);
    if text.contains(char::is_whitespace) {
        ark_core::decimal::parse(&text, ark_core::decimal::Input::TableCell).ok()?;
    }
    let text = text.replace([' ', '\u{a0}', '\u{202f}'], "");
    number(&text)?;
    Some((text, unit))
}
