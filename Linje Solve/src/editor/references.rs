// Keep changes local to real notebook dependencies, never plain text or an
// unrelated calculation with similar spelling.
use super::*;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

type Names = HashMap<usize, String>;

fn definition(line: &str, row: &Line) -> Option<Range<usize>> {
    if !row.calculation() || row.label.is_empty() {
        return None;
    }
    let body = line.trim_start();
    let body = body.strip_prefix('!').unwrap_or(body).trim_start();
    let start = line.len() - body.len();
    body.starts_with(&row.label)
        .then_some(start..start + row.label.len())
}

fn operands(text: &str, name: &str) -> Vec<Range<usize>> {
    let mut matches = vec![];
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let key = engine::key(name);
    let count = key.split_whitespace().count();
    for (start, c) in text.char_indices() {
        if !word(c) || text[..start].ends_with(word) || text[..start].ends_with("[^") {
            continue;
        }
        let mut tail = &text[start..];
        for n in 0..count {
            if n > 0 {
                tail = tail.trim_start();
            }
            tail = tail.trim_start_matches(word);
        }
        let end = text.len() - tail.len();
        if engine::key(&text[start..end]) == key
            && !(tail.trim_start().starts_with('(') && engine::hint(&key).is_some())
        {
            matches.push(start..end);
        }
    }
    matches
}

fn rewrite(source: &str, rows: &[Line], names: &Names, definitions: bool) -> Option<String> {
    let mut output = String::with_capacity(source.len());
    let lookup: HashMap<_, _> = names
        .iter()
        .map(|(&i, name)| (engine::key(&rows[i].label), name))
        .collect();
    for (i, (line, row)) in source.split('\n').zip(rows).enumerate() {
        if i > 0 {
            output.push('\n');
        }
        let mut edits = Vec::new();
        if definitions && let Some(new) = names.get(&i) {
            let range = definition(line, row)?;
            let rest = line[range.end..].trim_start();
            // Compact expense labels accept letters only.
            let explicit = rest == row.formula && !rest.starts_with('=');
            edits.push((
                range,
                if explicit {
                    format!("{new} =")
                } else {
                    new.clone()
                },
            ));
        }
        if row.calculation() {
            let mut seen = HashSet::new();
            for &id in &row.dependencies.named {
                if !seen.insert(id) {
                    continue;
                }
                let Some(new) = names.get(&(id - 1)) else {
                    continue;
                };
                let start = line.rfind(&row.formula)?;
                let ranges = operands(&row.formula, &rows[id - 1].label);
                if ranges.len() != row.dependencies.named.iter().filter(|&&v| v == id).count() {
                    return None;
                }
                for r in ranges {
                    edits.push((start + r.start..start + r.end, new.clone()));
                }
            }
        } else if let Some(body) = line.trim_start().strip_prefix("//").map(str::trim_start)
            && let Some(("@chart" | "@line" | "@grouped", labels)) = body.split_once(' ')
        {
            let mut at = line.len() - labels.len();
            for part in labels.split(',') {
                if let Some(new) = lookup.get(&engine::key(part)) {
                    let start = at + part.len() - part.trim_start().len();
                    edits.push((start..start + part.trim().len(), (*new).clone()));
                }
                at += part.len() + 1;
            }
        }
        edits.sort_by_key(|(r, _)| r.start);
        let mut at = 0;
        for (range, new) in edits {
            output.push_str(line.get(at..range.start)?);
            output.push_str(&new);
            at = range.end;
        }
        output.push_str(&line[at..]);
    }
    Some(output)
}

fn copied_block(text: &str, existing: &[Line], source: &str) -> Option<String> {
    // For an exact copy use the original evaluation, including references to
    // values defined before the copied range. Renumber only internal edges.
    let block = text.trim_matches('\n');
    if block.is_empty() {
        return None;
    }
    let leading = text.len() - text.trim_start_matches('\n').len();
    let mut rows = notebook::calculate(text, None);
    if let Some((start, _)) = source.match_indices(block).find(|(at, _)| {
        (*at == 0 || source[..*at].ends_with('\n'))
            && (*at + block.len() == source.len() || source[*at + block.len()..].starts_with('\n'))
    }) {
        let first = source[..start].matches('\n').count();
        for (offset, original) in existing
            .iter()
            .skip(first)
            .take(block.split('\n').count())
            .enumerate()
        {
            let mut row = original.clone();
            row.dependencies.named.retain_mut(|v| {
                if *v <= first {
                    return false;
                }
                *v = *v - first + leading;
                true
            });
            rows[leading + offset] = row;
        }
    }
    let mut used = notebook::named(existing)
        .into_keys()
        .collect::<HashSet<_>>();
    let mut names = Names::new();
    let mut reserved = notebook::named(&rows);
    for (i, row) in rows.iter().enumerate() {
        if !row.calculation() || row.label.is_empty() {
            continue;
        }
        if matches!(row.result.as_str(), "#LABEL!" | "#DUP!") {
            return None;
        }
        let key = engine::key(&row.label);
        if !used.insert(key.clone()) {
            let new = (2..).map(|n| format!("{}_{n}", row.label)).find(|name| {
                let key = engine::key(name);
                !reserved.contains_key(&key) && used.insert(key)
            })?;
            names.insert(i, new);
        }
        reserved.remove(&key);
    }
    if names.is_empty() {
        return None;
    }
    rewrite(text, &rows, &names, true)
}

