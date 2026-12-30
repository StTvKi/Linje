//! Table formulas are always evaluated in the parent sheet, including references
//! outside the selection. Only a fixed copy allows local changes to these cells.
use super::{tr, tr_format};
use crate::{
    mermaid::xy::{Chart, MAX_POINTS, MAX_SERIES, Series, TableLink, cell, number},
    sheet::{Align, Sheet},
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
    pub(super) linked: bool,
    title: String,
    y_title: String,
    horizontal: bool,
    bounds: Option<[String; 2]>,
    sheet: Sheet,
    plots: Vec<Plot>,
}

/// Retain the original positions even if the user temporarily omits a series.
pub(super) struct Binding {
    link: TableLink,
    rows: Vec<Vec<String>>,
}

impl Binding {
    pub(super) fn new(link: TableLink, data: &Data) -> Self {
        Self {
            link,
            rows: data.sheet.rows.clone(),
        }
    }

    pub(super) fn matches(&self, data: &Data) -> bool {
        self.rows == data.sheet.rows
    }

    pub(super) fn source(&self, data: &Data) -> Option<String> {
        if !data.linked || !self.matches(data) {
            return None;
        }
        let mut link = self.link.clone();
        link.columns = link
            .columns
            .into_iter()
            .zip(&data.plots)
            .filter_map(|(column, plot)| (*plot != Plot::Skip).then_some(column))
            .collect();
        Some(link.source(&data.chart().ok()?))
    }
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
        Some(Self::from_chart(chart, false, None))
    }

    pub(super) fn from_chart(chart: Chart, linked: bool, cells: Option<Vec<Vec<String>>>) -> Self {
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
        Self {
            linked,
            title: chart.title,
            y_title: chart.y_title,
            horizontal: chart.horizontal,
            bounds: chart.y_range,
            sheet: Sheet {
                align: vec![Align::Auto; plots.len() + 1],
                // Mermaid arrays contain plain numbers. Keep the original units
                // from the table when the user changes the value axis title.
                rows: cells.unwrap_or(rows),
            },
            plots,
        }
    }

    pub(super) fn table(table: &TableEditor) -> Result<(Self, TableLink), &'static str> {
        let (sheet, selection) = table.selection();
        let link = TableLink::selection(sheet, selection)?;
        let rows = link.cells(sheet)?;
        let mut plots = vec![Plot::Bar; link.columns.len()];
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
        Ok((
            Self {
                linked: true,
                title: String::new(),
                y_title: String::new(),
                horizontal: false,
                bounds: None,
                sheet: Sheet {
                    align: vec![Align::Auto; plots.len() + 1],
                    rows,
                },
                plots,
            },
            link,
        ))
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
        let range = match &chart.y_range {
            None => None,
            Some([a, b]) => match (number(a), number(b)) {
                (Some(lo), Some(hi)) if lo < hi => Some(lo..=hi),
                _ => {
                    return Err(tr(
                        "Enter a minimum below the maximum.",
                        "Angi et minimum under maksimum.",
                    )
                    .into());
                }
            },
        };
        if let Some(i) = chart.labels.iter().position(String::is_empty) {
            let row = i + 1;
            return Err(tr_format!(
                "Row {row} needs a category in the first column.",
                "Skriv en kategori i første kolonne på rad {row}."
            ));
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
                let at = tr_format!("Row {r} · Series {c}", "Rad {r} · Serie {c}");
                let (value, n, u) = cell(&row[c]).ok_or_else(|| {
                    let raw = row[c].trim();
                    if raw.starts_with('#') && raw.ends_with('!') {
                        let reason =
                            crate::locale::table_message(crate::calculation::explanation(raw));
                        format!("{at} · {reason}")
                    } else if raw.starts_with('=') {
                        tr_format!(
                            "{at} · Calculate this value in the table first.",
                            "{at} · Beregn verdien i tabellen først."
                        )
                    } else {
                        tr_format!("{at} · Enter a number.", "{at} · Angi et tall.")
                    }
                })?;
                if *unit.get_or_insert(u) != u {
                    return Err(tr_format!(
                        "{at} · Use the same unit for all series.",
                        "{at} · Bruk samme enhet i alle dataserier."
                    ));
                }
                if let Some(range) = &range
                    && !range.contains(&n)
                {
                    return Err(tr_format!(
                        "{at} · Extend the Y-axis range to include {value}.",
                        "{at} · Utvid Y-aksegrensene slik at de omfatter {value}."
                    ));
                }
                series.values.push(value);
            }
            chart.series.push(series);
        }
        if chart.series.is_empty() {
            return Err(tr(
                "Choose Line or Bar for at least one series.",
                "Velg Linje eller Stolpe for minst én serie.",
            )
            .into());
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
    fn axes(&mut self, ui: &mut Ui) {
        ui.columns(2, |cols| {
            for (col, title, value) in [
                (0, tr("Chart title", "Diagramtittel"), &mut self.title),
                (
                    1,
                    tr("Y-axis title", "Tittel på Y-aksen"),
                    &mut self.y_title,
                ),
            ] {
                let ui = &mut cols[col];
                let label = ui.label(title);
                ui.add(
                    egui::TextEdit::singleline(value)
                        .hint_text(tr("Optional", "Valgfritt"))
                        .desired_width(f32::INFINITY),
                )
                .labelled_by(label.id);
            }
        });
        let mut manual = self.bounds.is_some();
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.horizontal, tr("Horizontal", "Liggende"));
            ui.separator();
            if ui
                .checkbox(&mut manual, tr("Y-axis range", "Y-aksegrenser"))
                .changed()
            {
                self.bounds = manual.then(|| ["0".into(), "100".into()]);
            }
            if let Some([min, max]) = &mut self.bounds {
                for (hint, s) in [("Min", min), (tr("Max", "Maks"), max)] {
                    ui.horizontal(|ui| {
                        let label = ui.label(hint);
                        ui.add(egui::TextEdit::singleline(s).desired_width(51.))
                            .labelled_by(label.id);
                    });
                }
            }
        });
    }

    fn visible(&self) -> usize {
        self.plots.iter().filter(|p| **p != Plot::Skip).count()
    }

    fn series(&mut self, ui: &mut Ui, creating: bool) {
        // Updating overwrites the chart's only copy of the data. Require an explicit
        // deletion there, while allowing column selection for new charts and imports.
        let can_omit =
            (creating || self.linked || self.plots.contains(&Plot::Skip)) && self.plots.len() > 1;
        let visible = self.visible();
        let button = egui::vec2(56., 24.);
        let controls = if can_omit { 3. } else { 2. } * (button.x + ui.spacing().item_spacing.x);
        for (i, plot) in self.plots.iter_mut().enumerate() {
            let c = i + 1;
            let mut name = tr_format!("Series {c}", "Serie {c}");
            let heading = self.sheet.rows[0][c].trim();
            if !heading.is_empty() {
                name.push_str(" · ");
                name.push_str(heading);
            }
            ui.horizontal(|ui| {
                let width = (ui.available_width() - controls).max(70.);
                ui.allocate_ui_with_layout(
                    egui::vec2(width, 24.),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_width(width);
                        ui.add(egui::Label::new(&name).truncate())
                            .on_hover_text(&name)
                    },
                );
                for (choice, caption) in [
                    (Plot::Line, tr("Line", "Linje")),
                    (Plot::Bar, tr("Bar", "Stolpe")),
                    (Plot::Skip, tr("Omit", "Utelat")),
                ] {
                    if choice == Plot::Skip && !can_omit {
                        continue;
                    }
                    let last = choice == Plot::Skip && *plot != Plot::Skip && visible == 1;
                    let response = ui.add_enabled(
                        !last,
                        egui::Button::selectable(*plot == choice, caption).min_size(button),
                    );
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::Role::Button,
                            !last,
                            *plot == choice,
                            format!("{caption} · {name}"),
                        )
                    });
                    if response.clicked() {
                        *plot = choice;
                    }
                    if last {
                        response.on_disabled_hover_text(tr(
                            "Show another series before omitting this one.",
                            "Vis en annen serie før du utelater denne.",
                        ));
                    }
                }
            });
        }
        if self.plots.contains(&Plot::Skip) {
            ui.weak(tr(
                "Only visible series are saved in the chart and its source.",
                "Bare synlige serier lagres i diagrammet og kildekoden.",
            ));
        }
    }

    fn data_actions(&mut self, ui: &mut Ui, grid: &CellGrid, default: Plot) {
        let (row, column) = grid.active_cell();
        let rows = self.sheet.rows.len();
        let series = self.plots.len();
        ui.horizontal_wrapped(|ui| {
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(rows <= MAX_POINTS, egui::Button::new(tr("+ Row", "+ Rad")))
                    .on_disabled_hover_text(tr("Use up to 64 rows.", "Bruk opptil 64 rader."))
                    .clicked()
                {
                    self.sheet.rows.push(vec![String::new(); series + 1]);
                }
                let hint = if rows <= 2 {
                    tr("Keep at least one data row.", "Behold minst én datarad.")
                } else {
                    tr(
                        "Select a data cell in the row to delete.",
                        "Velg en datacelle i raden du vil slette.",
                    )
                };
                if ui
                    .add_enabled(
                        rows > 2 && row != 0,
                        egui::Button::new(tr("Delete row", "Slett rad")),
                    )
                    .on_disabled_hover_text(hint)
                    .on_hover_text(tr_format!("Delete row {row}", "Slett rad {row}"))
                    .clicked()
                {
                    self.sheet.rows.remove(row);
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        series < MAX_SERIES,
                        egui::Button::new(tr("+ Series", "+ Serie")),
                    )
                    .on_disabled_hover_text(tr("Use up to six series.", "Bruk opptil seks serier."))
                    .clicked()
                {
                    for row in &mut self.sheet.rows {
                        row.push(String::new());
                    }
                    self.sheet.align.push(Align::Auto);
                    self.plots.push(default);
                }
                let last =
                    column > 0 && self.plots[column - 1] != Plot::Skip && self.visible() == 1;
                let hint = if series <= 1 || last {
                    tr(
                        "Keep at least one visible series.",
                        "Behold minst én synlig serie.",
                    )
                } else {
                    tr(
                        "Select a cell in the series to delete.",
                        "Velg en celle i serien du vil slette.",
                    )
                };
                if ui
                    .add_enabled(
                        series > 1 && column > 0 && !last,
                        egui::Button::new(tr("Delete series", "Slett serie")),
                    )
                    .on_disabled_hover_text(hint)
                    .on_hover_text(tr_format!("Delete series {column}", "Slett serie {column}"))
                    .clicked()
                {
                    self.plots.remove(column - 1);
                    self.sheet.align.remove(column);
                    for row in &mut self.sheet.rows {
                        row.remove(column);
                    }
                }
            });
        });
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        grid: &mut Option<CellGrid>,
        height: f32,
        creating: bool,
    ) {
        let top = ui.cursor().top();
        self.axes(ui);
        ui.separator();
        self.series(ui, creating);
        ui.separator();
        let default = self
            .plots
            .iter()
            .copied()
            .find(|p| *p != Plot::Skip)
            .unwrap_or(Plot::Bar);
        let grid = grid.get_or_insert_with(|| CellGrid::for_chart(&self.sheet));
        if !self.linked {
            self.data_actions(ui, grid, default);
            ui.weak(tr(
                "Paste a table with headings at the top left. To delete a row or series, select a value in it.",
                "Lim inn en tabell med overskrifter øverst til venstre. Velg en verdi i raden eller serien du vil slette.",
            ));
        }
        let remaining = height - (ui.cursor().top() - top) - if self.linked { 28. } else { 60. };
        // Fit the four starter rows and both headers without a second
        // vertical scroll inside the compact form.
        let height = remaining.clamp(206., 400.);
        if self.linked {
            grid.linked_chart_data(ui, height);
            return;
        }
        grid.chart_data(ui, &mut self.sheet, height);
        self.plots.resize(self.sheet.align.len() - 1, default);
        // A smaller pasted dataset can truncate the only visible series.
        if self.visible() == 0 {
            self.plots[0] = default;
        }
    }
}
