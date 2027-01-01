//! A confidence scale for editorial relationships. Strong structure is
//! inferred from the parsed document. Punctuation alone is only a hint.
use super::*;

// Ordinary breaks carry a small cost. A required join removes the break
// from the section plan and also protects the pair when replaying it.
const ORDINARY_BOUNDARY: u8 = 10;
const ORDINARY_SPLIT: u8 = 35;
const COLUMN_PAIR: u8 = 65;
const QUESTION_ANSWER: u8 = 90;
const REQUIRED: u8 = 100;

#[derive(Clone, Copy, Debug)]
pub(super) struct Relation {
    pub before: u8,
    pub inside: u8,
}

impl Relation {
    pub(super) fn requires_previous(self) -> bool {
        self.before == REQUIRED
    }

    pub(super) fn prefers_previous(self) -> bool {
        self.before > ORDINARY_BOUNDARY
    }

    pub(super) fn prefers_intact(self) -> bool {
        self.inside > ORDINARY_SPLIT
    }
}

fn ordinary(block: &Block) -> bool {
    matches!(block.kind, BlockKind::Text)
        && !block.item
        && block.quote_depth == 0
        && block.alert.is_none()
        && block.spans.iter().all(|s| s.image.is_none())
}

fn ends(block: &Block, ch: char) -> bool {
    block
        .spans
        .iter()
        .rev()
        .map(|s| s.text.trim_end())
        .find(|s| !s.is_empty())
        .is_some_and(|s| s.trim_end_matches(['»', '"', '”', ')']).ends_with(ch))
}

fn closing(block: &Block) -> bool {
    if block.spans.iter().map(|s| s.text.len()).sum::<usize>() > 160 {
        return false;
    }
    let label = breaks::text_of(&block.spans);
    let label = label.trim().trim_end_matches([':', '.']).trim_end();
    let title = label
        .split_once(char::is_whitespace)
        .filter(|(prefix, _)| {
            prefix.starts_with(|c: char| c.is_ascii_digit())
                && prefix.chars().all(|c| c.is_ascii_digit() || c == '.')
        })
        .map_or(label, |(_, rest)| rest.trim_start());
    matches!(
        title.to_lowercase().as_str(),
        "konklusjon"
            | "konklusjoner"
            | "oppsummering"
            | "sammendrag"
            | "anbefaling"
            | "anbefalinger"
            | "conclusion"
            | "conclusions"
            | "summary"
            | "recommendations"
            | "recommendation"
    )
}

pub(in crate::paper) fn column_pair(left: &Block, right: &Block) -> bool {
    connection(left, right) >= COLUMN_PAIR
}

fn connection(left: &Block, right: &Block) -> u8 {
    if matches!(right.kind, BlockKind::Heading(_)) {
        return if matches!(left.kind, BlockKind::Heading(_)) {
            REQUIRED
        } else {
            0
        };
    }
    if matches!(left.kind, BlockKind::Heading(_) | BlockKind::Rule)
        || tables::chart_after(left, Some(right)).is_some()
        || Block::has_figure_text(left, Some(right)) && Block::image_caption(left, right)
    {
        return REQUIRED;
    }
    if left.definition_term && right.definition {
        return 85;
    }
    if ordinary(left) {
        if right.item || matches!(right.kind, BlockKind::TableRow { header: true, .. }) {
            return 85;
        }
        if matches!(right.kind, BlockKind::Code) {
            return if ends(left, ':') || left.spans.iter().all(|s| s.bold) {
                85
            } else {
                COLUMN_PAIR
            };
        }
        if ordinary(right) {
            if ends(left, '?') && !ends(right, '?') {
                return QUESTION_ANSWER;
            }
            if ends(left, ':') || left.spans.iter().all(|s| s.bold) {
                return 75;
            }
        }
    }
    if matches!(left.kind, BlockKind::Code) && ordinary(right) {
        return 70;
    }
    ORDINARY_BOUNDARY
}

