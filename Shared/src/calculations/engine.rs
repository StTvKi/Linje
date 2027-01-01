//! Notebook expressions, quantities, names and group totals.
use crate::locale::pick as tr;
mod language;
pub mod units;

use std::collections::HashMap;
use std::ops::Range;
type Result<T> = std::result::Result<T, &'static str>;

const REF: &str = "#NAME?";
const EMPTY: &str = "#EMPTY!";
const VALUE: &str = "#VALUE!";
const NUMBER: &str = "#NUMBER!";
const LIMIT: &str = "#LIMIT!";
pub(super) const SYNTAX: &str = "#FORMULA!";
const AMOUNT: &str = "#AMOUNT!";
const MONEY: &str = "#CURRENCY!";
pub fn explanation(code: &str) -> &'static str {
    match code {
        AMOUNT | "#AMBIG!" => tr(
            "Check the amount. Use spaces for thousands, e.g. 1 250,50 kr.",
            "Sjekk beløpet. Bruk mellomrom mellom tusener, f.eks. 1 250,50 kr.",
        ),
        units::OPERATION => tr(
            "Subtract temperatures to find a change. Use 10 Δ°C for a rise of 10 degrees.",
            "Trekk fra temperaturer for å finne en endring. Skriv 10 Δ°C for en økning på 10 grader.",
        ),
        units::UNKNOWN => tr(
            "Unknown unit. Check case and use convert(value; from; to).",
            "Ukjent enhet. Sjekk store og små bokstaver og bruk convert(verdi; fra; til).",
        ),
        units::AMBIGUOUS => tr(
            "Choose galUS for a US liquid gallon or galUK for an imperial gallon.",
            "Velg galUS for amerikansk gallon eller galUK for britisk gallon.",
        ),
        units::TEMPERATURE => tr(
            "Temperature is below absolute zero. Check the value and unit.",
            "Temperaturen er under det absolutte nullpunktet. Sjekk verdien og enheten.",
        ),
        REF => tr(
            "Use a name defined on an earlier line.",
            "Bruk et navn definert på en tidligere linje.",
        ),
        VALUE => tr("A number is required.", "Du må oppgi et tall."),
        NUMBER => tr(
            "Check the number format, size or decimal places.",
            "Sjekk tallformat, størrelse eller desimaler.",
        ),
        EMPTY => tr(
            "A required value is missing or the range is empty.",
            "Det mangler en verdi, eller området er tomt.",
        ),
        "#DIV/0!" => tr("Cannot divide by zero.", "Kan ikke dele på null."),
        "#LABEL!" => tr(
            "Use letters, numbers, spaces or underscores. Include a letter and avoid reserved names like ans, pi and e.",
            "Bruk bokstaver, tall, mellomrom eller understrek. Ta med en bokstav og unngå reserverte navn som ans, pi og e.",
        ),
        "#DUP!" => tr(
            "Names apply to the whole notebook. Rename this copy and its references.",
            "Navn gjelder hele notatboken. Endre navnet på kopien og referansene til den.",
        ),
        "#DOMAIN!" => tr(
            "Check the function’s range. Roots need nonnegative values and logarithms need positive values.",
            "Sjekk definisjonsmengden. Røtter krever ikke-negative verdier og logaritmer krever positive verdier.",
        ),
        "#ANGLE!" => tr(
            "Tangent is undefined here. Use an angle other than an odd multiple of π/2.",
            "Tangens er udefinert her. Unngå oddetallsmultipler av π/2.",
        ),
        "#CLOSE!" => tr("Add a closing parenthesis.", "Legg til en sluttparentes."),
        "#FUNCTION!" => tr(
            "Unknown function. Choose a function from ƒx or define the name first.",
            "Ukjent funksjon. Velg en funksjon fra ƒx eller definer navnet først.",
        ),
        "#ARGS!" => tr(
            "Check the arguments. Separate values with a semicolon.",
            "Sjekk argumentene. Skill verdiene med semikolon.",
        ),
        LIMIT => tr(
            "Calculation exceeds the safety limit.",
            "Beregningen overskrider sikkerhetsgrensen.",
        ),
        MONEY => tr(
            "Check units and currency. Use convert() for compatible units and one currency per sum.",
            "Sjekk enheter og valuta. Bruk convert() for kompatible enheter og én valuta per sum.",
        ),
        _ => tr(
            "Check the formula, function and arguments.",
            "Sjekk formelen, funksjonen og argumentene.",
        ),
    }
}

