//! Read bindings from the original fenced source. The parsed blocks instead
//! carry the current chart, so pagination, PDF, DOCX and Binder agree.
use super::{Block, BlockKind, Element, SourcePositions, fence_bounds, table_at_position, tr};
use crate::mermaid::{
    DiagramError,
    xy::{Chart, TableLink},
};
use std::ops::Range;

fn body(source: &str) -> Option<&str> {
    source
        .split_once('\n')?
        .1
        .rsplit_once('\n')
        .map(|(text, _)| text.trim())
}

fn gap(text: &str) -> bool {
    text.lines()
        .all(|s| matches!(s.trim(), "" | "<!-- linje:pagebreak -->"))
}

fn preceding(
    positions: &SourcePositions<'_>,
    blocks: &[Block],
    mut end: usize,
) -> Result<Option<(Range<usize>, crate::sheet::Sheet)>, &'static str> {
    for (i, b) in blocks.iter().enumerate().rev() {
        match b.kind {
            BlockKind::TableRow { header: true, .. } => {
                if let Some(at) = b.source_start
                    && let Some((range, sheet)) = table_at_position(positions, &blocks[i..], at)?
                    && positions.text.get(range.end..end).is_some_and(gap)
                {
                    return Ok(Some((range, sheet)));
                }
                break;
            }
            BlockKind::TableRow { .. } | BlockKind::PageBreak => (),
            // Inserting a second chart or detaching one must not break its siblings.
            BlockKind::Code => {
                let Some((Element::Diagram, range)) = fence_bounds(positions, b) else {
                    break;
                };
                if !positions.text.get(range.end..end).is_some_and(gap)
                    || !matches!(
                        body(&positions.text[range.clone()])
                            .and_then(|s| s.split_whitespace().next()),
                        Some("xychart" | "xychart-beta")
                    )
                {
                    break;
                }
                end = range.start;
            }
            _ => break,
        }
    }
    Ok(None)
}

/// Include the table units when editing a chart's value axis.
pub fn chart_table_cells(
    source: &str,
    blocks: &[Block],
    fence_start: usize,
    link: &TableLink,
) -> Option<Vec<Vec<String>>> {
    let positions = SourcePositions::new(source);
    let i = blocks.iter().position(|block| {
        matches!(block.kind, BlockKind::Code)
            && fence_bounds(&positions, block).is_some_and(|(_, range)| range.start == fence_start)
    })?;
    let (_, sheet) = preceding(&positions, &blocks[..i], fence_start).ok()??;
    link.cells(&sheet).ok()
}

/// The flag distinguishes an explicit binding from an exact match offered
/// to the user for linking. Matching alone never changes a diagram.
pub fn chart_binding(
    source: &str,
    blocks: &[Block],
    fence_start: usize,
) -> Result<Option<(TableLink, Chart, bool)>, String> {
    let positions = SourcePositions::new(source);
    for (i, block) in blocks.iter().enumerate() {
        if matches!(block.kind, BlockKind::Code)
            && let Some((Element::Diagram, range)) = fence_bounds(&positions, block)
            && range.start == fence_start
        {
            return binding(&positions, &blocks[..i], range);
        }
    }
    Ok(None)
}

fn binding(
    positions: &SourcePositions<'_>,
    before: &[Block],
    range: Range<usize>,
) -> Result<Option<(TableLink, Chart, bool)>, String> {
    let Some(raw) = body(&positions.text[range.clone()]) else {
        return Ok(None);
    };
    if let Some((mut link, mut chart)) = TableLink::read(raw)? {
        let (_, sheet) = preceding(positions, before, range.start)?.ok_or_else(|| {
            tr(
                "Place the linked chart directly after its table, or use a fixed copy.",
                "Plasser det koblede diagrammet rett etter tabellen, eller bruk en fast kopi.",
            )
        })?;
        link.resolve(&sheet, &mut chart)?;
        Ok(Some((link, chart, true)))
    } else if let Some(chart) = Chart::read(raw)
        && let Ok(Some((_, sheet))) = preceding(positions, before, range.start)
        && let Some(link) = TableLink::matching(&sheet, &chart)
    {
        Ok(Some((link, chart, false)))
    } else {
        Ok(None)
    }
}

pub(super) fn resolve(positions: &SourcePositions<'_>, blocks: &mut [Block]) {
    for i in 0..blocks.len() {
        let (before, rest) = blocks.split_at_mut(i);
        let b = &mut rest[0];
        if !matches!(b.kind, BlockKind::Code)
            || !b
                .language
                .as_deref()
                .is_some_and(|s| s.eq_ignore_ascii_case("mermaid"))
            || !b.spans.iter().any(|s| s.text.contains("%% linje:table"))
        {
            continue;
        }
        let result = match fence_bounds(positions, b) {
            Some((Element::Diagram, range)) => binding(positions, before, range),
            _ => Err(tr(
                "Close the linked Mermaid block.",
                "Avslutt den koblede Mermaid-blokken.",
            )
            .into()),
        };
        match result {
            Ok(Some((_, chart, true))) => {
                let mut span = b.spans[0].clone();
                span.text = chart.source();
                span.tokens = crate::syntax::tokens(&span.text, "mermaid");
                b.spans = vec![span];
                b.diagram.take();
            }
            Err(message) => {
                b.diagram = Err(DiagramError { line: 1, message }).into();
            }
            _ => (),
        }
    }
}

