//! Recognize whole expressions, never extract arbitrary numbers from prose.
//! Keep the user's spelling for display. Only the evaluator sees the operators.
use super::{
    LIMIT, MONEY, Notebook, Number, Offsets, Result, Unit, VALUE, hint, key, numeric, units,
    valid_name,
};
use std::borrow::Cow;

pub(super) fn question(s: &str) -> (&str, bool) {
    let s = s.strip_suffix('?').unwrap_or(s).trim_end();
    for prefix in [
        "hvor mange prosent er ",
        "what percentage is ",
        "what percent is ",
        "hvor mye er ",
        "hvor mye blir ",
        "hva blir ",
        "hva er ",
        "what is ",
        "what's ",
        "how much is ",
    ] {
        if s.get(..prefix.len())
            .is_some_and(|p| p.eq_ignore_ascii_case(prefix))
        {
            return (
                s[prefix.len()..].trim_start(),
                prefix.contains("prosent") || prefix.contains("percent"),
            );
        }
    }
    (s, false)
}

// Keep prose such as "We paid 200 kr" out of the one-word shortcut.
fn expense(price: &str) -> bool {
    let price = price
        .trim()
        .strip_prefix(['-', '−', '+'])
        .unwrap_or(price.trim())
        .trim();
    let Some(digits) = ark_core::decimal::CURRENCIES
        .iter()
        .map(|(m, _)| *m)
        .chain(["kroner", "krone"])
        .find_map(|m| price.strip_prefix(m).or_else(|| price.strip_suffix(m)))
    else {
        return false;
    };
    let digits = digits.trim();
    digits.contains(|c: char| c.is_ascii_digit())
        && digits
            .chars()
            .all(|c| c.is_ascii_digit() || c.is_whitespace() || matches!(c, '.' | ',' | '\'' | '’'))
}

fn assignment(s: &str) -> Option<(&str, &str)> {
    let (name, value) = s.split_once(':').or_else(|| {
        s.split_whitespace()
            .find(|word| word.eq_ignore_ascii_case("is") || word.eq_ignore_ascii_case("er"))
            .and_then(|word| s.split_once(&format!(" {word} ")))
    })?;
    // In "Møte 12:30" the colon belongs to the time, not a label.
    if s.contains(':')
        && !name.ends_with(char::is_whitespace)
        && value.len() == 2
        && matches!(value.parse::<u8>(), Ok(0..=59))
        && name
            .split_whitespace()
            .next_back()
            .is_some_and(|h| h.len() <= 2 && matches!(h.parse::<u8>(), Ok(0..=23)))
    {
        return None;
    }
    let (name, value) = (name.trim(), value.trim());
    (valid_name(&key(name)) && !value.is_empty()).then_some((name, value))
}

fn is_date(s: &str) -> bool {
    for sep in ['-', '.', '/'] {
        let mut parts = s.split(sep);
        if let (Some(a), Some(b), Some(c), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
            && (a.len() == 4 || c.len() == 4)
            && [a, b, c]
                .iter()
                .all(|v| v.bytes().all(|b| b.is_ascii_digit()))
        {
            let (day, month) = (if a.len() == 4 { c } else { a }, b);
            return matches!(day.parse::<u8>(), Ok(1..=31))
                && matches!(month.parse::<u8>(), Ok(1..=12));
        }
    }
    false
}

fn conversion(s: &str) -> Option<(&str, &str)> {
    let (left, target) = s.rsplit_once(char::is_whitespace)?;
    let (amount, direction) = left.trim_end().rsplit_once(char::is_whitespace)?;
    (matches!(
        direction.to_ascii_lowercase().as_str(),
        "i" | "til" | "to" | "in" | "as" | "→"
    ) && units::suffix(target).is_ok())
    .then_some((amount.trim_end(), target))
}

// A pair of durations such as "1 time 30 minutter" is additive.
// Keep other adjacent quantities out of this shorthand.
fn duration(s: &str) -> Option<Result<Number>> {
    let mut words = s.split_whitespace().peekable();
    let first = words.next()?;
    let second = words.next()?;
    if words
        .peek()
        .is_some_and(|w| w.eq_ignore_ascii_case("og") || w.eq_ignore_ascii_case("and"))
    {
        words.next();
    }
    let third = words.next();
    let fourth = words.next();
    let (left, right) = match (third, fourth, words.next()) {
        (None, None, None) => (numeric(first).ok()?, numeric(second).ok()?),
        (Some(n), Some(unit), None)
            if first.starts_with(|ch: char| ch.is_ascii_digit())
                && n.starts_with(|ch: char| ch.is_ascii_digit()) =>
        {
            (
                numeric(&format!("{first} {second}")).ok()?,
                numeric(&format!("{n} {unit}")).ok()?,
            )
        }
        _ => return None,
    };
    let index = |n: Number| {
        ["s", "min", "h", "d"]
            .iter()
            .position(|symbol| Some(*symbol) == n.unit.symbol())
    };
    if index(left)? <= index(right)? || left.raw < 0 || right.raw < 0 {
        return None;
    }
    Some(left.combine(right, b'+'))
}

fn group_function(s: &str) -> Option<&'static str> {
    match s.to_ascii_lowercase().as_str() {
        "sum" | "summa" | "total" | "totalt" => Some("sum"),
        "average" | "gjennomsnitt" => Some("average"),
        _ => None,
    }
}

