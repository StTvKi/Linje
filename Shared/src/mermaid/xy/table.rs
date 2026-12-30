//! A link is a Mermaid comment. The regular arrays remain usable in other readers.
//! Column letters refer to the original sheet, including columns omitted in the chart.
use super::{Chart, MAX_POINTS, MAX_SERIES, number, tr};
use crate::{
    calculation::ChartCells,
    locale::tr_format,
    sheet::{self, Sheet},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableLink {
    pub category: Option<usize>,
    pub columns: Vec<usize>,
    /// Inclusive one-based data rows. None follows the whole table as it grows.
    pub rows: Option<[usize; 2]>,
}

pub fn cell(input: &str) -> Option<(String, f64, &'static str)> {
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
    let text = raw.replace('−', "-").replace(',', ".");
    if text.contains(char::is_whitespace) {
        ark_core::decimal::parse(&text, ark_core::decimal::Input::TableCell).ok()?;
    }
    let text = text.replace([' ', '\u{a0}', '\u{202f}'], "");
    let value = number(&text)?;
    Some((text, value, unit))
}

fn column(name: &str) -> Option<usize> {
    let n = name.bytes().try_fold(0usize, |n, b| {
        if !b.is_ascii_uppercase() {
            return None;
        }
        let next = n * 26 + usize::from(b - b'A' + 1);
        (next <= sheet::LIMIT).then_some(next)
    })?;
    n.checked_sub(1)
}

fn invalid() -> &'static str {
    tr(
        "Check the chart link, series and row range, or create the chart from the table again.",
        "Kontroller diagramkoblingen, seriene og radområdet, eller lag diagrammet fra tabellen på nytt.",
    )
}

impl TableLink {
    pub fn selection(
        sheet: &Sheet,
        ((r, c), (end, last)): (sheet::Cell, sheet::Cell),
    ) -> Result<Self, &'static str> {
        if r > end || c > last || end >= sheet.rows.len() || last >= sheet.align.len() {
            return Err(invalid());
        }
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

