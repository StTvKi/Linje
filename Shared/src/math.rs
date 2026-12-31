use std::{ops::Range, sync::Arc};

use crate::markdown::{Block, BlockKind, Span};

const MAX_FORMULA_BYTES: usize = 2048;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    Normal,
    Roman,
    Bold,
    Text,
    Operator,
}

#[derive(Clone, Copy, Debug)]
pub enum FractionStyle {
    Auto,
    Display,
    Text,
}

#[derive(Debug)]
pub enum Expression {
    Text(String),
    Operator(&'static str),
    Styled(Variant, Box<Self>),
    Fenced(char, Box<Self>, char),
    /// Explicit math glue in eighteenths of an em.
    Space(i8),
    Row(Vec<Self>),
    Fraction(FractionStyle, Box<Self>, Box<Self>),
    Root(Option<Box<Self>>, Box<Self>),
    Accent(Accent, Box<Self>),
    Scripts {
        base: Box<Self>,
        sub: Option<Box<Self>>,
        sup: Option<Box<Self>>,
    },
    Matrix {
        rows: Vec<Vec<Self>>,
        fence: Option<(char, char)>,
    },
}

impl Expression {
    pub(crate) fn takes_limits(&self) -> bool {
        matches!(self, Self::Operator("∑" | "∏" | "lim"))
    }

    pub(crate) fn linear_text(&self) -> String {
        fn append(expression: &Expression, text: &mut String) {
            let group = |expression: &Expression, text: &mut String| {
                text.push('(');
                append(expression, text);
                text.push(')');
            };
            match expression {
                Expression::Text(value) => text.push_str(value),
                Expression::Operator(value) => text.push_str(value),
                Expression::Styled(_, value) => append(value, text),
                Expression::Space(mu) => {
                    if *mu > 0 {
                        text.push(' ');
                    }
                }
                Expression::Fenced(left, value, right) => {
                    if *left != '.' {
                        text.push(*left);
                    }
                    append(value, text);
                    if *right != '.' {
                        text.push(*right);
                    }
                }
                Expression::Row(row) => row.iter().for_each(|entry| append(entry, text)),
                Expression::Fraction(_, top, bottom) => {
                    group(top, text);
                    text.push('/');
                    group(bottom, text);
                }
                Expression::Root(degree, radicand) => {
                    text.push('√');
                    if let Some(degree) = degree {
                        text.push('[');
                        append(degree, text);
                        text.push(']');
                    }
                    group(radicand, text);
                }
                Expression::Accent(accent, base) => {
                    let mark = match accent {
                        Accent::Bar => '̅',
                        Accent::Hat => '̂',
                        Accent::Tilde => '̃',
                        Accent::Dot => '̇',
                        Accent::DoubleDot => '̈',
                        Accent::Vector => '⃗',
                    };
                    let mut value = String::new();
                    append(base, &mut value);
                    if value.chars().count() == 1 {
                        text.push_str(&value);
                    } else {
                        text.push('(');
                        text.push_str(&value);
                        text.push(')');
                    }
                    text.push(mark);
                }
                Expression::Scripts { base, sub, sup } => {
                    append(base, text);
                    for (operator, script) in [('_', sub), ('^', sup)] {
                        if let Some(script) = script {
                            text.push(operator);
                            group(script, text);
                        }
                    }
                }
                Expression::Matrix { rows, fence } => {
                    let (left, right) = fence.unwrap_or(('[', ']'));
                    text.push(left);
                    for (i, row) in rows.iter().enumerate() {
                        if i > 0 {
                            text.push_str("; ");
                        }
                        text.push('[');
                        for (j, cell) in row.iter().enumerate() {
                            if j > 0 {
                                text.push_str(", ");
                            }
                            append(cell, text);
                        }
                        text.push(']');
                    }
                    text.push(right);
                }
            }
        }
        let mut text = String::new();
        append(self, &mut text);
        text
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Accent {
    Bar,
    Hat,
    Tilde,
    Dot,
    DoubleDot,
    Vector,
}

impl Accent {
    fn for_command(command: &str) -> Option<Self> {
        Some(match command {
            "bar" | "overline" => Self::Bar,
            "hat" | "widehat" => Self::Hat,
            "tilde" | "widetilde" => Self::Tilde,
            "dot" => Self::Dot,
            "ddot" => Self::DoubleDot,
            "vec" => Self::Vector,
            _ => return None,
        })
    }
}

/// Spans in the original, undelimited formula. Retains braces, argument
/// boundaries and the source order of subscript and superscript.
#[derive(Debug)]
pub struct SourcePart {
    pub bytes: Range<usize>,
    pub kind: SourceKind,
    pub children: Vec<Self>,
}

#[derive(Debug)]
pub enum SourceKind {
    Row,
    Braces,
    /// Single-symbol commands have a display character. Other leaves
    /// (including named functions and explicit spacing) keep their spelling.
    Leaf(Option<char>),
    Scripts {
        upper_first: bool,
    },
    Fraction,
    Root,
    Accent(Accent),
    Styled(Variant),
    Fenced(char, char),
    Matrix {
        widths: Vec<usize>,
        fence: Option<(char, char)>,
    },
}

struct SourceMap {
    len: usize,
    parts: Vec<SourcePart>,
}

/// Use the document grammar even for a draft with empty template arguments.
/// Page composition and export never build the additional source map.
pub fn editor_parts(text: &str) -> Option<SourcePart> {
    if text.len() > MAX_FORMULA_BYTES {
        return None;
    }
    let mut parser = Parser::new(text);
    parser.map = Some(SourceMap {
        len: text.len(),
        parts: Vec::new(),
    });
    parser.row(&[])?;
    parser.map?.parts.pop()
}

struct Parser<'a> {
    rest: &'a str,
    depth: usize,
    in_text: bool,
    map: Option<SourceMap>,
}

impl<'a> Parser<'a> {
    fn new(rest: &'a str) -> Self {
        Self {
            rest,
            depth: 0,
            in_text: false,
            map: None,
        }
    }