fn operators(s: &str) -> (Cow<'_, str>, Offsets) {
    let mut offsets = Offsets::default();
    let mut out = String::new();
    let mut words = s.split_whitespace().peekable();
    while let Some(word) = words.next() {
        let lower = word.to_lowercase();
        let next = words.peek().copied().unwrap_or_default();
        let replacement = match lower.as_str() {
            "plus" | "pluss" => "+",
            "minus" => "-",
            "ganger" | "times" => "*",
            "x" if !out.is_empty() && !next.is_empty() => "*",
            "delt" if next.to_lowercase() == "på" => {
                words.next();
                "/"
            }
            "divided" if next.eq_ignore_ascii_case("by") => {
                words.next();
                "/"
            }
            "multiplied" if next.eq_ignore_ascii_case("by") => {
                words.next();
                "*"
            }
            "prosent" | "percent" => "%",
            "av" | "of" if out.ends_with('%') => "*",
            "med" | "rabatt" | "på" | "off" | "av" | "of" | "mva" => &lower,
            "økt" if next.eq_ignore_ascii_case("med") => {
                words.next();
                "+"
            }
            "redusert" if next.eq_ignore_ascii_case("med") => {
                words.next();
                "-"
            }
            "increased" if next.eq_ignore_ascii_case("by") => {
                words.next();
                "+"
            }
            "reduced" if next.eq_ignore_ascii_case("by") => {
                words.next();
                "-"
            }
            _ => word,
        };
        if !out.is_empty() {
            out.push(' ');
        }
        offsets.mark(out.len(), s.substr_range(word).expect("input word").start);
        out.push_str(replacement);
    }
    let mut bytes = out.into_bytes();
    for i in 1..bytes.len().saturating_sub(1) {
        if matches!(bytes[i], b'x' | b'X')
            && bytes[i - 1].is_ascii_digit()
            && bytes[i + 1].is_ascii_digit()
        {
            bytes[i] = b'*';
        }
    }
    let out = String::from_utf8(bytes).expect("only ASCII operators changed");
    if out == s {
        (Cow::Borrowed(s), offsets)
    } else {
        (Cow::Owned(out), offsets)
    }
}