/// Mirror a table edit into the portable Mermaid arrays in the *same* edit.
/// Opening a document, moving the cursor or editing a chart never writes back.
/// Only replace generated arrays, preserving fence style, titles, line endings
/// and all unrelated source. Parsing still resolves links in externally edited files.
pub fn refresh_table_charts(source: &mut String, caret: usize) -> bool {
    if !source.contains("%% linje:table") {
        return false;
    }
    let Some((at, _)) = source.char_indices().nth(caret) else {
        return false;
    };
    let line = source[..at].rfind('\n').map_or(0, |i| i + 1);
    if !source[line..]
        .lines()
        .next()
        .is_some_and(|s| s.contains('|'))
        || !source[at..].contains("%% linje:table")
    {
        return false;
    }
    let positions = SourcePositions::new(source);
    let blocks = super::parse_fragment(source, None);
    let Ok(Some((table, sheet))) = table_at_position(&positions, &blocks, caret) else {
        return false;
    };
    let mut end = table.end;
    let mut edits = Vec::new();
    for block in &blocks {
        if !matches!(block.kind, BlockKind::Code) || block.source_start.is_none_or(|s| s < caret) {
            continue;
        }
        let Some((Element::Diagram, range)) = fence_bounds(&positions, block) else {
            break;
        };
        if !source.get(end..range.start).is_some_and(gap) {
            break;
        }
        end = range.end;
        let Some(raw) = body(&source[range.clone()]) else {
            break;
        };
        if !matches!(
            raw.split_whitespace().next(),
            Some("xychart" | "xychart-beta")
        ) {
            break;
        }
        let Ok(Some((mut link, mut chart))) = TableLink::read(raw) else {
            continue;
        };
        let original_link = link.clone();
        if link.resolve(&sheet, &mut chart).is_err() {
            continue;
        }
        let mut series = chart.series.iter();
        let mut offset = range.start;
        for line in source[range].split_inclusive('\n') {
            if original_link != link && line.trim_start().starts_with("%% linje:table") {
                let start = offset + line.len() - line.trim_start().len();
                edits.push((start..offset + line.trim_end().len(), link.marker()));
            }
            let data = match line.split_whitespace().next() {
                Some("x-axis") => Some(format!("[\"{}\"]", chart.labels.join("\", \""))),
                Some("line" | "bar") => series.next().map(|s| format!("[{}]", s.values.join(", "))),
                _ => None,
            };
            if let Some(data) = data
                && let Some(start) = array_start(line)
            {
                let values = offset + start..offset + line.trim_end().len();
                if source[values.clone()] != data {
                    edits.push((values, data));
                }
            }
            offset += line.len();
        }
    }
    let changed = !edits.is_empty();
    for (range, replacement) in edits.into_iter().rev() {
        source.replace_range(range, &replacement);
    }
    changed
}

