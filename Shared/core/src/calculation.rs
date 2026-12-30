// Bounded, table-local arithmetic. No system locale, I/O or executable expressions.
use crate::sheet::{Cell, Change, Sheet, address};
use std::collections::HashMap;

type Result<T> = std::result::Result<T, &'static str>;
pub type Results = HashMap<Cell, Result<String>>;
const REF: &str = "#REF!";
const EMPTY: &str = "#EMPTY!";
const VALUE: &str = "#VALUE!";
const NUMBER: &str = "#NUMBER!";
const LIMIT: &str = "#LIMIT!";
const SYNTAX: &str = "#FORMULA!";
const MONEY: &str = "#CURRENCY!";
pub fn explanation(code: &str) -> &'static str {
    match code {
        REF => "Cell is missing or was deleted.",
        VALUE => "A number is required.",
        NUMBER => "Check the number format, size or decimal places.",
        "#AMBIG!" => "Ambiguous number. Use spaces for thousands.",
        EMPTY => "A required value is missing or the range is empty.",
        "#DIV/0!" => "Cannot divide by zero.",
        "#CYCLE!" => "Circular cell reference.",
        LIMIT => "Calculation exceeds the safety limit.",
        MONEY => "Incompatible currencies or units.",
        _ => "Check the formula, function and arguments.",
    }
}

