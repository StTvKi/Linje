//! Shared calculation model and native table layout for Linje Solve and Binder.
pub mod engine;
pub mod notebook;
use self::notebook::{Layout, Line, Plot};
use crate::{
    document::Document,
    markdown::{Block, BlockKind, Span},
    paper::Paper,
};
pub struct Preview {
    pub paper: Paper,
}
pub struct Chapter {
    pub document: Document,
    pub blocks: Vec<Block>,
    offsets: Vec<(usize, usize)>,
}
pub fn chapter(rows: &[Line], layout: &Layout, filename: &str) -> Chapter {
    prepare(rows, layout, filename, false)
}

/// Use the same tables, values and notes as print. Word stores entire charts
/// as pictures, so even single-series bars need a self-contained scene.
pub fn word(rows: &[Line], layout: &Layout, filename: &str) -> std::io::Result<Vec<u8>> {
    let Chapter {
        document,
        mut blocks,
        ..
    } = prepare(rows, layout, filename, true);
    crate::markdown::number_headings(&mut blocks);
    crate::resolve_footnotes(&mut blocks, &document.text, None);
    Ok(crate::docx::export(
        crate::native::Product::Tall,
        &document,
        &blocks,
        Some(&layout.page.pdf_metadata.language),
        None,
    )?
    .bytes)
}

fn prepare(rows: &[Line], layout: &Layout, filename: &str, word: bool) -> Chapter {
    let mut document = Document::default();
    document.settings.clone_from(&layout.page);
    document.path = Some(filename.into());
    // Produce native blocks from notebook values. A virtual text buffer gives
    // Linje Writer's source anchors and footnotes exact offsets without parsing formulas as Markdown.
    let mut blocks = vec![];
    let mut offsets = vec![];
    let mut offset = 0;
    let mut table = false;
    let defaults = notebook::columns(rows, layout);
    let alignments = || {
        if layout.formulas {
            vec![0, 0, 2]
        } else {
            vec![0, 2]
        }
    };
    let mut names = &defaults;
    for r in rows {
        offsets.push((offset, r.source_start));
        let mut span = |text: String, bold, code| {
            let start = offset;
            document.text.push_str(&text);
            document.text.push('\n');
            offset += text.chars().count() + 1;
            Span {
                text,
                bold,
                code,
                source: Some(start..offset - 1),
                ..Default::default()
            }
        };
        let mut block = Block {
            source_start: offsets.last().map(|&(start, _)| start),
            ..Default::default()
        };
        if !r.bars.is_empty() {
            table = false;
            names = &defaults;
            if word || r.plot != Plot::Bars {
                // Match the native chart width limit without dropping long bar series.
                for bars in r.bars.chunks(8) {
                    let chart = Block {
                        kind: BlockKind::Code,
                        language: Some("mermaid".into()),
                        source_start: block.source_start,
                        ..Default::default()
                    };
                    chart
                        .diagram
                        .get_or_init(|| Ok(std::sync::Arc::new(plot(r.plot, bars))));
                    blocks.push(chart);
                }
                continue;
            }
            for b in &r.bars {
                let mut bar = Block {
                    bar: Some((b.zero, b.end)),
                    source_start: block.source_start,
                    ..Default::default()
                };
                bar.spans.push(span(b.caption.clone(), true, false));
                blocks.push(bar);
            }
            continue;
        }
        if r.calculation() {
            if !table {
                let mut header = Block {
                    calculation_table: true,
                    ..Block::default()
                };
                let cells = names
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != 1 || layout.formulas)
                    .map(|(_, v)| vec![span(v.clone(), true, false)])
                    .collect();
                header.kind = BlockKind::TableRow {
                    header: true,
                    cells,
                    alignments: alignments(),
                };
                blocks.push(header);
                table = true;
            }
            let bold = r.kind == "total";
            let mut label = if r.label.is_empty() && !layout.formulas && !r.literal() {
                r.display_formula()
            } else {
                r.label.clone()
            };
            // A footnote directly after m² or m³ looks like another exponent.
            let labeled = !label.is_empty();
            for key in r.references.iter().filter(|_| labeled) {
                label.push_str(&format!("[^{key}]"));
            }
            let mut cells = vec![vec![span(label, bold, false)]];
            if layout.formulas {
                let expr = if r.literal() {
                    String::new()
                } else {
                    r.display_formula()
                };
                cells.push(vec![span(expr, false, true)]);
            }
            let mut value = r.display_result().to_owned();
            for key in r.references.iter().filter(|_| !labeled) {
                value.push_str(&format!(" [^{key}]"));
            }
            cells.push(vec![span(value, bold, false)]);
            block.kind = BlockKind::TableRow {
                header: false,
                cells,
                alignments: if word { alignments() } else { vec![] },
            };
        } else {
            table = false;
            names = r.columns.as_ref().unwrap_or(&defaults);
            if matches!(r.kind, "space" | "columns" | "document-columns") {
                continue;
            }
            let mut label = r
                .note_key
                .as_ref()
                .map_or_else(|| r.label.clone(), |k| format!("[^{k}]: {}", r.label));
            match r.kind {
                "title" => block.kind = BlockKind::Heading(1),
                "section" => block.kind = BlockKind::Heading(2),
                "text" => {
                    if let Some(prefix) = ["- ", "* ", "• "]
                        .into_iter()
                        .find(|p| label.starts_with(p))
                    {
                        block.item = true;
                        block.marker = Some("•".into());
                        block.indent = 1;
                        label.drain(..prefix.len());
                    }
                }
                _ => {}
            }
            block.spans.push(span(label, false, false));
        }
        blocks.push(block);
    }
    Chapter {
        document,
        blocks,
        offsets,
    }
}
impl Preview {
    pub fn compose(rows: &[Line], layout: &Layout, filename: &str) -> Self {
        let Chapter {
            document,
            mut blocks,
            offsets,
        } = chapter(rows, layout, filename);
        crate::markdown::number_headings(&mut blocks);
        crate::resolve_footnotes(&mut blocks, &document.text, None);
        let mut paper = Paper::notebook(&document, &blocks, &crate::paper::today());
        // Several cells and wrapped results can all belong to one editor line.
        paper.remap_sources(|source| {
            let row = offsets.partition_point(|&(virtual_start, _)| virtual_start <= source);
            offsets[row - 1].1
        });
        Self { paper }
    }
}

