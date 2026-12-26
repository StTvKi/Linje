// Project terminology is applied explicitly, once per review. Match source spans
// from Linje Writer's parser so link targets, markup, calculations and code stay intact.
use crate::locale::pick as tr;
use ark_desktop::markdown::{self, BlockKind};
use std::{collections::BTreeSet, io};

pub type Term = [String; 2];

pub fn validate(terms: &[Term]) -> io::Result<()> {
    match problem(terms) {
        None => Ok(()),
        Some((_, message)) => Err(io::Error::other(message)),
    }
}

pub fn problem(terms: &[Term]) -> Option<(usize, &'static str)> {
    let mut seen = BTreeSet::new();
    for (i, [old, new]) in terms.iter().enumerate() {
        if old.trim().is_empty()
            || new.trim().is_empty()
            || old == new
            || old.contains(['\r', '\n', '\0'])
            || new.contains(['\r', '\n', '\0'])
        {
            return Some((
                i,
                tr(
                    "Enter a term and a different preferred term.",
                    "Fyll ut begge feltene med ulike uttrykk.",
                ),
            ));
        }
        if !seen.insert(old) {
            return Some((
                i,
                tr(
                    "Give each term one preferred spelling.",
                    "Gi hvert uttrykk én foretrukket skrivemåte.",
                ),
            ));
        }
    }
    None
}

fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

pub fn apply(text: &mut String, terms: &[Term], details: &mut Vec<String>) {
    if terms.is_empty() {
        return;
    }
    let blocks = markdown::parse_shared(text, None);
    let positions = text
        .char_indices()
        .map(|(i, _)| i)
        .chain([text.len()])
        .collect::<Vec<_>>();
    let mut matches = vec![];
    for block in blocks
        .iter()
        .filter(|b| matches!(b.kind, BlockKind::Heading(_) | BlockKind::Text))
    {
        for span in &block.spans {
            if span.code
                || span.math.is_some()
                || span.image.is_some()
                || span.link.is_some()
                || span.footnote.is_some()
            {
                continue;
            }
            let Some(range) = &span.source else { continue };
            let (Some(&start), Some(&end)) = (positions.get(range.start), positions.get(range.end))
            else {
                continue;
            };
            if text.get(start..end) != Some(&span.text) {
                continue;
            }
            for (i, [old, _]) in terms.iter().enumerate() {
                for (pos, _) in span.text.match_indices(old) {
                    let at = start + pos;
                    let to = at + old.len();
                    if !text[..at].chars().next_back().is_some_and(word)
                        && !text[to..].chars().next().is_some_and(word)
                    {
                        matches.push((at, to, i));
                    }
                }
            }
        }
    }
    // Longest match wins at the same position. Never process a replacement again.
    matches.sort_by_key(|&(a, b, _)| (a, std::cmp::Reverse(b)));
    let mut end = 0;
    let mut counts = vec![0; terms.len()];
    let mut out = String::with_capacity(text.len());
    for (a, b, i) in matches {
        if a < end {
            continue;
        }
        out.push_str(&text[end..a]);
        out.push_str(&terms[i][1]);
        counts[i] += 1;
        end = b;
    }
    if end > 0 {
        out.push_str(&text[end..]);
        *text = out;
    }
    for ([old, new], count) in terms.iter().zip(counts) {
        if count > 0 {
            details.push(format!("{count} × “{old}” → “{new}”"));
        }
    }
}
