//! A lossless view of the templates Writer can edit as fields. All ranges
//! refer to the draft. Shared math remains the authority for rendering/export.
use super::{Range, tr, tr_format};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Kind {
    Fraction,
    Root,
    NthRoot,
    Power,
    Index,
    Sum,
    Integral,
    Limit,
    Matrix(usize, usize),
    Vector,
    Bar,
    Hat,
    Dot,
    DoubleDot,
    Tilde,
}
use Kind::*;

pub(super) const ACCENTS: [Kind; 5] = [Bar, Hat, Dot, DoubleDot, Tilde];
const BASIC: [Kind; 7] = [Fraction, Root, NthRoot, Sum, Integral, Limit, Vector];

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Fraction => tr("Fraction", "Brøk"),
            Root => tr("Root", "Rot"),
            NthRoot => tr("Nth root", "N-te rot"),
            Power => tr("Power", "Potens"),
            Index => tr("Index", "Indeks"),
            Sum => tr("Sum", "Sum"),
            Integral => "Integral",
            Limit => tr("Limit", "Grenseverdi"),
            Matrix(..) => tr("Matrix", "Matrise"),
            Vector => tr("Vector", "Vektor"),
            Bar => tr("Bar", "Strek"),
            Hat => tr("Hat", "Hatt"),
            Dot => tr("Dot", "Prikk"),
            DoubleDot => tr("Double dot", "To prikker"),
            Tilde => "Tilde",
        }
    }
    fn delimiters(self) -> &'static [&'static str] {
        match self {
            Fraction => &[r"\frac{", "}{", "}"],
            Root => &[r"\sqrt{", "}"],
            NthRoot => &[r"\sqrt[{", "}]{", "}"],
            Power => &["{", "}^{", "}"],
            Index => &["{", "}_{", "}"],
            Sum => &[r"\sum_{", "}^{", "}{", "}"],
            Integral => &[r"\int_{", "}^{", "}{", r"}\,d{", "}"],
            Limit => &[r"\lim_{", "}{", "}"],
            Matrix(..) => &[r"\begin{pmatrix}", r"\end{pmatrix}"],
            Vector => &[r"\vec{", "}"],
            Bar => &[r"\bar{", "}"],
            Hat => &[r"\hat{", "}"],
            Dot => &[r"\dot{", "}"],
            DoubleDot => &[r"\ddot{", "}"],
            Tilde => &[r"\tilde{", "}"],
        }
    }
    fn label(self, index: usize) -> String {
        match self {
            Fraction => [tr("Numerator", "Teller"), tr("Denominator", "Nevner")][index],
            NthRoot if index == 0 => tr("Degree", "Grad"),
            Root | NthRoot => tr("Radicand", "Rotuttrykk"),
            Power | Index if index == 0 => tr("Base", "Grunntall"),
            Power => tr("Exponent", "Eksponent"),
            Index => self.name(),
            Sum | Integral => [
                tr("Lower", "Nedre"),
                tr("Upper", "Øvre"),
                tr("Expression", "Uttrykk"),
                tr("Variable", "Variabel"),
            ][index],
            Limit if index == 0 => "x → 0",
            Matrix(_, cols) => {
                let (r, c) = (index / cols + 1, index % cols + 1);
                return tr_format!("Row {r}, column {c}", "Rad {r}, kolonne {c}");
            }
            _ => tr("Expression", "Uttrykk"),
        }
        .into()
    }

    // Return the next field to focus, relative to the inserted source.
    pub fn wrap(self, selected: &str) -> (String, usize) {
        let d = self.delimiters();
        let mut text = d[0].to_owned();
        let mut focus = None;
        let primary = match self {
            Sum | Integral => 2,
            Limit | NthRoot => 1,
            _ => 0,
        };
        let count = match self {
            Matrix(r, c) => r * c,
            _ => d.len() - 1,
        };
        for i in 0..count {
            if i == primary && !selected.is_empty() {
                text.push_str(selected);
            } else {
                focus.get_or_insert(text.len());
            }
            if let Matrix(_, cols) = self
                && i + 1 < count
            {
                text.push_str(if (i + 1).is_multiple_of(cols) {
                    r"\\"
                } else {
                    "&"
                });
            } else {
                text.push_str(if i + 1 == count {
                    d.last().unwrap()
                } else {
                    d[i + 1]
                });
            }
        }
        let at = focus.unwrap_or(text.len());
        (text, at)
    }
}

#[derive(Debug)]
pub(super) struct Field {
    pub bytes: Range<usize>,
    pub label: String,
    pub required: bool,
    pub depth: usize,
    pub before: bool,
    pub single: bool,
    pub parent: Option<(Kind, Range<usize>)>,
}

#[derive(Debug)]
pub(super) enum Piece {
    Text(usize),
    Group(Kind, Vec<Row>),
}

#[derive(Debug, Default)]
pub(super) struct Row(pub Vec<Piece>);

#[derive(Debug, Default)]
pub(super) struct Fields {
    pub row: Row,
    pub slots: Vec<Field>,
}