// Twelve fractional places throughout. Final presentation rounding never feeds back.
use crate::decimal::{self, CURRENCIES, Input, SCALE, div, multiply};
#[derive(Clone, Copy, PartialEq, Debug)]
enum Unit {
    Plain,
    Percent,
    Money(&'static str),
}
#[derive(Clone, Copy, Debug)]
struct Number {
    raw: i128,
    unit: Unit,
}

fn numeric(s: &str) -> Result<Number> {
    if s.len() > 128 {
        return Err(VALUE);
    }
    if let Some(p) = s.strip_suffix('%') {
        return Ok(Number {
            raw: div(decimal::parse(p, Input::TableCell)?, 100)?,
            unit: Unit::Percent,
        });
    }
    for (marker, currency) in CURRENCIES {
        if let Some(amount) = s.strip_prefix(marker).or_else(|| s.strip_suffix(marker)) {
            return Ok(Number {
                raw: decimal::parse(amount, Input::TableCell)?,
                unit: Unit::Money(currency),
            });
        }
    }
    Ok(Number {
        raw: decimal::parse(s, Input::TableCell)?,
        unit: Unit::Plain,
    })
}
impl Number {
    fn combine(self, b: Self, op: u8) -> Result<Self> {
        use Unit::*;
        let (a, v) = (self.raw, b.raw);
        let (raw, unit) = match op {
            b'+' | b'-' => {
                let unit = match (self.unit, b.unit) {
                    (Money(x), Money(y)) if x != y => return Err(MONEY),
                    (Money(_), Percent) | (Percent, Money(_)) => return Err(MONEY),
                    (Money(x), _) | (_, Money(x)) => Money(x),
                    (Percent, Percent) => Percent,
                    _ => Plain,
                };
                (
                    (if op == b'+' {
                        a.checked_add(v)
                    } else {
                        a.checked_sub(v)
                    })
                    .ok_or(NUMBER)?,
                    unit,
                )
            }
            b'*' => {
                let unit = match (self.unit, b.unit) {
                    (Money(_), Money(_)) => return Err(MONEY),
                    (Money(x), _) | (_, Money(x)) => Money(x),
                    (Percent, Percent) => Percent,
                    _ => Plain,
                };
                (multiply(a, v)?, unit)
            }
            b'/' => {
                let unit = match (self.unit, b.unit) {
                    (Money(x), Money(y)) if x == y => Plain,
                    (_, Money(_)) => return Err(MONEY),
                    (Percent, Percent) => Plain,
                    (u, _) => u,
                };
                (div(a.checked_mul(SCALE).ok_or(NUMBER)?, v)?, unit)
            }
            _ => return Err(SYNTAX),
        };
        if raw.unsigned_abs() > 10u128.pow(25) {
            return Err(NUMBER);
        }
        Ok(Self { raw, unit })
    }
    fn display(self) -> Result<String> {
        let (raw, precision) = match self.unit {
            Unit::Money(_) => (self.raw, 2),
            Unit::Percent => (self.raw.checked_mul(100).ok_or(NUMBER)?, 10),
            Unit::Plain => (
                self.raw,
                if self.raw.unsigned_abs() < 100 {
                    12
                } else {
                    10
                },
            ),
        };
        let n = div(raw, 10i128.pow(12 - precision))?;
        let scale = 10i128.pow(precision);
        let sign = if n < 0 { "-" } else { "" };
        let mut s = format!(
            "{sign}{}.{:0width$}",
            n.abs() / scale,
            n.abs() % scale,
            width = precision as usize
        );
        match self.unit {
            Unit::Money("kr") => Ok(format!("{} kr", s.replace('.', ","))),
            Unit::Money(c) => Ok(format!("{c} {s}")),
            _ => {
                s.truncate(s.trim_end_matches('0').trim_end_matches('.').len());
                if self.unit == Unit::Percent {
                    s.push('%')
                }
                Ok(s)
            }
        }
    }
}

// Reference scanning is shared by structural edits and expression parsing.
fn reference(s: &str) -> Option<(Cell, usize)> {
    let letters = s
        .bytes()
        .take(16)
        .take_while(u8::is_ascii_alphabetic)
        .count();
    if letters == 0 {
        return None;
    }
    let digits = s[letters..].bytes().take_while(u8::is_ascii_digit).count();
    let end = letters + digits;
    if digits == 0 || s.as_bytes()[letters] == b'0' {
        return None;
    }
    let mut c = 0usize;
    for ch in s[..letters].bytes() {
        c = c
            .checked_mul(26)?
            .checked_add((ch.to_ascii_uppercase() - b'A' + 1) as usize)?;
    }
    let r = s[letters..end].parse::<usize>().ok()?;
    Some(((r, c - 1), end))
}
fn refs(s: &str) -> Option<(Cell, Cell, usize)> {
    let (a, n) = reference(s)?;
    if let Some(tail) = s[n..].trim_start().strip_prefix(':') {
        let tail = tail.trim_start();
        let (b, k) = reference(tail)?;
        Some((a, b, s.len() - tail.len() + k))
    } else {
        Some((a, a, n))
    }
}
fn rewrite_range(a: Cell, b: Cell, column: bool, change: Change) -> String {
    let (mut lo, mut hi) = if column {
        (a.1.min(b.1), a.1.max(b.1))
    } else {
        (a.0.min(b.0), a.0.max(b.0))
    };
    let render = |l, h| {
        let (first, last) = if column {
            ((a.0, l), (b.0, h))
        } else {
            ((l, a.1), (h, b.1))
        };
        if first == last {
            address(first)
        } else {
            format!("{}:{}", address(first), address(last))
        }
    };
    match change {
        Change::Insert(i) => {
            if i <= lo {
                lo = lo.saturating_add(1)
            }
            if i <= hi {
                hi = hi.saturating_add(1)
            }
        }
        Change::Delete(i) => {
            if (lo..=hi).contains(&i) {
                return REF.into();
            }
            if i < lo {
                lo -= 1;
                hi -= 1;
            }
        }
        Change::Move(i, j) => {
            // Moving an item through a boundary can split a rectangular range.
            let inside = (lo..=hi).contains(&i);
            if inside && lo == hi {
                return render(j, j);
            }
            if i < lo {
                lo -= 1;
            }
            if i <= hi {
                hi -= 1;
            }
            if j <= lo {
                lo += 1;
            }
            if j <= hi {
                hi += 1;
            }
            if inside {
                if j + 1 == lo {
                    lo = j
                } else if j == hi.saturating_add(1) {
                    hi = j
                } else if !(lo..=hi).contains(&j) {
                    return format!("{},{}", render(lo, hi), render(j, j));
                }
            } else if j > lo && j < hi {
                return format!("{},{}", render(lo, j - 1), render(j + 1, hi));
            }
        }
    }
    render(lo, hi)
}
pub fn rewrite(text: &str, column: bool, change: Change) -> String {
    if text.len() > 4097 {
        return text.into();
    }
    let mut out = String::new();
    let mut rest = text;
    while !rest.is_empty() {
        if let Some((a, b, n)) = refs(rest) {
            out.push_str(&rewrite_range(a, b, column, change));
            rest = &rest[n..];
        } else {
            let ch = rest.chars().next().unwrap();
            out.push(ch);
            rest = &rest[ch.len_utf8()..];
        }
    }
    out
}

#[derive(Clone, Copy)]
enum Op<'a> {
    Literal(Number),
    Ref(Cell),
    Area(Cell, Cell),
    Sign,
    Percent,
    Binary(u8),
    Call(&'a str, usize),
}
struct Parser<'a> {
    s: &'a str,
    ops: Vec<Op<'a>>,
}
impl<'a> Parser<'a> {
    fn peek(&mut self) -> u8 {
        self.s = self.s.trim_start();
        self.s.as_bytes().first().copied().unwrap_or(0)
    }
    fn eat(&mut self, b: u8) -> bool {
        if self.peek() != b {
            return false;
        }
        self.s = &self.s[1..];
        true
    }
    fn expression(&mut self, min: u8, depth: usize) -> Result<()> {
        if depth > 24 || self.ops.len() > 512 {
            return Err(LIMIT);
        }
        let input = self.s;
        if self.eat(b'-') {
            self.expression(3, depth + 1)?;
            self.ops.push(Op::Sign)
        } else if self.eat(b'+') {
            self.expression(3, depth + 1)?;
        } else if self.eat(b'(') {
            self.expression(0, depth + 1)?;
            if !self.eat(b')') {
                return Err(SYNTAX);
            }
        } else if self.peek().is_ascii_digit() {
            let n = self
                .s
                .bytes()
                .take_while(|b| b.is_ascii_digit() || *b == b'.')
                .count();
            let raw = decimal::parse(&self.s[..n], Input::Formula)?;
            self.ops.push(Op::Literal(Number {
                raw,
                unit: Unit::Plain,
            }));
            self.s = &self.s[n..];
        } else if let Some((a, b, n)) = refs(self.s) {
            self.ops
                .push(if a == b { Op::Ref(a) } else { Op::Area(a, b) });
            self.s = &self.s[n..];
        } else {
            if self.s.starts_with(REF) {
                return Err(REF);
            }
            let n = self.s.bytes().take_while(u8::is_ascii_alphabetic).count();
            let name = &self.s[..n];
            self.s = &self.s[n..];
            if n > 0 && self.peek().is_ascii_digit() {
                return Err(REF);
            }
            if n == 0 || !self.eat(b'(') {
                return Err(SYNTAX);
            }
            let mut args = 0;
            loop {
                self.expression(0, depth + 1)?;
                args += 1;
                if self.eat(b')') {
                    break;
                }
                if !self.eat(b',') && !self.eat(b';') {
                    return Err(SYNTAX);
                }
            }
            self.ops.push(Op::Call(name, args));
        }
        if self.eat(b'%') {
            self.ops.push(Op::Percent)
        }
        loop {
            // Function calls and cell references have already been consumed
            // as operands. Only allow juxtaposition at a parenthesis boundary.
            let next = self.peek();
            let implicit = next == b'('
                || (next.is_ascii_alphanumeric()
                    && input[..input.len() - self.s.len()]
                        .trim_end()
                        .ends_with(')'));
            let op = if implicit { b'*' } else { next };
            let precedence = match op {
                b'+' | b'-' => 1,
                b'*' | b'/' => 2,
                _ => break,
            };
            if precedence < min {
                break;
            }
            if !implicit {
                self.s = &self.s[1..];
            }
            self.expression(precedence + 1, depth + 1)?;
            self.ops.push(Op::Binary(op));
        }
        Ok(())
    }
}
enum Arg {
    Value(Option<Number>),
    Area(Cell, Cell),
}
impl Arg {
    fn number(self) -> Result<Number> {
        match self {
            Self::Value(v) => v.ok_or(EMPTY),
            Self::Area(..) => Err(VALUE),
        }
    }
}
struct Engine<'a> {
    sheet: &'a Sheet,
    cache: HashMap<Cell, Result<Number>>,
    budget: usize,
}
impl<'a> Engine<'a> {
    fn new(sheet: &'a Sheet) -> Self {
        Self {
            sheet,
            cache: HashMap::new(),
            budget: 250_000,
        }
    }
    fn cell(&mut self, cell: Cell, depth: usize) -> Result<Option<Number>> {
        if depth > 48 {
            return Err(LIMIT);
        }
        if let Some(value) = self.cache.get(&cell) {
            return value.map(Some);
        }
        let (r, c) = cell;
        let text = self
            .sheet
            .rows
            .get(r)
            .and_then(|row| row.get(c))
            .ok_or(REF)?
            .trim();
        // Only literal blanks can be skipped. A formula that depends on a
        // missing value must still propagate its error through an aggregate.
        if text.is_empty() {
            return Ok(None);
        }
        self.cache.insert(cell, Err("#CYCLE!"));
        let result = if let Some(s) = text.strip_prefix('=') {
            self.eval(s, depth + 1)
        } else {
            numeric(text)
        };
        self.cache.insert(cell, result);
        result.map(Some)
    }
    fn eval(&mut self, s: &str, depth: usize) -> Result<Number> {
        if s.len() > 4096 {
            return Err(LIMIT);
        }
        let mut parser = Parser { s, ops: Vec::new() };
        parser.expression(0, 0)?;
        if !parser.s.trim().is_empty() {
            return Err(SYNTAX);
        }
        self.budget = self.budget.checked_sub(parser.ops.len()).ok_or(LIMIT)?;
        let mut stack = Vec::<Arg>::new();
        for op in parser.ops {
            let num = match op {
                Op::Literal(n) => n,
                Op::Ref(cell) => {
                    stack.push(Arg::Value(self.cell(cell, depth)?));
                    continue;
                }
                Op::Area(a, b) => {
                    stack.push(Arg::Area(a, b));
                    continue;
                }
                Op::Binary(op) => {
                    let b = stack.pop().ok_or(SYNTAX)?.number()?;
                    stack.pop().ok_or(SYNTAX)?.number()?.combine(b, op)?
                }
                Op::Sign | Op::Percent => {
                    let mut v = stack.pop().ok_or(SYNTAX)?.number()?;
                    if matches!(op, Op::Sign) {
                        v.raw = v.raw.checked_neg().ok_or(NUMBER)?;
                    } else {
                        if v.unit != Unit::Plain {
                            return Err(VALUE);
                        }
                        v.raw = div(v.raw, 100)?;
                        v.unit = Unit::Percent;
                    }
                    v
                }
                Op::Call(name, count) => {
                    let args = stack.split_off(stack.len().checked_sub(count).ok_or(SYNTAX)?);
                    self.call(&name.to_ascii_uppercase(), args, depth)?
                }
            };
            stack.push(Arg::Value(Some(num)));
        }
        stack.pop().ok_or(SYNTAX)?.number()
    }
    fn call(&mut self, name: &str, args: Vec<Arg>, depth: usize) -> Result<Number> {
        if name == "ROUND" {
            let mut args = args.into_iter();
            let mut n = args.next().ok_or(SYNTAX)?.number()?;
            let digits = args.next().map(Arg::number).transpose()?.unwrap_or(Number {
                raw: 0,
                unit: Unit::Plain,
            });
            if args.next().is_some()
                || digits.unit != Unit::Plain
                || digits.raw % SCALE != 0
                || !(-12..=12).contains(&(digits.raw / SCALE))
            {
                return Err(SYNTAX);
            }
            let step = 10i128.pow((12 - digits.raw / SCALE) as u32);
            n.raw = div(n.raw, step)?.checked_mul(step).ok_or(NUMBER)?;
            return Ok(n);
        }
        if !matches!(name, "SUM" | "AVERAGE" | "MIN" | "MAX") {
            return Err(SYNTAX);
        }
        let mut total: Option<Number> = None;
        let mut count = 0i128;
        let mut add = |v: Option<Number>| -> Result<()> {
            let Some(v) = v else { return Ok(()) };
            count += 1;
            total = Some(match total {
                None => v,
                Some(old) => {
                    let sum = old.combine(v, b'+')?;
                    match name {
                        "MIN" => Number {
                            raw: old.raw.min(v.raw),
                            unit: sum.unit,
                        },
                        "MAX" => Number {
                            raw: old.raw.max(v.raw),
                            unit: sum.unit,
                        },
                        _ => sum,
                    }
                }
            });
            Ok(())
        };
        for arg in args {
            match arg {
                Arg::Value(n) => add(n)?,
                Arg::Area(a, b) => {
                    if a.0.max(b.0) >= self.sheet.rows.len()
                        || a.1.max(b.1) >= self.sheet.align.len()
                    {
                        return Err(REF);
                    }
                    for r in a.0.min(b.0)..=a.0.max(b.0) {
                        for c in a.1.min(b.1)..=a.1.max(b.1) {
                            self.budget = self.budget.checked_sub(1).ok_or(LIMIT)?;
                            add(self.cell((r, c), depth)?)?;
                        }
                    }
                }
            }
        }
        let Some(mut n) = total else {
            return if name == "SUM" {
                Ok(Number {
                    raw: 0,
                    unit: Unit::Plain,
                })
            } else {
                Err(EMPTY)
            };
        };
        if name == "AVERAGE" {
            n.raw = div(n.raw, count)?
        }
        Ok(n)
    }
}
/// Resolve selected cells in the original sheet so references outside the
/// selection still work. Preserve all twelve places before presentation.
pub struct ChartCells<'a>(Engine<'a>);

