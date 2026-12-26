//! IDs name a source header (or the first line of an implicit story) in one revision.
use crate::{
    paper::Paper,
    source::{Kind::*, structure},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, HashMap},
    io::{self, Error},
    ops::Range,
};

pub(super) struct Element {
    pub kind: &'static str,
    pub line: usize,
    pub last: usize,
    pub group: Option<usize>,
    pub range: Range<usize>,
    pub properties: Range<usize>,
    pub body_end: usize,
}

impl Element {
    pub fn id(&self) -> String {
        format!("{}-{}", self.kind, self.line)
    }
    pub fn matches(&self, line: usize, group: usize) -> bool {
        self.line == line || self.line == group
    }
}

pub(super) struct Index {
    pub items: Vec<Element>,
}

impl Index {
    pub fn new(src: &str) -> Self {
        let mut items: Vec<Element> = Vec::new();
        let mut group: Option<usize> = None;
        let mut current: Option<usize> = None;
        let mut offset = 0;
        for (i, entry) in structure::scan(src).enumerate() {
            let line = i + 1;
            let start = offset;
            offset += entry.raw.len();
            let kind = match entry.kind {
                Defaults => Some("defaults"),
                Style => Some("style"),
                Row => Some("row"),
                Layers => Some("layers"),
                Box | Legacy => Some("box"),
                Markdown | Fenced
                    if entry.owner == 0
                        && !entry.content.trim().is_empty()
                        && current.is_none_or(|n| items[n].kind != "story") =>
                {
                    Some("story")
                }
                _ => None,
            };
            if let Some(kind) = kind {
                let start = if i == 0 {
                    src.len() - src.trim_start_matches('\u{feff}').len()
                } else {
                    start
                };
                let props = if kind == "story" { start } else { offset };
                current = Some(items.len());
                if matches!(entry.kind, Row | Layers) {
                    group = current;
                }
                items.push(Element {
                    kind,
                    line,
                    last: line,
                    group: entry.group.filter(|&n| n != line),
                    range: start..offset,
                    properties: props..props,
                    body_end: offset,
                });
            }
            if let Some(n) = group {
                items[n].range.end = offset;
                items[n].last = line;
            }
            if matches!(entry.kind, EndRow | EndLayers) {
                group = None;
                current = None;
                continue;
            }
            if let Some(n) = current {
                let item = &mut items[n];
                item.range.end = offset;
                item.last = line;
                if entry.kind == Property {
                    item.properties.end = offset;
                }
                if entry.kind == EndBox {
                    current = None;
                } else {
                    item.body_end = offset;
                }
            }
        }
        Self { items }
    }
    pub fn find(&self, id: &str) -> io::Result<&Element> {
        id.rsplit_once('-')
            .and_then(|(kind, n)| {
                let line = n.parse::<usize>().ok()?;
                self.get(line).filter(|e| e.kind == kind && e.id() == id)
            })
            .ok_or_else(|| {
                Error::other(format!(
                    "Unknown element '{id}'. Inspect the current revision."
                ))
            })
    }
    pub fn get(&self, line: usize) -> Option<&Element> {
        self.items
            .binary_search_by_key(&line, |e| e.line)
            .ok()
            .map(|n| &self.items[n])
    }
}

pub(super) fn inspect(
    src: &str,
    paper: &Paper,
    args: &Value,
    report: &mut Value,
) -> io::Result<()> {
    let index = Index::new(src);
    let selected = args["element"]
        .as_str()
        .map(|s| index.find(s))
        .transpose()?;
    let offset = args["offset"].as_u64().unwrap_or(0) as usize;
    let limit = args["limit"].as_u64().unwrap_or(100) as usize;
    if selected.is_some() && (args.get("limit").is_some() || args.get("offset").is_some()) {
        return Err(Error::other("Use element or pagination separately."));
    }
    let mut pages = HashMap::new();
    let mut frames = HashMap::new();
    for b in &paper.blocks {
        frames.entry(b.frame.line).or_insert(&b.frame);
        for line in [b.frame.line, b.group_line] {
            let span = pages.entry(line).or_insert([b.page + 1; 2]);
            span[1] = b.page + 1;
        }
    }
    if selected.is_none() {
        let mut fonts = BTreeSet::new();
        let mut colors = BTreeSet::new();
        for f in frames.values() {
            if f.line_style.is_none() {
                fonts.extend([f.body.name, f.headings.name]);
                colors.extend([f.text_color(false), f.text_color(true)]);
            }
            colors.extend(
                [
                    f.fill,
                    f.decoration.border,
                    f.decoration.accent,
                    f.cell_background.map(|(_, c)| c),
                ]
                .into_iter()
                .flatten(),
            );
        }
        report["fonts"] = json!(fonts);
        report["colors"] = json!(
            colors
                .into_iter()
                .map(super::layout::hex)
                .collect::<Vec<_>>()
        );
    }
    let mut results = Vec::new();
    let slice = if let Some(e) = selected {
        std::slice::from_ref(e)
    } else {
        let start = offset.min(index.items.len());
        &index.items[start..(start + limit).min(index.items.len())]
    };
    for e in slice {
        let raw = &src[e.range.clone()];
        let mut info = json!({"id":e.id(),"kind":e.kind,"line":e.line,"end_line":e.last});
        if let Some(span) = pages.get(&e.line) {
            info["pages"] = json!(span);
        }
        if let Some(parent) = e.group.and_then(|n| index.get(n)) {
            info["group"] = json!(parent.id());
        }
        if e.kind != "story" {
            info["header"] = json!(raw.lines().next().unwrap_or("").trim());
        }
        if !e.properties.is_empty() {
            info["properties"] = json!(
                src[e.properties.clone()]
                    .lines()
                    .map(str::trim)
                    .collect::<Vec<_>>()
            );
        }
        if let Some(f) = frames.get(&e.line) {
            info["excerpt"] = json!(f.text.trim().chars().take(90).collect::<String>());
            if let Some((_, file)) = &f.image.file {
                info["image"] = json!(file);
                info["image_alt"] = json!(f.image.alt.as_deref().filter(|s| !s.is_empty()));
                info["image_decorative"] = json!(f.image.alt.as_deref() == Some(""));
            }
            if let Some(markup) = paper.markup.get(&e.line) {
                let headings: Vec<_> = markup
                    .headings()
                    .map(|(level, range)| {
                        let title: String = f.text[range].trim().chars().take(140).collect();
                        json!({"level":level,"text":title})
                    })
                    .collect();
                if !headings.is_empty() {
                    info["headings"] = json!(headings);
                }
            }
        }
        if selected.is_some() {
            info["source"] = json!(raw);
        }
        results.push(info);
    }
    report["total"] = json!(index.items.len());
    if selected.is_none() && offset.saturating_add(limit) < index.items.len() {
        report["next_offset"] = json!(offset + limit);
    }
    report["elements"] = Value::Array(results);
    Ok(())
}
