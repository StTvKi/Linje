//! The same source rows feed the result gutter, pagination and Markdown export.
use crate::locale::{pick as tr, tr_format};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fmt::Write;
use std::ops::Range;

pub use crate::document::NOTEBOOK_STYLES as STYLES;
use crate::document::{DocumentStyle, PaperSize, Settings};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layout {
    pub digits: Option<u32>,
    pub formulas: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub columns: Option<Fields>,
    pub page: Settings,
}

// Read the compact header used by the original example notebooks.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OriginalLayout {
    digits: Option<u32>,
    formulas: bool,
    columns: Option<Fields>,
    style: usize,
    letter: bool,
    header: Option<Fields>,
    footer: Option<Fields>,
}

impl OriginalLayout {
    fn upgrade(self) -> Option<Layout> {
        let mut page = Settings {
            document_style: Some(
                *[
                    DocumentStyle::Signature,
                    DocumentStyle::Corporate,
                    DocumentStyle::Technical,
                ]
                .get(self.style)?,
            ),
            ..Settings::default()
        };
        if self.letter {
            page.layout.paper = PaperSize::Letter;
        }
        for (target, fields) in [
            (&mut page.header, self.header),
            (&mut page.footer, self.footer),
        ] {
            if let Some(fields) = fields {
                for (out, value) in target.values_mut().into_iter().zip(fields) {
                    *out = value;
                }
            }
        }
        Some(Layout {
            digits: self.digits,
            formulas: self.formulas,
            columns: self.columns,
            page,
        })
    }
}

pub type Fields = [String; 3];
pub fn default_columns() -> Fields {
    [
        tr("Item", "Post"),
        tr("Calculation", "Beregning"),
        tr("Result", "Resultat"),
    ]
    .map(String::from)
}
pub const MAX_DIGITS: u32 = 12;
pub const COLUMN_TAG: &str = "// @columns ";

impl Default for Layout {
    fn default() -> Self {
        Self {
            digits: Some(2),
            formulas: true,
            columns: None,
            page: Settings {
                document_style: Some(DocumentStyle::Technical),
                ..Settings::default()
            },
        }
    }
}

const TAG: &str = "// tall-layout ";
impl Layout {
    pub fn valid(&self) -> bool {
        self.columns
            .iter()
            .flatten()
            .all(|s| !s.contains(['\0', '\r', '\n']))
            && STYLES.contains(&self.page.style_id())
            && self.digits.unwrap_or(0) <= MAX_DIGITS
    }

    fn parse_header(header: &str) -> Option<Self> {
        // Settings also reads legacy Markdown. A notebook must never silently
        // drop unknown nested metadata when using that more permissive reader.
        if let Ok(layout) = serde_json::from_str::<Self>(header) {
            let original: serde_json::Value = serde_json::from_str(header).ok()?;
            let saved = serde_json::to_value(&layout).ok()?;
            return (original == saved).then_some(layout);
        }
        serde_json::from_str::<OriginalLayout>(header)
            .ok()?
            .upgrade()
    }

    pub fn decode(source: &str) -> Result<(String, Self), &'static str> {
        if source.contains('\0') {
            return Err(tr(
                "Expected a UTF-8 notebook without NUL characters.",
                "Forventet en UTF-8-notatbok uten NUL-tegn.",
            ));
        }
        let text = source.replace("\r\n", "\n").replace('\r', "\n");
        if let Some((header, body)) = text.strip_prefix(TAG).and_then(|s| s.split_once('\n'))
            && let Some(layout) = Self::parse_header(header)
            && layout.valid()
        {
            return Ok((body.to_owned(), layout));
        }
        // Future or malformed metadata belongs to the user's source.
        Ok((text, Self::default()))
    }
    pub fn encode(&self, text: &str) -> String {
        if *self == Self::default() && !text.starts_with(TAG) {
            return text.to_owned();
        }
        format!(
            "{TAG}{}\n{text}",
            serde_json::to_string(&self).expect("Serializable notebook layout")
        )
    }
}

/// UTF-8 byte ranges within one line. The result gutter uses character
/// positions instead, so these must not be added to source_start.
#[derive(Clone, Debug)]
pub struct FormulaSource {
    pub definition: Option<Range<usize>>,
    pub expression: Range<usize>,
    pub compact_expense: bool,
}