impl<'a> ChartCells<'a> {
    pub fn new(sheet: &'a Sheet) -> Self {
        Self(Engine::new(sheet))
    }
    pub fn value(&mut self, cell: Cell) -> Result<(String, &'static str)> {
        let n = self.0.cell(cell, 0)?.ok_or(EMPTY)?;
        let (raw, unit) = match n.unit {
            Unit::Percent => (n.raw.checked_mul(100).ok_or(NUMBER)?, "%"),
            Unit::Money(symbol) => (n.raw, symbol),
            Unit::Plain => (n.raw, ""),
        };
        let sign = if raw < 0 { "-" } else { "" };
        let n = raw.unsigned_abs();
        let scale = SCALE as u128;
        let value = format!("{sign}{}.{:012}", n / scale, n % scale);
        Ok((
            value.trim_end_matches('0').trim_end_matches('.').to_owned(),
            unit,
        ))
    }
}

#[test]
fn chart_cells_keep_precision_units_and_outside_references() {
    let sheet =
        Sheet::parse("A|B|C|D\n---|---|---|---\n1,25 kr|=A1/3|25%|=C1*2\n0||=A2|=A1/A2").unwrap();
    let mut cells = ChartCells::new(&sheet);
    assert_eq!(cells.value((1, 1)), Ok(("0.416666666667".into(), "kr")));
    assert_eq!(cells.value((1, 2)), Ok(("25".into(), "%")));
    assert_eq!(cells.value((1, 3)), Ok(("0.5".into(), "")));
    assert_eq!(cells.value((2, 1)), Err(EMPTY));
    assert_eq!(cells.value((2, 2)), Ok(("0".into(), "")));
    assert_eq!(cells.value((2, 3)), Err("#DIV/0!"));
}

