//! Suggest document numbers in the table's display order. Nothing is saved
//! here. Accepted suggestions become ordinary, individually editable cells.
use super::{Changes, Editor, Entry, Field, Ui};
use crate::locale::{pick as tr, tr_format};
use std::{collections::HashSet, ops::Range};

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Series {
    group: Option<usize>,
    replace: bool,
}

fn groups(seed: &str) -> Vec<Range<usize>> {
    let mut result = Vec::new();
    let mut end = 0;
    while let Some(offset) = seed[end..].find(|c: char| c.is_ascii_digit()) {
        let start = end + offset;
        end = start + seed[start..].bytes().take_while(u8::is_ascii_digit).count();
        result.push(start..end);
    }
    result
}

// Decimal carry preserves leading zeros and does not impose an integer limit.
fn increment(digits: &mut Vec<u8>) {
    for digit in digits.iter_mut().rev() {
        if *digit < b'9' {
            *digit += 1;
            return;
        }
        *digit = b'0';
    }
    digits.insert(0, b'1');
}

pub(crate) fn next_revision(seed: &str) -> String {
    let seed = seed.trim();
    if let Some(range) = groups(seed).pop() {
        let mut digits = seed.as_bytes()[range.clone()].to_vec();
        increment(&mut digits);
        return format!(
            "{}{}{}",
            &seed[..range.start],
            std::str::from_utf8(&digits).unwrap(),
            &seed[range.end..]
        );
    }
    if let [letter @ (b'A'..=b'Y' | b'a'..=b'y')] = seed.as_bytes() {
        return char::from(letter + 1).to_string();
    }
    format!("{seed}1")
}

struct Plan {
    edits: Vec<(usize, String)>,
    skipped: usize,
}

impl Editor {
    fn plan_series(
        &self,
        entries: &[&Entry],
        library: &[Entry],
        shared: &mut Changes,
        start: usize,
        group: Range<usize>,
        replace: bool,
    ) -> Plan {
        let numbers: Vec<_> = entries
            .iter()
            .map(|e| self.value(e, Field::Number, shared).trim().to_owned())
            .collect();
        let seed = &numbers[start];
        let mut digits = seed.as_bytes()[group.clone()].to_vec();
        let prefix = &seed[..group.start];
        let suffix = &seed[group.end..];

        // Reserve numbers outside the selection too. Use pending edits inside
        // it, so changing a cell immediately updates the suggestions.
        let selected: HashSet<_> = entries.iter().map(|e| &e.source.path).collect();
        let keep = if replace { start + 1 } else { numbers.len() };
        let taken: HashSet<_> = library
            .iter()
            .filter(|e| !selected.contains(&e.source.path))
            .map(|e| e.fields.number.trim())
            .chain(numbers[..keep].iter().map(String::as_str))
            .filter(|s| !s.is_empty())
            .map(str::to_lowercase)
            .collect();
        let mut edits = Vec::new();
        let mut skipped = 0;
        for (i, current) in numbers.iter().enumerate().skip(start + 1) {
            if !replace && !current.is_empty() {
                continue;
            }
            loop {
                increment(&mut digits);
                let next = format!("{prefix}{}{suffix}", std::str::from_utf8(&digits).unwrap());
                if !taken.contains(&next.to_lowercase()) {
                    if next != *current {
                        edits.push((i, next));
                    }
                    break;
                }
                skipped += 1;
            }
        }
        Plan { edits, skipped }
    }