fn array_start(line: &str) -> Option<usize> {
    let mut quoted = false;
    for (at, c) in line.char_indices() {
        if c == '"' {
            quoted = !quoted;
        }
        if !quoted && c == '[' {
            return Some(at);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::{DiagramNotice, parse, span_text};

    const TABLE: &str =
        "År | Antall | Dobbel\n--- | --- | ---\nMars | 2,5 | =B1*2\nApril | 6 | =B2*2";
    const CHART: &str = "~~~mermaid\nxychart horizontal\n    %% linje:table A C *\n    title \"Mål\"\n    x-axis \"År\" [\"Mars\"]\n    line \"Dobbel\" [1]\n~~~";

    fn current(source: &str) -> Chart {
        let blocks = parse(source, None);
        assert!(DiagramNotice::first(&blocks, source).is_none(), "{source}");
        let last = blocks.last().unwrap();
        assert!(last.diagram_result().unwrap().is_ok());
        Chart::read(&span_text(&last.spans)).unwrap()
    }

    #[test]
    fn linked_charts_use_original_formula_context_and_follow_new_rows() {
        for (last, values) in [("6", ["5", "12"]), ("9", ["5", "18"])] {
            let table = TABLE.replace("6", last);
            let chart = current(&format!("{table}\n\n{CHART}"));
            assert!(chart.horizontal);
            assert_eq!(chart.title, "Mål");
            assert_eq!(chart.labels, ["Mars", "April"]);
            assert_eq!(chart.series[0].values, values);
        }
        let source = format!("{TABLE}\nMai | 8 | =B3*2\n\n{CHART}");
        assert_eq!(current(&source).series[0].values, ["5", "12", "16"]);
        let fixed_rows = current(&source.replace("C *", "C 2:2"));
        assert_eq!(fixed_rows.labels, ["April"]);
        assert_eq!(fixed_rows.series[0].values, ["12"]);
    }

    #[test]
    fn missing_input_and_invalid_bindings_do_not_fall_back_to_stale_arrays() {
        let source = format!("{TABLE}\n\n{CHART}");
        for broken in [
            CHART.to_owned(),
            source.replace("=B2*2", "=1/0"),
            source.replace("=B2*2", "missing"),
            source.replace("Antall | Dobbel", "Antall | Salg"),
            source.replace("April | 6", " | 6"),
            source.replace("C *", "C 0:1"),
            source.replace("C *", "C 1:3"),
            source.replace("C *", "C,C *"),
            source.replace("C *", "C *\n    %% linje:table A B *"),
            source.replace("C *", "ZZZZZZZZZZZZZZ *"),
            source.replace("C *", "C * ignored"),
            source.replace("~~~mermaid", "New section\n\n~~~mermaid"),
            source.replace("    line", "    y-axis 0 --> 10\n    line"),
        ] {
            let blocks = parse(&broken, None);
            let notice =
                DiagramNotice::first(&blocks, &broken).unwrap_or_else(|| panic!("{broken}"));
            assert!(notice.message.contains("Mermaid"));
            assert!(blocks.last().unwrap().diagram_result().unwrap().is_err());
        }
        let faulty = source.replace("=B2*2", "=1/0");
        let notice = DiagramNotice::first(&parse(&faulty, None), &faulty).unwrap();
        assert!(notice.message.contains("C2"), "{}", notice.message);
    }

    #[test]
    fn chart_refresh_preserves_authored_text_and_works_across_siblings() {
        let fixed = CHART.replace("    %% linje:table A C *\n", "");
        let editable = CHART
            .replace("    title", "  title")
            .replace("line \"Dobbel\"", "line  \"Dobbel\"  ");
        let mut source = format!("# Årlig 🙂\n\n{TABLE}\n\n{fixed}\n\n{editable}\n\n<!-- linje:pagebreak -->\n\n{CHART}\n\n{TABLE}\n\n{CHART}\n").replace('\n',"\r\n");
        let before = source.clone();
        let caret = source[..source.find("2,5").unwrap()].chars().count();
        assert!(!refresh_table_charts(&mut source, 2));
        assert_eq!(source, before);
        assert!(refresh_table_charts(&mut source, caret));
        assert_eq!(source.matches("[5, 12]").count(), 2);
        assert!(source.contains("line  \"Dobbel\"   [5, 12]"));
        assert_eq!(source.matches("[1]").count(), 2);
        assert_eq!(
            source.matches("\r\n").count(),
            before.matches("\r\n").count()
        );
        assert!(!refresh_table_charts(&mut source, caret));
        assert_eq!(current(&source).series[0].values, ["5", "12"]);
    }

    #[test]
    fn an_unlinked_chart_is_only_a_candidate_when_its_data_match() {
        let mut source = format!("{TABLE}\n\n{CHART}");
        assert!(refresh_table_charts(&mut source, 0));
        let source = source.replace("    %% linje:table A C *\n", "");
        let start = source.find("~~~").unwrap();
        let (link, _, linked) = chart_binding(&source, &parse(&source, None), start)
            .unwrap()
            .unwrap();
        assert_eq!(link.columns, [2]);
        assert!(!linked);
        let mut edited = source.replace("2,5", "2,1");
        assert!(!refresh_table_charts(&mut edited, 0));
        assert!(
            chart_binding(&edited, &parse(&edited, None), start)
                .unwrap()
                .is_none()
        );
        assert_eq!(current(&edited).series[0].values, ["5", "12"]);
    }

    #[test]
    fn relink_moved_columns_by_unique_name() {
        let table = "Dobbel | År | Antall\n--- | --- | ---\n=C1*2 | Mai | 5";
        let source = format!("{table}\n\n{CHART}");
        let (link, chart, linked) =
            chart_binding(&source, &parse(&source, None), source.find("~~~").unwrap())
                .unwrap()
                .unwrap();
        assert!(linked);
        assert_eq!(link.columns, [0]);
        assert_eq!(link.category, Some(1));
        assert_eq!(chart.series[0].values, ["10"]);
        assert_eq!(chart.labels, ["Mai"]);
        let mut edited = source.clone();
        assert!(refresh_table_charts(&mut edited, 0));
        assert!(edited.contains("%% linje:table B A *"));
        assert_eq!(current(&edited), chart);
    }
}
