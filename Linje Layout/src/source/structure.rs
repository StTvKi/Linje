//! One structural scan for parsing, formatting, navigation and local edits.
use super::Kind::{self, *};

pub struct Line<'a> {
    pub kind: Kind,
    pub raw: &'a str,
    pub content: &'a str,
    pub depth: usize,
    pub owner: usize,
    pub group: Option<usize>,
}

// A capitalized, one-word name avoids reserving prose such as "Box contents".
fn named(s: &str, word: &str) -> bool {
    s.split_once(' ').is_some_and(|(key, value)| {
        key.eq_ignore_ascii_case(word)
            && value.starts_with(char::is_uppercase)
            && value.chars().all(|c| c.is_alphanumeric() || c == '-')
    })
}
pub fn scan(text: &str) -> impl Iterator<Item = Line<'_>> {
    scan_editing(text, None)
}

// A property being typed keeps the rest of its header intact. Only the
// live editor supplies this line number. Files always use the normal scan.
pub fn scan_editing(text: &str, pending: Option<usize>) -> impl Iterator<Item = Line<'_>> {
    let mut properties = false;
    let mut fence: Option<(char, usize)> = None;
    let mut group = None;
    let mut header = 0;
    let mut in_box = false;
    let mut nested = false;
    text.split_inclusive('\n')
        .enumerate()
        .map(move |(index, raw)| {
            let number = index + 1;
            let line = if index == 0 {
                raw.trim_start_matches('\u{feff}')
            } else {
                raw
            };
            let s = line.trim_end();
            let trimmed = s.trim_start();
            let indent = s.len() - trimmed.len();
            // One space is the legacy escape for literal layout words. Four
            // spaces can introduce Markdown code, even inside a flat group.
            let directive = if group.is_some() && indent == 2 {
                trimmed
            } else {
                s
            };
            let kind = if let Some((marker, len)) = fence {
                if trimmed.len() >= len && trimmed.chars().all(|c| c == marker) {
                    fence = None;
                }
                Fenced
            } else if trimmed.starts_with("~~~") || trimmed.starts_with("\x60\x60\x60") {
                let marker = trimmed.chars().next().unwrap();
                fence = Some((marker, trimmed.chars().take_while(|&c| c == marker).count()));
                Fenced
            } else if s.eq_ignore_ascii_case("defaults") {
                Defaults
            } else if named(s, "style") {
                Style
            } else if s.eq_ignore_ascii_case("row") {
                Row
            } else if s.eq_ignore_ascii_case("layers") {
                Layers
            } else if directive.eq_ignore_ascii_case("end layers") {
                EndLayers
            } else if directive.eq_ignore_ascii_case("end row") {
                EndRow
            } else if directive.eq_ignore_ascii_case("end box") {
                EndBox
            } else if directive.eq_ignore_ascii_case("box")
                || (named(directive, "box") && !directive.eq_ignore_ascii_case("box at"))
            {
                Box
            } else if s.get(..3).is_some_and(|v| v.eq_ignore_ascii_case("box"))
                && s[3..].starts_with(char::is_whitespace)
                && s.split_whitespace()
                    .nth(1)
                    .is_some_and(|v| v.eq_ignore_ascii_case("at"))
            {
                Legacy
            } else if properties
                && (pending == Some(number)
                    || indent > 0 && (!nested || s.contains(':'))
                    || s.split_once(':').is_some_and(|(key, _)| {
                        super::PROPERTIES
                            .iter()
                            .any(|k| k.eq_ignore_ascii_case(key.trim()))
                    }))
            {
                Property
            } else {
                Markdown
            };
            properties = matches!(kind, Defaults | Style | Row | Layers | Box | Property);
            match kind {
                Row | Layers => {
                    group = Some(number);
                    header = number;
                    in_box = false;
                    nested = false;
                }
                Defaults | Style | Box | Legacy => {
                    header = number;
                    in_box = matches!(kind, Box | Legacy);
                    nested = group.is_some() && indent == 2;
                }
                _ => {}
            }
            let body = matches!(kind, Markdown | Fenced);
            let owner = match kind {
                EndRow | EndLayers => group.unwrap_or(number),
                Markdown | Fenced if !in_box => group.unwrap_or(0),
                _ => header,
            };
            let depth = match kind {
                Box | EndBox => usize::from(group.is_some()),
                Property => 1 + usize::from(group.is_some() && in_box),
                Markdown | Fenced => usize::from(group.is_some()) + usize::from(in_box),
                _ => 0,
            };
            let content = if nested && in_box && body {
                line.strip_prefix("    ").unwrap_or(line)
            } else {
                line
            };
            let result = Line {
                kind,
                raw,
                content,
                depth,
                owner,
                group,
            };
            if matches!(kind, EndBox | EndRow | EndLayers) {
                in_box = false;
                nested = false;
                if matches!(kind, EndRow | EndLayers) {
                    group = None;
                }
                header = group.unwrap_or(0);
            }
            result
        })
}

