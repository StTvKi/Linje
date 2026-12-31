use super::*;
#[derive(Clone, PartialEq)]
pub(super) struct Part {
    pub(super) line: usize,
    pub(super) nested: bool,
    pub(super) positioning: bool,
    pub(super) weighted: bool,
    pub(super) group: Option<Kind>,
    pub(super) style: String,
    pub(super) props: BTreeMap<String, String>,
    pub(super) story: String,
    body: std::ops::Range<usize>,
}
impl Part {
    fn read(rows: &[source::structure::Line<'_>], line: usize) -> Result<Self, String> {
        let header = rows.get(line.wrapping_sub(1)).ok_or_else(unsupported)?;
        if !matches!(
            header.kind,
            Kind::Box | Kind::Row | Kind::Layers | Kind::Defaults
        ) {
            return Err(unsupported());
        }
        let mut props = BTreeMap::new();
        let mut i = line;
        while let Some(p) = rows.get(i).filter(|p| p.kind == Kind::Property) {
            let (key, value) = p.raw.split_once(':').ok_or_else(unsupported)?;
            if props
                .insert(key.trim().to_ascii_lowercase(), value.trim().to_owned())
                .is_some()
            {
                return Err(unsupported());
            }
            i += 1;
        }
        let nested =
            header.kind == Kind::Box && header.group.is_some() && header.raw.starts_with("  ");
        let mut end = i;
        if header.kind == Kind::Box {
            while rows
                .get(end)
                .is_some_and(|r| r.owner == line && matches!(r.kind, Kind::Markdown | Kind::Fenced))
            {
                end += 1;
            }
        }
        while i < end && rows[i].raw.trim().is_empty() {
            i += 1
        }
        while end > i && rows[end - 1].raw.trim().is_empty() {
            end -= 1
        }
        let story = rows[i..end]
            .iter()
            .map(|r| r.content)
            .collect::<String>()
            .trim_end_matches('\n')
            .to_owned();
        Ok(Self {
            line,
            nested,
            weighted: props.contains_key("weight"),
            positioning: ["at", "x", "y"].iter().any(|k| props.contains_key(*k)),
            group: if header.kind == Kind::Box {
                header
                    .group
                    .and_then(|g| rows.get(g.wrapping_sub(1)))
                    .map(|g| g.kind)
            } else {
                None
            },
            style: if header.kind == Kind::Box {
                header
                    .content
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or_default()
                    .into()
            } else {
                String::new()
            },
            props,
            story,
            body: i..end,
        })
    }
    fn patch(&self, base: &Part, lines: &mut Vec<String>) -> Result<(), String> {
        if self.style != base.style {
            let header = &mut lines[self.line - 1];
            *header = values::named_header(header, &self.style);
        }
        if self.story != base.story {
            let pad = if self.nested { "    " } else { "" };
            let mut text = String::new();
            if base.body.is_empty()
                && base.body.start > 0
                && !lines[base.body.start - 1].trim().is_empty()
            {
                text.push('\n');
            }
            for s in self.story.split('\n') {
                if !s.is_empty() {
                    text.push_str(pad);
                }
                text.push_str(s);
                text.push('\n');
            }
            lines.splice(base.body.clone(), [text]);
        }
        for (k, v) in &self.props {
            let v = v.trim();
            if v == base.get(k) {
                continue;
            }
            if v.contains(['\r', '\n', '\0']) {
                return Err(unsupported());
            }
            if base.props.contains_key(k) {
                let i = (self.line..lines.len())
                    .find(|&i| {
                        lines[i]
                            .split_once(':')
                            .is_some_and(|(key, _)| key.trim().eq_ignore_ascii_case(k))
                    })
                    .ok_or_else(unsupported)?;
                if v.is_empty() {
                    lines.remove(i);
                } else {
                    let key = lines[i].split_once(':').unwrap().0;
                    let end = if lines[i].ends_with('\n') { "\n" } else { "" };
                    lines[i] = format!("{key}: {v}{end}");
                }
            } else if !v.is_empty() {
                if !lines[self.line - 1].ends_with('\n') {
                    lines[self.line - 1].push('\n');
                }
                let pad = if self.nested { "    " } else { "  " };
                lines.insert(self.line, format!("{pad}{k}: {v}\n"));
            }
        }
        Ok(())
    }
    // Keep source addresses in their slots. Exchange the entire payload once,
    // including keys present on both boxes, and explicitly remove stale keys.
    pub(super) fn exchange(&mut self, other: &mut Self) {
        for key in self.props.keys() {
            other.props.entry(key.clone()).or_default();
        }
        for key in other.props.keys() {
            self.props.entry(key.clone()).or_default();
        }
        std::mem::swap(&mut self.weighted, &mut other.weighted);
        std::mem::swap(&mut self.positioning, &mut other.positioning);
        std::mem::swap(&mut self.props, &mut other.props);
        std::mem::swap(&mut self.story, &mut other.story);
        std::mem::swap(&mut self.style, &mut other.style);
    }

    pub(super) fn fixed_height(&self) -> bool {
        let height =
            source::measurements(self.get("size")).map_or(self.get("height"), |(_, h)| h.trim());
        !matches!(height, "" | "auto")
    }

    // A size pair controls both axes. Keep the other axis when reverting one.
    pub(super) fn follow_row(&mut self, axis: &str) {
        if axis == "width" {
            self.weighted = false;
        }
        if let Ok((w, h)) = source::measurements(self.get("size")) {
            let (keep, value) = if axis == "width" {
                ("height", h)
            } else {
                ("width", w)
            };
            let value = value.trim().to_owned();
            self.props.insert("size".into(), String::new());
            // Even 'auto' overrides a non-uniform row distribution.
            if !value.is_empty() || keep == "width" {
                self.props.insert(
                    keep.into(),
                    if value.is_empty() {
                        "auto".into()
                    } else {
                        value
                    },
                );
            }
        }
        for (key, value) in &mut self.props {
            if key == axis || (key == "weight" && axis == "width") {
                value.clear();
            }
        }
    }

    pub(super) fn get(&self, k: &str) -> &str {
        self.props.get(k).map_or("", String::as_str)
    }
}
fn unsupported() -> String {
    tr(
        "Edit this structure in Source to preserve its formatting.",
        "Rediger strukturen i Kilde for å bevare formateringen.",
    )
    .into()
}

pub(super) fn seed(text: &str, a: Action, caret: usize, count: usize) -> (String, usize) {
    if a == Action::Defaults {
        let mut s = text.to_owned();
        s.insert_str(
            text.len() - text.trim_start_matches('\u{feff}').len(),
            "Defaults\n\n",
        );
        return (s, 1);
    }
    let mut s = text.to_owned();
    if matches!(
        a,
        Action::Add | Action::Shape | Action::Appearance | Action::Geometry | Action::Divider
    ) && let Some((end, widths, kind)) = group_insertion(text, caret)
        && (a != Action::Divider || kind == Kind::Layers)
    {
        let line = text[..end].lines().count() + 2;
        s.insert_str(
            end,
            if a == Action::Divider {
                "\n  Box\n    line style: solid\n    height: 0.5\n    fill: black\n\n"
            } else if a == Action::Shape {
                "\n  Box\n    shape: circle\n    width: 30\n    fill: teal\n\n"
            } else {
                "\n  Box\n\n"
            },
        );
        if let Some(offset) = widths {
            s.insert_str(offset, ", auto");
        }
        return (s, line);
    }
    if !s.is_empty() {
        if !s.ends_with('\n') {
            s.push('\n');
        }
        if !s.ends_with("\n\n") {
            s.push('\n');
        }
    }
    let line = s.lines().count() + 1;
    match a {
        Action::Row | Action::Layers => {
            let tag = if a == Action::Row { "Row" } else { "Layers" };
            s.push_str(&format!("{tag}\n\n"));
            for i in 0..count {
                s.push_str("  Box\n");
                if a == Action::Layers && i > 0 {
                    s.push_str("    anchor: middle right\n    width: 50%\n");
                }
                s.push('\n');
            }
            s.push_str(&format!("End {tag}\n"));
        }
        Action::Divider => s.push_str(
            "Box\n  line style: solid\n  width: auto\n  fill: black\n  height: 0.5\n\nEnd Box\n",
        ),
        Action::Shape => s.push_str("Box\n  shape: circle\n  width: 36\n  fill: teal\n\nEnd Box\n"),
        Action::Columns => s.push_str("Box\n  columns: 2\n\nEnd Box\n"),
        _ => s.push_str("Box\n\nEnd Box\n"),
    }
    (s, line)
}

pub(super) fn parts(text: &str, line: usize, a: Action) -> Result<Vec<Part>, String> {
    let rows: Vec<_> = scan(text).collect();
    let mut list = vec![Part::read(&rows, line)?];
    if matches!(a, Action::Row | Action::Layers) {
        for (i, r) in rows
            .iter()
            .enumerate()
            .skip(line)
            .take_while(|(_, r)| r.group == Some(line))
        {
            if r.kind == Kind::Box {
                list.push(Part::read(&rows, i + 1)?);
            }
        }
    }
    Ok(list)
}
pub(super) fn render(
    seed: &str,
    base: &[Part],
    current: &[Part],
    a: Action,
) -> Result<String, String> {
    Ok(render_with_lines(seed, base, current, a)?.0)
}

/// The base headers are stable patch addresses. Inserting even a single
/// property changes the line numbers in Paper, so return the checked map too.
pub(super) fn render_with_lines(
    seed: &str,
    base: &[Part],
    current: &[Part],
    a: Action,
) -> Result<(String, Vec<usize>), String> {
    let current = &current[..base.len()];
    let mut lines: Vec<_> = seed.split_inclusive('\n').map(String::from).collect();
    for (b, c) in base.iter().zip(current).rev() {
        c.patch(b, &mut lines)?;
    }
    let s = lines.concat();
    let locations = if s != seed {
        let after = parts(&s, base[0].line, a)?;
        if after.len() != current.len()
            || current.iter().zip(&after).any(|(c, n)| {
                c.style != n.style
                    || c.story.trim_end() != n.story.trim_end()
                    || c.props.iter().any(|(k, v)| v.trim() != n.get(k))
            })
        {
            return Err(unsupported());
        }
        after.iter().map(|p| p.line).collect()
    } else {
        base.iter().map(|p| p.line).collect()
    };
    Ok((s, locations))
}

pub(in crate::editor) fn image_size(
    text: &str,
    line: usize,
    fit: &str,
    height: &str,
) -> io::Result<String> {
    let orig = Part::read(&scan(text).collect::<Vec<_>>(), line).map_err(io::Error::other)?;
    let mut part = orig.clone();
    part.props.insert("fit".into(), fit.into());
    part.props.insert("image height".into(), height.into());
    render(text, &[orig], &[part], Action::Add).map_err(io::Error::other)
}