    pub(super) fn series_panel(
        &mut self,
        ui: &mut Ui,
        entries: &[&Entry],
        library: &[Entry],
        shared: &mut Changes,
    ) -> std::collections::BTreeMap<usize, String> {
        let Some(mut series) = self.series else {
            return Default::default();
        };
        let row = self.active.0;
        // Enter moves to the next cell. A blank cell still continues the
        // preceding number, without using an unrelated earlier row.
        let start = if row > 0
            && self
                .value(entries[row], Field::Number, shared)
                .trim()
                .is_empty()
        {
            row - 1
        } else {
            row
        };
        let seed = self
            .value(entries[start], Field::Number, shared)
            .trim()
            .to_owned();
        let parts = groups(&seed);
        if parts.is_empty() {
            ui.weak(tr(
                "Enter a starting document number such as K-001 or select a number in the table.",
                "Skriv et dokumentnummer som K-001 eller velg et nummer i tabellen.",
            ));
            return Default::default();
        }
        if start + 1 == entries.len() {
            ui.weak(tr(
                "Select a starting number with rows below it.",
                "Velg et startnummer med rader under.",
            ));
            return Default::default();
        }
        let mut index = series
            .group
            .filter(|i| *i < parts.len())
            .unwrap_or(parts.len() - 1);
        ui.horizontal_wrapped(|ui| {
            ui.label(tr_format!(
                "Row {}  ·  Start",
                "Rad {}  ·  Start",
                start + 1
            ));
            if parts.len() == 1 {
                ui.strong(&seed);
            } else {
                ui.separator();
                ui.weak(tr(
                    "Choose digits to increment",
                    "Velg sifrene som skal økes",
                ));
                let mut end = 0;
                for (i, part) in parts.iter().enumerate() {
                    if part.start > end {
                        ui.label(&seed[end..part.start]);
                    }
                    ui.selectable_value(&mut index, i, &seed[part.clone()]);
                    end = part.end;
                }
                if end < seed.len() {
                    ui.label(&seed[end..]);
                }
            }
            ui.separator();
            ui.checkbox(
                &mut series.replace,
                tr(
                    "Replace existing numbers below",
                    "Erstatt eksisterende numre nedenfor",
                ),
            );
        });
        series.group = Some(index);
        self.series = Some(series);
        let plan = self.plan_series(
            entries,
            library,
            shared,
            start,
            parts[index].clone(),
            series.replace,
        );
        let count = plan.edits.len();
        if count == 0 {
            ui.weak(if series.replace {
                tr("The numbers already match.", "Numrene stemmer allerede.")
            } else {
                tr(
                    "There are no blank numbers below this row.",
                    "Ingen tomme nummerfelt under denne raden.",
                )
            });
            return Default::default();
        }
        ui.horizontal_wrapped(|ui| {
            let label = if series.replace {
                tr_format!("Renumber · {count}", "Nummerer på nytt · {count}")
            } else {
                tr_format!("Fill blanks · {count}", "Fyll tomme felt · {count}")
            };
            if ui.add(crate::chrome::primary(&label)).clicked() {
                self.error.clear();
                for (i, value) in &plan.edits {
                    self.edit(entries[*i], Field::Number, value.clone(), shared);
                }
                self.series = None;
            }
            let mut preview = plan
                .edits
                .iter()
                .take(3)
                .map(|(_, value)| value.as_str())
                .collect::<Vec<_>>();
            if count > 3 {
                if count > 4 {
                    preview.push("…");
                }
                preview.push(&plan.edits[count - 1].1);
            }
            ui.label(preview.join("  →  "));
            if plan.skipped > 0 {
                ui.weak(tr_format!(
                    "Already in use · {} skipped",
                    "Allerede i bruk · {} hoppet over",
                    plan.skipped
                ));
            }
        });
        if self.series.is_some() {
            plan.edits.into_iter().collect()
        } else {
            Default::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Folder;

    #[test]
    fn counts_the_selected_digits_in_user_order_and_skips_reserved_numbers() {
        let root = Folder::new("number series");
        for i in 0..5 {
            root.put(&format!("{i}.md"), "# Test");
        }
        let mut library = root.scan();
        library.entries[0].fields.number = "k-002".into();
        let entries: Vec<_> = library.entries[1..].iter().rev().collect();
        let mut editor = Editor::default();
        let shared = &mut Changes::default();
        let series = |ed: &Editor, group: Range<usize>, replace: bool| {
            ed.plan_series(
                &entries,
                &library.entries,
                &mut Changes::default(),
                0,
                group,
                replace,
            )
        };
        editor
            .paste(&entries, shared, "K-001\t02\n\nK-004")
            .unwrap();
        let plan = series(&editor, 2..5, false);
        assert_eq!(plan.edits, [(1, "K-003".into()), (3, "K-005".into())]);
        assert_eq!(plan.skipped, 2);
        editor.edit(entries[2], Field::Number, "Manual".into(), shared);
        let plan = series(&editor, 2..5, true);
        assert_eq!(
            plan.edits,
            [
                (1, "K-003".into()),
                (2, "K-004".into()),
                (3, "K-005".into())
            ]
        );
        assert_eq!(editor.value(entries[2], Field::Number, shared), "Manual");
        for (seed, part, next) in [
            ("K-001", 0, "K-003"),
            ("009", 0, "010"),
            ("99", 0, "100"),
            ("ØK.009/2026-B", 0, "ØK.010/2026-B"),
            ("ØK.009/2026-B", 1, "ØK.009/2027-B"),
            ("2026-QA 009-en", 1, "2026-QA 010-en"),
            ("B999999999999999999999", 0, "B1000000000000000000000"),
        ] {
            editor.edit(entries[0], Field::Number, seed.into(), shared);
            let plan = series(&editor, groups(seed)[part].clone(), false);
            assert_eq!(plan.edits[0].1, next);
        }
        assert!(groups("Manual").is_empty());
    }
}