    fn mark(&self) -> (usize, usize) {
        (
            self.rest.len(),
            self.map.as_ref().map_or(0, |m| m.parts.len()),
        )
    }

    fn record(&mut self, (remaining, first): (usize, usize), kind: SourceKind) {
        if let Some(map) = &mut self.map {
            let children = map.parts.split_off(first);
            map.parts.push(SourcePart {
                bytes: map.len - remaining..map.len - self.rest.len(),
                kind,
                children,
            });
        }
    }

    fn eat(&mut self, token: &str) -> bool {
        if let Some(rest) = self.rest.strip_prefix(token) {
            self.rest = rest;
            true
        } else {
            false
        }
    }

    fn row(&mut self, stop: &[&str]) -> Option<Expression> {
        if self.depth >= 24 {
            return None;
        }
        self.depth += 1;
        let start = self.mark();
        let mut row = Vec::new();
        while !self.rest.is_empty()
            && !stop.iter().any(|token| {
                self.rest.starts_with(token)
                    && (*token != "\\right" || !self.rest.starts_with("\\rightarrow"))
            })
        {
            let item = self.mark();
            let base = self.atom()?;
            let after_base = self.rest;
            let (mut sub, mut sup) = (None, None);
            loop {
                let rest = self.rest.trim_start();
                let (script, tail) = if let Some(tail) = rest.strip_prefix('_') {
                    (&mut sub, tail)
                } else if let Some(tail) = rest.strip_prefix('^') {
                    (&mut sup, tail)
                } else {
                    break;
                };
                if script.is_some() {
                    return None;
                }
                self.rest = tail;
                *script = Some(Box::new(self.argument()?));
            }
            row.push(if sub.is_some() || sup.is_some() {
                if self.map.is_some() {
                    self.record(
                        item,
                        SourceKind::Scripts {
                            upper_first: after_base.trim_start().starts_with('^'),
                        },
                    );
                }
                Expression::Scripts {
                    base: Box::new(base),
                    sub,
                    sup,
                }
            } else {
                base
            });
        }
        self.depth -= 1;
        self.record(start, SourceKind::Row);
        Some(Expression::Row(row))
    }