impl Notebook {
    fn phrase(&self, source: &str) -> Result<Number> {
        if source.len() > 4096 {
            return Err(LIMIT);
        }
        let (s, percentage) = question(source);
        let prefix = source.substr_range(s).expect("question body").start;
        let original = if percentage {
            Err(VALUE)
        } else {
            // Existing formulas and exact references take precedence over words
            // like "x", "in" and "minus" inside a name.
            let original = self.eval(s, |i| prefix + i);
            if original.is_ok() || self.names.contains_key(&key(s)) {
                return original;
            }
            if (self.group.count > 0 || self.group.error.is_some())
                && let Some(function) = group_function(s)
            {
                return self.group_value(function);
            }
            if !s.contains(char::is_whitespace) && !s.contains(['x', 'X']) {
                return original;
            }
            original
        };
        let (words, offsets) = operators(s);
        // A natural-language expression may evaluate several slices, even in
        // reverse order. Each operand still belongs to its original source.
        let eval = |part: &str| {
            let start = words.substr_range(part).expect("expression part").start;
            self.eval(part, |i| prefix + offsets.original(start + i))
        };
        if percentage {
            let (part, whole) = words
                .split_once(" av ")
                .or_else(|| words.split_once(" of "))
                .ok_or(VALUE)?;
            let fraction = eval(part)?.combine(eval(whole)?, b'/')?;
            if fraction.unit != Unit::Plain {
                return Err(MONEY);
            }
            return Ok(Number {
                unit: Unit::Percent,
                ..fraction
            });
        }
        let (expression, target) =
            conversion(&words).map_or((words.as_ref(), None), |(s, t)| (s, Some(t)));
        // Discard references from the unsuccessful literal interpretation.
        if target.is_some()
            || matches!(words, Cow::Owned(_))
            || [" off ", " rabatt på ", " med ", " av ", " of "]
                .iter()
                .any(|op| expression.contains(op))
        {
            self.trace.take();
        }
        let result = if let Some((percent, price)) = expression
            .split_once(" off ")
            .or_else(|| expression.split_once(" rabatt på "))
        {
            let percent = eval(percent)?;
            if percent.unit != Unit::Percent {
                return Err(VALUE);
            }
            eval(price)?.combine(percent, b'-')?
        } else if let Some((price, rate)) = expression.split_once(" med ")
            && let Some(percent) = rate
                .strip_suffix(" rabatt")
                .or_else(|| rate.strip_suffix(" mva"))
        {
            let percent = eval(percent)?;
            if percent.unit != Unit::Percent {
                return Err(VALUE);
            }
            eval(price)?.combine(percent, if rate.ends_with("rabatt") { b'-' } else { b'+' })?
        } else if let Some((a, b)) = expression
            .split_once(" av ")
            .or_else(|| expression.split_once(" of "))
        {
            let rate = eval(a)?;
            if rate.unit != Unit::Percent {
                return Err(VALUE);
            }
            rate.combine(eval(b)?, b'*')?
        } else if let Some(time) = duration(expression) {
            time?
        } else if target.is_some() || matches!(words, Cow::Owned(_)) {
            eval(expression)?
        } else {
            return original;
        };
        let value = match target {
            Some(unit) => units::convert_to(result, unit)?,
            None => result,
        };
        if value.raw.unsigned_abs() > 10u128.pow(25) {
            return Err(super::NUMBER);
        }
        Ok(value)
    }

    // Failed text matches are notes unless the line clearly asks for math.
    // Explicit '=' and '!' always report errors, including unknown names.
    fn math_error(&self, s: &str, error: &str) -> bool {
        if s.is_empty() || s.chars().all(|ch| ch.is_whitespace() || "-.*".contains(ch)) {
            return false;
        }
        if self.names.contains_key(&key(s))
            || (self.group.error.is_some() && group_function(s).is_some())
        {
            return true;
        }
        let head = s
            .split(['+', '-', '−', '*', '×', '/', '÷', '^', '%', '('])
            .next()
            .unwrap()
            .trim();
        if s.contains('(')
            && (hint(&key(head)).is_some()
                || s.split_once('(').is_some_and(|(id, args)| {
                    !id.is_empty()
                        && id.chars().all(char::is_alphabetic)
                        && args.trim_start().starts_with(|c: char| c.is_ascii_digit())
                }))
        {
            return true;
        }
        if !s.contains(char::is_alphabetic) {
            return s.chars().all(|ch| {
                ch.is_ascii_digit() || ch.is_whitespace() || ".,+-−*/×÷·()^%²³√;$€£".contains(ch)
            });
        }
        if matches!(error, super::AMOUNT | units::OPERATION)
            || error == MONEY
            || error == units::TEMPERATURE
            || error == units::AMBIGUOUS
            || error == "#DIV/0!"
        {
            return true;
        }
        if s.eq_ignore_ascii_case("ans") {
            return true;
        }
        let arithmetic = s.contains(['+', '-', '−', '*', '×', '/', '÷', '^', '√', '·']);
        if !arithmetic {
            return false;
        }
        // Keep lists, paths, dates inside sentences and ordinary prose with
        // punctuation out of the calculation group.
        let mut unknown = 0;
        let mut reference = false;
        for part in s.split([
            '+', '-', '−', '*', '×', '/', '÷', '^', '%', '(', ')', '√', '·',
        ]) {
            let part = part.trim();
            if part.is_empty() || numeric(part).is_ok() {
                continue;
            }
            let id = key(part);
            if self.names.contains_key(&id) || matches!(id.as_str(), "ans" | "π" | "pi" | "e") {
                reference |= !matches!(id.as_str(), "π" | "pi" | "e");
                continue;
            }
            if !valid_name(&id) || part.contains(char::is_whitespace) {
                return false;
            }
            unknown += 1;
        }
        unknown <= 1 && (s.contains(|c: char| c.is_ascii_digit()) || unknown == 0 || reference)
    }

