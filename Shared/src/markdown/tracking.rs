//! A standalone comment belongs to one top-level paragraph or heading.
use super::{Block, BlockKind, SourcePositions};
use crate::document::PageLayout;

/// Unicode character positions in the editor, including an attached marker.
/// An explicit zero overrides document tracking just like any other value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tracking {
    pub start: usize,
    pub end: usize,
    pub value: Option<i16>,
}

fn parse_value(line: &str) -> Option<i16> {
    let value = line
        .trim()
        .strip_prefix("<!-- linje:tracking ")?
        .strip_suffix("% -->")?;
    let magnitude = value.strip_prefix(['-', '+']).unwrap_or(value);
    let (whole, tenth) = match magnitude.split_once(['.', ',']) {
        Some((a, b)) if b.len() == 1 && b.as_bytes()[0].is_ascii_digit() => {
            (a, b.parse::<i16>().ok()?)
        }
        Some(_) => return None,
        None => (magnitude, 0),
    };
    if whole.is_empty() || whole.len() > 2 || !whole.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let amount = whole.parse::<i16>().ok()? * 10 + tenth;
    Some(if value.starts_with('-') {
        -amount
    } else {
        amount
    })
}

impl SourcePositions<'_> {
    fn raw_line(&self, line: usize) -> &str {
        &self.text[self.lines[line]..self.lines.get(line + 1).copied().unwrap_or(self.text.len())]
    }

    fn tracking_for(&self, block: &Block, heading: bool) -> Option<Tracking> {
        let at = block.source_start?;
        let byte = *self.characters.get(at)?;
        let line = self.lines.binary_search(&byte).ok()?;
        if self.details.iter().any(|range| range.contains(&at)) {
            return None;
        }
        let last = block
            .spans
            .iter()
            .filter_map(|s| s.source.as_ref()?.end.checked_sub(1))
            .max()
            .unwrap_or(at);
        let last_byte = *self.characters.get(last.max(at))?;
        let mut next = self.lines.partition_point(|&b| b <= last_byte);
        if heading && next < self.lines.len() && !self.raw_line(line).trim_start().starts_with('#')
        {
            let underline = self.raw_line(next).trim();
            if !underline.is_empty()
                && (underline.bytes().all(|b| b == b'=') || underline.bytes().all(|b| b == b'-'))
            {
                next += 1;
            }
        }
        let end = self
            .lines
            .get(next)
            .map_or(self.characters.len(), |&b| self.character(b) - 1);
        let mut result = Tracking {
            start: at,
            end,
            value: None,
        };
        let range = if heading {
            PageLayout::HEADING_TRACKING
        } else {
            PageLayout::BODY_TRACKING
        };
        // Only native block HTML events can supply a marker. Never scan past
        // another block or two blank lines, or interpret examples in code.
        let mut before = line;
        while before > 0 && !self.tracking.is_empty() {
            let mut marker = before - 1;
            if marker > 0 && self.raw_line(marker).trim().is_empty() {
                marker -= 1;
            }
            if self.tracking.binary_search(&marker).is_err() {
                break;
            }
            let Some(value) = parse_value(self.raw_line(marker)).filter(|v| range.contains(v))
            else {
                break;
            };
            result.start = self.line_start(marker)?;
            result.value.get_or_insert(value);
            before = marker;
        }
        Some(result)
    }
}

pub(super) fn attach(blocks: &mut [Block], positions: &SourcePositions<'_>) {
    for index in 0..blocks.len() {
        let b = &blocks[index];
        let heading = matches!(b.kind, BlockKind::Heading(_));
        if b.indent == 0
            && b.quote_depth == 0
            && !b.item
            && !b.definition
            && !b.definition_term
            && b.alert.is_none()
            && b.spans.iter().any(|s| {
                !s.code && s.footnote.is_none() && s.math.is_none() && !s.text.trim().is_empty()
            })
            && b.spans.iter().all(|s| s.image.is_none())
            && (heading || b.is_body_text(&blocks[..index]))
        {
            blocks[index].tracking = positions.tracking_for(b, heading);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn tracking_follows_one_block_without_changing_markdown_positions() {
        let text = "Før 😀\n\n<!-- linje:tracking +6% -->\n\n## Øst {-toc}\n\n<!-- linje:tracking -0.5% -->\n\nEt **avsnitt**\nmed to linjer.\n\nNeste.\n\n<!-- linje:tracking 0% -->\nSiste.";
        let blocks = crate::markdown::parse_shared(text, None);
        let values: Vec<_> = blocks
            .iter()
            .map(|b| b.tracking.and_then(|t| t.value))
            .collect();
        assert_eq!(values, [None, Some(60), Some(-5), None, Some(0)]);
        assert!(blocks[1].omit_from_contents);
        let target = blocks[2].tracking.unwrap();
        assert_eq!(
            target.start,
            text.split("<!-- linje:tracking -")
                .next()
                .unwrap()
                .chars()
                .count()
        );
        assert_eq!(
            target.end,
            text.split("\n\nNeste").next().unwrap().chars().count()
        );
        assert_eq!(
            crate::markdown::EditorContent::from_blocks(&blocks).word_count,
            crate::markdown::EditorContent::from_blocks(&crate::markdown::parse_shared(
                "Før 😀\n\n## Øst {-toc}\n\nEt **avsnitt**\nmed to linjer.\n\nNeste.\n\nSiste.",
                None
            ))
            .word_count
        );
    }

    #[test]
    fn local_spacing_accepts_both_slider_endpoints() {
        for (block, low, high) in [("Body", -20, 30), ("# Title", -50, 120)] {
            for v in [low - 1, low, 0, high, high + 1] {
                let text = format!(
                    "<!-- linje:tracking {:.1}% -->\n\n{block}",
                    f64::from(v) / 10.
                );
                let blocks = crate::markdown::parse_shared(&text, None);
                assert_eq!(
                    blocks[0].tracking.unwrap().value,
                    (low..=high).contains(&v).then_some(v)
                );
            }
        }
    }

    #[test]
    fn tracking_ignores_invalid_or_unrelated_comments_and_containers() {
        for body in [
            "- List",
            "> Quote",
            "~~~\nexample\n~~~",
            "|A|B|\n|---|---|\n|1|2|",
            "![a](missing.png)",
            "<!-- linje:pagebreak -->",
        ] {
            let text = format!("<!-- linje:tracking 1% -->\n\n{body}\n\nAfter.");
            assert!(
                crate::markdown::parse_shared(&text, None)
                    .iter()
                    .all(|b| b.tracking.is_none_or(|t| t.value.is_none())),
                "{body}"
            );
        }
        for marker in [
            "<!-- linje:tracking 3.1% -->",
            "<!-- linje:tracking NaN% -->",
            "<!-- linje:tracking 0.33% -->",
            "~~~\n<!-- linje:tracking 1% -->\n~~~",
            "Text <!-- linje:tracking 1% -->",
            "<!-- linje:tracking 1% -->\n",
        ] {
            let text = format!("{marker}\n\nAfter.");
            assert_eq!(
                crate::markdown::parse_shared(&text, None)
                    .last()
                    .unwrap()
                    .tracking
                    .unwrap()
                    .value,
                None,
                "{marker}"
            );
        }
    }
}