// Twelve fractional places throughout. Final presentation rounding never feeds back.
use ark_core::decimal::{self, CURRENCIES, Input, SCALE, div, multiply};
#[derive(Clone, Copy, PartialEq, Debug)]
enum Unit {
    Plain,
    Percent,
    Money(&'static str),
    Metre(u8),
    Measure(units::Symbol),
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Number {
    raw: i128,
    unit: Unit,
}

// Shift decimal digits before rounding once to the notebook scale. In particular,
// a signed exponent is part of its literal, never an addition or subtraction.
fn decimal(s: &str) -> Result<i128> {
    let s = s.trim();
    let (mantissa, power) = match s.split_once(['e', 'E']) {
        Some((m, p)) if m.ends_with(|c: char| c.is_ascii_digit()) => {
            (m, p.parse::<i32>().map_err(|_| VALUE)?)
        }
        _ => (s, 0),
    };
    let normalized = decimal::notebook_literal(mantissa, false)?;
    let mantissa = normalized.as_ref();
    if power == 0
        && mantissa
            .split_once(['.', ','])
            .is_none_or(|(_, f)| f.len() <= 12)
    {
        return decimal::parse(mantissa, Input::Notebook);
    }
    if power.unsigned_abs() > 128 {
        return Err(NUMBER);
    }
    let (whole, fraction) = mantissa.split_once(['.', ',']).unwrap_or((mantissa, ""));
    if !fraction.bytes().all(|b| b.is_ascii_digit()) || mantissa.ends_with(['.', ',']) {
        return Err(VALUE);
    }
    let whole = if whole.is_empty() { "0" } else { whole };
    if !whole
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, ' ' | '\u{a0}' | '\u{202f}'))
    {
        return Err(VALUE);
    }
    let integer = decimal::parse(whole, Input::Notebook)? / SCALE;
    let digits = format!("{integer}{fraction}");
    let cut = digits.len() as i32 + 12 + power - fraction.len() as i32;
    if cut < 0 {
        return Err(NUMBER);
    }
    let keep = (cut as usize).min(digits.len());
    let value = if keep == 0 {
        0
    } else {
        digits[..keep].parse::<i128>().map_err(|_| NUMBER)?
    };
    let factor = 10i128.checked_pow(cut as u32 - keep as u32).ok_or(NUMBER)?;
    let round = digits.as_bytes().get(keep).is_some_and(|d| *d >= b'5');
    let raw = value
        .checked_mul(factor)
        .and_then(|v| v.checked_add(i128::from(round)))
        .ok_or(NUMBER)?;
    if raw == 0 && digits.contains(|c| c != '0') {
        return Err(NUMBER);
    }
    Ok(raw)
}
fn unit_start(s: &str) -> Option<usize> {
    s.char_indices().find_map(|(i, c)| {
        if matches!(c, 'e' | 'E')
            && s[..i].ends_with(|v: char| v.is_ascii_digit())
            && s[i + 1..]
                .trim_start_matches(['+', '-'])
                .starts_with(|v: char| v.is_ascii_digit())
        {
            return None;
        }
        (c.is_alphabetic() || c == '°').then_some(i)
    })
}
fn amount(s: &str) -> Result<i128> {
    if !s
        .trim()
        .starts_with(|c: char| c.is_ascii_digit() || c == '.' || c == ',')
        || s.contains(|c: char| c.is_alphabetic() && !matches!(c, 'e' | 'E'))
    {
        return Err(VALUE);
    }
    let s = decimal::notebook_literal(s, true).map_err(|_| AMOUNT)?;
    decimal(&s).map_err(|_| AMOUNT)
}
fn numeric(s: &str) -> Result<Number> {
    numeric_literal(s).map(|(number, _)| number)
}

