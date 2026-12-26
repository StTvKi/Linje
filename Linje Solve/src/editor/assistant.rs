use super::{notebook, preview};
use ark_desktop::mcp;
use serde_json::json;
use std::io;

const EDITOR: mcp::Editor = mcp::Editor {
    extensions: &["solve", "tall"],
    guide: include_str!("../../help/calculations.md"),
    source_description: "Complete editable .solve source. Write notes and named formulas on separate lines, keeping units and references. See guide for example_source.",
    inspect_description: "Evaluate a Linje Solve draft or saved notebook. Review results, calculation errors, tables and the fixed Markdown output in details.",
    example_source: "# Workshop\n\nLength = 4 m\nWidth = 3 m\n! Area = Length × Width\n",
    compose: |source, path| {
        let (body, layout) = notebook::Layout::decode(source).map_err(io::Error::other)?;
        let rows = notebook::calculate(&body, layout.digits);
        let issues = rows
            .iter()
            .enumerate()
            .filter(|(_, r)| !r.problem.is_empty())
            .map(|(i, r)| format!("Line {} · {}", i + 1, r.problem))
            .collect();
        let paper = preview::Preview::compose(&rows, &layout, &path.to_string_lossy()).paper;
        let results: Vec<_> = rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row.calculation())
            .map(|(index, row)| {
                json!({
                    "line": index + 1,
                    "label": row.label,
                    "formula": row.formula,
                    "result": row.display_result(),
                    "problem": row.problem,
                })
            })
            .collect();
        Ok(mcp::Output {
            paper,
            issues,
            details: json!({"results":results,"tables":notebook::tables(&rows,&layout),"document_columns":notebook::columns(&rows,&layout),"markdown":notebook::export(&rows,&layout)}),
        })
    },
};
pub fn serve() -> io::Result<()> {
    mcp::Server {
        name: env!("CARGO_PKG_NAME"),
        version: env!("CARGO_PKG_VERSION"),
        instructions: "Linje Solve creates editable calculation notebooks. Write the notes and formulas in .solve source. Use guide, named references, units and native charts. \
            Let Linje Solve compute results with inspect_document and check its fixed Markdown and errors. Validate and preview before save_document. Use the saved path and revision for export_pdf. Preserve layout and comments on revision-checked patch_document edits.",
        catalog: catalog(),
        call,
    }
    .serve()
}

fn catalog() -> Vec<serde_json::Value> {
    let mut tools = EDITOR.catalog();
    let s = json!({"type":"string"});
    let filter = json!({"type":"array","items":s,"minItems":1,"maxItems":64});
    tools.push(mcp::tool(
        "export_results",
        "Publish named calculation results as reviewed {{tall.Name}} fields. The source revision is checked again on template use.",
        json!({"path":s,"revision":s,"labels":filter,"fields_path":s,"fields_revision":s}),
        &["path","labels"],false,
    ));
    tools.push(mcp::tool(
        "chart",
        "Preview a labelled chart of named calculations. Set png_path for a cropped graphic for Linje Writer and Linje Layout, or pdf_path for a full page. Use // @chart A, B in a notebook for automatic updates.",
        json!({"path":s,"revision":s,"labels":filter,"kind":{"type":"string","enum":["bars","line","grouped"]},"png_path":s,"png_revision":s,"pdf_path":s,"pdf_revision":s,"width":{"type":"integer","minimum":200,"maximum":1600}}),
        &["path","labels"],false,
    ));
    tools
}

fn call(
    root: &std::path::Path,
    name: &str,
    args: &serde_json::Value,
) -> io::Result<serde_json::Value> {
    if !matches!(name, "export_results" | "chart") {
        return EDITOR.call(root, name, args);
    }
    let path = mcp::resolve(root, args["path"].as_str().unwrap(), EDITOR.extensions)?;
    let (source, rev) = mcp::read(&path)?;
    if args["revision"].as_str().is_some_and(|v| v != rev.token()) {
        return Err(io::Error::other("Notebook changed."));
    }
    let (body, layout) = notebook::Layout::decode(&source).map_err(io::Error::other)?;
    let rows = notebook::calculate(&body, layout.digits);
    let index = notebook::named(&rows);
    let labels = args["labels"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap());
    let report = json!({"origin":{"notebook":path.strip_prefix(root).unwrap_or(&path),"revision":rev.token(),"sha256":mcp::links::digest(&path)?}});
    if name == "chart" {
        let bars = notebook::bars(&index, labels).map_err(io::Error::other)?;
        let mut chart = rows[0].clone();
        let kind = match args["kind"].as_str() {
            Some("line") => notebook::Plot::Line,
            Some("grouped") => notebook::Plot::Grouped,
            _ => notebook::Plot::Bars,
        };
        chart.set_chart(kind, bars).map_err(io::Error::other)?;
        let mut layout = layout;
        layout.page.header = Default::default();
        layout.page.footer = Default::default();
        layout.page.contents = false;
        layout.page.title_page = Default::default();
        let paper = preview::Preview::compose(&[chart], &layout, &path.to_string_lossy()).paper;
        if paper.page_count() != 1 {
            return Err(io::Error::other("Choose fewer bars to fit one page."));
        }
        if args["pdf_path"].is_string() && args["png_path"].is_string() {
            return Err(io::Error::other("Choose either a PNG or a PDF."));
        }
        if args["pdf_path"].is_string() {
            return mcp::export_pdf(root, &paper, report, args);
        }
        let width = args["width"].as_u64().unwrap_or(1600) as usize;
        let picture = trim(paper.preview(0, false, width))?;
        if let Some(name) = args["png_path"].as_str() {
            let target = mcp::resolve(root, name, &["png"])?;
            let data = mcp::png(&picture)?;
            let mut report = report;
            report["png_revision"] =
                json!(mcp::save(&target, &data, args["png_revision"].as_str())?);
            report["png_path"] = json!(target);
            report["pixels"] = json!(picture.resolution());
            return Ok(mcp::text(report));
        }
        return mcp::image(report, picture);
    }
    let mut values = mcp::fields::Fields::new();
    for label in labels {
        let row = index
            .get(&super::engine::key(label))
            .filter(|r| r.problem.is_empty())
            .ok_or_else(|| io::Error::other(format!("Missing or invalid calculation {label}.")))?;
        values.insert(
            format!("tall.{}", row.label),
            row.display_result().to_owned(),
        );
    }
    mcp::fields::publish(root, args, &values, report)
}

// Keep the same type, spacing and bars as the printed page. Strip the page
// margins for an inline image, leaving a small inset around the visible ink.
fn trim(image: eframe::egui::ColorImage) -> io::Result<eframe::egui::ColorImage> {
    use eframe::egui::{Rect, pos2};
    let [w, h] = image.resolution();
    let background = image.pixels()[0];
    let (mut left, mut top, mut right, mut bottom) = (w, h, 0, 0);
    for (i, pixel) in image.pixels().iter().enumerate() {
        if *pixel != background {
            left = left.min(i % w);
            right = right.max(i % w + 1);
            top = top.min(i / w);
            bottom = bottom.max(i / w + 1);
        }
    }
    if right <= left || bottom <= top {
        return Err(io::Error::other("No chart marks."));
    }
    let pad = w / 80;
    let region = Rect::from_min_max(
        pos2(
            left.saturating_sub(pad) as f32,
            top.saturating_sub(pad) as f32,
        ),
        pos2((right + pad).min(w) as f32, (bottom + pad).min(h) as f32),
    );
    Ok(image.region(&region, None))
}