    fn argument(&mut self) -> Option<Expression> {
        if self.depth >= 24 {
            return None;
        }
        self.depth += 1;
        self.rest = self.rest.trim_start();
        let result = self.atom();
        self.depth -= 1;
        result
    }

    fn delimiter(&mut self) -> Option<char> {
        self.rest = self.rest.trim_start();
        let Expression::Text(value) = self.argument()? else {
            return None;
        };
        // The fence owns its delimiters. Only its content is an argument.
        if let Some(map) = &mut self.map {
            map.parts.pop();
        }
        value
            .chars()
            .next()
            .filter(|ch| ".()[]{}|‖⟨⟩/⌊⌋⌈⌉".contains(*ch))
    }

    fn atom(&mut self) -> Option<Expression> {
        if self.map.is_none() {
            return self.parse_atom();
        }
        let start = self.mark();
        let result = self.parse_atom()?;
        let kind = match &result {
            Expression::Row(_) => SourceKind::Braces,
            Expression::Text(s) => SourceKind::Leaf(s.chars().next()),
            Expression::Operator(s) => SourceKind::Leaf(s.chars().next().filter(|c| !c.is_ascii())),
            Expression::Space(_) => SourceKind::Leaf(None),
            Expression::Fraction(..) => SourceKind::Fraction,
            Expression::Root(..) => SourceKind::Root,
            Expression::Accent(accent, _) => SourceKind::Accent(*accent),
            Expression::Styled(style, _) => SourceKind::Styled(*style),
            Expression::Fenced(left, _, right) => SourceKind::Fenced(*left, *right),
            Expression::Matrix { rows, fence } => SourceKind::Matrix {
                widths: rows.iter().map(Vec::len).collect(),
                fence: *fence,
            },
            Expression::Scripts { .. } => unreachable!("scripts are attached in row"),
        };
        self.record(start, kind);
        Some(result)
    }

    fn parse_atom(&mut self) -> Option<Expression> {
        if self.eat("{") {
            let expression = self.row(&["}"])?;
            return self.eat("}").then_some(expression);
        }
        if self.eat("\\") {
            let end = self
                .rest
                .bytes()
                .take_while(u8::is_ascii_alphabetic)
                .count();
            let command = if end == 0 {
                self.rest.get(..self.rest.chars().next()?.len_utf8())?
            } else {
                &self.rest[..end]
            };
            self.rest = &self.rest[command.len()..];
            return match command {
                "frac" | "dfrac" | "tfrac" => Some(Expression::Fraction(
                    match command {
                        "dfrac" => FractionStyle::Display,
                        "tfrac" => FractionStyle::Text,
                        _ => FractionStyle::Auto,
                    },
                    Box::new(self.argument()?),
                    Box::new(self.argument()?),
                )),
                "sqrt" => {
                    let degree = if self.eat("[") {
                        let value = self.row(&["]"])?;
                        if !self.eat("]") {
                            return None;
                        }
                        Some(Box::new(value))
                    } else {
                        None
                    };
                    Some(Expression::Root(degree, Box::new(self.argument()?)))
                }
                "begin" => self.matrix(),
                "sum" => Some(Expression::Operator("∑")),
                "prod" => Some(Expression::Operator("∏")),
                "int" => Some(Expression::Operator("∫")),
                "iint" => Some(Expression::Operator("∬")),
                "iiint" => Some(Expression::Operator("∭")),
                "oint" => Some(Expression::Operator("∮")),
                "left" => {
                    let left = self.delimiter()?;
                    let body = self.row(&["\\right"])?;
                    self.eat("\\right").then_some(())?;
                    Some(Expression::Fenced(left, Box::new(body), self.delimiter()?))
                }
                "text" | "mathrm" | "mathbf" | "operatorname" => {
                    let variant = match command {
                        "mathrm" => Variant::Roman,
                        "mathbf" => Variant::Bold,
                        "operatorname" => Variant::Operator,
                        _ => Variant::Text,
                    };
                    let previous = self.in_text;
                    self.in_text = variant == Variant::Text;
                    let body = self.argument()?;
                    self.in_text = previous;
                    Some(Expression::Styled(variant, Box::new(body)))
                }
                "sin" | "cos" | "tan" | "ln" | "log" | "lim" => {
                    Some(Expression::Operator(symbol(command)?))
                }
                "quad" | "qquad" | "," | ";" | " " | "!" => {
                    Some(Expression::Space(match command {
                        "quad" => 18,
                        "qquad" => 36,
                        ";" => 5,
                        " " => 6,
                        "!" => -3,
                        _ => 3,
                    }))
                }
                _ => match Accent::for_command(command) {
                    Some(accent) => Some(Expression::Accent(accent, Box::new(self.argument()?))),
                    None => Some(Expression::Text(symbol(command)?.into())),
                },
            };
        }
        let ch = self.rest.chars().next()?;
        if matches!(ch, '}' | '^' | '_' | '$' | '&') || ch.is_control() && !ch.is_whitespace() {
            return None;
        }
        self.rest = &self.rest[ch.len_utf8()..];
        Some(match ch {
            '∑' => Expression::Operator("∑"),
            '∏' => Expression::Operator("∏"),
            '∫' => Expression::Operator("∫"),
            '∬' => Expression::Operator("∬"),
            '∭' => Expression::Operator("∭"),
            '∮' => Expression::Operator("∮"),
            _ => Expression::Text(match ch {
                '-' if !self.in_text => "−".into(),
                '\n' | '\r' | '\t' => " ".into(),
                _ => ch.to_string(),
            }),
        })
    }