#[derive(Clone, Debug)]
pub struct Line {
    pub dependencies: super::engine::Dependencies,
    pub source_start: usize,
    pub source: Option<FormulaSource>,
    pub columns: Option<Fields>,
    pub kind: &'static str,
    pub label: String,
    pub formula: String,
    number: Option<super::engine::Number>,
    pub bars: Vec<Bar>,
    pub plot: Plot,
    pub result: String,
    pub problem: String,
    pub references: Vec<String>,
    pub note_key: Option<String>,
}

impl Line {
    pub fn calculation(&self) -> bool {
        matches!(self.kind, "calc" | "total")
    }
    /// A visual edit can surround several operands, but must not split a
    /// parsed number or mistake the digits in a reference for a number.
    pub fn whole_operands(&self, mut selection: Range<usize>) -> Range<usize> {
        if self.calculation() {
            for range in self
                .dependencies
                .literals
                .iter()
                .chain(self.dependencies.named.iter().map(|r| &r.range))
            {
                if selection.start < range.end && range.start < selection.end {
                    selection.start = selection.start.min(range.start);
                    selection.end = selection.end.max(range.end);
                }
            }
        }
        selection
    }

    pub fn display_result(&self) -> &str {
        if self.problem.is_empty() {
            &self.result
        } else {
            "—"
        }
    }
    pub fn display_formula(&self) -> String {
        // Keep compact units such as km/t and USD/galUS intact.
        let mut text = String::with_capacity(self.formula.len());
        let mut chars = self.formula.chars().peekable();
        while let Some(c) = chars.next() {
            text.push(match c {
                '*' => '×',
                '-' => '−',
                '/' if !text.ends_with(char::is_alphabetic)
                    || !chars.peek().is_some_and(|c| c.is_alphabetic()) =>
                {
                    '÷'
                }
                _ => c,
            });
        }
        text
    }
    pub fn literal(&self) -> bool {
        let normalized = |v: &str| {
            let v = v.replace(' ', "").replace('.', ",");
            if let Some((whole, fraction)) = v.split_once(',')
                && fraction.bytes().all(|b| b.is_ascii_digit())
            {
                let fraction = fraction.trim_end_matches('0');
                if fraction.is_empty() {
                    return whole.to_owned();
                }
                return format!("{whole},{fraction}");
            }
            v
        };
        normalized(&self.formula) == normalized(&self.result)
    }
}

// Keep byte ranges internal. The editor uses character positions.
fn markers(line: &str) -> impl Iterator<Item = (usize, &str)> {
    line.match_indices("[^").filter_map(|(at, _)| {
        let key = line[at + 2..].split(['[', ']']).next()?;
        (!key.is_empty()
            && !key.contains(char::is_whitespace)
            && line[at + 2 + key.len()..].starts_with(']'))
        .then_some((at, key))
    })
}
fn without_markers(line: &str) -> (String, Vec<String>, super::engine::Offsets) {
    let mut clean = String::new();
    let mut refs = Vec::new();
    let mut offsets = super::engine::Offsets::default();
    let mut start = 0;
    for (at, key) in markers(line) {
        clean.push_str(&line[start..at]);
        refs.push(key.to_string());
        start = at + key.len() + 3;
        offsets.mark(clean.len(), start);
    }
    clean.push_str(&line[start..]);
    (clean, refs, offsets)
}