pub fn calculate(sheet: &Sheet) -> Results {
    let mut engine = Engine::new(sheet);
    let mut results = Results::new();
    for (r, row) in sheet.rows.iter().enumerate().skip(1) {
        for (c, cell) in row.iter().enumerate() {
            if cell.trim_start().starts_with('=') {
                let value = engine.cell((r, c), 0).and_then(|n| n.ok_or(EMPTY));
                results.insert((r, c), value.and_then(Number::display));
            }
        }
    }
    results
}

#[cfg(test)]
mod tests {
    use super::*;
    fn check(expr: &str) -> Result<String> {
        let mut s = Sheet::blank();
        s.rows[1][0] = expr.into();
        calculate(&s)[&(1, 0)].clone()
    }
    #[test]
    fn parenthesized_factors_share_multiplication_precedence() {
        for (expression, expected) in [
            ("=5(5+6)", "55"),
            ("=5*(5+6)", "55"),
            ("=(2+3)*4", "20"),
            ("=(2+3)4", "20"),
            ("=2*(2+3)4", "40"),
            ("=-(2+1)SUM(1,2)", "-9"),
            ("=2(3+4)", "14"),
            ("=(2+3)(4+1)", "25"),
            ("=2+3*4", "14"),
            ("=2*(3+(4*5))", "46"),
            ("=-2(+3-4)", "2"),
            ("=2(-3(2+1))", "-18"),
            ("=12/3(2)", "8"),
            ("=SUM(1,2)(4)+ROUND(2(2.4),0)", "17"),
            ("=20%(15)", "3"),
        ] {
            assert_eq!(check(expression), Ok(expected.into()), "{expression}");
        }
        let sheet = Sheet::parse("A|B\n---|---\n3|=A1(SUM(A1,2))").unwrap();
        assert_eq!(calculate(&sheet)[&(1, 1)].as_deref(), Ok("15"));
        let sheet = Sheet::parse("A|B\n---|---\n3|=(1+2)A1").unwrap();
        assert_eq!(calculate(&sheet)[&(1, 1)].as_deref(), Ok("9"));
        for invalid in ["=5()", "=2(3", "=2(3+)", "=5 2", "=BAD(2)", "=2(3))"] {
            assert_eq!(check(invalid), Err(SYNTAX), "{invalid}");
        }
    }
    #[test]
    fn decimal_and_percentage() {
        for (expr, expected) in [
            ("=0.1+0.2", "0.3"),
            ("=ROUND(1.005,2)", "1.01"),
            ("=ROUND(-2.675,2)", "-2.68"),
            ("=(4+2)*25%", "1.5"),
            ("=SUM(1,2,3)/3", "2"),
            ("=MAX(-4,MIN(2,8))", "2"),
            ("=AVERAGE(1,2)", "1.5"),
            ("=1/3*3", "1"),
        ] {
            assert_eq!(check(expr).unwrap(), expected, "{expr}");
        }
    }
    #[test]
    fn costs_refs_and_moves() {
        let mut sheet=Sheet::parse("Item | Qty | Unit | Price | Total\n---|---:|:---:|---:|---:\nLabour|2|hrs|500|=B1*D1\nParts|3|pcs|320|=B2*D2\n**Total**||||=SUM(E1:E2)").unwrap();
        let values = calculate(&sheet);
        for (r, n) in [(1, "1000"), (2, "960"), (3, "1960")] {
            assert_eq!(values[&(r, 4)].as_deref(), Ok(n));
        }
        sheet.change(true, Change::Move(3, 2));
        sheet.change(false, Change::Move(1, 2));
        assert_eq!(sheet.rows[2][4], "=B2*C2");
        assert_eq!(calculate(&sheet)[&(3, 4)].as_deref(), Ok("1960"));
        sheet.change(true, Change::Insert(0));
        sheet.change(false, Change::Insert(2));
        assert_eq!(sheet.rows[4][5], "=SUM(F1:F3)");
        sheet.change(true, Change::Delete(2));
        assert_eq!(calculate(&sheet)[&(4, 4)], Err(REF));
        assert_eq!(
            rewrite("=SUM(A1:A2)", false, Change::Move(2, 3)),
            "=SUM(A1,A3)"
        );
        assert_eq!(
            rewrite("=SUM(A1:A4)", false, Change::Delete(2)),
            "=SUM(#REF!)"
        );
    }
    #[test]
    fn finance_and_errors() {
        let mut sheet=Sheet::parse("Value|Calculation\n---|---\nkr 500,00|=SUM(A1:A2)\n1 250,50 kr|=B1*A3\n25%|=B2*2\nUSD 5|=SUM(A1:A4)\n1,250|=A5\n||=A6|\n500,00|=A7+1").unwrap();
        let v = calculate(&sheet);
        assert_eq!(v[&(1, 1)].as_deref(), Ok("1750,50 kr"));
        assert_eq!(v[&(2, 1)].as_deref(), Ok("437,63 kr"));
        assert_eq!(v[&(3, 1)].as_deref(), Ok("875,25 kr"));
        assert_eq!(v[&(4, 1)], Err(MONEY));
        assert_eq!(v[&(5, 1)], Err("#AMBIG!"));
        assert_eq!(v[&(6, 1)], Err("#EMPTY!"));
        assert_eq!(v[&(7, 1)].as_deref(), Ok("501"));
        sheet.rows[1][0] = "=B1".into();
        assert_eq!(calculate(&sheet)[&(2, 1)], Err("#CYCLE!"));
        for (expr, err) in [
            ("=A1", "#CYCLE!"),
            ("=1/0", "#DIV/0!"),
            ("=ZZ9", REF),
            ("=1+", SYNTAX),
            ("=RUN(1)", SYNTAX),
            ("=SUM(A1:ZZ9999)", REF),
        ] {
            assert_eq!(check(expr), Err(err));
        }
        assert_eq!(check(&format!("={}1", "-".repeat(300))), Err(LIMIT));
        assert!(check(&format!("={}", "9".repeat(80))).is_err());
    }

