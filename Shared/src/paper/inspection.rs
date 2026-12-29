//! Inspect the final display list. Coordinates and bounds are in page space.
use super::*;
use serde_json::{Value, json};

impl Paper {
    /// One-based physical pages after pagination. Count repeated titles and
    /// exclude unused definitions, empty lists and markers in code samples.
    pub fn inspect_structure(&self) -> Value {
        let generated = &self.generated_pages;
        let mut titles = Vec::new();
        if generated.cover_count > 0 {
            titles.push(json!({
                "number": generated.cover_number, "first_page": 1,
                "last_page": generated.cover_count,
            }));
        }
        for (pages, number) in &generated.titles {
            titles.push(json!({
                "number": number, "first_page": pages.start + 1, "last_page": pages.end,
            }));
        }
        let contents: std::collections::BTreeSet<_> = generated
            .contents
            .clone()
            .chain(generated.placed_contents.keys().copied())
            .map(|page| page + 1)
            .collect();
        json!({"title_pages": titles, "contents_pages": contents})
    }

    pub fn inspect_layout(&self, number: usize) -> std::io::Result<Value> {
        let index = number
            .checked_sub(1)
            .filter(|&n| n < self.pages.len())
            .ok_or_else(|| std::io::Error::other("Page outside the document."))?;
        let g = self.geometry;
        let mm = |v: f64| (v * 25.4 / 72. * 100.).round() / 100.;
        let mut elements = Vec::new();
        let mut bottom = g.top;
        let mut outside = 0;
        let mut put = |mut data: Value, x: f64, y: f64, w: f64, h: f64| {
            data["bounds"] = json!({"x":mm(x),"y":mm(y),"width":mm(w),"height":mm(h)});
            if x < -0.5 || y < -0.5 || x + w > g.width + 0.5 || y + h > g.height + 0.5 {
                data["outside_page"] = json!(true);
                outside += 1;
            }
            if y < g.bottom && y + h > g.top {
                bottom = bottom.max((y + h).min(g.bottom))
            }
            elements.push(data);
        };
        #[cfg(feature = "pdf-covers")]
        if self.cover_at(index).is_some() {
            put(json!({"kind":"pdf_cover"}), 0., 0., g.width, g.height);
        }
        #[cfg(feature = "pdf-covers")]
        if let Some((_, x, y, scale)) = self.sheet(index) {
            put(
                json!({"kind":"pdf_page"}),
                x,
                y,
                g.width * scale,
                g.height * scale,
            );
        }
        for mark in &self.pages[index].0 {
            match mark {
                Mark::Text {
                    x, baseline, line, ..
                } => {
                    #[cfg(windows)]
                    let text = line.logical_text.as_str();
                    #[cfg(target_os = "macos")]
                    let text = line.logical_text.as_deref();
                    put(
                        json!({
                            "kind":"text","text":text,"source_offset":line.source,
                            "base_font":line.base_face.font_names()[0],"base_size_pt":line.base_size,
                            "tracking":line.tracking,"automatic_hyphen":line.ends_with_hyphen(),
                            "formulas":line.formulas.len(),"baseline":mm(*baseline)
                        }),
                        *x,
                        baseline - line.ascent,
                        line.width,
                        line.ascent + line.descent,
                    );
                }
                Mark::Rect { x, y, w, h, .. } => put(json!({"kind":"rectangle"}), *x, *y, *w, *h),
                Mark::Image {
                    x, y, w, h, alt, ..
                } => put(json!({"kind":"image","alt":alt}), *x, *y, *w, *h),
                Mark::Diagram {
                    x,
                    y,
                    scale,
                    diagram,
                } => put(
                    json!({"kind":"diagram"}),
                    *x,
                    *y,
                    scale * diagram.width,
                    scale * diagram.height,
                ),
                Mark::ChapterDestination { .. } => {}
                Mark::Destination { x, y, heading } => {
                    put(json!({"kind":"heading","id":heading}), *x, *y, 0., 0.)
                }
                Mark::NoteDestination { x, y, number } => {
                    let entry = self.notes.entries.get(number);
                    let end =
                        entry.is_some_and(|e| e.placement != crate::document::NotePlacement::Page);
                    put(
                        json!({"kind": if end {"endnote"} else {"footnote"}, "number":number,
                        "id":entry.map(|e| &e.id), "label":entry.map(|e| &e.label),
                        "placement":entry.map(|e| e.placement)}),
                        *x,
                        *y,
                        0.,
                        0.,
                    )
                }
                Mark::Jump { heading, y, height } => put(
                    json!({"kind":"contents_link","target":heading}),
                    g.left,
                    *y,
                    g.content(),
                    *height,
                ),
            }
        }
        let headings: Vec<_> = self
            .outline
            .iter()
            .filter(|h| h.page == index)
            .map(|h| json!({"title":h.title,"level":h.level}))
            .collect();
        Ok(
            json!({"units":"mm","page":number,"pages":self.page_count(),"width":mm(g.width),"height":mm(g.height),
        "region":if index<self.generated_pages.cover_count{"cover"}else if self.generated_pages.contents.contains(&index){"contents"}else{"body"},
        "content_bounds":{"x":mm(g.left),"y":mm(g.top),"width":mm(g.content()),"height":mm(g.bottom-g.top)},
        "space_to_bottom":mm(g.bottom-bottom),"outside_page":outside,"headings":headings,"elements":elements}),
        )
    }
}

#[test]
fn layout_coordinates_follow_composed_pages() {
    let doc = Document::from_markdown("# Første\n\nText with **bold**.");
    let paper = Paper::compose(
        &doc,
        &crate::markdown::parse(&doc.text, None),
        "Today",
        None,
        None,
    );
    let info = paper.inspect_layout(1).unwrap();
    assert_eq!(info["width"], 210.);
    assert!(
        info["headings"][0]["title"]
            .as_str()
            .unwrap()
            .contains("Første")
    );
    assert!(
        info["elements"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["kind"] == "text" && e["bounds"]["height"].as_f64().unwrap() > 0.)
    );
    assert!(paper.inspect_layout(0).is_err() && paper.inspect_layout(2).is_err());
}