// Use the native vector renderer for both screen and print. Paired bars
// share a baseline. Every point has its own searchable label and value.
fn plot(kind: Plot, bars: &[notebook::Bar]) -> crate::mermaid::Scene {
    use crate::mermaid::{Border, Kind, LineStyle, Scene, Shape};
    let mut shapes = Vec::new();
    let n = bars.len();
    let grouped = kind == Plot::Grouped;
    let columns = kind != Plot::Line;
    let stride = 432.
        / (n as f64
            + if grouped {
                (n / 2 - 1) as f64 * 0.5
            } else {
                0.
            });
    let y = |v: f64| 12. + (1. - v) * 124.;
    let zero = y(bars[0].zero);
    shapes.push(Shape::Path {
        points: vec![(0., zero), (432., zero)],
        arrow: false,
        style: LineStyle::Dashed,
    });
    let mut points = vec![];
    for (i, b) in bars.iter().enumerate() {
        let x = stride * (i as f64 + 0.5 + if grouped { (i / 2) as f64 * 0.5 } else { 0. });
        let top = y(b.end);
        points.push((x, top));
        if !columns || b.end != b.zero {
            let w = if columns { stride * 0.72 } else { 5. };
            shapes.push(Shape::Box {
                x: x - w / 2.,
                y: if columns { top.min(zero) } else { top - 2.5 },
                w,
                h: if columns { (top - zero).abs() } else { 5. },
                border: Border::Square,
                color: if grouped { 2 + i % 2 } else { 2 },
            });
        }
        let (label, value) = b.caption.split_once("   ·   ").unwrap_or((&b.caption, ""));
        for (y, text) in [(152., label), (175., value)] {
            shapes.push(Shape::Text {
                x: x - stride / 2. + 1.,
                y,
                width: stride - 2.,
                height: 21.,
                label: text.into(),
                layout: crate::mermaid::Label::Center,
                on_fill: false,
            });
        }
    }
    if !columns {
        shapes.push(Shape::Path {
            points,
            arrow: false,
            style: LineStyle::Solid,
        });
    }
    Scene {
        kind: Kind::Gantt,
        width: 432.,
        height: 192.,
        shapes,
        identifiers: vec![],
    }
}