    fn matrix(&mut self) -> Option<Expression> {
        if !self.eat("{") {
            return None;
        }
        let (environment, rest) = self.rest.split_once('}')?;
        let fence = match environment {
            "matrix" => None,
            "pmatrix" => Some(('(', ')')),
            "bmatrix" => Some(('[', ']')),
            "vmatrix" => Some(('|', '|')),
            "Bmatrix" => Some(('{', '}')),
            "Vmatrix" => Some(('‖', '‖')),
            _ => return None,
        };
        self.rest = rest;
        let end = format!("\\end{{{environment}}}");
        let mut rows = Vec::new();
        let mut row = Vec::new();
        loop {
            row.push(self.row(&["&", "\\\\", &end])?);
            if row.len() > 16 || rows.len() > 16 {
                return None;
            }
            if self.eat("&") {
                continue;
            }
            rows.push(std::mem::take(&mut row));
            if self.eat(&end) {
                break;
            }
            if !self.eat("\\\\") {
                return None;
            }
        }
        Some(Expression::Matrix { rows, fence })
    }
}

fn symbol(command: &str) -> Option<&'static str> {
    Some(match command {
        "alpha" => "α",
        "beta" => "β",
        "gamma" => "γ",
        "delta" => "δ",
        "epsilon" => "ε",
        "varepsilon" => "ϵ",
        "zeta" => "ζ",
        "eta" => "η",
        "theta" => "θ",
        "vartheta" => "ϑ",
        "iota" => "ι",
        "kappa" => "κ",
        "lambda" => "λ",
        "mu" => "μ",
        "nu" => "ν",
        "xi" => "ξ",
        "pi" => "π",
        "rho" => "ρ",
        "sigma" => "σ",
        "tau" => "τ",
        "upsilon" => "υ",
        "phi" => "φ",
        "varphi" => "ϕ",
        "chi" => "χ",
        "psi" => "ψ",
        "omega" => "ω",
        "Gamma" => "Γ",
        "Delta" => "Δ",
        "Theta" => "Θ",
        "Lambda" => "Λ",
        "Xi" => "Ξ",
        "Pi" => "Π",
        "Sigma" => "Σ",
        "Upsilon" => "Υ",
        "Phi" => "Φ",
        "Psi" => "Ψ",
        "Omega" => "Ω",
        "sum" => "∑",
        "prod" => "∏",
        "int" => "∫",
        "iint" => "∬",
        "oint" => "∮",
        "infty" => "∞",
        "pm" => "±",
        "mp" => "∓",
        "times" => "×",
        "cdot" => "·",
        "div" => "÷",
        "neq" | "ne" => "≠",
        "leq" | "le" => "≤",
        "geq" | "ge" => "≥",
        "approx" => "≈",
        "equiv" => "≡",
        "to" | "rightarrow" => "→",
        "leftarrow" => "←",
        "Rightarrow" => "⇒",
        "partial" => "∂",
        "nabla" => "∇",
        "in" => "∈",
        "notin" => "∉",
        "forall" => "∀",
        "exists" => "∃",
        "sin" => "sin",
        "cos" => "cos",
        "tan" => "tan",
        "log" => "log",
        "ln" => "ln",
        "lim" => "lim",
        "langle" => "⟨",
        "rangle" => "⟩",
        "vert" => "|",
        "ldots" | "dots" => "…",
        "{" => "{",
        "}" => "}",
        "%" => "%",
        "$" => "$",
        "_" => "_",
        "#" => "#",
        "&" => "&",
        _ => return None,
    })
}

fn parse(text: &str) -> Option<Arc<Expression>> {
    let text = text.trim();
    if text.is_empty() || text.len() > MAX_FORMULA_BYTES {
        return None;
    }
    let mut parser = Parser::new(text);
    let result = parser.row(&[])?;
    parser.rest.is_empty().then(|| Arc::new(result))
}

pub struct Formula {
    placeholder: Range<usize>,
    source: Range<usize>,
    expression: Option<Arc<Expression>>,
    display: bool,
}

// Validate the complete delimited expression using the document scanner.
pub fn editor_expression(source: &str) -> Option<Arc<Expression>> {
    if source.len() > 2100 {
        return None;
    }
    let (_, mut matches) = mask(source, &[]);
    let formula = matches.pop()?;
    (formula.source == (0..source.len())).then_some(formula.expression)?
}

pub fn mask(source: &str, protected: &[Range<usize>]) -> (Option<String>, Vec<Formula>) {
    if !source.contains('$') {
        return (None, Vec::new());
    }
    let mut candidates = Vec::new();
    let mut lines = source
        .split_inclusive('\n')
        .scan(0, |offset, line| {
            let at = *offset;
            *offset += line.len();
            Some((at, line))
        })
        .peekable();
    let mut fence: Option<(u8, usize)> = None;
    while let Some((offset, line)) = lines.next() {
        let start = line.trim_start_matches(' ');
        let indent = line.len() - start.len();
        let run = start
            .as_bytes()
            .first()
            .filter(|&&ch| matches!(ch, b'`' | b'~'))
            .map(|&marker| (marker, start.bytes().take_while(|&ch| ch == marker).count()));
        if indent <= 3
            && let Some((marker, count)) = run
            && count >= 3
        {
            if let Some((open, minimum)) = fence {
                if marker == open && count >= minimum && start[count..].trim().is_empty() {
                    fence = None;
                }
            } else {
                fence = Some((marker, count));
            }
            continue;
        }
        if fence.is_some() || indent > 3 || start.starts_with('\t') {
            continue;
        }
        let trimmed = start.trim_end();
        if trimmed == "$$" {
            // Markdown block boundaries end an unclosed display. Keep later displays independent.
            let closing = lines
                .clone()
                .take(64)
                .take_while(|(_, tail)| {
                    let text = tail.trim();
                    !text.is_empty()
                        && !text.starts_with(['#', '>', '`', '~'])
                        && (!text.starts_with("$$") || text == "$$")
                })
                .find(|(_, tail)| tail.trim() == "$$");
            if let Some((close, tail)) = closing {
                let expression = parse(&source[offset + line.len()..close]);
                candidates.push(Formula {
                    placeholder: offset + indent..offset + indent + 2,
                    source: offset + indent..close + tail.len() - tail.trim_start().len() + 2,
                    expression,
                    display: true,
                });
                for (at, _) in lines.by_ref() {
                    if at == close {
                        break;
                    }
                }
                continue;
            }
        }
        if let Some(inner) = trimmed
            .strip_prefix("$$")
            .and_then(|rest| rest.strip_suffix("$$"))
            && !inner.is_empty()
            && !inner.starts_with('$')
            && !inner.ends_with('$')
        {
            let range = offset + indent..offset + indent + trimmed.len();
            candidates.push(Formula {
                placeholder: range.clone(),
                source: range,
                expression: parse(inner),
                display: true,
            });
            continue;
        }
        scan_inline(line, offset, &mut candidates);
    }

    if !protected.is_empty() {
        candidates.retain(|formula| {
            let first = protected.partition_point(|span| span.end <= formula.source.start);
            protected.get(first).is_none_or(|span| {
                if formula.display {
                    span.start >= formula.placeholder.end
                } else {
                    span.start >= formula.source.end
                }
            })
        });
    }
    if candidates.is_empty() {
        return (None, candidates);
    }
    let mut masked = source.as_bytes().to_vec();
    for formula in &candidates {
        for byte in &mut masked[formula.placeholder.clone()] {
            *byte = b'Q';
        }
        for byte in &mut masked[formula.placeholder.end..formula.source.end] {
            if !matches!(*byte, b'\r' | b'\n') {
                *byte = b' ';
            }
        }
    }
    (String::from_utf8(masked).ok(), candidates)
}

fn scan_inline(line: &str, offset: usize, candidates: &mut Vec<Formula>) {
    let bytes = line.as_bytes();
    let mut index = 0;
    let mut code = 0;
    let mut target_depth = 0;
    let mut angle = false;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'\\' && code == 0 {
            index = (index + 2).min(bytes.len());
            continue;
        }
        if byte == b'`' && target_depth == 0 && !angle {
            let count = bytes[index..].iter().take_while(|&&ch| ch == b'`').count();
            if code == 0 {
                code = count;
            } else if code == count {
                code = 0;
            }
            index += count;
            continue;
        }
        if code == 0 {
            match byte {
                b'<' => angle = true,
                b'>' => angle = false,
                b'(' if index > 0 && bytes[index - 1] == b']' || target_depth > 0 => {
                    target_depth += 1
                }
                b')' if target_depth > 0 => target_depth -= 1,
                b'$' if !angle
                    && target_depth == 0
                    && bytes
                        .get(index + 1)
                        .is_some_and(|b| !b.is_ascii_whitespace() && *b != b'$')
                    && (index == 0 || bytes[index - 1] != b'$') =>
                {
                    let mut end = index + 1;
                    while end < bytes.len() && end - index <= MAX_FORMULA_BYTES {
                        if bytes[end] == b'\\' {
                            end += 2;
                            continue;
                        }
                        if bytes[end] == b'$' {
                            break;
                        }
                        end += 1;
                    }
                    if end < bytes.len()
                        && bytes[end] == b'$'
                        && !bytes[end - 1].is_ascii_whitespace()
                        && line[end + 1..]
                            .chars()
                            .next()
                            .is_none_or(|ch| !ch.is_alphanumeric() && ch != '$')
                    {
                        let inner = &line[index + 1..end];
                        let expression = parse(inner);
                        // TeX-style commands distinguish malformed formula source from currency.
                        if expression.is_some() || inner.contains('\\') {
                            let range = offset + index..offset + end + 1;
                            candidates.push(Formula {
                                placeholder: range.clone(),
                                source: range,
                                expression,
                                display: false,
                            });
                            index = end;
                        }
                    }
                }
                _ => {}
            }
        }
        index += 1;
    }
}

