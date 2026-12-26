//! Resolve every edit against the same source, then splice once in byte order.
use super::elements::{Element, Index};
use crate::{
    paper::Paper,
    source::{self, Kind, structure},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashSet},
    io::{self, Error},
    ops::Range,
};

struct Edit {
    range: Range<usize>,
    value: String,
    story: Option<Range<usize>>,
}

fn properties(src: &str, e: &Element, change: &Value, nl: &str) -> io::Result<Edit> {
    let header = &src[e.range.start..e.properties.start];
    if e.kind == "story"
        || structure::scan(header.trim_start())
            .next()
            .is_some_and(|l| l.kind == Kind::Legacy)
    {
        return Err(Error::other("Use a modern header to edit properties."));
    }
    let mut updates = BTreeMap::new();
    for (key, value) in change["set"].as_object().into_iter().flatten() {
        let v = value
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| value.to_string());
        if v.trim().is_empty() || v.contains(['\r', '\n']) {
            return Err(Error::other("Use one nonempty value per property."));
        }
        updates.insert(key.as_str(), Some(v));
    }
    for key in change["remove"].as_array().into_iter().flatten() {
        if updates.insert(key.as_str().unwrap(), None).is_some() {
            return Err(Error::other("Repeated property in patch."));
        }
    }
    if updates.is_empty()
        || updates.keys().any(|k| {
            !source::PROPERTIES.contains(k)
                && !(e.kind == "defaults"
                    && source::values::valid_name(k)
                    && k.to_ascii_lowercase() == **k)
        })
    {
        return Err(Error::other(
            "Use lowercase property names or $names in Defaults.",
        ));
    }
    let mut value = String::new();
    if !header.ends_with('\n') {
        value.push_str(nl);
    }
    let mut found = HashSet::new();
    for raw in src[e.properties.clone()].split_inclusive('\n') {
        if let Some((k, old)) = raw.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            if let Some(update) = updates.get(key.as_str()) {
                if !found.insert(key) {
                    return Err(Error::other(
                        "Multiple definitions of the requested property.",
                    ));
                }
                if let Some(new) = update {
                    value.push_str(k);
                    value.push(':');
                    let end = old.trim_end().len();
                    let start = old.len() - old.trim_start().len();
                    value.push_str(&old[..start.min(end)]);
                    value.push_str(new);
                    value.push_str(&old[end..]);
                }
                continue;
            }
        }
        value.push_str(raw);
    }
    let indent = if e.group.is_some() { "    " } else { "  " };
    for (key, v) in updates {
        if found.contains(key) {
            continue;
        }
        let Some(v) = v else {
            return Err(Error::other(format!("No local '{key}' to remove.")));
        };
        if !value.is_empty() && !value.ends_with('\n') {
            value.push_str(nl);
        }
        value.push_str(&format!("{indent}{key}: {v}{nl}"));
    }
    Ok(Edit {
        range: e.properties.clone(),
        value,
        story: None,
    })
}

fn insert(src: &str, at: usize, raw: &str, nl: &str) -> Edit {
    let mut value = String::new();
    if at > 0 && !src[..at].ends_with(['\n', '\u{feff}']) {
        value.push_str(nl);
    }
    value.push_str(raw);
    if !raw.ends_with('\n') {
        value.push_str(nl);
    }
    Edit {
        range: at..at,
        value,
        story: None,
    }
}