// Preserve the exact literal for source edits. A trailing unit can stay
// outside a function call, but a currency prefix belongs inside it.
fn numeric_literal(s: &str) -> Result<(Number, &str)> {
    if s.len() > 128 {
        return Err(VALUE);
    }
    if let Some(i) = unit_start(s)
        && i > 0
        && let Ok(unit) = units::suffix(&s[i..])
    {
        let raw = if matches!(unit, Unit::Money(_)) {
            amount(&s[..i])?
        } else {
            decimal(&s[..i])?
        };
        return Ok((Number { raw, unit }, s[..i].trim_end()));
    }
    for (marker, currency) in CURRENCIES {
        if let Some(amount) = s.strip_prefix(marker).or_else(|| s.strip_suffix(marker)) {
            return Ok((
                Number {
                    raw: self::amount(amount)?,
                    unit: Unit::Money(currency),
                },
                s,
            ));
        }
    }
    Ok((
        Number {
            raw: decimal(s)?,
            unit: Unit::Plain,
        },
        s.trim_end(),
    ))
}
impl Number {
    fn combine(self, b: Self, op: u8) -> Result<Self> {
        use Unit::*;
        if let Some(result) = units::temperature_operation(self, b, op) {
            return result;
        }
        // In a running estimate, adding 10% increases the left amount by 10%.
        if matches!(op, b'+' | b'-') && b.unit == Percent && self.unit != Percent {
            return self.combine(self.combine(b, b'*')?, op);
        }
        let b = if matches!(op, b'+' | b'-')
            && self.unit != b.unit
            && matches!(self.unit, Measure(_) | Metre(_))
            && matches!(b.unit, Measure(_) | Metre(_))
        {
            units::for_addition(b, self.unit)?
        } else {
            b
        };
        let (a, v) = (self.raw, b.raw);
        let (raw, unit) = match op {
            b'+' | b'-' => {
                let unit = match (self.unit, b.unit) {
                    (Measure(x), Measure(y)) if x == y => Measure(x),
                    (Measure(_), _) | (_, Measure(_)) => return Err(MONEY),
                    (Metre(x), Metre(y)) if x == y => Metre(x),
                    (Metre(_), _) | (_, Metre(_)) => return Err(MONEY),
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
                    (x, y)
                        if let Some(unit) =
                            units::product(x, y).or_else(|| units::product(y, x)) =>
                    {
                        unit
                    }
                    (Measure(x), Plain | Percent) | (Plain | Percent, Measure(x)) => Measure(x),
                    (Measure(_), _) | (_, Measure(_)) => return Err(MONEY),
                    (Metre(x), Metre(y)) if x + y <= 3 => Metre(x + y),
                    (Metre(x), Plain | Percent) | (Plain | Percent, Metre(x)) => Metre(x),
                    (Metre(_), _) | (_, Metre(_)) => return Err(MONEY),
                    (Money(_), Money(_)) => return Err(MONEY),
                    (Money(x), _) | (_, Money(x)) => Money(x),
                    (Percent, Percent) => Percent,
                    _ => Plain,
                };
                (multiply(a, v)?, unit)
            }
            b'/' => {
                let unit = match (self.unit, b.unit) {
                    (x, y) if let Some(unit) = units::quotient(x, y) => unit,
                    (Measure(x), Measure(y)) if x == y => Plain,
                    (_, Measure(_)) => return Err(MONEY),
                    (Metre(x), Metre(y)) if x == y => Plain,
                    (Metre(x), Metre(y)) if x > y => Metre(x - y),
                    (_, Metre(_)) => return Err(MONEY),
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
    fn display(self, digits: Option<u32>) -> Result<String> {
        let (raw, precision) = match self.unit {
            Unit::Money(_) => (self.raw, 2),
            Unit::Percent => (self.raw.checked_mul(100).ok_or(NUMBER)?, 10),
            Unit::Plain | Unit::Metre(_) | Unit::Measure(_) => (
                self.raw,
                if self.raw.unsigned_abs() < 100 {
                    12
                } else {
                    10
                },
            ),
        };
        let precision = digits.unwrap_or(precision);
        let n = div(raw, 10i128.pow(12 - precision))?;
        let scale = 10i128.pow(precision);
        let sign = if n < 0 { "-" } else { "" };
        let mut s = format!(
            "{sign}{}.{:0width$}",
            n.abs() / scale,
            n.abs() % scale,
            width = precision as usize
        );

        if precision == 0 {
            s = n.to_string();
        } else if digits.is_none() && !matches!(self.unit, Unit::Money(_)) {
            s.truncate(s.trim_end_matches('0').trim_end_matches('.').len());
        }
        let end = s.find('.').unwrap_or(s.len());
        for i in (sign.len() + 1..end).rev().filter(|i| (end - i) % 3 == 0) {
            s.insert(i, ' ');
        }
        let s = s.replace('.', ",");
        Ok(match self.unit {
            Unit::Money(c) => format!("{s} {c}"),
            Unit::Measure(sym) => format!("{s} {}", sym.as_str()),
            Unit::Percent => format!("{s}%"),
            Unit::Metre(d) => format!("{s} {}", ["", "m", "m²", "m³"][d as usize]),
            _ => s,
        })
    }
}

impl Number {
    fn plain(n: i128) -> Self {
        Self {
            raw: n * SCALE,
            unit: Unit::Plain,
        }
    }
    fn integer(self) -> Result<i128> {
        if self.unit != Unit::Plain || self.raw % SCALE != 0 {
            return Err(VALUE);
        }
        Ok(self.raw / SCALE)
    }
    fn power(self, exponent: Self) -> Result<Self> {
        let k = exponent.integer()?;
        if k.unsigned_abs() > 128 || !matches!(self.unit, Unit::Plain | Unit::Metre(_)) {
            return Err(VALUE);
        }
        let mut n = Self::plain(1);
        for _ in 0..k.unsigned_abs() {
            n = n.combine(self, b'*')?;
        }
        if k < 0 {
            Self::plain(1).combine(n, b'/')
        } else {
            Ok(n)
        }
    }
}

// Ordinary arithmetic stays decimal. Only transcendental functions use the
// standard library's floating point operations, returning to the same scale.
fn real(value: f64) -> Result<Number> {
    if !value.is_finite() || value.abs() > 1e13 {
        return Err(NUMBER);
    }
    Ok(Number {
        unit: Unit::Plain,
        raw: (value * SCALE as f64).round() as i128,
    })
}

pub fn functions() -> [(&'static str, &'static str); 12] {
    [
        (
            "sum",
            tr(
                "sum(2; 3) or sum() for the group",
                "sum(2; 3) eller sum() for gruppen",
            ),
        ),
        (
            "average",
            tr(
                "average(2; 4) or average() for the group",
                "average(2; 4) eller average() for gruppen",
            ),
        ),
        (
            "min",
            tr(
                "min(3; 5) or min() for the group",
                "min(3; 5) eller min() for gruppen",
            ),
        ),
        (
            "max",
            tr(
                "max(3; 5) or max() for the group",
                "max(3; 5) eller max() for gruppen",
            ),
        ),
        (
            "round",
            tr(
                "round(10 / 3; 2) rounds to two decimals",
                "round(10 / 3; 2) avrunder til to desimaler",
            ),
        ),
        (
            "abs",
            tr(
                "abs(-4) gives the distance from zero",
                "abs(-4) gir avstanden fra null",
            ),
        ),
        (
            "sqrt",
            tr("sqrt(81) or √(81) gives 9", "sqrt(81) eller √(81) gir 9"),
        ),
        (
            "ln",
            tr(
                "ln(e) gives 1, using the natural logarithm",
                "ln(e) gir 1 med naturlig logaritme",
            ),
        ),
        (
            "log",
            tr(
                "log(100) gives 2 in base ten",
                "log(100) gir 2 med grunntall ti",
            ),
        ),
        (
            "sin",
            tr(
                "sin(pi / 2) gives 1. Use radians.",
                "sin(pi / 2) gir 1. Bruk radianer.",
            ),
        ),
        (
            "cos",
            tr(
                "cos(0) gives 1. Use radians.",
                "cos(0) gir 1. Bruk radianer.",
            ),
        ),
        (
            "tan",
            tr(
                "tan(pi / 4) gives 1. Use radians.",
                "tan(pi / 4) gir 1. Bruk radianer.",
            ),
        ),
    ]
}
pub fn hint(name: &str) -> Option<&'static str> {
    match name {
        "convert" => Some(tr(
            "convert(10; km; mi) converts kilometres to miles",
            "convert(10; km; mi) regner om kilometer til engelske mil",
        )),
        "avg" => hint("average"),
        _ => functions()
            .iter()
            .find(|(n, _)| name.eq_ignore_ascii_case(n))
            .map(|(_, h)| *h),
    }
}
fn function(name: &str, args: &[Number]) -> Result<Number> {
    let Some(&first) = args.first() else {
        return Err(EMPTY);
    };
    let mut n = first;
    match name {
        "round" if args.len() <= 2 => {
            let digits = args.get(1).copied().unwrap_or(Number::plain(0)).integer()?;
            if !(-12..=12).contains(&digits) {
                return Err(NUMBER);
            }
            let step = 10i128.pow((12 - digits) as u32);
            n.raw = div(n.raw, step)?.checked_mul(step).ok_or(NUMBER)?;
        }
        "ln" | "log" | "sin" | "cos" | "tan" if args.len() == 1 => {
            if first.unit != Unit::Plain {
                return Err(VALUE);
            }
            let x = first.raw as f64 / SCALE as f64;
            return real(match name {
                "ln" | "log" if x <= 0. => return Err("#DOMAIN!"),
                "ln" => x.ln(),
                "log" => x.log10(),
                "sin" => x.sin(),
                "cos" => x.cos(),
                _ if x.cos().abs() < 1e-12 => return Err("#ANGLE!"),
                _ => x.tan(),
            });
        }
        "sqrt" if first.raw < 0 => return Err("#DOMAIN!"),
        "abs" if args.len() == 1 => n.raw = n.raw.abs(),
        "sqrt"
            if args.len() == 1
                && matches!(first.unit, Unit::Plain | Unit::Metre(2))
                && first.raw >= 0 =>
        {
            if first.unit == Unit::Metre(2) {
                n.unit = Unit::Metre(1);
            }
            let square = first.raw.checked_mul(SCALE).ok_or(NUMBER)?;
            let root = square.isqrt();
            n.raw = root + i128::from(square - root * root > root);
        }
        "sum" | "average" | "avg" | "min" | "max" => {
            let mut group = Group::default();
            for &v in args {
                group.push(Ok(v));
            }
            return group.get(name);
        }
        _ => return Err("#ARGS!"),
    }
    Ok(n)
}

// Keep a wider running total. Only the final result needs to fit the
// expression limit. MIN and MAX do not depend on a representable SUM.
#[derive(Default)]
struct Group {
    entries: usize,
    unit: Option<Unit>,
    count: i128,
    sum: i128,
    min: i128,
    max: i128,
    error: Option<&'static str>,
}
impl Group {
    fn push(&mut self, value: Result<Number>) {
        self.entries += 1;
        if self.error.is_some() {
            return;
        }
        let v = match value {
            Ok(n) => n,
            Err(e) => {
                self.error = Some(e);
                return;
            }
        };
        if self.count == 0 {
            self.min = v.raw;
            self.max = v.raw;
        }
        self.min = self.min.min(v.raw);
        self.max = self.max.max(v.raw);
        self.count += 1;
        if let Some(old) = self.unit
            && ((matches!(old, Unit::Metre(_) | Unit::Measure(_))
                || matches!(v.unit, Unit::Metre(_) | Unit::Measure(_)))
                && old != v.unit
                || (old == Unit::Percent) != (v.unit == Unit::Percent)
                || matches!((old,v.unit),(Unit::Money(a),Unit::Money(b)) if a!=b))
        {
            self.error = Some(MONEY);
            return;
        }
        if self.unit.is_none() || v.unit != Unit::Plain {
            self.unit = Some(v.unit)
        }
        if let Some(total) = self.sum.checked_add(v.raw) {
            self.sum = total
        } else {
            self.error = Some(NUMBER)
        }
    }
    fn get(&self, name: &str) -> Result<Number> {
        if let Some(e) = self.error {
            return Err(e);
        }
        let unit = self.unit.ok_or(EMPTY)?;
        if name == "sum" && unit.absolute() && self.count > 1 {
            return Err(units::OPERATION);
        }
        let raw = match name {
            "min" => self.min,
            "max" => self.max,
            "avg" | "average" => div(self.sum, self.count)?,
            "sum" => self.sum,
            _ => return Err(SYNTAX),
        };
        if raw.unsigned_abs() > 10u128.pow(25) {
            return Err(NUMBER);
        }
        Ok(Number { raw, unit })
    }
}

/// Byte offsets in transformed text change only where a replacement changes
/// length. Keep the common case (unchanged text) allocation-free.
#[derive(Default)]
pub(super) struct Offsets(Vec<(usize, usize)>);

impl Offsets {
    pub(super) fn mark(&mut self, output: usize, input: usize) {
        if self.0.last().map_or(output, |&(a, b)| b + (output - a)) != input {
            self.0.push((output, input));
        }
    }

    pub(super) fn original(&self, byte: usize) -> usize {
        match self.0.partition_point(|&(out, _)| out <= byte) {
            0 => byte,
            n => {
                let (output, input) = self.0[n - 1];
                input + (byte - output)
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct NamedReference {
    pub line: usize,
    /// UTF-8 byte range in the source line, independent of the display label.
    pub range: Range<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct Dependencies {
    pub group: Option<std::ops::Range<usize>>,
    pub lines: Vec<usize>,
    /// One entry per named operand, including repetitions. Excludes implicit ans.
    pub named: Vec<NamedReference>,
    /// Multi-character literals that a selection can split.
    pub(super) literals: Vec<Range<usize>>,
}

#[derive(Default)]
pub(super) struct Notebook {
    pub(super) digits: Option<u32>,
    index: usize,
    trace: std::cell::RefCell<Dependencies>,
    names: HashMap<String, (Result<Number>, usize)>,
    last: Option<(Result<Number>, usize)>,
    group: Group,
}
struct Expression<'a> {
    source: &'a str,
    original: &'a dyn Fn(usize) -> usize,
    rest: &'a str,
    book: &'a Notebook,
}
impl Number {
    pub(super) fn magnitude(self, reference: Self) -> Option<f64> {
        (self.unit == reference.unit).then_some(self.raw as f64)
    }
}
pub fn key(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}
fn valid_name(s: &str) -> bool {
    s.starts_with(char::is_alphanumeric)
        && s.contains(char::is_alphabetic)
        && s.chars()
            .all(|c| c.is_alphanumeric() || c == ' ' || c == '_')
        && !matches!(s, "ans" | "pi" | "π" | "e")
        && !s.split_once('e').is_some_and(|(m, p)| {
            !m.is_empty() && !p.is_empty() && m.bytes().chain(p.bytes()).all(|b| b.is_ascii_digit())
        })
}

// Stop before an operator, except for the sign inside a scientific literal.
fn operand_end(s: &str) -> usize {
    for (i, c) in s.char_indices() {
        if matches!(c, '+' | '-')
            && s[..i].ends_with(['e', 'E'])
            && s[..i - 1].ends_with(|v: char| v.is_ascii_digit())
            && s[i + 1..].starts_with(|v: char| v.is_ascii_digit())
            && decimal::parse(&s[..i - 1], Input::Notebook).is_ok()
        {
            continue;
        }
        if "+-*/^%();√".contains(c) {
            return i;
        }
    }
    s.len()
}
impl Expression<'_> {
    fn source_range(&self, word: &str) -> Range<usize> {
        let range = self.source.substr_range(word).expect("parsed operand");
        (self.original)(range.start)..(self.original)(range.end)
    }

    fn eat(&mut self, op: char) -> bool {
        self.rest = self.rest.trim_start();
        if let Some(t) = self.rest.strip_prefix(op) {
            self.rest = t;
            true
        } else {
            false
        }
    }
    fn read(&mut self, min: u8, depth: u8) -> Result<Number> {
        if depth > 32 {
            return Err(LIMIT);
        }
        let mut n = if self.eat('√') {
            function("sqrt", &[self.read(3, depth + 1)?])?
        } else if self.eat('-') {
            let mut x = self.read(3, depth + 1)?;
            x.raw = -x.raw;
            x
        } else if self.eat('+') {
            self.read(3, depth + 1)?
        } else if self.eat('(') {
            let x = self.read(0, depth + 1)?;
            if !self.eat(')') {
                return Err("#CLOSE!");
            }
            x
        } else {
            let end = operand_end(self.rest);
            let token = self.rest[..end].trim();
            if token.is_empty() {
                return Err(SYNTAX);
            }
            let mut word = token;
            let mut id = key(word);
            let mut used = end;
            // A complete name or quantity wins over a coefficient, e.g. 10 km.
            if !self.book.names.contains_key(&id)
                && let Some(i) = unit_start(token)
                && i > 0
                && decimal(&token[..i]).is_ok()
            {
                let suffix = key(&token[i..]);
                let call = self.rest[end..].starts_with('(') && hint(&suffix).is_some();
                if call
                    || (numeric(token).is_err()
                        && (matches!(suffix.as_str(), "π" | "pi" | "e" | "ans")
                            || self.book.names.contains_key(&suffix)))
                {
                    word = &token[..i];
                    used = i;
                    id = key(word);
                }
            }
            self.rest = &self.rest[used..];
            if hint(&id).is_some() && self.eat('(') {
                let mut args = Vec::new();
                if id == "convert" {
                    let value = self.read(0, depth + 1)?;
                    if !self.eat(';') {
                        return Err(SYNTAX);
                    }
                    let (from, rest) = self.rest.split_once(';').ok_or(SYNTAX)?;
                    let (to, rest) = rest.split_once(')').ok_or(SYNTAX)?;
                    self.rest = rest;
                    units::convert(value, from, to)?
                } else if self.eat(')') {
                    if !matches!(id.as_str(), "sum" | "avg" | "average" | "min" | "max") {
                        return Err(SYNTAX);
                    }
                    self.book.group_value(&id)?
                } else {
                    loop {
                        args.push(self.read(0, depth + 1)?);
                        if self.eat(')') {
                            break;
                        }
                        if !self.eat(';') {
                            return Err(SYNTAX);
                        }
                    }
                    function(&id, &args)?
                }
            } else if id == "e" {
                real(std::f64::consts::E)?
            } else if matches!(id.as_str(), "π" | "pi") {
                Number {
                    raw: 3_141_592_653_590,
                    unit: Unit::Plain,
                }
            } else if id == "ans" {
                self.book.reference(self.book.last.ok_or(EMPTY)?)?
            } else if let Some(v) = self.book.names.get(&id) {
                self.book.trace.borrow_mut().named.push(NamedReference {
                    line: v.1,
                    range: self.source_range(word),
                });
                self.book.reference(*v)?
            } else {
                let (number, literal) = match numeric_literal(word) {
                    Ok((n, literal)) => (Ok(n), literal),
                    // Keep an ambiguous amount with its currency. Otherwise
                    // 1,250 kr could become an unambiguous decimal inside round().
                    Err(AMOUNT) => (Err(AMOUNT), word),
                    Err(VALUE) if self.rest.starts_with('(') && valid_name(&id) => {
                        return Err("#FUNCTION!");
                    }
                    Err(VALUE) if valid_name(&id) => return Err(REF),
                    Err(error) => return Err(error),
                };
                if literal.len() > 1 {
                    let range = self.source_range(literal);
                    self.book.trace.borrow_mut().literals.push(range);
                }
                number?
            }
        };
        if n.unit == Unit::Plain {
            let tail = self.rest.trim_start();
            let end = tail
                .find(['+', '-', '*', '/', '^', '%', '(', ')', ';'])
                .unwrap_or(tail.len());
            if end > 0
                && !(tail[end..].starts_with('(') && hint(tail[..end].trim()).is_some())
                && let Ok(unit) = units::suffix(tail[..end].trim())
            {
                n.unit = unit;
                self.rest = &tail[end..];
            }
        }
        // A compact denominator is part of a quantity unless it names an
        // existing operand. Spaced division remains an arithmetic operator.
        if let Some(rest) = self.rest.strip_prefix('/') {
            let end = rest
                .find(['+', '-', '*', '/', '^', '%', '(', ')', ';', ' '])
                .unwrap_or(rest.len());
            let denom = &rest[..end];
            if let Some(numerator) = n.unit.symbol()
                && !denom.is_empty()
                && !self.book.names.contains_key(&key(denom))
                && let Ok(unit) = units::suffix(&format!("{numerator}/{denom}"))
            {
                n.unit = unit;
                self.rest = &rest[end..];
            }
        }
        if n.raw.unsigned_abs() > 10u128.pow(25) {
            return Err(NUMBER);
        }
        units::validate(n)?;
        if self.eat('%') {
            if n.unit != Unit::Plain {
                return Err(MONEY);
            }
            n.raw = div(n.raw, 100)?;
            n.unit = Unit::Percent;
        }
        loop {
            self.rest = self.rest.trim_start();
            let implicit =
                self.rest.starts_with(['(', '√']) || self.rest.starts_with(char::is_alphanumeric);
            let op = if implicit {
                b'*'
            } else {
                self.rest
                    .trim_start()
                    .as_bytes()
                    .first()
                    .copied()
                    .unwrap_or(0)
            };
            let level = match op {
                b'+' | b'-' => 1,
                b'*' | b'/' => 2,
                b'^' => 3,
                _ => break,
            };
            if level < min {
                break;
            }
            if !implicit {
                self.rest = &self.rest[1..];
            }
            let rhs = self.read(if op == b'^' { level } else { level + 1 }, depth + 1)?;
            n = if op == b'^' {
                n.power(rhs)?
            } else {
                n.combine(rhs, op)?
            };
        }
        units::validate(n)?;
        Ok(n)
    }
}

/// Keep an introductory question and its punctuation outside a formula edit.
pub fn expression(source: &str) -> &str {
    language::question(source).0
}

#[derive(Debug)]
pub struct Row<'a> {
    pub kind: &'static str,
    pub label: &'a str,
    pub formula: &'a str,
    pub(super) number: Option<Number>,
    pub result: String,
    pub problem: &'static str,
}
impl Notebook {
    fn eval(&self, formula: &str, original: impl Fn(usize) -> usize) -> Result<Number> {
        if formula.len() > 4096 {
            return Err(LIMIT);
        }
        let mut s = String::new();
        let mut offsets = Offsets::default();
        let mut chars = formula.char_indices().peekable();
        while let Some((at, c)) = chars.next() {
            offsets.mark(s.len(), at);
            match c {
                '×' | '·' => s.push('*'),
                '÷' => s.push('/'),
                '−' => s.push('-'),

                'm' if s
                    .trim_end()
                    .ends_with(|c: char| c.is_ascii_digit() || c == ')') =>
                {
                    s.push('m');
                    if matches!(chars.peek(), Some((_, '^')))
                        && matches!(chars.clone().nth(1), Some((_, '2' | '3')))
                    {
                        chars.next();
                        s.push(if matches!(chars.next(), Some((_, '2'))) {
                            '²'
                        } else {
                            '³'
                        });
                    } else if let Some((_, exponent @ ('²' | '³'))) = chars.peek().copied() {
                        s.push(exponent);
                        chars.next();
                    }
                }
                '²' | '³'
                    if s.ends_with(|v: char| v.is_ascii_alphabetic()) && {
                        let head = s.trim_end_matches(|v: char| v.is_ascii_alphabetic());
                        (head
                            .trim_end()
                            .ends_with(|v: char| v.is_ascii_digit() || v == ')')
                            || head.ends_with('/'))
                            && units::suffix(&s[head.len()..]).is_ok()
                    } =>
                {
                    s.push(c)
                }
                '²' => s.push_str("^2"),
                '³' => s.push_str("^3"),
                _ => s.push(c),
            }
        }
        let mut expr = Expression {
            source: &s,
            original: &|byte| original(offsets.original(byte)),
            rest: &s,
            book: self,
        };
        let v = expr.read(0, 0)?;
        if !expr.rest.trim().is_empty() {
            return Err(SYNTAX);
        }
        Ok(v)
    }
    pub(super) fn take_dependencies(&self) -> Dependencies {
        self.trace.take()
    }
    fn group_value(&self, name: &str) -> Result<Number> {
        self.trace.borrow_mut().group = Some(self.index - self.group.entries..self.index);
        self.group.get(name)
    }
    fn reference(&self, (value, line): (Result<Number>, usize)) -> Result<Number> {
        let mut trace = self.trace.borrow_mut();
        if !trace.lines.contains(&line) {
            trace.lines.push(line);
        }
        value
    }
    pub(super) fn line<'a>(&mut self, text: &'a str) -> Row<'a> {
        self.index += 1;
        self.trace.take();
        let s = text.trim();
        let note = |kind, label| Row {
            kind,
            label,
            formula: "",
            number: None,
            result: String::new(),
            problem: "",
        };
        if s.is_empty() {
            self.group = Group::default();
            return note("space", "");
        }
        if s.starts_with('#') {
            self.group = Group::default();
            return note(
                if s.starts_with("##") {
                    "section"
                } else {
                    "title"
                },
                s.trim_start_matches('#').trim(),
            );
        }
        if let Some(comment) = s.strip_prefix("//") {
            self.group = Group::default();
            return note("text", comment.trim());
        }
        let total = s.starts_with('!');
        let body = s.strip_prefix('!').unwrap_or(s).trim();
        let Some((label, formula, mut value)) = self.interpret(body, total) else {
            self.group = Group::default();
            return note("text", s);
        };
        if !label.is_empty() {
            let id = key(label);
            if !valid_name(&id) {
                value = Err("#LABEL!");
            } else {
                if self.names.contains_key(&id) {
                    value = Err("#DUP!");
                }
                self.names.insert(id, (value, self.index));
            }
        }
        self.last = Some((value, self.index));
        if total {
            self.group = Group::default()
        } else {
            self.group.push(value)
        }
        let (result, problem) = match value.and_then(|x| x.display(self.digits)) {
            Ok(s) => (s, ""),
            Err(code) => (code.into(), explanation(code)),
        };
        Row {
            kind: if total { "total" } else { "calc" },
            label,
            formula,
            number: value.ok(),
            result,
            problem,
        }
    }
}

/// Evaluate a UTF-8 notebook in source order, preserving blank and final lines.
/// Values are scoped to one notebook. No file access or global state is needed.
#[cfg(test)]
fn evaluate(source: &str) -> impl Iterator<Item = Row<'_>> {
    formatted(source, None)
}
#[cfg(test)]
fn formatted(source: &str, digits: Option<u32>) -> impl Iterator<Item = Row<'_>> {
    let mut book = Notebook {
        digits: digits.filter(|&d| d <= 12),
        ..Default::default()
    };
    source.split('\n').map(move |line| book.line(line))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(s: &str) -> String {
        let mut b = Notebook::default();
        s.split('\n').fold(String::new(), |_, s| b.line(s).result)
    }
    #[test]
    fn rates_and_peak_power() {
        assert_eq!(run("72 m² × 36000 kr/m²"), "2 592 000,00 kr");
        assert_eq!(run("Pris = 100 kr / 2 m²\nPris * 3 m²"), "150,00 kr");
        assert_eq!(run("10 kWp * 950 kWh/kWp"), "9 500 kWh");
        assert_eq!(run("9500 kWh / 10 kWp"), "950 kWh/kWp");
        assert_eq!(run("72 m * 36000 kr/m²"), MONEY);
    }
    #[test]
    fn quality_amounts_and_groups() {
        for amount in [
            "1.250,50 kr",
            "1,250.50 kr",
            "1\u{a0}250,50 kr",
            "1\u{202f}250.50 kr",
        ] {
            let text = format!("Mat 500 kr\nUtstyr {amount}\nLeie 200 kr\n! Total = sum()");
            assert_eq!(run(&text), "1 950,50 kr", "{text}");
        }
        for bad in [
            "1,250 kr",
            "1.250 kr",
            "1.25,50 kr",
            "12 34 kr",
            "1,2,33 kr",
            "-1,250 kr",
            "1.250,5,0 kr",
        ] {
            let text = format!("Mat 500 kr\nUtstyr {bad}\nLeie 200 kr\n! Total = sum()");
            let rows = formatted(&text, Some(2)).collect::<Vec<_>>();
            assert!(
                !rows[1].problem.is_empty() && !rows[3].problem.is_empty(),
                "{text}"
            );
        }
        assert_eq!(run("1.234.567,50 + 1,234.50"), "1 235 802");
        assert_eq!(run("1,234"), "1,234");
        assert_eq!(
            run("Mat 500 kr\nRabatt -12,50 kr\n! Total = sum()"),
            "487,50 kr"
        );
        assert_eq!(run("A 500 kr\nB 1 000 kr\nC = 3 xyz"), units::UNKNOWN);
        assert_eq!(run("Tid = 3 døgn"), "3 d");
        assert_eq!(run("Utstyr $1,250.50"), "1 250,50 USD");
        assert_eq!(
            run("Mat 500 kr\n// Utstyr 1.250 kr\nLeie 200 kr\n! Total = sum()"),
            "200,00 kr"
        );
    }
    #[test]
    fn quality_temperatures() {
        for s in [
            "-1 K",
            "-300 °C",
            "-460 °F",
            "abs(-300 °C)",
            "0 K - 1 ΔK",
            "-300 °C in K",
            "-1 K + 3 K",
        ] {
            assert_eq!(run(s), units::TEMPERATURE, "{s}");
        }
        for (s, want) in [
            ("T=20 °C - 10 °C\nconvert(T; °C; °F)", "18 Δ°F"),
            ("10 Δ°C in °F", "18 Δ°F"),
            ("10 °C in °F", "50 °F"),
            ("100 °C - 32 °F", "100 Δ°C"),
            ("32 °F + 10 Δ°C", "50 °F"),
            ("-10 Δ°C in K", "-10 ΔK"),
            ("T=10 °C - 20 °C\nT in K", "-10 ΔK"),
            ("convert(-273.15; °C; K)", "0 K"),
            ("convert(-459.67; °F; °C)", "-273,15 °C"),
            ("20 °C + (50 °F - 32 °F)", "30 °C"),
            ("20 °C - 50 °F", "10 Δ°C"),
            ("20 °C - 10 Δ°C", "10 °C"),
            ("average(10 °C;20 °C)", "15 °C"),
        ] {
            assert_eq!(run(s), want, "{s}");
        }
        for s in [
            "20 °C + 10 °C",
            "10 °C * 2",
            "sum(10 °C;20 °C)",
            "20 °C + 2 K",
        ] {
            assert!(
                !formatted(s, None).next().unwrap().problem.is_empty(),
                "{s}"
            );
        }
    }
    #[test]
    fn natural_input_and_names() {
        for (src, result) in [
            ("test = 5(5+6)", "55"),
            ("2(3+4)^2", "98"),
            ("2(3)(4)", "24"),
            ("2(3+1) + (4+2)2", "20"),
            ("a=3\n2a^2", "18"),
            ("a=3\na(2+2)", "12"),
            ("2π / pi", "2"),
            ("2min(3;4)", "6"),
            ("2 min", "2 min"),
            ("sqrtt(9)", "#FUNCTION!"),
            ("Year (2026)", ""),
            ("(10) km", "10 km"),
            ("√9+√(16)", "7"),
            ("log(100)+ln(e)", "3"),
            ("sin(pi/2)+cos(0)", "2"),
            ("tan(pi/2)", "#ANGLE!"),
            ("log(-2)", "#DOMAIN!"),
            ("1.25e-2 + 2E+3", "2 000,0125"),
            ("2e3 m + 1 m", "2 001 m"),
            ("2e3=7", "#LABEL!"),
            ("123=5", "#LABEL!"),
            ("x2=4\n2 Rooms = x2 * 3\n2 Rooms + 1", "13"),
            (
                "10 km = convert(10; km; mi)\nconvert(10 km; mi; km)",
                "10 km",
            ),
            (
                "10 km = convert(10; km; mi)\nconvert(10; km; m)",
                "10 000 m",
            ),
            ("2(3 m)", "6 m"),
            ("1.5e-3*2", "0,003"),
            ("1/2(3+1)", "2"),
        ] {
            assert_eq!(run(src), result, "{src}");
        }
        let rows = formatted(
            "10\n12.5\n3.141592653589793\nA=1/3\nA*3\n10 km = convert(10; km; mi)",
            Some(2),
        )
        .map(|r| r.result)
        .collect::<Vec<_>>();
        assert_eq!(rows, ["10,00", "12,50", "3,14", "0,33", "1,00", "6,21 mi"]);
    }
    #[test]
    fn limits_and_classification() {
        for (src, expected) in [
            ("max(9000000000000;8000000000000)", "9 000 000 000 000"),
            ("average(9000000000000;8000000000000)", "8 500 000 000 000"),
            (
                "9000000000000\n8000000000000\naverage()",
                "8 500 000 000 000",
            ),
            ("sum(9000000000000;8000000000000)", NUMBER),
            ("min(2 kr;8 USD)", MONEY),
            ("missing+3", REF),
            ("Price2/2", REF),
            ("x=2\ny=3\nx+y", "5"),
            ("// 2026-02", ""),
            ("ans = 42", "#LABEL!"),
            (".5+,25", "0,75"),
            ("sqrt(2)*1000000000000", "1 414 213 562 373"),
            ("sqrt(3)*1000000000000", "1 732 050 807 569"),
            ("2\n4\nsum()\nmin()", "2"),
            ("x=1/0\ny=x+2", "#DIV/0!"),
        ] {
            assert_eq!(run(src), expected, "{src}")
        }
    }
    #[test]
    fn every_picker_entry_produces_a_quantity() {
        for &symbol in units::UNITS.iter().chain(units::CODES) {
            let source = format!("1 {symbol}");
            let row = evaluate(&source).next().unwrap();
            assert!(row.problem.is_empty(), "{source}: {row:?}");
        }
    }
    #[test]
    fn quantities_and_display() {
        for (s, expected) in [
            ("3 m × 4 m", "12 m²"),
            ("2 m^2 + 3 m²", "5 m²"),
            ("2 m² * 3 m", "6 m³"),
            ("(3+2) m³", "5 m³"),
            ("4 m² + 1 m³", MONEY),
            ("12 m³ / 4 m²", "3 m"),
            ("√(9 m²)", "3 m"),
            ("4² + 2³", "24"),
            ("m=5\nm²", "25"),
            ("(2 + 3) GBP", "5,00 GBP"),
            ("π × (2 m)²", "12,5663706144 m²"),
            ("Sum = 3\nSum^2", "9"),
            ("2 m³\n2 m²\nsum()", MONEY),
            ("2 m² + 10%", "2,2 m²"),
            ("round(π · 2²; 2)", "12,57"),
            ("£20", "20,00 GBP"),
            ("10 NOK", "10,00 kr"),
            ("€4 + 2 USD", MONEY),
        ] {
            assert_eq!(run(s), expected, "{s}")
        }
        for (d, expected) in [(0, "-2"), (2, "-1,50"), (4, "-1,5000")] {
            assert_eq!(formatted("-1,5", Some(d)).next().unwrap().result, expected);
        }
        let lines = formatted("A=1/3\nA*3\n15%\n€2\n2 m^3", Some(2))
            .map(|r| r.result)
            .collect::<Vec<_>>();
        assert_eq!(lines, ["0,33", "1,00", "15,00%", "2,00 EUR", "2,00 m³"]);
    }
    #[test]
    fn conversions_and_text() {
        for (s, expected) in [
            ("convert(36; km/h; m/s)", "10 m/s"),
            ("Speed = 36 km/h\nconvert(Speed; km/h; m/s)", "10 m/s"),
            ("h=2\n10 m/h", "5 m"),
            ("convert(1 ft²; ft²; m²)", "0,09290304 m²"),
            ("convert(1 kg/m³; kg/m³; g/L)", "1 g/L"),
            ("convert(1; kg/m³; g/L)", "1 g/L"),
            ("convert(3.785411784; USD/galUS; USD/L)", "1 USD/L"),
            ("convert(1; galUK; L)", "4,54609 L"),
            ("convert(100; NOK/m²; NOK/ft²)", "9,290304 NOK/ft²"),
            ("convert(68; °F; °C)", "20 °C"),
            ("convert(-40; °C; °F)", "-40 °F"),
            ("convert(0; K; °C)", "-273,15 °C"),
            ("convert(-1; K; °F)", units::TEMPERATURE),
            ("convert(2; gal; L)", units::AMBIGUOUS),
            ("convert(1; m; s)", MONEY),
            ("convert(2; USD/L; CAD/galUS)", MONEY),
            ("convert(2 m; ft; m)", MONEY),
            ("Distance=2 km\nconvert(Distance*3; km; m)+4 m", "6 004 m"),
            ("A=convert(1; kWh; MJ)\nconvert(A; MJ; J)", "3 600 000 J"),
            ("2 CHF + 3 CHF", "5,00 CHF"),
            ("- Materials", ""),
            ("a=3\nb=2\n- a - b", "-5"),
            ("- USD 3", "-3,00 USD"),
            ("a=2\n- a", "-2"),
            ("convert(1; bar; Pa)", "100 000 Pa"),
            ("convert(1; h; s)", "3 600 s"),
        ] {
            assert_eq!(run(s), expected, "{s}");
        }
    }
    #[test]
    fn math() {
        for (s, v) in [
            ("0.1+0,2", "0,3"),
            ("round(1,005; 2)", "1,01"),
            ("round(-2.675;2)", "-2,68"),
            ("3 + 4 × 2^3", "35"),
            ("−2^2", "-4"),
            ("2^3^2", "512"),
            ("100 + 10%", "110"),
            ("1/3*3", "1"),
            ("7%+2%", "9%"),
            ("100 kr - 20%", "80,00 kr"),
            ("(20 + 4) * 25%", "6"),
            ("max(5; min(10; 7))", "7"),
            ("sqrt(9) + 2^-1", "3,5"),
            ("average(1;2)", "1,5"),
            ("2 000,50 kr * 3", "6 001,50 kr"),
            ("USD 55 / 2", "27,50 USD"),
            ("3 kr / 3 kr", "1"),
            ("1 / 3 kr", "#CURRENCY!"),
        ] {
            assert_eq!(run(s), v, "{s}")
        }
    }
    #[test]
    fn lines() {
        let src = include_str!("../../../Linje Solve/examples/Studio.solve");
        let rows: Vec<_> = evaluate(src).collect();
        assert!(rows.iter().all(|r| r.problem.is_empty()));
        assert_eq!(rows[13].result, "1 184,33 kr");
        assert_eq!(rows.last().unwrap().kind, "space");
    }
    #[test]
    fn named_and_running() {
        for (s, v) in [
            (
                "År = 3\nPer måned = 20 kr\n! Sum = år * PER måned * 12",
                "720,00 kr",
            ),
            ("1\n2\n3\n! sum()", "6"),
            ("40\n\n4\n5\n! sum()", "9"),
            ("1\n2\n! sum()\n3\n4\nsum()", "7"),
            ("1\nHello there\n2\nsum()", "2"),
            ("4+4\n\nans * 2", "16"),
            ("0,01 kr / 3\nans * 3", "0,01 kr"),
            ("// 3 items", ""),
        ] {
            assert_eq!(run(s), v, "{s}")
        }
    }
    #[test]
    fn errors() {
        for (s, v) in [
            ("3/0", "#DIV/0!"),
            ("1 kr + €2", "#CURRENCY!"),
            ("foo = bar+1", "#NAME?"),
            ("x = 2\nX = 4", "#DUP!"),
            ("1\n2/0\n! sum()", "#DIV/0!"),
            ("=ans", "#EMPTY!"),
            ("sum()", "#EMPTY!"),
            ("1,23,4", "#VALUE!"),
            ("round(5;18)", "#NUMBER!"),
            ("2^999", "#VALUE!"),
            ("1 +", "#FORMULA!"),
            ("1 kr * 3 kr", "#CURRENCY!"),
            ("100000000000000000000", "#NUMBER!"),
            ("2\n10%\n! sum()", "#CURRENCY!"),
        ] {
            assert_eq!(run(s), v, "{s}")
        }
        assert_eq!(run(&"(".repeat(100)), LIMIT);
        assert_eq!(run(&"4".repeat(5000)), LIMIT);
    }
}