pub fn restore(blocks: &mut Vec<Block>, source: &str, formulas: &[Formula]) {
    if formulas.is_empty() {
        return;
    }
    let mut positions = crate::markdown::character_offsets(source);
    positions.push(source.len());
    for mut block in std::mem::take(blocks) {
        if let BlockKind::TableRow { cells, .. } = &mut block.kind {
            for cell in cells {
                replace_spans(cell, source, formulas, &positions);
            }
        } else if !matches!(
            block.kind,
            BlockKind::Code | BlockKind::Rule | BlockKind::PageBreak
        ) && replace_spans(&mut block.spans, source, formulas, &positions)
        {
            let mut prose = std::mem::take(&mut block.spans);
            let spans = std::mem::take(&mut prose);
            for span in spans {
                let display = span
                    .source
                    .as_ref()
                    .and_then(|range| positions.get(range.start))
                    .and_then(|byte| {
                        formulas
                            .binary_search_by_key(byte, |formula| formula.source.start)
                            .ok()
                    })
                    .is_some_and(|index| formulas[index].display);
                if display {
                    if prose.iter().any(|span| !span.text.trim().is_empty()) {
                        block.spans = std::mem::take(&mut prose);
                        let next = Block {
                            indent: block.indent,
                            quote_depth: block.quote_depth,
                            ..Block::default()
                        };
                        blocks.push(std::mem::replace(&mut block, next));
                    } else {
                        prose.clear();
                    }
                    blocks.push(Block {
                        kind: BlockKind::Math,
                        source_start: span.source.as_ref().map(|range| range.start),
                        spans: vec![span],
                        indent: block.indent,
                        quote_depth: block.quote_depth,
                        ..Block::default()
                    });
                    block.source_start = None;
                } else {
                    block.source_start = block
                        .source_start
                        .or_else(|| span.source.as_ref().map(|range| range.start));
                    prose.push(span);
                }
            }
            if !prose.iter().any(|span| !span.text.trim().is_empty()) {
                continue;
            }
            block.spans = prose;
        }
        blocks.push(block);
    }
}