        Ok(Self {
            category: (!single).then_some(category),
            columns: (from..=last).collect(),
            rows: (start != 1 || end != sheet.rows.len() - 1).then_some([start, end]),
        })
    }

    pub fn cells(&self, sheet: &Sheet) -> Result<Vec<Vec<String>>, &'static str> {
        let [start, end] = self.rows.unwrap_or([1, sheet.rows.len().saturating_sub(1)]);
        if start == 0 || start > end || end >= sheet.rows.len() || end - start >= MAX_POINTS {
            return Err(tr(
                "The linked chart needs 1–64 data rows. Check the table and selected range.",
                "Det koblede diagrammet trenger 1–64 datarader. Kontroller tabellen og det valgte området.",
            ));
        }
        if self
            .columns
            .iter()
            .chain(&self.category)
            .any(|&i| i >= sheet.align.len())
        {
            return Err(invalid());
        }
        let mut values = ChartCells::new(sheet);
        let single = self.category.is_none();
        let category = self.category.unwrap_or_default();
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
            for &col in &self.columns {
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

        Ok(rows)
    }

    pub fn source(&self, chart: &Chart) -> String {
        chart
            .source()
            .replacen('\n', &format!("\n    {}\n", self.marker()), 1)
    }

    pub(crate) fn marker(&self) -> String {
        let category = self
            .category
            .map(sheet::letter)
            .unwrap_or_else(|| "-".into());
        let columns = self
            .columns
            .iter()
            .copied()
            .map(sheet::letter)
            .collect::<Vec<_>>()
            .join(",");
        let rows = self
            .rows
            .map_or_else(|| "*".into(), |[start, end]| format!("{start}:{end}"));
        format!("%% linje:table {category} {columns} {rows}")
    }

    fn decode(spec: &str) -> Option<Self> {
        let mut fields = spec.split_whitespace();
        let category = match fields.next()? {
            "-" => None,
            s => Some(column(s)?),
        };
        let columns = fields
            .next()?
            .split(',')
            .map(column)
            .collect::<Option<Vec<_>>>()?;
        if columns.len() > MAX_SERIES
            || columns
                .iter()
                .enumerate()
                .any(|(i, &c)| Some(c) == category || columns[..i].contains(&c))
        {
            return None;
        }
        let rows = match fields.next()? {
            "*" => None,
            s => {
                let (a, b) = s.split_once(':')?;
                let (a, b) = (a.parse::<usize>().ok()?, b.parse::<usize>().ok()?);
                if a == 0 || b < a || b - a >= MAX_POINTS || b > sheet::LIMIT {
                    return None;
                }
                Some([a, b])
            }
        };
        fields.next().is_none().then_some(Self {
            category,
            columns,
            rows,
        })
    }

    pub fn read(body: &str) -> Result<Option<(Self, Chart)>, String> {
        let mut source = String::new();
        let mut link = None;
        for line in body.lines() {
            if let Some(spec) = line.trim_start().strip_prefix("%% linje:table")
                && (spec.is_empty() || spec.starts_with(char::is_whitespace))
            {
                if link.is_some() {
                    return Err(invalid().into());
                }
                link = Some(Self::decode(spec).ok_or_else(invalid)?);
            } else {
                source.push_str(line);
                source.push('\n');
            }
        }
        let Some(link) = link else {
            return Ok(None);
        };
        let chart = Chart::read(&source)
            .filter(|c| c.x_range.is_none() && c.series.len() == link.columns.len())
            .ok_or_else(invalid)?;
        Ok(Some((link, chart)))
    }

    /// Follow unambiguous header moves. A removed or renamed column is never
    /// silently replaced by whichever values happen to be at the old position.
    pub(crate) fn resolve(
        &mut self,
        sheet: &Sheet,
        chart: &mut Chart,
    ) -> Result<Vec<Vec<String>>, String> {
        let header = &sheet.rows[0];
        let locate = |index: &mut usize, name: &str| -> Result<(), String> {
            if header.get(*index).is_some_and(|h| h.trim() == name) {
                return Ok(());
            }
            let mut matching = header
                .iter()
                .enumerate()
                .filter(|(_, h)| h.trim() == name && !name.is_empty());
            if let Some((i, _)) = matching.next()
                && matching.next().is_none()
            {
                *index = i;
                return Ok(());
            }
            Err(tr_format!(
                "Check the linked column “{name}” in the preceding table.",
                "Kontroller den koblede kolonnen «{name}» i tabellen foran."
            ))
        };
        if let Some(c) = &mut self.category {
            locate(c, &chart.x_title)?;
        }
        for (c, s) in self.columns.iter_mut().zip(&chart.series) {
            locate(c, &s.name)?;
        }
        if self
            .columns
            .iter()
            .enumerate()
            .any(|(i, &c)| self.category == Some(c) || self.columns[..i].contains(&c))
        {
            return Err(invalid().into());
        }
        let rows = self.cells(sheet)?;
        let first = self.rows.map_or(1, |range| range[0]);
        chart.labels.clear();
        for series in &mut chart.series {
            series.values.clear();
        }
        let mut unit = None;
        for (offset, row) in rows[1..].iter().enumerate() {
            let r = first + offset;
            let label = row[0].trim();
            if label.is_empty() || label.contains(['"', '\r', '\n']) {
                return Err(tr_format!(
                    "Enter a category without double quotes in row {r}.",
                    "Skriv en kategori uten doble anførselstegn på rad {r}."
                ));
            }
            chart.labels.push(label.to_owned());
            for ((s, &c), raw) in chart.series.iter_mut().zip(&self.columns).zip(&row[1..]) {
                let at = sheet::address((r, c));
                let Some((value, n, u)) = cell(raw) else {
                    let reason = if raw.starts_with('#') && raw.ends_with('!') {
                        crate::locale::table_message(crate::calculation::explanation(raw))
                    } else {
                        tr(
                            "Enter a number in the linked table.",
                            "Skriv et tall i den koblede tabellen.",
                        )
                    };
                    return Err(format!("{at} · {reason}"));
                };
                if unit.replace(u).is_some_and(|old| old != u) {
                    return Err(tr_format!(
                        "{at} · Use the same unit in all linked series.",
                        "{at} · Bruk samme enhet i alle koblede serier."
                    ));
                }
                if let Some([a, b]) = &chart.y_range
                    && (number(a).is_some_and(|lo| n < lo) || number(b).is_some_and(|hi| n > hi))
                {
                    return Err(tr_format!(
                        "{at} · Extend the Y-axis range to include {value}.",
                        "{at} · Utvid Y-aksegrensene slik at de omfatter {value}."
                    ));
                }
                s.values.push(value);
            }
        }
        if let Some(u) = unit
            && !u.is_empty()
            && !chart.y_title.contains(u)
        {
            return Err(tr_format!(
                "Check the linked chart’s axis unit ({u}).",
                "Kontroller akseenheten i det koblede diagrammet ({u})."
            ));
        }
        Ok(rows)
    }

    pub(crate) fn matching(sheet: &Sheet, chart: &Chart) -> Option<(Self, Vec<Vec<String>>)> {
        if chart.x_range.is_some() || sheet.rows.len() != chart.labels.len() + 1 {
            return None;
        }
        let category = (sheet.align.len() > 1).then_some(0);
        let first = usize::from(category.is_some());
        let mut link = Self {
            category,
            columns: (first..first + chart.series.len()).collect(),
            rows: None,
        };
        let mut updated = chart.clone();
        let cells = link.resolve(sheet, &mut updated).ok()?;
        (updated == *chart).then_some((link, cells))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn references_handle_columns_beyond_z_and_numeric_only_tables() {
        let mut sheet = Sheet::parse("Tall\n---\n1\n3").unwrap();
        let single = TableLink::selection(&sheet, ((0, 0), (0, 0))).unwrap();
        assert_eq!(single.category, None);
        let mut chart = Chart::read("xychart\nbar Tall [0]").unwrap();
        single.clone().resolve(&sheet, &mut chart).unwrap();
        assert_eq!(chart.labels, ["1", "2"]);
        assert_eq!(chart.series[0].values, ["1", "3"]);
        assert_eq!(single.marker(), "%% linje:table - A *");
        for row in &mut sheet.rows {
            row.resize(27, "2".into());
        }
        sheet.align.resize(27, sheet::Align::Auto);
        let selection = TableLink::selection(&sheet, ((1, 25), (2, 26))).unwrap();
        assert_eq!(selection.marker(), "%% linje:table A Z,AA *");
        let chart = Chart::read("xychart\nbar [1]\nline [2]").unwrap();
        assert_eq!(
            TableLink::read(&selection.source(&chart)).unwrap(),
            Some((selection, chart))
        );
    }

    #[test]
    fn selection_is_bounded_and_dynamic_rows_cannot_overflow_the_chart() {
        let source = format!("Label | N\n--- | ---\n{}", "A | 1\n".repeat(65));
        let sheet = Sheet::parse(&source).unwrap();
        assert!(TableLink::selection(&sheet, ((1, 1), (1, 1))).is_err());
        assert!(TableLink::selection(&sheet, ((0, 0), (0, 1))).is_err());
        let link = TableLink::selection(&sheet, ((2, 1), (65, 1))).unwrap();
        assert_eq!(link.rows, Some([2, 65]));
        assert_eq!(link.cells(&sheet).unwrap().len(), 65);
        assert!(TableLink { rows: None, ..link }.cells(&sheet).is_err());
    }
}
