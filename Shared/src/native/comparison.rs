// Keep the comparison inside the native conflict flow so pending close and
// switch operations still use the exact revision the user reviewed.
use super::{confirmation, tr, tr_format};

type Line<'a> = Option<(usize, &'a str)>;
fn changes<'a>(open: &'a str, disk: &'a str) -> impl Iterator<Item = (Line<'a>, Line<'a>)> + 'a {
    let lines = |s: &'a str| {
        s.trim_start_matches('\u{feff}')
            .split('\n')
            .map(|l| l.strip_suffix('\r').unwrap_or(l))
            .collect::<Vec<_>>()
    };
    let a = lines(open);
    let b = lines(disk);
    let (mut i, mut j) = (0, 0);
    std::iter::from_fn(move || {
        while i < a.len() && j < b.len() && a[i] == b[j] {
            i += 1;
            j += 1;
        }
        if i == a.len() && j == b.len() {
            return None;
        }
        // Bounded lookahead realigns unchanged lines after insertions and deletions.
        let skip = |v: &[&str], value: Option<&&str>| {
            v.iter()
                .take(32)
                .position(|s| Some(s) == value)
                .unwrap_or(usize::MAX)
        };
        let add = skip(&b[j..], a.get(i));
        let remove = skip(&a[i..], b.get(j));
        let left = if i < a.len() && remove <= add {
            i += 1;
            Some((i, a[i - 1]))
        } else {
            None
        };
        let right = if j < b.len() && add <= remove {
            j += 1;
            Some((j, b[j - 1]))
        } else {
            None
        };
        Some((left, right))
    })
}

// Keep both line labels visible even deep inside a long settings header.
// Skip equal segments and retain the character offset for orientation.
fn pages<'a>(open: &'a str, disk: &'a str) -> impl Iterator<Item = String> + 'a {
    changes(open, disk).flat_map(|(a, b)| {
        let mut left = a.map_or("", |v| v.1).chars().peekable();
        let mut right = b.map_or("", |v| v.1).chars().peekable();
        let mut offset = 0;
        std::iter::from_fn(move || {
            loop {
                if offset > 0 && left.peek().is_none() && right.peek().is_none() {
                    return None;
                }
                let x: String = left.by_ref().take(96).collect();
                let y: String = right.by_ref().take(96).collect();
                let column = offset + 1;
                offset += 96;
                if a.is_some() && b.is_some() && x == y {
                    continue;
                }
                let label = |title: &str, n: usize, value: &str| {
                    let part = if column == 1 {
                        String::new()
                    } else {
                        format!(" · {column}")
                    };
                    format!("{title} {n}{part}  {}", value.replace('\0', "␀"))
                };
                let mut pair = Vec::new();
                if let Some((n, _)) = a {
                    pair.push(label(tr("Open", "Åpen"), n, &x));
                }
                if let Some((n, _)) = b {
                    pair.push(label(tr("Disk", "Disk"), n, &y));
                }
                return Some(pair.join("\n"));
            }
        })
    })
}
pub(super) fn review(title: &str, open: &str, disk: &str) -> Option<String> {
    let mut pages = pages(open, disk).peekable();
    let mut index = 1;
    loop {
        let group = pages.by_ref().take(3).collect::<Vec<_>>();
        if group.is_empty() {
            return Some(
                tr(
                    "No text differences (ignoring line endings and BOM).",
                    "Ingen tekstforskjeller (ser bort fra linjeskiftformat og BOM).",
                )
                .into(),
            );
        }
        let message = group.join("\n\n");
        if pages.peek().is_none() {
            return Some(message);
        }
        let label = tr_format!("More differences · {index}", "Flere forskjeller · {index}");
        match confirmation(
            title,
            &format!("{label}\n\n{message}"),
            &[
                tr("Next", "Neste"),
                tr("Choose action…", "Velg handling…"),
                tr("Cancel", "Avbryt"),
            ],
        ) {
            0 => index += 1,
            1 => return Some(format!("{message}\n…")),
            _ => return None,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compare_insert_remove_replace_and_unicode() {
        let changes = pages("a\r\nØ\r\nb\r\nc\r\nx", "a\nb\nc\ny").collect::<Vec<_>>();
        assert_eq!(changes.len(), 2);
        assert!(
            changes[0].contains("2  Ø")
                && changes[1].contains("5  x")
                && changes[1].contains("4  y")
        );
        assert_eq!(pages("a\nb", "a\nnew\nb").count(), 1);
        assert_eq!(pages("a", "a\n").count(), 1);
        assert_eq!(pages("\u{feff}a\r\nb", "a\nb").count(), 0);
        assert!(pages(&"å".repeat(400), "a").count() > 3);
        let long = "Ø".repeat(384);
        let edits = pages(&format!("{long}X"), &format!("{long}Y")).collect::<Vec<_>>();
        assert_eq!(edits.len(), 1);
        assert!(edits[0].contains("385  X") && edits[0].contains("385  Y"));
    }
}