/// Never strip indentation from Markdown. Only an indented group member has
/// an unambiguous four-space structural prefix. Top-level stories use a
/// visual inset so existing code, list continuations and hard breaks survive.
pub fn format_document(text: &str) -> String {
    format_range(text, 0..usize::MAX)
}

pub fn format_range(text: &str, range: std::ops::Range<usize>) -> String {
    let mut out = String::with_capacity(text.len());
    if text.starts_with('\u{feff}') {
        out.push('\u{feff}');
    }
    for (i, l) in scan(text).enumerate() {
        if !range.contains(&i) {
            out.push_str(if i == 0 {
                l.raw.trim_start_matches('\u{feff}')
            } else {
                l.raw
            });
        } else if matches!(l.kind, Markdown | Fenced) {
            if l.depth == 2 && !l.content.trim_matches(['\r', '\n']).is_empty() {
                out.push_str("    ");
            }
            out.push_str(l.content);
        } else {
            out.push_str(&"  ".repeat(l.depth));
            out.push_str(l.content.trim_start_matches([' ', '\t']));
        }
    }
    let semantic = |l: Line<'_>| {
        (
            l.kind,
            if matches!(l.kind, Markdown | Fenced) {
                l.content.to_owned()
            } else {
                l.content.trim_start().to_owned()
            },
        )
    };
    if scan(text).map(semantic).eq(scan(&out).map(semantic)) {
        out
    } else {
        text.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn format_preserves_stories_and_rendering() {
        let text = "\u{feff}Defaults\r\nfont: 10\r\nRow\r\n gap: 6\r\nBox\r\n fill: sand\r\n\r\n# Æ\r\n- First  \r\n  - nested\r\n\r\n    code\r\n~~~\r\n  Box\r\n~~~\r\nEnd Box\r\nBox\r\nOther\r\nEnd Row\r\nBox\r\n\r\n    example\r\n";
        let formatted = format_document(text);
        assert!(formatted.contains("  Box\r\n    fill: sand"));
        assert!(formatted.contains("    - First  \r\n      - nested"));
        assert_eq!(formatted, format_document(&formatted));
        let a = crate::paper::Paper::layout(text);
        let b = crate::paper::Paper::layout(&formatted);
        assert!(a.issues.is_empty() && b.issues.is_empty());
        assert_eq!(a.blocks.len(), 3);
        for (left, right) in a.blocks.iter().zip(&b.blocks) {
            assert_eq!(format!("{:?}", left.frame), format!("{:?}", right.frame));
        }
        assert_eq!(a.preview(400).pixels(), b.preview(400).pixels());
    }
    #[test]
    fn partial_rows_have_owners_and_no_fake_code_headers() {
        let s = "Row\n  Box\n    # Title\n    ~~~\n    End Row\n";
        let lines: Vec<_> = scan(s).collect();
        assert_eq!(lines[4].owner, 2);
        assert_eq!(lines[4].group, Some(1));
        assert_eq!(lines[4].kind, Fenced);
        assert_eq!(super::super::parse(s).1[0].line, 1);
    }
}
