//! Project the shared parser's source ranges onto the visual editor.
//! Only the structure is reconstructed. Edits use the original draft.
use super::{Range, input::Input, tr, tr_format};
use crate::math::{self, Accent, SourceKind as Part, SourcePart, Variant};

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
    Scripts { upper_first: bool },
    Fence(char, char),
    Styled(Variant),
    Braces,
}
use Kind::*;

pub(super) const ACCENTS: [Kind; 5] = [Bar, Hat, Dot, DoubleDot, Tilde];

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
            Scripts { .. } => tr("Scripts", "Indeks og potens"),
            Fence(..) => tr("Delimiters", "Parenteser"),
            Styled(Variant::Text) => tr("Text", "Tekst"),
            Styled(Variant::Bold) => tr("Bold", "Fet skrift"),
            Styled(Variant::Operator) => tr("Operator", "Operator"),
            Styled(_) => tr("Upright", "Rett skrift"),
            Braces => tr("Group", "Gruppe"),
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
            _ => unreachable!("only palette templates can wrap a selection"),
        }
    }
    fn label(self, index: usize) -> String {
        match self {
            Fraction => [tr("Numerator", "Teller"), tr("Denominator", "Nevner")][index],
            NthRoot if index == 0 => tr("Degree", "Grad"),
            Root | NthRoot => tr("Radicand", "Rotuttrykk"),
            Power | Index | Scripts { .. } if index == 0 => tr("Base", "Grunntall"),
            Scripts { upper_first } => {
                return if upper_first == (index == 1) {
                    Power.label(1)
                } else {
                    Index.label(1)
                };
            }
            Styled(_) => self.name(),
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

    pub fn primary(self) -> usize {
        match self {
            Sum | Integral => 2,
            Limit | NthRoot => 1,
            _ => 0,
        }
    }

    pub fn count(self) -> usize {
        match self {
            Matrix(r, c) => r * c,
            _ => self.delimiters().len() - 1,
        }
    }

    pub fn wrap(self, selected: &str) -> (String, usize) {
        self.wrap_at(selected, self.primary())
    }

    // Return the next field to focus, relative to the inserted source.
    pub fn wrap_at(self, selected: &str, position: usize) -> (String, usize) {
        let d = self.delimiters();
        let mut text = d[0].to_owned();
        let mut focus = None;
        let count = self.count();
        for i in 0..count {
            if i == position && !selected.is_empty() {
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
    pub input: Input,
    pub bytes: Range<usize>,
    pub label: String,
    pub required: bool,
    pub depth: usize,
    pub before: bool,
    pub single: bool,
    pub parent: Option<Parent>,
}

pub(super) fn edge_label(before: bool) -> &'static str {
    if before {
        tr("Before", "Før")
    } else {
        tr("Continue", "Fortsett")
    }
}

#[derive(Debug)]
pub(super) struct Parent {
    pub kind: Kind,
    bytes: Range<usize>,
    argument: bool,
}

impl Parent {
    pub fn remove(&self, body: &mut String) -> usize {
        replace_part(body, self.bytes.clone(), self.argument, "")
    }
}

impl Span {
    pub fn replace(&self, body: &mut String, replacement: &str) -> usize {
        replace_part(body, self.bytes.clone(), self.single, replacement)
    }
}

// Keep a command and a following letter separate at both joins after a cut
// or paste. An unbraced argument must remain present even when emptied.
fn replace_part(body: &mut String, range: Range<usize>, single: bool, replacement: &str) -> usize {
    fn joins(left: &str, right: &str) -> bool {
        right.starts_with(|c: char| c.is_ascii_alphabetic())
            && left.rsplit_once('\\').is_some_and(|(_, word)| {
                !word.is_empty() && word.bytes().all(|b| b.is_ascii_alphabetic())
            })
    }
    let mut value = if single {
        format!("{{{replacement}}}")
    } else {
        replacement.to_owned()
    };
    let tail = &body[range.end..];
    if joins(
        &body[..range.start],
        if value.is_empty() { tail } else { &value },
    ) {
        value.insert(0, ' ');
    }
    let offset = range.start + value.len() - usize::from(single);
    if joins(&value, tail) {
        value.push(' ');
    }
    body.replace_range(range, &value);
    offset
}

// A complete piece of source and the visual fields it contains. A bare
// argument (e.g. the root in x^\sqrt{2}) must stay a single atom on edit.
#[derive(Clone, Debug)]
pub(super) struct Span {
    pub bytes: Range<usize>,
    pub slots: Range<usize>,
    pub single: bool,
}

#[derive(Debug)]
pub(super) enum Piece {
    Text(usize),
    Group(Kind, Vec<Row>, Span),
}

#[derive(Debug, Default)]
pub(super) struct Row(pub Vec<Piece>);

#[derive(Debug, Default)]
pub(super) struct Fields {
    pub row: Row,
    pub slots: Vec<Field>,
    pub fractions: Vec<FractionParts>,
}

#[derive(Debug)]
pub(super) struct FractionParts {
    pub slots: Range<usize>,
    pub top: Range<usize>,
    pub bottom: Range<usize>,
}

impl Fields {
    pub fn edge(&self, i: usize) -> bool {
        i == 0 || i + 1 == self.slots.len()
    }

    pub fn compact(&self, i: usize, active: usize) -> bool {
        let field = &self.slots[i];
        i != active && !self.edge(i) && !field.required && field.input.value.is_empty()
    }

    pub fn read(text: &str) -> Option<Self> {
        let root = math::editor_parts(text)?;
        let mut reader = Reader {
            text,
            slots: vec![],
            fractions: vec![],
        };
        let row = reader.row(&root, 0, tr("Type a formula", "Skriv en formel").into());
        Some(Self {
            row,
            slots: reader.slots,
            fractions: reader.fractions,
        })
    }
    pub fn incomplete(&self, body: &str) -> bool {
        self.slots
            .iter()
            .any(|f| f.required && body[f.bytes.clone()].trim().is_empty())
    }
    pub fn at(&self, offset: usize) -> usize {
        self.slots
            .partition_point(|s| s.bytes.end < offset)
            .min(self.slots.len() - 1)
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
    slots: Vec<Field>,
    fractions: Vec<FractionParts>,
}

impl Reader<'_> {
    fn field(
        &mut self,
        bytes: Range<usize>,
        leaves: &[SourcePart],
        depth: usize,
        label: String,
        required: bool,
        single: bool,
    ) -> Piece {
        let mut input = Input::default();
        for leaf in leaves {
            let raw = &self.text[leaf.bytes.clone()];
            if let Part::Leaf(Some(ch)) = leaf.kind
                && raw.starts_with('\\')
            {
                input.push(ch, leaf.bytes.clone());
            } else {
                input.literal(self.text, leaf.bytes.clone());
            }
        }
        let id = self.slots.len();
        self.slots.push(Field {
            input,
            bytes,
            label,
            depth,
            required,
            single,
            before: false,
            parent: None,
        });
        Piece::Text(id)
    }

    fn row(&mut self, row: &SourcePart, depth: usize, label: String) -> Row {
        let mut nodes = row.children.as_slice();
        let mut parts = vec![];
        let mut start = row.bytes.start;
        loop {
            let n = nodes
                .iter()
                .take_while(|p| matches!(p.kind, Part::Leaf(_)))
                .count();
            let (leaves, tail) = nodes.split_at(n);
            let end = tail.first().map_or(row.bytes.end, |p| p.bytes.start);
            let required = tail.is_empty() && parts.is_empty();
            let before = !tail.is_empty() && start == end;
            let hint = if required {
                label.clone()
            } else {
                edge_label(before || parts.is_empty()).into()
            };
            parts.push(self.field(start..end, leaves, depth, hint, required, false));
            self.slots.last_mut().unwrap().before = before;
            if tail.is_empty() {
                break;
            }
            let (piece, used) = self.group(tail, depth + 1, false);
            parts.push(piece);
            start = tail[used - 1].bytes.end;
            nodes = &tail[used..];
        }
        Row(parts)
    }

    fn argument(&mut self, part: &SourcePart, depth: usize, label: String) -> Row {
        match part.kind {
            Part::Braces => self.row(&part.children[0], depth, label),
            Part::Row => self.row(part, depth, label),
            Part::Leaf(_) => Row(vec![self.field(
                part.bytes.clone(),
                std::slice::from_ref(part),
                depth,
                label,
                true,
                true,
            )]),
            _ => Row(vec![
                self.group(std::slice::from_ref(part), depth + 1, true).0,
            ]),
        }
    }

    // Only associate the operand and differential with the operator when
    // Writer's explicit template boundaries are present. Never guess how
    // much of an unbraced sum or integral belongs to it.
    fn template(&self, nodes: &[SourcePart]) -> Option<(Kind, usize)> {
        let op = &nodes[0];
        let body = nodes.get(1)?;
        if !matches!(body.kind, Part::Braces)
            || !matches!(op.kind, Part::Scripts { upper_first: false })
        {
            return None;
        }
        let name = &self.text[op.children[0].bytes.clone()];
        match (name, op.children.len()) {
            (r"\sum", 3) => Some((Sum, 2)),
            (r"\lim", 2) => Some((Limit, 2)),
            (r"\int", 3)
                if nodes.len() >= 5
                    && matches!(nodes[4].kind, Part::Braces)
                    && &self.text[body.bytes.end..nodes[4].bytes.start] == r"\,d" =>
            {
                Some((Integral, 5))
            }
            _ => None,
        }
    }

    fn group(&mut self, nodes: &[SourcePart], depth: usize, argument: bool) -> (Piece, usize) {
        let part = &nodes[0];
        let mut args: Vec<_> = part.children.iter().collect();
        let mut used = 1;
        let mut fence = None;
        let kind = match &part.kind {
            Part::Fraction => Fraction,
            Part::Root if args.len() == 2 => {
                // The palette wraps the degree in braces, handwritten roots
                // often omit them. Both expose the degree as one argument.
                if let [degree] = args[0].children.as_slice()
                    && matches!(degree.kind, Part::Braces)
                {
                    args[0] = degree;
                }
                NthRoot
            }
            Part::Root => Root,
            Part::Accent(accent) => match accent {
                Accent::Bar => Bar,
                Accent::Hat => Hat,
                Accent::Vector => Vector,
                Accent::Dot => Dot,
                Accent::DoubleDot => DoubleDot,
                Accent::Tilde => Tilde,
            },
            Part::Styled(v) => Styled(*v),
            Part::Braces => Braces,
            Part::Fenced(l, r) => Fence(*l, *r),
            Part::Matrix {
                widths,
                fence: delimiters,
            } => {
                let cols = widths[0];
                if widths.iter().any(|&n| n != cols) {
                    // A ragged matrix has no rectangular grid. Keep just
                    // this part as editable source inside the surrounding row.
                    return (
                        self.field(
                            part.bytes.clone(),
                            &nodes[..1],
                            depth,
                            tr("Matrix source", "Matrisekilde").into(),
                            true,
                            false,
                        ),
                        1,
                    );
                }
                fence = *delimiters;
                Matrix(widths.len(), cols)
            }
            Part::Scripts { upper_first } => {
                if let Some((kind, n)) = self.template(nodes) {
                    used = n;
                    args.remove(0);
                    args.push(&nodes[1]);
                    if kind == Integral {
                        args.push(&nodes[4]);
                    }
                    kind
                } else if args.len() == 3 {
                    Scripts {
                        upper_first: *upper_first,
                    }
                } else if *upper_first {
                    Power
                } else {
                    Index
                }
            }
            Part::Row | Part::Leaf(_) => unreachable!("row and leaf handled by caller"),
        };
        let first = self.slots.len();
        let rows = args
            .iter()
            .enumerate()
            .map(|(i, arg)| self.argument(arg, depth, kind.label(i)))
            .collect();
        let range = part.bytes.start..nodes[used - 1].bytes.end;
        for field in &mut self.slots[first..] {
            field.parent.get_or_insert_with(|| Parent {
                kind,
                bytes: range.clone(),
                argument,
            });
        }
        let span = Span {
            bytes: range,
            slots: first..self.slots.len(),
            single: argument,
        };
        if kind == Fraction {
            self.fractions.push(FractionParts {
                slots: span.slots.clone(),
                top: args[0].bytes.clone(),
                bottom: args[1].bytes.clone(),
            });
        }
        let mut group = Piece::Group(kind, rows, span.clone());
        if let Some((l, r)) = fence {
            group = Piece::Group(Fence(l, r), vec![Row(vec![group])], span);
        }
        (group, used)
    }
}