impl FormulaSource {
    fn parsed(
        line: &str,
        clean: &str,
        offsets: &super::engine::Offsets,
        r: &super::engine::Row<'_>,
        dependencies: &mut super::engine::Dependencies,
    ) -> Self {
        let indent = line.len() - line.trim_start().len();
        let source_range = |range: Range<usize>| {
            let start = indent + offsets.original(range.start);
            // A marker immediately after an operand belongs outside its range.
            let end = if range.is_empty() {
                start
            } else {
                indent + offsets.original(range.end - 1) + 1
            };
            start..end
        };
        let formula = clean.substr_range(r.formula).expect("parsed formula");
        for reference in &mut dependencies.named {
            let range = &reference.range;
            reference.range = source_range(formula.start + range.start..formula.start + range.end);
        }
        dependencies.literals.retain_mut(|range| {
            *range = source_range(formula.start + range.start..formula.start + range.end);
            // A superscript expands into an operator and an exponent, which
            // cannot be selected independently in the original source.
            line.get(range.clone()).is_some()
        });
        let label =
            (!r.label.is_empty()).then(|| clean.substr_range(r.label).expect("parsed label"));
        let expression = clean
            .substr_range(super::engine::expression(r.formula))
            .expect("expression");
        Self {
            compact_expense: label
                .is_some_and(|name| clean[name.end..formula.start].trim().is_empty()),
            definition: label.map(|name| source_range(name.into())),
            expression: source_range(expression.into()),
        }
    }
}

