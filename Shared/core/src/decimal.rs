//! Checked arithmetic with twelve fractional places. Each parser retains
//! its own grammar, percentage rules and presentation.
type Result<T> = std::result::Result<T, &'static str>;
const NUMBER: &str = "#NUMBER!";
const VALUE: &str = "#VALUE!";
pub const SCALE: i128 = 1_000_000_000_000;
pub const CURRENCIES: [(&str, &str); 15] = [
    ("NOK", "kr"),
    ("SEK", "SEK"),
    ("DKK", "DKK"),
    ("USD", "USD"),
    ("EUR", "EUR"),
    ("GBP", "GBP"),
    ("CHF", "CHF"),
    ("CAD", "CAD"),
    ("AUD", "AUD"),
    ("JPY", "JPY"),
    ("CNY", "CNY"),
    ("kr", "kr"),
    ("$", "USD"),
    ("€", "EUR"),
    ("£", "GBP"),
];
pub fn div(a: i128, b: i128) -> Result<i128> {
    if b == 0 {
        return Err("#DIV/0!");
    }
    let q = a.checked_div(b).ok_or(NUMBER)?;
    if (a % b).unsigned_abs() * 2 >= b.unsigned_abs() {
        q.checked_add(a.signum() * b.signum()).ok_or(NUMBER)
    } else {
        Ok(q)
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Input {
    TableCell,
    Formula,
    Notebook,
}

/// Normalize only fully grouped numbers. A single separator remains decimal
/// outside amounts, where three trailing digits can also mean thousands.
pub fn notebook_literal(s: &str, amount: bool) -> Result<std::borrow::Cow<'_, str>> {
    use std::borrow::Cow;
    let s = s.trim();
    let Some(last) = s.rfind(['.', ',']) else {
        return Ok(Cow::Borrowed(s));
    };
    let whole = &s[..last];
    let fraction = &s[last + 1..];
    let decimal = s.as_bytes()[last] as char;
    let group = if decimal == '.' { ',' } else { '.' };
    if !whole.contains(['.', ',']) {
        if amount
            && fraction.len() == 3
            && (1..=3).contains(&whole.len())
            && !whole.starts_with('0')
            && whole
                .bytes()
                .chain(fraction.bytes())
                .all(|b| b.is_ascii_digit())
        {
            return Err("#AMBIG!");
        }
        return Ok(Cow::Borrowed(s));
    }
    let (integer, sep, tail) = if whole.contains(group) {
        if fraction.is_empty() || !fraction.bytes().all(|c| c.is_ascii_digit()) {
            return Err(VALUE);
        }
        (whole, group, &s[last..])
    } else {
        (s, decimal, "")
    };
    for (i, chunk) in integer.split(sep).enumerate() {
        if !(if i == 0 {
            (1..=3).contains(&chunk.len())
        } else {
            chunk.len() == 3
        }) || !chunk.bytes().all(|c| c.is_ascii_digit())
        {
            return Err(VALUE);
        }
    }
    Ok(Cow::Owned(integer.replace(sep, "") + tail))
}

pub fn parse(s: &str, input: Input) -> Result<i128> {
    let s = s.trim();
    let neg = s.starts_with(['-', '−']);
    let s = s.strip_prefix(['+', '-', '−']).unwrap_or(s);
    let extended;
    let s = if input == Input::Notebook && s.starts_with(['.', ',']) {
        extended = format!("0{s}");
        &extended
    } else {
        s
    };
    let (whole, frac) = s.split_once(['.', ',']).unwrap_or((s, ""));
    if whole.is_empty()
        || (input != Input::Formula && s.len() != whole.len() && frac.is_empty())
        || !frac.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(VALUE);
    }
    if frac.len() > 12 {
        return Err(NUMBER);
    }
    let mut n = 0i128;
    let mut grouped = false;
    for (i, part) in whole.split([' ', '\u{a0}', '\u{202f}']).enumerate() {
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return Err(VALUE);
        }
        if i > 0 {
            grouped = true;
            if part.len() != 3 || whole.split_whitespace().next().unwrap_or("").len() > 3 {
                return Err(NUMBER);
            }
        }
        for b in part.bytes() {
            n = n
                .checked_mul(10)
                .and_then(|v| v.checked_add((b - b'0') as i128))
                .ok_or(NUMBER)?;
        }
    }
    if input == Input::TableCell && !grouped && frac.len() == 3 && n > 0 && whole.len() <= 3 {
        return Err("#AMBIG!");
    }
    let fraction = frac.parse::<i128>().unwrap_or(0) * 10i128.pow(12 - frac.len() as u32);
    let value = n
        .checked_mul(SCALE)
        .and_then(|v| v.checked_add(fraction))
        .ok_or(NUMBER)?;
    Ok(if neg { -value } else { value })
}

pub fn multiply(a: i128, v: i128) -> Result<i128> {
    let whole = (a / SCALE).checked_mul(v).ok_or(NUMBER)?;
    let fraction = div((a % SCALE).checked_mul(v).ok_or(NUMBER)?, SCALE)?;
    whole.checked_add(fraction).ok_or(NUMBER)
}

#[cfg(test)]
mod tests {
    use super::{Input::*, *};
    #[test]
    fn grammar_is_context_specific() {
        assert_eq!(parse("1,250", TableCell), Err("#AMBIG!"));
        assert_eq!(parse("1,250", Notebook), Ok(5 * SCALE / 4));
        assert_eq!(parse(".5", Notebook), Ok(SCALE / 2));
        assert_eq!(parse("2.", Formula), Ok(2 * SCALE));
        assert!(parse("2.", Notebook).is_err());
        assert_eq!(div(-5, 2), Ok(-3));
        assert_eq!(multiply(SCALE * 12, SCALE / 4), Ok(3 * SCALE));
    }
}