impl Fields {
    pub fn read(text: &str) -> Option<Self> {
        if text.len() > 2100 || text.contains(['\n', '\r', '\t']) {
            return None;
        }
        let mut reader = Reader {
            text,
            pos: 0,
            slots: vec![],
        };
        let row = reader.row(0, tr("Type a formula", "Skriv en formel").into())?;
        (reader.pos == text.len()).then_some(Self {
            row,
            slots: reader.slots,
        })
    }
    pub fn incomplete(&self, body: &str) -> bool {
        self.slots
            .iter()
            .any(|f| f.required && body[f.bytes.clone()].trim().is_empty())
    }
    pub fn at(&self, offset: usize) -> usize {
        self.slots
            .iter()
            .position(|s| s.bytes.contains(&offset) || s.bytes.end == offset)
            .unwrap_or(0)
    }
    pub fn next(&self, current: usize, reverse: bool) -> Option<usize> {
        let mut iter = self.slots.iter().enumerate().filter(|(_, s)| !s.before);
        if reverse {
            iter.rfind(|(i, _)| *i < current)
        } else {
            iter.find(|(i, _)| *i > current)
        }
        .map(|(i, _)| i)
    }
}

struct Reader<'a> {
    text: &'a str,
    pos: usize,
    slots: Vec<Field>,
}

impl Reader<'_> {
    fn rest(&self) -> &str {
        &self.text[self.pos..]
    }
    fn take(&mut self, token: &str) -> bool {
        if !self.rest().starts_with(token) {
            return false;
        }
        self.pos += token.len();
        true
    }
    fn row(&mut self, depth: usize, label: String) -> Option<Row> {
        if depth > 12 {
            return None;
        }
        let mut parts = vec![];
        loop {
            let start = self.pos;
            self.pos += self
                .rest()
                .find(['\\', '{', '}', '^', '_', '$', '&'])
                .unwrap_or(self.rest().len());
            // A shorthand script binds to the last atom, e.g. the x in 2x^2.
            let shorthand = self.rest().starts_with(['^', '_']);
            if shorthand {
                let base = self.text[start..self.pos].chars().next_back()?;
                if !base.is_alphanumeric() {
                    return None;
                }
                self.pos -= base.len_utf8();
            }
            let end = self.pos;
            let more = shorthand
                || self.rest().starts_with(['\\', '{'])
                    && !self.rest().starts_with(r"\\")
                    && !self.rest().starts_with(r"\end{");
            let required = !more && parts.is_empty();
            let before = more && start == end;
            parts.push(Piece::Text(self.slots.len()));
            self.slots.push(Field {
                bytes: start..end,
                depth,
                required,
                before,
                single: false,
                parent: None,
                label: if required {
                    label.clone()
                } else if before {
                    tr("Before", "Før").into()
                } else {
                    tr("Continue", "Fortsett").into()
                },
            });
            if !more {
                break;
            }
            let first = self.slots.len();
            let group = self.group(depth + 1, shorthand)?;
            let Piece::Group(kind, _) = &group else {
                return None;
            };
            for field in &mut self.slots[first..] {
                field.parent.get_or_insert((*kind, end..self.pos));
            }
            parts.push(group);
        }
        Some(Row(parts))
    }
    fn argument(&mut self, depth: usize, label: String) -> Option<Row> {
        if self.take("{") {
            let row = self.row(depth, label)?;
            return self.take("}").then_some(row);
        }
        let ch = self.rest().chars().next().filter(|c| c.is_alphanumeric())?;
        let start = self.pos;
        self.pos += ch.len_utf8();
        let id = self.slots.len();
        self.slots.push(Field {
            bytes: start..self.pos,
            label,
            depth,
            required: true,
            before: false,
            single: true,
            parent: None,
        });
        Some(Row(vec![Piece::Text(id)]))
    }
    fn group(&mut self, depth: usize, shorthand: bool) -> Option<Piece> {
        if shorthand || self.rest().starts_with('{') {
            let base = self.argument(depth, Power.label(0))?;
            let kind = if self.take("^") {
                Power
            } else if self.take("_") {
                Index
            } else {
                return None;
            };
            let script = self.argument(depth, kind.label(1))?;
            return Some(Piece::Group(kind, vec![base, script]));
        }
        if self.take(Matrix(0, 0).delimiters()[0]) {
            let mut cells = vec![];
            let mut cols = None;
            let mut n = 0;
            loop {
                cells.push(self.row(depth, String::new())?);
                n += 1;
                if n > 16 || cells.len() > 256 {
                    return None;
                }
                if self.take("&") {
                    continue;
                }
                if *cols.get_or_insert(n) != n {
                    return None;
                }
                if self.take(Matrix(0, 0).delimiters()[1]) {
                    break;
                }
                if !self.take(r"\\") {
                    return None;
                }
                n = 0;
            }
            let kind = Matrix(cells.len() / n, n);
            for (i, cell) in cells.iter().enumerate() {
                if let [Piece::Text(id)] = cell.0.as_slice() {
                    self.slots[*id].label = kind.label(i);
                }
            }
            return Some(Piece::Group(kind, cells));
        }
        let kind = BASIC
            .into_iter()
            .chain(ACCENTS)
            .find(|k| self.take(k.delimiters()[0]))?;
        let mut rows = vec![];
        for (i, sep) in kind.delimiters()[1..].iter().enumerate() {
            rows.push(self.row(depth, kind.label(i))?);
            if !self.take(sep) {
                return None;
            }
        }
        Some(Piece::Group(kind, rows))
    }
}