pub(super) fn classify(blocks: &[Block], rows: &[Placement], balance: i16) -> Vec<Relation> {
    let mut relations = Vec::with_capacity(rows.len());
    let groups = Groups::for_balance(balance);
    let mut list = 0..0;
    let mut closing_left = 0;
    for (i, row) in rows.iter().enumerate() {
        let block = &blocks[row.index];
        let lines = row.metrics.text_lines.max(row.lines);
        let mut inside = ORDINARY_SPLIT;
        let mut before = 0;
        if i > 0 {
            let previous = &rows[i - 1];
            let left = &blocks[previous.index];
            before = connection(left, block);
            let previous_lines = previous.metrics.text_lines.max(previous.lines);
            if before != REQUIRED && (previous_lines > 3 || lines > 8) {
                before = before.min(45);
            }
            if before == QUESTION_ANSWER || matches!(left.kind, BlockKind::Heading(_)) {
                inside = if lines <= 6 { 75 } else { 45 };
            }
        }
        if matches!(block.kind, BlockKind::Heading(_)) {
            closing_left = if closing(block) { 2 } else { 0 };
        } else if closing_left > 0 && ordinary(block) {
            inside = if lines <= 8 { 75 } else { 45 };
            before = before.max(65);
            closing_left -= 1;
        } else {
            closing_left = 0;
        }
        // Avoid leaving the last short paragraph of a section alone
        // immediately above the next heading.
        if i > 0
            && ordinary(block)
            && ordinary(&blocks[rows[i - 1].index])
            && (1..=3).contains(&lines)
            && (1..=3).contains(&rows[i - 1].metrics.text_lines.max(rows[i - 1].lines))
            && rows
                .get(i + 1)
                .is_some_and(|r| matches!(blocks[r.index].kind, BlockKind::Heading(_)))
        {
            before = before.max(60);
        }
        if lists::is_item(block) {
            if i >= list.end {
                let count = rows[i..]
                    .iter()
                    .take_while(|r| lists::same_list(block, &blocks[r.index]))
                    .count();
                list = i..i + count;
            }
            if i > 0 {
                let parent = &blocks[rows[i - 1].index];
                // The first child has a new list ID but still needs its parent.
                if lists::is_item(parent) && lists::attached(parent, block) {
                    before = REQUIRED;
                } else if i > list.start {
                    before = if groups.permits_split(i - list.start, list.end - i) {
                        (20 + 45 * 20_usize.saturating_sub(list.len()) / 16).min(65) as u8
                    } else {
                        REQUIRED
                    };
                }
            }
        }
        relations.push(Relation { before, inside });
    }
    relations
}

#[cfg(test)]
mod tests {
    use super::*;

    fn weights(text: &str, balance: i16) -> Vec<Relation> {
        let blocks = crate::markdown::parse(text, None);
        let rows = (0..blocks.len())
            .map(|index| Placement {
                metrics: Default::default(),
                quality: Default::default(),
                index,
                page: 1,
                width: 200.,
                lines: 1,
                last: 75.,
                hyphens: 0,
                split: false,
                column_split: false,
                gap: None,
                shortfall: None,
            })
            .collect::<Vec<_>>();
        classify(&blocks, &rows, balance)
    }

    #[test]
    fn semantic_links_depend_on_structure_and_on_both_neighbours() {
        let q = weights("Hvorfor?\n\nDerfor.\n\nNår?\n\nHvem?", 0);
        assert_eq!((q[1].before, q[1].inside, q[3].before), (90, 75, 10));
        for title in [
            "Konklusjon",
            "SUMMARY",
            "Anbefalinger",
            "Conclusion",
            "4.2 Konklusjon:",
        ] {
            let v = weights(&format!("## {title}\n\nA.\n\nB.\n\nC."), 0);
            assert_eq!(
                (v[1].before, v[2].before, v[2].inside, v[3].inside),
                (100, 65, 75, 35)
            );
        }
        let ordinary = weights("## Other\n\nA.\n\nB.\n\nC.", 0);
        assert_eq!(ordinary[2].inside, 35);
        let code = weights("Example:\n\n~~~\nx = 1\n~~~\n\nExplanation.", 0);
        assert_eq!((code[1].before, code[2].before), (85, 70));
        let table = weights("Resultat\n\n| Måling | Tid |\n| --- | --- |\n| A | B |", 0);
        assert_eq!(table[1].before, 85);
        let chart = |body| {
            weights(
                &format!(
                    "| Month | Sales |\n| --- | --- |\n| May | 10 |\n\n~~~mermaid\n{body}\n~~~"
                ),
                0,
            )
            .last()
            .unwrap()
            .before
        };
        assert_eq!(chart("xychart\nline [10]"), 100);
        assert_eq!(chart("xychart\nline [invalid]"), 10);
        assert_eq!(chart("flowchart TD\nA --> B"), 10);
    }

    #[test]
    fn nested_first_item_is_attached_but_a_new_list_can_move() {
        let text = "- Parent\n  - Child\n- Last\n\n1. New list\n2. Next\n";
        for step in -2..=2 {
            let v = weights(text, step);
            assert_eq!(v[1].before, 100);
            assert!(v[3].before < 100);
        }
    }

    #[test]
    fn list_length_and_filling_control_only_interior_edges() {
        let items = |n, balance| weights(&format!("Intro\n\n{}", "- Entry\n".repeat(n)), balance);
        let four = items(4, 2);
        assert_eq!(
            four.iter().map(|r| r.before).collect::<Vec<_>>(),
            [0, 85, 100, 65, 100]
        );
        assert_eq!(items(4, 0)[3].before, 100);
        let twenty = items(20, 0);
        assert_eq!(
            (twenty[2].before, twenty[11].before, twenty[20].before),
            (100, 20, 100)
        );
    }
}
