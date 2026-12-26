use super::elements::{Element, Index};
use crate::{
    markdown,
    paper::{self, Paper},
    source::{self, Frame, MM, Rect},
};
use serde_json::{Value, json};
use std::io::{self, Error};

pub(super) fn mm(v: f64) -> f64 {
    (v / MM * 1000.).round() / 1000.
}
pub(super) fn rect(r: Rect) -> Value {
    json!([mm(r.x), mm(r.y), mm(r.w), mm(r.h)])
}
pub(super) fn hex(c: source::Color) -> String {
    format!("{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

fn typography(f: &Frame) -> Value {
    let headings: Vec<_> = (1..=6)
        .map(|n| markdown::metrics(f.sizes, n, false).0)
        .collect();
    json!({"font":f.sizes.body,"body":f.body.name,"headings":f.headings.name,"heading_sizes":headings,
        "columns":f.columns,"column_width":mm(f.column_width()),"gap":mm(f.gap),"pad":mm(f.pad),"vertical":f.vertical})
}

fn page_number(args: &Value, paper: &Paper) -> io::Result<Option<usize>> {
    let page = args["page"].as_u64().map(|p| p as usize);
    if page.is_some_and(|p| p > paper.pages) {
        return Err(Error::other(format!(
            "Choose page 1 through {}.",
            paper.pages
        )));
    }
    Ok(page)
}

pub(super) fn geometry(
    src: &str,
    paper: &Paper,
    args: &Value,
    report: &mut Value,
) -> io::Result<()> {
    let index = Index::new(src);
    let selected = args["element"]
        .as_str()
        .map(|id| index.find(id))
        .transpose()?;
    let page = page_number(args, paper)?.or_else(|| selected.is_none().then_some(1));
    let mut elements = Vec::new();
    let mut bottom = 0_f64;
    for b in &paper.blocks {
        if page.is_some_and(|n| n != b.page + 1) {
            continue;
        }
        bottom = bottom.max(b.group_rect.y + b.group_rect.h);
        let f = &b.frame;
        if selected.is_some_and(|e| !e.matches(f.line, b.group_line)) {
            continue;
        }
        let Some(element) = index.get(f.line) else {
            continue;
        };
        let (count, height, width) = b.text_metrics();
        let mut item = json!({
            "id":element.id(),"line":f.line,"page":b.page+1,"bounds":rect(f.rect),
            "paths":f.art.paths.len(),"repeat":f.art.repeat,"gradient":f.art.gradient,
            "auto_height":f.auto_height,"shape":if f.line_style.is_some(){"line".to_string()}else{format!("{:?}",f.shape).to_lowercase()},
            "rotation":f.rotation,"text_rotation":f.text_rotation,"opacity":f.opacity,
            "fill":f.fill.map(hex),"ink":hex(f.text_color(false)),"heading_ink":hex(f.text_color(true)),
            "overflow":b.hidden_lines>0,"hidden_lines":b.hidden_lines,"lines":count,"content_height":mm(height),"max_line_width":mm(width),
        });
        if f.line_style.is_none() {
            item["text_area"] = rect(f.rect.inset(&f.insets()));
            item["type"] = typography(f);
        }
        if b.group_line != f.line
            && let Some(group) = index.get(b.group_line)
        {
            item["group"] = json!(group.id());
            item["group_bounds"] = rect(b.group_rect);
        }
        elements.push(item);
    }
    if selected.is_some() && elements.is_empty() && report["valid"] == true {
        return Err(Error::other("No rendered fragment for this selection."));
    }
    report["units"] = json!("mm");
    report["width"] = json!(mm(paper.sheet.width));
    report["height"] = json!(mm(paper.sheet.height));
    if let Some(n) = page {
        report["page"] = json!(n);
        report["space_to_bottom"] = json!(mm(paper.sheet.height - bottom));
    }
    report["elements"] = Value::Array(elements);
    Ok(())
}

fn first<'a>(paper: &'a Paper, e: &Element, page: Option<usize>) -> io::Result<&'a paper::Block> {
    paper
        .blocks
        .iter()
        .find(|b| e.matches(b.frame.line, b.group_line) && page.is_none_or(|p| p == b.page + 1))
        .ok_or_else(|| Error::other("No rendered fragment for this selection."))
}

