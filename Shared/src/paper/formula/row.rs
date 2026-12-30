//! Inter-atom glue, expressed in TeX math units (1/18 of the current em).
use super::{Expression, Graphic, Layout, Level, Style, Variant};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Ordinary,
    Operator,
    Binary,
    Relation,
    Open,
    Close,
    Punctuation,
    Inner,
}
use Class::*;

fn class(expr: &Expression) -> Option<Class> {
    Some(match expr {
        Expression::Scripts { base, .. } => class(base).unwrap_or(Ordinary),
        Expression::Operator(_) | Expression::Styled(Variant::Operator, _) => Operator,
        Expression::Fraction(..) | Expression::Fenced(..) => Inner,
        Expression::Space(_) => return None,
        Expression::Text(s) => match s.as_str() {
            "=" | "≠" | "<" | ">" | "≤" | "≥" | "≈" | "≡" | "→" | "←" | "⇒" | "↔" | "∈" | "∉"
            | ":" => Relation,
            "+" | "−" | "×" | "÷" | "·" | "±" | "∓" | "*" => Binary,
            "(" | "[" | "{" | "⟨" => Open,
            ")" | "]" | "}" | "⟩" => Close,
            "," | ";" => Punctuation,
            _ if s.trim().is_empty() => return None,
            _ => Ordinary,
        },
        _ => Ordinary,
    })
}

fn spacing(left: Class, right: Class, script: bool) -> f64 {
    match (left, right) {
        (Open, _) | (_, Close | Punctuation) | (Relation, Relation) => 0.,
        (Ordinary | Close | Inner | Operator, Operator) | (Operator, Ordinary | Inner) => 3.,
        _ if script => 0.,
        (Punctuation, _) => 3.,
        (Relation, _) | (_, Relation) => 5.,
        (Binary, _) | (_, Binary) => 4.,
        (Inner, _) | (_, Inner) => 3.,
        _ => 0.,
    }
}

impl Layout<'_> {
    pub(super) fn text(&mut self, text: &str, style: Style) -> Graphic {
        if style.variant == Variant::Text {
            let size = style.em() / self.typesetter.style.graphics.inline_math_scale;
            return Graphic::text(text, size, self.face, self.typesetter);
        }
        let mut out = Graphic::empty();
        for ch in text.chars().filter(|c| !c.is_whitespace()) {
            let letter = Graphic::letter(ch, style).unwrap_or_else(|| {
                Graphic::text(&ch.to_string(), style.em(), self.face, self.typesetter)
            });
            if text.len() == ch.len_utf8() {
                return letter;
            }
            out.place(letter, out.width, 0.);
        }
        out
    }

    pub(super) fn row(&mut self, row: &[Expression], style: Style) -> Graphic {
        if let [child] = row {
            return self.layout(child, style);
        }
        if style.variant == Variant::Text && row.iter().all(|e| matches!(e, Expression::Text(_))) {
            let mut text = String::new();
            for item in row {
                if let Expression::Text(s) = item {
                    text.push_str(s);
                }
            }
            return self.text(&text, style);
        }
        let mut out = Graphic::empty();
        let mu = style.em() / 18.;
        let script = matches!(style.level, Level::Script | Level::ScriptScript);
        let mut previous = None;
        let mut x = 0.;
        for (i, item) in row.iter().enumerate() {
            let Some(mut kind) = class(item) else {
                if let Expression::Space(amount) = item {
                    x += f64::from(*amount) * mu;
                } else if style.variant == Variant::Text {
                    x += 6. * mu;
                }
                continue;
            };
            // A sign at the start or after an operator is unary.
            if kind == Binary
                && (matches!(
                    previous,
                    None | Some(Binary | Relation | Open | Operator | Punctuation)
                ) || matches!(
                    row[i + 1..].iter().find_map(class),
                    None | Some(Relation | Close | Punctuation)
                ))
            {
                kind = Ordinary;
            }
            if let Some(left) = previous {
                x += spacing(left, kind, script) * mu;
            }
            let child = self.layout(item, style);
            let advance = child.width + child.italic;
            out.place(child, x, 0.);
            x += advance;
            previous = Some(kind);
        }
        out.width = x;
        out
    }
}