pub(super) struct Edit {
    original: Option<Vec<Line>>,
    index: usize,
    line: String,
}
impl Workspace {
    pub(super) fn prepare_reference_edit(&mut self, ctx: &Context) -> Option<Edit> {
        if !ctx.memory(|m| m.has_focus(editor_id()))
            || !ctx.input(|i| {
                i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Text(_)
                            | egui::Event::Paste(_)
                            | egui::Event::Key {
                                key: egui::Key::Backspace | egui::Key::Delete,
                                pressed: true,
                                ..
                            }
                    )
                })
            })
        {
            return None;
        }
        let range = TextEditState::load(ctx, editor_id())?.cursor.char_range()?;
        let range = range.primary.index.0.min(range.secondary.index.0)
            ..range.primary.index.0.max(range.secondary.index.0);
        let index = self.current_row(ctx);
        let row = self.rows.get(index)?;
        let line = self.note.text.split('\n').nth(index)?;
        let start = range.start.checked_sub(row.source_start)?;
        let end = range.end - row.source_start;
        if end > line.chars().count() {
            return None;
        }
        let left: String = line.chars().take(start).collect();
        let right: String = line.chars().skip(end).collect();
        if range.is_empty() {
            ctx.input_mut(|input| {
                for event in &mut input.events {
                    if let egui::Event::Paste(s) = event
                        && (left.trim().is_empty() || s.starts_with('\n'))
                        && (right.trim().is_empty() || s.ends_with('\n'))
                        && let Some(copy) = copied_block(s, &self.rows, &self.note.text)
                    {
                        *s = copy;
                    }
                }
            });
        }
        if let Some((revision, edit)) = self.pending_rename.take()
            && revision == self.revision
            && edit.index == index
        {
            return Some(edit);
        }
        let label = definition(line, row)?;
        if left.len() > label.end || line.len() - right.len() > label.end {
            return None;
        }
        Some(Edit {
            original: None,
            index,
            line: line.into(),
        })
    }
    fn defer_rename(&mut self, mut edit: Edit) {
        if edit.original.is_none() {
            edit.original = Some(self.rows.clone());
        }
        self.pending_rename = Some((self.revision + 1, edit));
    }

    pub(super) fn finish_reference_edit(&mut self, edit: Edit) {
        let i = edit.index;
        let rows = edit.original.as_deref().unwrap_or(&self.rows);
        let old = &rows[i];
        let Some(current) = self.note.text.split('\n').nth(i) else {
            return;
        };
        let Some(label) = definition(&edit.line, old) else {
            return;
        };
        let Some(new) = current
            .strip_prefix(&edit.line[..label.start])
            .and_then(|s| s.strip_suffix(&edit.line[label.end..]))
            .map(str::trim)
        else {
            return;
        };
        if new == old.label || self.note.text.split('\n').count() != rows.len() {
            return;
        }
        // A name may be briefly empty, reserved or duplicated as the user
        // types. Retain bindings only for the next edit on this same line.

        if new.is_empty() {
            self.defer_rename(edit);
            return;
        }
        let key = engine::key(new);
        let prior = engine::key(&old.label);
        if rows.iter().enumerate().any(|(n, r)| {
            n != i
                && r.calculation()
                && [key.as_str(), prior.as_str()].contains(&engine::key(&r.label).as_str())
        }) {
            self.defer_rename(edit);
            return;
        }
        let names = HashMap::from([(i, new.to_owned())]);
        let Some(text) = rewrite(&self.note.text, rows, &names, false) else {
            return;
        };
        if text == self.note.text {
            return;
        }
        // Reject changes in interpretation, including collisions with quantities,
        // other names, reserved words and prose.
        let after = notebook::calculate(&text, self.note.layout.digits);
        if after[i].label != new
            || after.iter().zip(rows).any(|(a, b)| {
                a.kind != b.kind
                    || a.result != b.result
                    || a.dependencies.named != b.dependencies.named
            })
        {
            self.defer_rename(edit);
            return;
        }
        self.note.text = text;
        self.history.finish_source_edit(&self.note.text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reference_copy_preserves_names_from_outside_the_selection() {
        let block = "A = 10\nB = Rate * A";
        let text = format!("Rate = 5\n{block}");
        let rows = notebook::calculate(&text, None);
        assert_eq!(
            copied_block(block, &rows, &text).unwrap(),
            "A_2 = 10\nB_2 = Rate * A_2"
        );
    }
    #[test]
    fn reference_copy_rewrites_only_inside_the_block() {
        let src =
            "Blå pris = 10\nTotal = Blå pris + blå pris\n// Blå pris\n// @chart Blå pris, Total";
        let existing = notebook::calculate(&format!("{src}\nTotal_2 = 1"), None);
        let copied = copied_block(src, &existing, src).unwrap();
        assert_eq!(
            copied,
            "Blå pris_2 = 10\nTotal_3 = Blå pris_2 + Blå pris_2\n// Blå pris\n// @chart Blå pris_2, Total_3"
        );
        assert!(
            notebook::calculate(&format!("{src}\n{copied}"), None)
                .iter()
                .all(|r| r.problem.is_empty())
        );
    }
}