fn replace_spans(
    spans: &mut Vec<Span>,
    source: &str,
    formulas: &[Formula],
    positions: &[usize],
) -> bool {
    let mut display = false;
    let original = std::mem::take(spans);
    for span in original {
        let Some((start, end)) = span
            .source
            .as_ref()
            .and_then(|range| Some((*positions.get(range.start)?, *positions.get(range.end)?)))
        else {
            spans.push(span);
            continue;
        };
        let first = formulas.partition_point(|formula| formula.placeholder.end <= start);
        let mut cursor = 0;
        let mut source_cursor = start;
        for formula in formulas[first..]
            .iter()
            .take_while(|formula| formula.placeholder.start < end)
        {
            if formula.placeholder.start < start || formula.placeholder.end > end {
                continue;
            }
            let length = formula.placeholder.len();
            let marker = "Q".repeat(length);
            let preferred = cursor + formula.placeholder.start.saturating_sub(source_cursor);
            let at = span
                .text
                .get(preferred..)
                .filter(|slice| slice.starts_with(&marker))
                .map(|_| preferred)
                .or_else(|| {
                    span.text
                        .get(cursor..)?
                        .find(&marker)
                        .map(|start| cursor + start)
                });
            let Some(at) = at else { continue };
            if at > cursor {
                let mut prefix = span.clone();
                prefix.text = span.text[cursor..at].into();
                prefix.source = Some(
                    char_index(positions, source_cursor)
                        ..char_index(positions, formula.placeholder.start),
                );
                spans.push(prefix);
            }
            let mut restored = span.clone();
            restored.text = source[formula.source.clone()].into();
            restored.math = formula.expression.clone();
            restored.source = Some(
                char_index(positions, formula.source.start)
                    ..char_index(positions, formula.source.end),
            );
            spans.push(restored);
            display |= formula.display;
            cursor = at + length;
            source_cursor = formula.placeholder.end;
        }
        if cursor == 0 {
            spans.push(span);
        } else if cursor < span.text.len() {
            let mut suffix = span;
            suffix.text.drain(..cursor);
            suffix.source = Some(char_index(positions, source_cursor)..char_index(positions, end));
            spans.push(suffix);
        }
    }
    display
}

fn char_index(positions: &[usize], byte: usize) -> usize {
    positions.partition_point(|position| *position < byte)
}
