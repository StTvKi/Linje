use super::{elements, layout, patch};
use crate::{EXAMPLE, file_io, paper::Paper, source, title};
pub(super) use ark_desktop::mcp::MAX_SOURCE;
use ark_desktop::mcp::{read, resolve, save, text};
use serde_json::{Value, json};
use std::{
    io::{self, Error},
    path::Path,
};
fn guide(root: &Path, template: Option<&str>) -> Value {
    let mut info = json!({
        "workspace":root,
        "workflow":"Write the requested text and design in Linje Layout source. Use existing folders in the workspace. Validate and preview source, save_document to a .layout, then export_pdf with the saved path and revision. Use a new name unless updating a known revision.",
        "editing":"Use inspect_document for revision-specific IDs and source ranges. Select one element to read its source. get_layout returns page 1 by default or all fragments of an element. Bounds are [x,y,width,height] in mm from the top left. Use preview with region or element and optional padding for a close-up. measure_text takes Markdown text and width in mm, or inherits settings from a box or story with path or source. For a split story, fits checks the first fragment. Use a dry run to check reflow across pages.",
        "patch":"For an existing .layout, use its path and revision with changes and dry_run: true. Check valid, issues and comparison. Repeat without dry_run to save. Refresh IDs after every write. Combine set, remove and unique find/replace in one change per element. For boxes use delete: true, insert_before/after with one sibling Box in source form, or move_before/after with a sibling ID.",
        "patch_example":{"path":"Draft.layout","revision":"from inspect_document","dry_run":true,"changes":[{"element":"box-12","set":{"font":14,"fill":"mint"},"find":"Morning","replace":"Friday morning"}]},
        "syntax":"Plain Markdown supports headings, paragraphs, lists, emphasis and code. Separate stories with Box. Put properties immediately under each header with two spaces per level and a blank line before prose. End Box resumes document defaults. Use one Defaults at the top. Define Style Name before content and reuse with Box Name. Defaults, Row or Layers, named style and local properties apply in order.",
        "vector":"Group filled paths in a named Style. Coordinates run from 0 to 100. M x y starts a figure, L draws a line, C takes two control points and an endpoint, Z closes. Separate colors with semicolons. Use shape for clipping and rotation for the group.",
        "vector_example":"Style Ridge\n  gradient: navy teal\n  path: gold M 0 100 L 50 0 L 100 100 Z\n\nBox Ridge\n  size: 120, 40\n  repeat: 3, 1",
        "live":"Share open text and selection in Settings. Use read_open_document and propose_open_edit with live_revision. Wait for local review.",
        "shared_values":"Define $name: literal under Defaults. Names begin with an ASCII letter followed by letters, digits, underscores or hyphens, ignoring case. Use $name as the entire value of a supported property. No aliases or substitution in Markdown, image paths or legacy lines. Inspect Defaults and patch its lowercase $name to update all references.",
        "shared_properties":source::PROPERTIES.iter().filter(|key| source::values::supported(key)).collect::<Vec<_>>(),
        "shared_example":"Defaults\n  $brand: teal\n  ink: $brand\n\nBox\n  border: $brand\n  pad: 6\n\nWelcome",
        "typography":"font sets body size. Use h1 through h6 for individual Markdown heading sizes in Defaults, Row, Layers, Style or Box. Set 5 to 120 points. Omit a size to inherit it. Use h1: auto to scale with the local body again. At 11 pt, automatic heading sizes are 23, 15.5, 12, 11, 11 and 11 pt.",
        "layout":"A4 portrait and single page by default. Choose mode: flow for longer documents. Geometry is in mm, type in points. Omit coordinates, width and height for automatic placement. Use Row with independent Box children and End Row. Use weight: 2 for a larger share or columns: 2 for one continuous story. Use pad: 5 for inset cards. Colors leave placement unchanged. Use image: photo.jpg with a local PNG, JPEG or WebP relative to the .layout path.",
        "layers":"Use Layers with independent Box children and End Layers for intentional overlap. Order is back to front. No nesting or page splits. On each child use width in mm or percent (default full), anchor (default top left) and optional offset: -4, 2 in mm (right, down). Automatic height reserves the tallest box plus any vertical overhang. Stay within the width and any fixed height. Use Row for weight or widths. Check that foreground boxes leave important text visible.",
        "anchors":source::ANCHORS,
        "image_accessibility":"On the same Box as image, use image alt: A boat beside the pier or image decorative: yes. Use a single plain line in the document language. Omit both only for undecided images. inspect_document reports image_alt and image_decorative.",
        "opacity":"Use opacity: 70% on a Box, Style, Row, Layers or Defaults. Range 0% to 100%, default 100%. Each box composites as a unit including text, image and trim. Use a separate text box over a translucent panel for solid type.",
        "layers_example":"Layers\n  Box\n    fill: navy\n    pad: 10\n\n    **Open studio**\n\n  Box\n    width: 30%\n    anchor: middle right\n    offset: -4, 0\n    opacity: 80%\n    fill: gold\n    align: center\n    pad: 4\n\n    **Friday**\n\nEnd Layers",
        "lines":"Use an empty Box on its own or in Layers with line style: solid, dashed or dotted. Set fill for color, width: auto for the margins or full group width and height for thickness in mm (default 0.5). Close with End Box.",
        "size":"Size takes width, height in mm. Use size: auto, 50 or size: , 50 for flexible width. Use size: 80, auto or size: 80, for flexible height. Both can be auto.",
        "labels":"Use shape: arrow (points right) or shape: star (five points). Rotation in degrees turns the shape and label clockwise together. Use text rotation: upright to keep the label level, or text rotation: -15 for an extra tilt relative to the shape. Use text direction: vertical to stack upright letters, horizontal for ordinary lines. Shapes and rotated labels stay on one page. Keep labels short.",
        "shape_example":"Row\n  Box\n    shape: arrow\n    rotation: -15\n    fill: teal\n\n    Go\n\n  Box\n    shape: star\n    fill: gold\n    rotation: 15\n    text rotation: upright\n\n    New\n\n  Box\n    text direction: vertical\n\n    Down\nEnd Row",
        "example":"Defaults\n  mode: flow\n  margin: 16\n\n# A day by the sea\n\nRow\n  pad: 5\n\n  Box\n    fill: mint\n\n    **Morning**\n    Meet at the pier.\n\n  Box\n    fill: sand\n\n    **Afternoon**\n    Walk along the coast.\n\nEnd Row\n",
        "properties":source::PROPERTIES,
        "colors":source::COLORS.iter().map(|(name,_)| name).collect::<Vec<_>>(),
        "font_choices":"Use body and headings with a name from the listed fonts. A family follows Markdown emphasis and heading weight. A named face fixes the style. Use headings: auto to follow body. Helvetica and Times remain aliases for Helvetica Neue and Times New Roman. Restart the server after installing fonts.",
        "fonts":source::fonts::names().collect::<Vec<_>>(),
        "paper":source::PAPERS.iter().map(|p| p.name).collect::<Vec<_>>(),
        "shapes":source::SHAPES.iter().map(|(name,_)| name).collect::<Vec<_>>()
    });
    if let Some(name) = template {
        info["source"] = json!(match name {
            "Tour" => EXAMPLE,
            "Corporate" => include_str!("../../templates/Corporate.layout"),
            "Editorial" => include_str!("../../templates/Editorial.layout"),
            "Minimal" => include_str!("../../templates/Minimal.layout"),
            _ => unreachable!(),
        });
    }
    text(info)
}