pub fn calculate(source: &str, digits: Option<u32>) -> Vec<Line> {
    let mut book = super::engine::Notebook::default();
    book.digits = digits.filter(|&d| d <= MAX_DIGITS);
    let mut keys = HashSet::new();
    let mut lines = Vec::new();
    let mut offset = 0;
    for line in source.split('\n') {
        let source_start = offset;
        offset += line.chars().count() + 1;
        let s = line.trim();
        if let Some(value) = s
            .strip_prefix(COLUMN_TAG)
            .or_else(|| s.strip_prefix("// @document-columns "))
            && let Ok(columns) = serde_json::from_str::<Fields>(value)
            && columns.iter().all(|v| !v.contains(['\0', '\n', '\r']))
        {
            book.line("");
            lines.push(Line {
                source_start,
                source: None,
                dependencies: Default::default(),
                kind: if s.starts_with(COLUMN_TAG) {
                    "columns"
                } else {
                    "document-columns"
                },
                columns: Some(columns),
                label: String::new(),
                formula: String::new(),
                number: None,
                bars: vec![],
                plot: Plot::Bars,
                result: String::new(),
                problem: String::new(),
                references: vec![],
                note_key: None,
            });
            continue;
        }
        if let Some((0, key)) = markers(s).next()
            && let Some(body) = s[key.len() + 3..].strip_prefix(':')
        {
            book.line("");
            let problem = if !keys.insert(key.to_lowercase()) {
                tr_format!(
                    "Duplicate footnote [^{key}].",
                    "Duplikat av fotnote [^{key}]."
                )
            } else if body.trim().is_empty() {
                tr_format!(
                    "Enter text for footnote [^{key}].",
                    "Skriv tekst til fotnote [^{key}]."
                )
            } else {
                String::new()
            };
            lines.push(Line {
                source_start,
                source: None,
                dependencies: Default::default(),
                kind: "footnote",
                columns: None,
                label: body.trim().into(),
                formula: String::new(),
                number: None,
                bars: vec![],
                plot: Plot::Bars,
                result: String::new(),
                problem,
                references: vec![],
                note_key: Some(key.into()),
            });
            continue;
        }
        let (clean, references, offsets) = without_markers(s);
        let r = book.line(&clean);
        let mut dependencies = book.take_dependencies();
        let source = matches!(r.kind, "calc" | "total")
            .then(|| FormulaSource::parsed(line, &clean, &offsets, &r, &mut dependencies));
        let mut row = Line {
            source_start,
            source,
            dependencies,
            kind: r.kind,
            columns: None,
            label: r.label.into(),
            formula: r.formula.into(),
            number: r.number,
            bars: vec![],
            plot: Plot::Bars,
            result: r.result,
            problem: r.problem.into(),
            references,
            note_key: None,
        };
        if matches!(row.result.as_str(), super::engine::SYNTAX | "#ARGS!") {
            if let Some(op @ ('+' | '-' | '*' | '/' | '×' | '÷' | '^')) = row.formula.chars().last()
            {
                row.problem = tr_format!(
                    "Expected a value after ‘{op}’.",
                    "Forventet en verdi etter «{op}»."
                );
            } else if let Some((name, _)) = row.formula.rsplit_once('(')
                && let Some(hint) = super::engine::hint(
                    name.trim_end()
                        .rsplit(|c: char| !c.is_alphabetic())
                        .next()
                        .unwrap_or(""),
                )
            {
                row.problem = tr_format!("Try {hint}.", "Prøv {hint}.");
            } else if row.formula.matches('(').count() > row.formula.matches(')').count() {
                row.problem = tr("Add a closing parenthesis.", "Legg til en sluttparentes.").into();
            } else if row.formula.is_empty() {
                row.problem = tr("Enter a value after ‘=’.", "Skriv en verdi etter «=».").into()
            }
        }
        if !row.references.is_empty() && !row.calculation() {
            row.label = s
                .strip_prefix("//")
                .unwrap_or_else(|| s.trim_start_matches('#'))
                .trim()
                .into();
            if row.kind == "space" {
                row.kind = "text";
            }
        }
        lines.push(row)
    }
    for line in &mut lines {
        if let Some(missing) = line
            .references
            .iter()
            .find(|k| !keys.contains(&k.to_lowercase()))
        {
            line.problem = tr_format!(
                "Missing definition for footnote [^{missing}].",
                "Mangler definisjon av fotnote [^{missing}]."
            );
        }
    }
    let mut global = false;
    for i in 0..lines.len() {
        if lines[i].kind == "document-columns" && std::mem::replace(&mut global, true) {
            lines[i].problem = tr("Use one document header.", "Bruk én dokumentoverskrift.").into();
        }
        if lines[i].kind == "columns" && !lines.get(i + 1).is_some_and(Line::calculation) {
            lines[i].problem = tr(
                "Put @columns immediately above a table.",
                "Sett @columns rett over en tabell.",
            )
            .into();
        }
    }
    if source.contains("@chart") || source.contains("@line ") || source.contains("@grouped ") {
        let index = named(&lines);
        let charts = lines
            .iter()
            .zip(source.split('\n'))
            .enumerate()
            .filter_map(|(i, (r, text))| {
                let (kind, labels) = r.label.split_once(' ')?;
                let plot = match kind {
                    "@chart" => Plot::Bars,
                    "@line" => Plot::Line,
                    "@grouped" => Plot::Grouped,
                    _ => return None,
                };
                (r.kind == "text" && text.trim_start().starts_with("//"))
                    .then(|| (i, plot, bars(&index, labels.split(',').map(str::trim))))
            })
            .collect::<Vec<_>>();
        for (i, plot, chart) in charts {
            match chart {
                Ok(b) => {
                    if let Err(reason) = lines[i].set_chart(plot, b) {
                        lines[i].problem = reason.into()
                    }
                }
                Err(reason) => lines[i].problem = reason.into(),
            }
        }
    }
    lines
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Plot {
    Bars,
    Line,
    Grouped,
}
impl Line {
    pub fn set_chart(&mut self, kind: Plot, bars: Vec<Bar>) -> Result<(), &'static str> {
        if kind != Plot::Bars && !(2..=8).contains(&bars.len()) {
            return Err(tr("Choose 2–8 points.", "Velg 2–8 punkter."));
        }
        if kind == Plot::Grouped && !bars.len().is_multiple_of(2) {
            return Err(tr("Group bars in pairs.", "Grupper stolpene parvis."));
        }
        self.plot = kind;
        self.bars = bars;
        Ok(())
    }
}
pub fn columns(rows: &[Line], layout: &Layout) -> Fields {
    rows.iter()
        .find(|r| r.kind == "document-columns")
        .and_then(|r| r.columns.clone())
        .or_else(|| layout.columns.clone())
        .unwrap_or_else(default_columns)
}
pub fn tables(rows: &[Line], layout: &Layout) -> Vec<serde_json::Value> {
    let defaults = columns(rows, layout);
    let mut tables = vec![];
    for (i, r) in rows.iter().enumerate() {
        if r.calculation() && (i == 0 || !rows[i - 1].calculation()) {
            let local = i
                .checked_sub(1)
                .map(|j| &rows[j])
                .filter(|b| b.kind == "columns");
            tables.push(serde_json::json!({"first_line":i+1,"last_line":i+rows[i..].iter().take_while(|r|r.calculation()).count(),"columns":local.and_then(|r|r.columns.as_ref()).unwrap_or(&defaults),"directive_line":local.map(|_|i)}));
        }
    }
    tables
}
#[derive(Debug, Clone)]
pub struct Bar {
    pub caption: String,
    pub zero: f64,
    pub end: f64,
}
pub fn named(rows: &[Line]) -> std::collections::HashMap<String, &Line> {
    rows.iter()
        .filter(|r| r.calculation() && !r.label.is_empty())
        .map(|r| (super::engine::key(&r.label), r))
        .collect()
}
// Use only named rows in this calculation group, with the selected unit.
// The result is editable source, so no separate chart settings are needed.
pub fn chart_group(rows: &[Line], at: usize) -> Option<String> {
    let selected = rows.get(at)?;
    let reference = selected.number?;
    let first = rows[..at]
        .iter()
        .rposition(|r| r.kind != "calc")
        .map_or(0, |i| i + 1);
    let mut labels = vec![];
    for row in &rows[first..] {
        if !row.calculation() {
            break;
        }
        if row.problem.is_empty()
            && !row.label.is_empty()
            && !row.label.contains(',')
            && row.number.and_then(|v| v.magnitude(reference)).is_some()
        {
            labels.push(row.label.as_str());
        }
        if row.kind == "total" {
            break;
        }
    }
    if !(1..=64).contains(&labels.len()) || !labels.contains(&selected.label.as_str()) {
        return None;
    }
    let names = named(rows);
    if labels
        .iter()
        .any(|l| names[&super::engine::key(l)].number.is_none())
    {
        return None;
    }
    Some(labels.join(", "))
}