pub(super) fn measurement(
    src: &str,
    paper: &Paper,
    args: &Value,
    report: &mut Value,
) -> io::Result<()> {
    let mut frame = if let Some(id) = args["element"].as_str() {
        let index = Index::new(src);
        let e = index.find(id)?;
        if !matches!(e.kind, "story" | "box") {
            return Err(Error::other("Choose a box or story."));
        }
        first(paper, e, None)?.frame.clone()
    } else {
        if args.get("width").is_none() || args.get("path").is_some() || args.get("source").is_some()
        {
            return Err(Error::other(
                "Use width alone or supply element with a document.",
            ));
        }
        paper
            .blocks
            .first()
            .ok_or_else(|| Error::other("Missing measurement frame."))?
            .frame
            .clone()
    };
    let length = |key: &str| args[key].as_f64().map(|v| v * MM);
    if let Some(width) = length("width") {
        frame.rect.w = width;
    }
    let constrained = args["height"].is_number() || args["element"].is_string();
    if let Some(h) = length("height") {
        frame.rect.h = h;
    }
    if let Some(font) = args["font"].as_f64() {
        frame.sizes.body = font;
    }
    if let Some(name) = args["family"].as_str() {
        let family = source::fonts::Family::parse(name).map_err(Error::other)?;
        if frame.headings_follow_body {
            frame.headings = family;
        }
        frame.body = family;
    }
    if let Some(n) = args["columns"].as_u64() {
        frame.columns = n as usize;
    }
    if let Some(pad) = length("pad") {
        frame.pad = pad;
    }
    if let Some(gap) = length("gap") {
        frame.gap = gap;
    }
    let text = args["text"].as_str().unwrap();
    if text.len() > super::documents::MAX_SOURCE {
        return Err(Error::other("Text exceeds 4 MiB."));
    }
    let measurement = paper::measure(&frame, text, constrained).map_err(Error::other)?;
    let inset = frame.insets();
    report["type"] = typography(&frame);
    report["lines"] = json!(measurement.lines);
    report["max_line_width"] = json!(mm(measurement.width));
    report["content_height"] = json!(mm(measurement.height));
    report["height"] = json!(mm(measurement.height + inset.top + inset.bottom));
    report["width"] = json!(mm(frame.rect.w));
    report["fits"] = json!(measurement.fits);
    if constrained {
        report["available_height"] = json!(mm(frame.rect.h));
    }
    Ok(())
}

pub(super) fn crop(src: &str, paper: &Paper, args: &Value) -> io::Result<(usize, Rect)> {
    let page = page_number(args, paper)?;
    let sheet = paper.sheet;
    let element = args["element"].as_str();
    let region = args["region"].as_array();
    if element.is_some() && region.is_some() || element.is_none() && args.get("padding").is_some() {
        return Err(Error::other("Use region or element with optional padding."));
    }
    let (page, area) = if let Some(id) = element {
        let index = Index::new(src);
        let e = index.find(id)?;
        let b = first(paper, e, page)?;
        let r = if e.line == b.group_line {
            b.group_rect
        } else {
            b.frame.rect
        };
        let pad = args["padding"].as_f64().unwrap_or(0.) * MM;
        let x = (r.x - pad).max(0.);
        let y = (r.y - pad).max(0.);
        (
            b.page + 1,
            Rect {
                x,
                y,
                w: (r.x + r.w + pad).min(sheet.width) - x,
                h: (r.y + r.h + pad).min(sheet.height) - y,
            },
        )
    } else {
        let r = if let Some(values) = region {
            let point = |i: usize| values[i].as_f64().unwrap() * MM;
            Rect {
                x: point(0),
                y: point(1),
                w: point(2),
                h: point(3),
            }
        } else {
            Rect {
                x: 0.,
                y: 0.,
                w: sheet.width,
                h: sheet.height,
            }
        };
        (page.unwrap_or(1), r)
    };
    if area.w < 0.01 * MM
        || area.h < 0.01 * MM
        || area.x + area.w > sheet.width + 0.001
        || area.y + area.h > sheet.height + 0.001
        || area.h > 4096. * area.w
    {
        return Err(Error::other(
            "Choose a positive region inside the sheet. Add padding for a narrow selection.",
        ));
    }
    Ok((page, area))
}