pub(super) fn apply(src: &str, changes: &[Value]) -> io::Result<String> {
    let index = Index::new(src);
    let nl = if src.split_once('\n').is_some_and(|(s, _)| s.ends_with('\r')) {
        "\r\n"
    } else {
        "\n"
    };
    let mut edits = Vec::new();
    let mut count = index.items.len();
    let mut touched = HashSet::new();
    for change in changes {
        let fields = change.as_object().unwrap();
        let e = index.find(change["element"].as_str().unwrap())?;
        let structural = [
            "insert_before",
            "insert_after",
            "move_before",
            "move_after",
            "delete",
        ]
        .into_iter()
        .find(|key| fields.contains_key(*key));
        if !touched.insert(e.line) {
            return Err(Error::other(
                "Combine edits to the same element in one change.",
            ));
        }
        if let Some(op) = structural {
            if fields.len() != 2 || e.kind != "box" {
                return Err(Error::other("Use one structural operation on a Box."));
            }
            let at = |target: &Element| {
                if op.ends_with("before") {
                    target.range.start
                } else {
                    target.range.end
                }
            };
            match op {
                "insert_before" | "insert_after" => {
                    let raw = change[op].as_str().unwrap();
                    let mut scan = structure::scan(raw.trim_start());
                    if !scan.next().is_some_and(|l| l.kind == Kind::Box)
                        || scan.any(|l| {
                            !matches!(
                                l.kind,
                                Kind::Property | Kind::Markdown | Kind::Fenced | Kind::EndBox
                            )
                        })
                    {
                        return Err(Error::other("Insert one Box in source form."));
                    }
                    edits.push(insert(src, at(e), raw, nl));
                    count += 1;
                    continue;
                }
                "delete" if change[op] == true => {
                    count -= 1;
                }
                "delete" => return Err(Error::other("Use delete: true.")),
                _ => {
                    let target = index.find(change[op].as_str().unwrap())?;
                    if target.kind != "box"
                        || target.group != e.group
                        || !touched.insert(target.line)
                    {
                        return Err(Error::other("Move relative to an untouched sibling Box."));
                    }
                    edits.push(insert(src, at(target), &src[e.range.clone()], nl));
                }
            }
            edits.push(Edit {
                range: e.range.clone(),
                value: String::new(),
                story: None,
            });
            continue;
        }
        if fields.len() == 1 {
            return Err(Error::other("Specify an edit."));
        }
        if fields.contains_key("set") || fields.contains_key("remove") {
            edits.push(properties(src, e, change, nl)?);
        }
        if fields.contains_key("find") || fields.contains_key("replace") {
            let (Some(find), Some(replace)) = (change["find"].as_str(), change["replace"].as_str())
            else {
                return Err(Error::other("Supply both find and replace."));
            };
            if !matches!(e.kind, "story" | "box") || find.is_empty() {
                return Err(Error::other("Find nonempty text in one story or Box."));
            }
            let story = &src[e.properties.end..e.body_end];
            let Some(pos) = story.find(find) else {
                return Err(Error::other("No matching text in this story."));
            };
            if story.rfind(find) != Some(pos) {
                return Err(Error::other("Ambiguous match. Include more context."));
            }
            let start = e.properties.end + pos;
            edits.push(Edit {
                range: start..start + find.len(),
                value: replace.into(),
                story: Some(e.properties.end..e.body_end),
            });
        }
    }
    edits.sort_by_key(|e| (e.range.start, e.range.end));
    let mut out = String::with_capacity(src.len());
    let mut cursor = 0;
    let mut stories = Vec::new();
    for edit in edits {
        if edit.range.start < cursor {
            return Err(Error::other("Overlapping edits."));
        }
        out.push_str(&src[cursor..edit.range.start]);
        if let Some(story) = edit.story {
            let start = out.len() - (edit.range.start - story.start);
            let end = out.len() + edit.value.len() + (story.end - edit.range.end);
            stories.push(start..end);
        }
        out.push_str(&edit.value);
        cursor = edit.range.end;
    }
    out.push_str(&src[cursor..]);
    if out.len() > super::documents::MAX_SOURCE {
        return Err(Error::other("Patched source exceeds 4 MiB."));
    }
    // Check the actual result with all edits in place. Counting headers alone
    // misses prose extending Defaults or a replacement swallowing End Box.
    let updated = Index::new(&out);
    let mut bodies = updated
        .items
        .iter()
        .filter(|e| matches!(e.kind, "story" | "box"));
    for story in stories {
        let Some(body) = bodies.find(|e| e.body_end >= story.end) else {
            return Err(Error::other(
                "Text edits must stay inside the original story.",
            ));
        };
        // Blank lines before implicit Markdown are outside the indexed story.
        if body.body_end != story.end
            || body.properties.end < story.start
            || !out[story.start..body.properties.end].trim().is_empty()
        {
            return Err(Error::other(
                "Text edits must preserve the story. Check properties and End Box.",
            ));
        }
    }
    if updated.items.len() != count {
        return Err(Error::other(
            "This edit changes story boundaries. Check Box indentation and End Box.",
        ));
    }
    Ok(out)
}

pub(super) fn comparison(before: &Paper, after: &Paper, changes: &[Value]) -> Value {
    let metrics = |p: &Paper| {
        let bottom = p
            .blocks
            .iter()
            .filter(|b| b.page + 1 == p.pages)
            .map(|b| b.group_rect.y + b.group_rect.h)
            .fold(0., f64::max);
        json!({"pages":p.pages,"words":p.words,"boxes":p.boxes,"issues":p.issues.len(),
            "last_page_bottom_mm":super::layout::mm(bottom)})
    };
    let mut result = json!({"before":metrics(before),"after":metrics(after)});
    // Only local edits preserve the story order. Source line numbers may
    // change, so pair stories by order and compare all their fragments.
    if before.issues.is_empty()
        && after.issues.is_empty()
        && changes
            .iter()
            .all(|c| c.get("set").is_some() || c.get("remove").is_some() || c.get("find").is_some())
    {
        let mut moved = 0;
        let mut resized = 0;
        let same_story =
            |a: &crate::paper::Block, b: &crate::paper::Block| a.frame.line == b.frame.line;
        for (old, new) in before
            .blocks
            .chunk_by(same_story)
            .zip(after.blocks.chunk_by(same_story))
        {
            let mut position = false;
            let mut size = old.len() != new.len();
            for (a, b) in old.iter().zip(new) {
                let (r, s) = (a.frame.rect, b.frame.rect);
                position |=
                    a.page != b.page || (r.x - s.x).abs() > 0.001 || (r.y - s.y).abs() > 0.001;
                size |= (r.w - s.w).abs() > 0.001 || (r.h - s.h).abs() > 0.001;
            }
            moved += usize::from(position);
            resized += usize::from(size);
        }
        result["moved_elements"] = json!(moved);
        result["resized_elements"] = json!(resized);
    }
    result
}