pub fn bars<'a>(
    index: &std::collections::HashMap<String, &Line>,
    labels: impl Iterator<Item = &'a str>,
) -> Result<Vec<Bar>, &'static str> {
    let mut reference = None;
    let mut series = vec![];
    let (mut lo, mut hi) = (0f64, 0f64);
    for label in labels {
        if series.len() >= 64 {
            return Err(tr(
                "Use up to 64 bars per chart.",
                "Bruk inntil 64 stolper per diagram.",
            ));
        }
        let row = index.get(&super::engine::key(label)).ok_or(tr(
            "Use named calculations separated by commas.",
            "Bruk navngitte beregninger skilt med komma.",
        ))?;
        let n = row.number.filter(|_| row.problem.is_empty()).ok_or(tr(
            "Fix the calculation before charting.",
            "Rett beregningen før du lager diagrammet.",
        ))?;
        let v = n.magnitude(*reference.get_or_insert(n)).ok_or(tr(
            "Convert all chart values to the same unit.",
            "Konverter alle verdiene i diagrammet til samme enhet.",
        ))?;
        lo = lo.min(v);
        hi = hi.max(v);
        series.push((format!("{}   ·   {}", row.label, row.display_result()), v))
    }
    let scale = (hi - lo).max(1.);
    Ok(series
        .into_iter()
        .map(|(caption, v)| Bar {
            caption,
            zero: -lo / scale,
            end: (v - lo) / scale,
        })
        .collect())
}

#[test]
fn linked_plots_and_headers() {
    let rows = calculate(
        "// @document-columns [\"Vare\",\"Pris\",\"Beløp\"]\nA=1\nB=3\n// @line A, B\n// @columns [\"A\",\"B\",\"C\"]\nC=2\nD=1\n// @grouped A,B,C,D",
        None,
    );
    assert!(rows.iter().all(|r| r.problem.is_empty()));
    assert_eq!(rows[3].plot, Plot::Line);
    assert_eq!(rows[7].plot, Plot::Grouped);
    let tables = tables(&rows, &Layout::default());
    assert_eq!(tables[0]["columns"][0], "Vare");
    assert_eq!(tables[1]["directive_line"], 5);
    assert!(
        super::Preview::compose(&rows, &Layout::default(), "Test.solve")
            .paper
            .pdf()
            .is_ok()
    );
}
#[test]
fn charts_follow_exact_named_results() {
    let rows = calculate("A = -2\nB = 6\n// @chart A, B", None);
    let sample = calculate(
        "First = 5 kr\n\nØst = -2 kr\nTime = 3 s\nVest = 4 kr\n! Sum = Øst + Vest\nExtra = 9 kr",
        None,
    );
    assert_eq!(chart_group(&sample, 2).as_deref(), Some("Øst, Vest, Sum"));
    assert_eq!(rows[2].bars[0].zero, 0.25);
    assert_eq!(rows[2].bars[1].end, 1.);
    for label in ["B", "Missing"] {
        assert!(
            !calculate(&format!("A = 3 m\nB = 2 s\n// @chart A, {label}"), None)[2]
                .problem
                .is_empty()
        )
    }
}
fn escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if "\\|*_\x60[]<>#~$".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn escape_cell(s: &str) -> String {
    let mut cell = escape(s);
    // Linje Writer treats a leading equals sign in a table cell as a live formula.
    if cell.trim_start().starts_with('=') {
        cell.insert(0, '\\');
    }
    cell
}