    #[test]
    fn aggregates_skip_blank_cells_but_count_zero() {
        let mut sheet = Sheet::blank();
        sheet.rows[1][0] = " \u{a0}\t".into();
        sheet.rows[2][0] = "12".into();
        sheet.rows[2][1] = "0".into();
        for (expr, expected) in [
            ("=SUM(A1:A2)", "12"),
            ("=AVERAGE(A1:A2)", "12"),
            ("=AVERAGE(A1:B2)", "6"),
            ("=MIN(A1:A2)", "12"),
            ("=MAX(A1,-5)", "-5"),
            ("=SUM(A1,A2,3)", "15"),
            ("=SUM(A1:A1)", "0"),
        ] {
            sheet.rows.push(vec![expr.into(), String::new()]);
            assert_eq!(
                calculate(&sheet)[&(sheet.rows.len() - 1, 0)].as_deref(),
                Ok(expected),
                "{expr}"
            );
        }
        for expr in [
            "=AVERAGE(B1:B2)",
            "=MIN(B1:B2)",
            "=MAX(B1:B2)",
            "=ROUND(B1,2)",
            "=B1+2",
        ] {
            assert_eq!(check(expr), Err("#EMPTY!"), "{expr}");
        }
        assert_eq!(check("=SUM(B1:B2)").as_deref(), Ok("0"));
    }

    #[test]
    fn aggregates_propagate_errors_from_nonempty_cells() {
        let mut sheet = Sheet::blank();
        sheet.rows[1][1] = "=SUM(A1:A2)".into();
        for (source, error) in [
            ("=A1", "#EMPTY!"),
            ("=1/0", "#DIV/0!"),
            ("=B1", "#CYCLE!"),
            ("=Z9", REF),
            ("unknown", VALUE),
        ] {
            sheet.rows[2][0] = source.into();
            assert_eq!(calculate(&sheet)[&(1, 1)], Err(error), "{source}");
        }
    }

    #[test]
    fn limits_and_errors_propagate() {
        let mut sheet = Sheet::blank();
        sheet.rows.extend((3..100).map(|_| vec![String::new(); 2]));
        for (r, row) in sheet.rows.iter_mut().enumerate().take(99).skip(1) {
            row[0] = format!("=A{}", r + 1);
        }
        assert_eq!(calculate(&sheet)[&(1, 0)], Err(LIMIT));
        assert_eq!(check("=A0"), Err(REF));
        assert_eq!(check("=1/100000000000").as_deref(), Ok("0.00000000001"));
        assert_eq!(check("=SUM(A1:A18446744073709551615)"), Err(REF));
    }
}