    pub(super) fn interpret<'a>(
        &self,
        body: &'a str,
        total: bool,
    ) -> Option<(&'a str, &'a str, Result<Number>)> {
        if let Some((name, formula)) = body.split_once('=') {
            let formula = formula.trim();
            let mut result = self.phrase(formula);
            if matches!(result, Err(VALUE | super::REF))
                && let Some(i) = super::unit_start(formula)
                && super::decimal(&formula[..i]).is_ok()
                && formula[i..]
                    .chars()
                    .all(|c| c.is_alphabetic() || matches!(c, '°' | '²' | '³'))
                && let Err(code) = units::suffix(&formula[i..])
            {
                result = Err(code);
            }
            return Some((name.trim(), formula, result));
        }
        if !total && (is_date(body) || (body.len() > 4096 && body.contains(char::is_alphabetic))) {
            return None;
        }
        // A short expense label followed by an actual currency amount.
        // A bare number after prose (e.g. "Chapter 3") is not a price.
        if let Some((name, price)) = body.split_once(char::is_whitespace)
            && name.chars().all(char::is_alphabetic)
            && !matches!(
                name.to_ascii_lowercase().as_str(),
                "plus" | "pluss" | "minus"
            )
            && valid_name(&key(name))
            && !(price.trim().starts_with(['-', '−', '+']) && self.names.contains_key(&key(name)))
            && expense(price)
        {
            return Some((name, price.trim_start(), self.eval(price.trim(), |i| i)));
        }
        let (label, formula) = if question(body).0 != body || self.names.contains_key(&key(body)) {
            ("", body)
        } else {
            assignment(body).unwrap_or(("", body))
        };
        if !total && !label.is_empty() && is_date(formula) {
            return None;
        }
        let result = self.phrase(formula);
        if !total
            && let Err(code) = result
            && !self.math_error(formula, code)
        {
            return None;
        }
        Some((label, formula, result))
    }
}

#[cfg(test)]
mod tests {
    use super::super::formatted;