#[cfg(test)]
fn markdown(rows: &[Line], formulas: bool) -> String {
    export(
        rows,
        &Layout {
            formulas,
            ..Layout::default()
        },
    )
}

pub fn export(rows: &[Line], layout: &Layout) -> String {
    let formulas = layout.formulas;
    let defaults = columns(rows, layout);
    let mut columns = &defaults;
    let mut out = String::new();
    let mut table = false;
    for r in rows {
        if r.calculation() {
            if !table {
                let [item, expression, result] = columns.each_ref().map(|s| escape(s));
                if formulas {
                    writeln!(
                        out,
                        "| {item} | {expression} | {result} |\n| :--- | :--- | ---: |"
                    )
                    .unwrap();
                } else {
                    writeln!(out, "| {item} | {result} |\n| :--- | ---: |").unwrap();
                }
                table = true;
            }
            let expr = r.display_formula();
            let emp = if r.kind == "total" { "**" } else { "" };
            let literal = r.literal();
            let item = if r.label.is_empty() && !formulas && !literal {
                escape_cell(&expr)
            } else {
                escape_cell(&r.label)
            };
            out.push_str("| ");
            if !item.is_empty() {
                write!(out, "{emp}{item}{emp}").unwrap();
            }
            for key in r.references.iter().filter(|_| !item.is_empty()) {
                write!(out, "[^{key}]").unwrap();
            }
            out.push_str(" |");
            if formulas {
                if literal {
                    out.push_str("  |");
                } else if expr.contains(['|', '`']) {
                    // Incomplete input can break a Markdown code span or split the row.
                    write!(out, " {} |", escape_cell(&expr)).unwrap();
                } else {
                    write!(out, " \x60{expr}\x60 |").unwrap();
                }
            }
            write!(out, " {emp}{}{emp}", r.display_result()).unwrap();
            for key in r.references.iter().filter(|_| item.is_empty()) {
                write!(out, " [^{key}]").unwrap();
            }
            out.push_str(" |\n");
        } else {
            if table {
                out.push('\n');
                table = false;
            }
            columns = r.columns.as_ref().unwrap_or(&defaults);
            if matches!(r.kind, "space" | "columns" | "document-columns") {
                continue;
            }
            if !r.bars.is_empty() {
                for b in &r.bars {
                    writeln!(out, "- {}", escape(&b.caption)).unwrap();
                }
                out.push('\n');
                continue;
            }
            if let Some(key) = &r.note_key {
                writeln!(out, "[^{key}]: {}\n", escape(&r.label)).unwrap();
                continue;
            }
            out.push_str(match r.kind {
                "title" => "# ",
                "section" => "## ",
                _ => "",
            });
            let mut start = 0;
            for (at, key) in markers(&r.label) {
                out.push_str(&escape(&r.label[start..at]));
                write!(out, "[^{key}]").unwrap();
                start = at + key.len() + 3;
            }
            out.push_str(&escape(&r.label[start..]));
            out.push_str("\n\n");
        }
    }
    format!("{}\n", out.trim())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ark_core::{
        calculation,
        sheet::{Align, Sheet},
    };
    #[test]
    fn quality_notes_reach_both_pdfs() {
        for note in ["Anslag", "Foreløpig anslag.", "SSB.", "2026", "12,5%"] {
            let source = format!("Volum = 3 m * 10 m²[^1]\n\n[^1]: {note}");
            let layout = Layout::default();
            let rows = calculate(&source, layout.digits);
            let md = export(&rows, &layout);
            let blocks = crate::markdown::parse(&md, None);
            let paper = crate::paper::Paper::compose(
                &crate::document::Document::from_markdown(&md),
                &blocks,
                "",
                None,
                None,
            );
            for pdf in [
                paper.pdf().unwrap(),
                crate::calculations::Preview::compose(&rows, &layout, "Test.solve")
                    .paper
                    .pdf()
                    .unwrap(),
            ] {
                let text = crate::native::pdf_page_text(&pdf, 0);
                let compact = text.split_whitespace().collect::<String>();
                assert!(
                    text.contains(note)
                        && compact.contains("Volum1")
                        && compact.contains("30,00m³"),
                    "{note}: {text}"
                );
            }
        }
    }
    #[test]
    fn incomplete_formulas_and_totals_keep_valid_source_ranges_while_typing() {
        for input in [
            "",
            "  ",
            "!",
            "!  ",
            "=",
            "! =  ",
            " ! Øst[^n] =  ",
            " ! Øst = [^n]",
            "Øst = ?",
            " ! Sum = Hva er ?",
            " ! Sum = round(Øst × ",
            " ! Sum: Øst delt på ",
            " ! Hva er Øst?",
            " ! Hvor mange prosent er Øst av ",
            " ! = Øst[^n] +",
        ] {
            for end in input.char_indices().map(|(i, _)| i).chain([input.len()]) {
                let typing = &input[..end];
                let rows = calculate(&format!("Øst = 4\n{typing}\n[^n]: Note"), None);
                let row = &rows[1];
                if !row.calculation() {
                    continue;
                }
                let source = row.source.as_ref().unwrap();
                assert!(typing.get(source.expression.clone()).is_some(), "{typing}");
                if let Some(range) = &source.definition {
                    assert!(typing.get(range.clone()).is_some(), "{typing}");
                }
                for reference in &row.dependencies.named {
                    assert!(typing.get(reference.range.clone()).is_some(), "{typing}");
                }
            }
        }
    }

    #[test]
    fn source_ranges_follow_normalized_words_and_math_symbols() {
        let prefix = "Øst = 10\nVest = 30\nSats = 25%\n";
        for (formula, expected) in [
            ("  ! Sum[^n] = Øst × 2 − Vest ÷ 3", vec!["Øst", "Vest"]),
            ("Hvor mange prosent er Øst av Vest?", vec!["Øst", "Vest"]),
            ("Sum er Øst   delt på Vest", vec!["Øst", "Vest"]),
            ("Øst med Sats rabatt", vec!["Sats", "Øst"]),
            ("Sum = 2Øst + round(Vest; 1)", vec!["Øst", "Vest"]),
            ("Sum = Øst[^n] + [^n]Vest", vec!["Øst", "Vest"]),
            ("Sum = ", vec![]),
        ] {
            let rows = calculate(&format!("{prefix}{formula}\n[^n]: Note"), None);
            let row = &rows[3];
            assert!(row.calculation(), "{formula}");
            let ranges: Vec<_> = row
                .dependencies
                .named
                .iter()
                .map(|r| &formula[r.range.clone()])
                .collect();
            assert_eq!(ranges, expected, "{formula}");
        }
    }

    #[test]
    fn dependencies_follow_actual_groups_and_references() {
        let rows = calculate(
            "A=2\n// note\nB=3\nA + B + ans\n! Total = sum()\naverage()",
            None,
        );
        assert_eq!(rows[3].dependencies.lines, [1, 3]);
        assert_eq!(rows[4].dependencies.group, Some(3..5));
        assert_eq!(rows[5].dependencies.group, Some(6..6));
    }
    #[test]
    fn both_examples_export_fixed_values_and_round_trip_in_linje() {
        for (source, expected, total) in [
            (
                include_str!("../../../Linje Solve/examples/Studio.solve"),
                include_str!("../../../Linje Solve/examples/Studio.md"),
                "**1 184,33 kr**",
            ),
            (
                include_str!("../../../Linje Solve/examples/Measurements.solve"),
                include_str!("../../../Linje Solve/examples/Measurements.md"),
                "**30,00 m³**",
            ),
        ] {
            let (text, layout) = Layout::decode(source).unwrap();
            assert_eq!(
                Layout::decode(&layout.encode(&text)).unwrap(),
                (text.clone(), layout.clone())
            );
            let rows = calculate(&text, layout.digits);
            assert!(rows.iter().all(|r| r.problem.is_empty()));
            let md = markdown(&rows, true);
            assert_eq!(md, expected);
            if total.contains("m³") {
                assert!(md.contains("**Volume**[^1]"));
            }
            let mut values = vec![];
            for part in md.split("\n\n").filter(|s| s.starts_with('|')) {
                let sheet = Sheet::parse(part).unwrap();
                assert_eq!(sheet.align[2], Align::Right);
                assert!(calculation::calculate(&sheet).is_empty());
                assert_eq!(Sheet::parse(&sheet.markdown()).unwrap(), sheet);
                values.extend(sheet.rows.into_iter().map(|r| r[2].clone()));
            }
            assert!(values.iter().any(|v| v == total));
        }
    }
    #[test]
    fn notes_and_natural_expressions_transfer_with_fixed_results() {
        let body = "2 personer på tur\nMat er 800 kr\nMat / 2\n60 km/t til m/s";
        let rows = calculate(body, Some(2));
        let md = markdown(&rows, true);
        assert!(md.contains("2 personer på tur") && md.contains("Mat ÷ 2"));
        assert!(
            md.contains("400,00 kr") && md.contains("60 km/t til m/s") && md.contains("16,67 m/s"),
            "{md}"
        );
        assert!(markdown(&rows, false).contains("60 km/t til m/s"));
    }
    #[test]
    fn incomplete_formulas_stay_in_their_own_markdown_cells() {
        let rows = calculate("X = 2 | =1+2\n==3+4\nY = 2`\nZ = 42", Some(2));
        for formulas in [true, false] {
            let md = markdown(&rows, formulas);
            let sheet = Sheet::parse(&md).unwrap();
            assert!(calculation::calculate(&sheet).is_empty(), "{md}");
            let values: Vec<_> = sheet
                .rows
                .iter()
                .map(|row| row.last().unwrap().as_str())
                .collect();
            assert_eq!(values, ["Result", "—", "—", "—", "42,00"], "{md}");
        }
    }
    #[test]
    fn document_and_table_columns_and_footnotes() {
        let layout = Layout {
            columns: Some(["What", "How", "Cost"].map(String::from)),

            ..Default::default()
        };
        let body = "X[^1] = sqrt(9)\n// @columns [\"A\",\"B\",\"C\"]\nY=1\n\nZ=3\n[^1]: note";
        assert_eq!(
            Layout::decode(&layout.encode(body)),
            Ok((body.to_string(), layout.clone()))
        );
        let md = export(&calculate(body, None), &layout);
        assert_eq!(md.matches("| What | How | Cost |").count(), 2);
        assert!(md.contains("| A | B | C |") && md.contains("X[^1] |") && !md.contains("3[^1]"));
        let rows = calculate("X=3+\nY=X*2\nZ=4\n// - 2+3\n// 4/0", None);
        assert!(rows[0].problem.contains("after") && !rows[1].problem.is_empty());
        assert_eq!(rows[2].result, "4");
        assert_eq!(rows[4].label, "4/0");
    }
    #[test]
    fn future_layout_and_notes_are_safe() {
        let mut nested = serde_json::to_value(Layout::default()).unwrap();
        nested["page"]["future"] = true.into();
        let raw = format!("{TAG}{nested}\n1+1");
        assert_eq!(Layout::decode(&raw).unwrap().0, raw);
        let future = "// tall-layout {\"style\":3,\"letter\":false,\"formulas\":true}\n1+1";
        let (body, l) = Layout::decode(future).unwrap();
        assert_eq!(body, future);
        assert_eq!(Layout::decode(&l.encode(&body)).unwrap().0, future);
        let lines = calculate("2 * 3[^x]\n[^x]: text\n[^X]: again\n# Missing[^no]", None);
        assert_eq!(lines[0].result, "6");
        assert!(lines[2].problem.contains("Duplicate"));
        assert!(lines[3].problem.contains("Missing"));
        assert!(markdown(&lines, false).contains("2 × 3"));
    }
}