pub(super) fn call(root: &Path, name: &str, args: &Value) -> io::Result<Value> {
    let arg = |key: &str| args[key].as_str();
    if name == "guide" {
        return Ok(guide(root, arg("template")));
    }
    if name == "fill_template" {
        return ark_desktop::mcp::fields::fill(root, args, &["layout", "folio"], |op, data| {
            call(root, op, data)
        });
    }
    let saving = name == "save_document";
    let patching = name == "patch_document";
    let extensions = if saving || patching {
        &["layout", "folio"][..]
    } else {
        crate::native::SOURCE_TYPES
    };
    let path = arg("path")
        .map(|s| resolve(root, s, extensions))
        .transpose()?;
    let revision = arg("revision");
    let mut report = json!({});
    let source = if name == "measure_text" && arg("element").is_none() {
        if revision.is_some() {
            return Err(Error::other("Use revision with a saved element."));
        }
        "Box".to_string()
    } else if let Some(source) = arg("source") {
        if source.len() > MAX_SOURCE {
            return Err(Error::other(
                "Linje Layout MCP accepts up to 4 MiB of source.",
            ));
        }
        if !saving && revision.is_some() {
            return Err(Error::other(
                "To check a saved revision, omit inline source.",
            ));
        }
        source.to_owned()
    } else {
        let file = path
            .as_deref()
            .ok_or_else(|| Error::other("Provide source or path."))?;
        let (contents, current) = read(file)?;
        let token = current.token();
        if revision.is_some_and(|r| r != token) {
            return Err(file_io::changed());
        }
        report["path"] = json!(file);
        report["revision"] = json!(token);
        if name == "read_document" {
            report["source"] = json!(contents);
            return Ok(text(report));
        }
        contents
    };
    let base = root.join("Untitled.layout");
    let document = Some(path.as_deref().unwrap_or(&base));
    let mut paper = Paper::layout_at(&source, document, None);
    if name == "measure_text" {
        layout::measurement(&source, &paper, args, &mut report)?;
        return Ok(text(report));
    }
    let source = if patching {
        let changes = args["changes"].as_array().unwrap();
        let updated = patch::apply(&source, changes)?;
        let next = Paper::layout_at(&updated, document, Some(&paper));
        report["comparison"] = patch::comparison(&paper, &next, changes);
        report["dry_run"] = json!(args["dry_run"] == true);
        report["saved"] = json!(false);
        paper = next;
        updated
    } else {
        source
    };
    report["pages"] = json!(paper.pages);
    report["sheet"] = json!(paper.sheet.dimensions());
    report["words"] = json!(paper.words);
    report["boxes"] = json!(paper.boxes);
    let mut issues: Vec<_> = paper
        .issues
        .iter()
        .map(|i| json!({"line":i.line,"message":i.message}))
        .collect();
    if issues.is_empty() && paper.blocks.is_empty() {
        issues.push(json!({"line":1,"message":"Add a story, shape or image."}));
    }
    report["valid"] = json!(issues.is_empty());
    if !issues.is_empty() {
        report["issues"] = Value::Array(issues);
    }
    if name == "inspect_layout" {
        let mut measured = json!({"valid":report["valid"],"pages":paper.pages});
        layout::geometry(&source, &paper, args, &mut measured)?;
        report["layout"] = measured;
        return Ok(text(report));
    }
    match name {
        "inspect_document" => elements::inspect(&source, &paper, args, &mut report)?,
        "get_layout" => layout::geometry(&source, &paper, args, &mut report)?,
        _ => (),
    }
    if matches!(name, "inspect_document" | "get_layout") {
        return Ok(text(report));
    }
    if report["valid"] == false {
        let mut result = text(report);
        result["isError"] = json!(true);
        return Ok(result);
    }
    match name {
        "validate" => (),
        "patch_document" if report["dry_run"] == true => (),
        "preview" => {
            let (page, area) = layout::crop(&source, &paper, args)?;
            let width = args["width"].as_u64().unwrap_or(900) as usize;
            let image = paper.preview_region(page - 1, width, area);
            let [w, h] = image.resolution();
            report["pixels"] = json!([w, h]);
            report["region"] = layout::rect(area);
            report["page"] = json!(page);
            return ark_desktop::mcp::image(report, image);
        }
        "save_document" | "patch_document" => {
            if patching {
                report["saved"] = json!(true);
            }
            let file = path.as_deref().unwrap();
            report["revision"] = json!(save(file, source.as_bytes(), revision)?);
            report["path"] = json!(file);
        }
        "export_pdf" => {
            let destination = match arg("pdf_path") {
                Some(s) => resolve(root, s, &["pdf"])?,
                None => path
                    .as_deref()
                    .ok_or_else(|| Error::other("Provide pdf_path for inline export."))?
                    .with_extension("pdf"),
            };
            if path
                .as_ref()
                .is_some_and(|p| file_io::same_path(p, &destination))
            {
                return Err(Error::other("Choose a separate .pdf destination."));
            }
            let bytes = paper.pdf_with(
                &title(path.as_deref().unwrap_or(&destination)),
                ark_desktop::mcp::pdf_profile(root, args)?,
            )?;
            report["pdf_revision"] = json!(save(&destination, &bytes, arg("pdf_revision"))?);
            report["pdf_path"] = json!(destination);
            report["bytes"] = json!(bytes.len());
        }
        _ => unreachable!(),
    }
    Ok(text(report))
}