    #[test]
    fn everyday_questions_and_references_use_the_notebook_engine() {
        for (source, expected) in [
            ("Hva er 25 % av 800 kr?", "200,00 kr"),
            ("Hvor mange prosent er 50 kr av 200 kr?", "25,00%"),
            ("What percentage is 15 of 60?", "25,00%"),
            ("1 time og 45 minutter i min", "105,00 min"),
            ("Hvor mye er 25 prosent av 800 kroner?", "200,00 kr"),
            ("What is 20 percent of 80 USD?", "16,00 USD"),
            (
                "Pris er 800 kr\nMva: 25% av pris\nPris pluss Mva",
                "1 000,00 kr",
            ),
            ("Cost is 1 200 kr\nRate is 10%\nRate of Cost", "120,00 kr"),
            ("800 kr med 25 % mva", "1 000,00 kr"),
            ("800 kr med 25 % MVA", "1 000,00 kr"),
            ("minus 30 kr", "-30,00 kr"),
            ("Del 2: 30\nDel 2 + 3", "33,00"),
            ("Hva blir 20 PROSENT AV 150?", "30,00"),
            ("500 kr med 20% rabatt", "400,00 kr"),
            ("20% rabatt på 500 kr", "400,00 kr"),
            ("20 percent off 500 kr", "400,00 kr"),
            ("Pris = 30 kr\nPris økt med 10%", "33,00 kr"),
            ("100 reduced by 25%", "75,00"),
            ("5 pluss 6 ganger 3", "23,00"),
            ("(5 plus 6) times 3", "33,00"),
            ("100 delt på 4 minus 3", "22,00"),
            ("5 x 4", "20,00"),
            ("3x4", "12,00"),
            ("10 km i miles", "6,21 mi"),
            ("10 km in miles", "6,21 mi"),
            ("2 mil til km", "20,00 km"),
            ("2,5 timer til minutter", "150,00 min"),
            ("1 time 30 minutter i min", "90,00 min"),
            ("1h 30min in hours", "1,50 h"),
            ("2 kg + 250 g", "2,25 kg"),
            ("1 km + 250 m i meter", "1 250,00 m"),
            ("Distanse: 2,5 km\nDistanse ganger 4 i miles", "6,21 mi"),
            ("60 km/t til m/s", "16,67 m/s"),
            ("68 °F in celsius", "20,00 °C"),
            ("1 foot to cm", "30,48 cm"),
            ("3 divided by 7\nans times 7", "3,00"),
            ("Kaffe 45 kr\nLunsj 120 kr\nSum", "165,00 kr"),
            ("Total = 100 kr\nTotal", "100,00 kr"),
            (
                "Pris per time = 250 kr\nPris per time ganger 3",
                "750,00 kr",
            ),
        ] {
            let row = formatted(source, Some(2)).last().unwrap();
            assert_eq!(row.result, expected, "{source} {row:?}");
        }
    }

    #[test]
    fn ordinary_notes_are_preserved_and_leave_the_previous_answer_alone() {
        for note in [
            "2026-12-16",
            "Frist: 2026-12-16",
            "...",
            "---",
            "e-post",
            "Pris - gjelder bare i dag",
            "16.12.2026",
            "01/03/2026",
            "Møte kl. 12:30",
            "Møte 12:30",
            "Henting kl 9:15",
            "Vi møtes 14:45",
            "Hvor mange prosent er 50?",
            "Husk å kjøpe 2 kg epler og 3 liter melk",
            "2026 blir et spennende år",
            "2. etasje",
            "3 varer igjen",
            "2 + 3 personer kommer på fredag",
            "Husk 10 kg epler",
            "20% rabatt i dag",
            "Levering + montering",
            "Budsjett 2025/2026",
            "Plan A/B",
            "2 timer til lunsj",
            "1. First item",
            "Husk: ring Robin i morgen",
            "- 2 liter melk",
            "Prisene er foreløpige",
            "This is a note",
            "The project costs 300 dollars.",
            "Area (m²)",
            "Frakt / levering",
            "3 m² parkett",
            "eggs + milk",
            "Oppfølging (uke 12)",
        ] {
            let source = format!("Pris = 10\n{note}\nans + 1");
            let rows: Vec<_> = formatted(&source, Some(2)).collect();
            assert_eq!(rows[1].kind, "text", "{note}: {:?}", rows[1]);
            assert_eq!(rows[1].label, note);
            assert_eq!(rows[2].result, "11,00");
        }
    }

    #[test]
    fn clear_errors_are_not_silently_treated_as_notes() {
        for source in [
            "1 +",
            "10 / 0",
            "10 / 0\nSum",
            "Pris = 10\nPris + ukjent",
            "5 delt på 0",
            "10 km til kg",
            "5 kg + 2 m",
            "missing + 5",
            "Pris = feil",
            "Pris: 1 / 0",
            "sqrt(-1)",
            "convert(2; km; kg)",
            "10 kr + 20 USD",
            "1 + (2 * 3",
            "10 km +",
            "30 °C + 4 °F",
        ] {
            let row = formatted(source, Some(2)).last().unwrap();
            assert!(!row.problem.is_empty(), "{source} {row:?}");
        }
    }
}
