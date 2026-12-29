//! Fixed conversions. Use exact ratios until rounding to the notebook scale.
//! SI definitions and customary factors follow NIST SP 811, Appendix B.
use super::{MONEY, NUMBER, Number, Result, SCALE, Unit, div};
use crate::locale::pick as tr;
use ark_core::decimal::CURRENCIES;

pub const UNKNOWN: &str = "#UNIT!";
pub const AMBIGUOUS: &str = "#GALLON!";
pub const TEMPERATURE: &str = "#TEMPERATURE!";
pub const UNITS: &[&str] = &[
    "mm", "cm", "m", "km", "in", "ft", "yd", "mi", "m²", "ft²", "ha", "m³", "ft³", "mL", "L",
    "galUS", "galUK", "mg", "g", "kg", "t", "oz", "lb", "s", "min", "h", "d", "km/h", "m/s",
    "mi/h", "kg/m³", "g/L", "°C", "°F", "K", "Pa", "kPa", "bar", "atm", "J", "kJ", "MJ", "Wh",
    "kWh", "W", "kW", "MW", "kWp", "kWh/kWp", "kr/m²",
];
pub const CODES: &[&str] = &[
    "NOK", "SEK", "DKK", "EUR", "USD", "GBP", "CHF", "CAD", "AUD", "JPY", "CNY",
];
pub fn currency_name(code: &str) -> &str {
    match code {
        "NOK" => tr("Norwegian krone", "Norsk krone"),
        "SEK" => tr("Swedish krona", "Svensk krone"),
        "DKK" => tr("Danish krone", "Dansk krone"),
        "EUR" => "Euro",
        "USD" => "US dollar",
        "GBP" => tr("British pound", "Britisk pund"),
        "CHF" => tr("Swiss franc", "Sveitsisk franc"),
        "CAD" => tr("Canadian dollar", "Kanadisk dollar"),
        "AUD" => tr("Australian dollar", "Australsk dollar"),
        "JPY" => tr("Japanese yen", "Japansk yen"),
        "CNY" => tr("Chinese yuan", "Kinesisk yuan"),
        _ => code,
    }
}

// Preserve the spelling and scale of a converted quantity across named references.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Symbol([u8; 48]);
impl Symbol {
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.0).unwrap().trim_end_matches('\0')
    }
    fn new(s: &str) -> Result<Self> {
        let mut buf = [0; 48];
        buf.get_mut(..s.len())
            .ok_or(UNKNOWN)?
            .copy_from_slice(s.as_bytes());
        Ok(Self(buf))
    }
}
#[derive(Clone, Copy)]
struct Ratio(i128, i128);
impl Ratio {
    fn times(self, other: Self) -> Result<Self> {
        fn gcd(mut a: i128, mut b: i128) -> i128 {
            while b != 0 {
                (a, b) = (b, a % b)
            }
            a
        }
        let a = gcd(self.0, other.1);
        let b = gcd(self.1, other.0);
        Ok(Self(
            (self.0 / a).checked_mul(other.0 / b).ok_or(NUMBER)?,
            (self.1 / b).checked_mul(other.1 / a).ok_or(NUMBER)?,
        ))
    }
    fn inverse(self) -> Self {
        Self(self.1, self.0)
    }
    fn apply(self, n: i128) -> Result<i128> {
        let whole = (n / self.1).checked_mul(self.0).ok_or(NUMBER)?;
        let rem = (n % self.1).checked_mul(self.0).ok_or(NUMBER)?;
        whole.checked_add(div(rem, self.1)?).ok_or(NUMBER)
    }
}

struct Measure {
    // Exponents of metre, kilogram and second, plus a protected currency identity.
    dimensions: [i8; 3],
    currency: Option<&'static str>,
    ratio: Ratio,
    unit: Unit,
}
fn parse(s: &str) -> Result<Measure> {
    let s = s
        .trim()
        .replace("^2", "²")
        .replace("^3", "³")
        .replace('·', "*");
    let mut unit = match s.as_str() {
        "m" => Unit::Metre(1),
        "m²" => Unit::Metre(2),
        "m³" => Unit::Metre(3),
        _ => Unit::Measure(Symbol::new(&s)?),
    };
    let mut dimensions = [0; 3];
    let mut currency = None;
    let mut ratio = Ratio(1, 1);
    let mut sign = 1;
    for term in s.split_inclusive(['*', '/']) {
        let token = term.trim_end_matches(['*', '/']).trim();
        let (name, power) = if let Some(x) = token.strip_suffix('²') {
            (x, 2)
        } else if let Some(x) = token.strip_suffix('³') {
            (x, 3)
        } else {
            (token, 1)
        };
        let (dims, mut factor) = match name {
            "mm" => ([1, 0, 0], Ratio(1, 1000)),
            "cm" => ([1, 0, 0], Ratio(1, 100)),
            "m" => ([1, 0, 0], Ratio(1, 1)),
            "km" => ([1, 0, 0], Ratio(1000, 1)),
            "mil" => ([1, 0, 0], Ratio(10000, 1)),
            "in" => ([1, 0, 0], Ratio(254, 10000)),
            "ft" => ([1, 0, 0], Ratio(3048, 10000)),
            "yd" => ([1, 0, 0], Ratio(9144, 10000)),
            "mi" => ([1, 0, 0], Ratio(1609344, 1000)),
            "ha" => ([2, 0, 0], Ratio(10000, 1)),
            "L" | "l" => ([3, 0, 0], Ratio(1, 1000)),
            "mL" => ([3, 0, 0], Ratio(1, 1000000)),
            "galUS" | "US gal" => ([3, 0, 0], Ratio(3785411784, 1000000000000)),
            "galUK" | "UK gal" | "imp gal" => ([3, 0, 0], Ratio(454609, 100000000)),
            "gal" | "gallon" => return Err(AMBIGUOUS),
            "mg" => ([0, 1, 0], Ratio(1, 1000000)),
            "g" => ([0, 1, 0], Ratio(1, 1000)),
            "kg" => ([0, 1, 0], Ratio(1, 1)),
            "t" => ([0, 1, 0], Ratio(1000, 1)),
            "lb" => ([0, 1, 0], Ratio(45359237, 100000000)),
            "oz" => ([0, 1, 0], Ratio(45359237, 1600000000)),
            "s" => ([0, 0, 1], Ratio(1, 1)),
            "min" => ([0, 0, 1], Ratio(60, 1)),
            "h" => ([0, 0, 1], Ratio(3600, 1)),
            "d" => ([0, 0, 1], Ratio(86400, 1)),
            "Pa" => ([-1, 1, -2], Ratio(1, 1)),
            "kPa" => ([-1, 1, -2], Ratio(1000, 1)),
            "bar" => ([-1, 1, -2], Ratio(100000, 1)),
            "atm" => ([-1, 1, -2], Ratio(101325, 1)),
            "J" => ([2, 1, -2], Ratio(1, 1)),
            "kJ" => ([2, 1, -2], Ratio(1000, 1)),
            "MJ" => ([2, 1, -2], Ratio(1000000, 1)),
            "Wh" => ([2, 1, -2], Ratio(3600, 1)),
            "kWh" => ([2, 1, -2], Ratio(3600000, 1)),
            "W" => ([2, 1, -3], Ratio(1, 1)),
            "kW" | "kWp" => ([2, 1, -3], Ratio(1000, 1)),
            "MW" => ([2, 1, -3], Ratio(1000000, 1)),
            _ => {
                let (_, code) = CURRENCIES
                    .into_iter()
                    .find(|(marker, _)| *marker == name)
                    .ok_or(UNKNOWN)?;
                if sign < 0 || power != 1 || currency.is_some() {
                    return Err(MONEY);
                }
                currency = Some(code);
                if token == s {
                    unit = Unit::Money(code)
                }
                ([0, 0, 0], Ratio(1, 1))
            }
        };
        for (d, e) in dimensions.iter_mut().zip(dims) {
            *d += sign * power * e;
        }
        if sign < 0 {
            factor = factor.inverse()
        }
        for _ in 0..power {
            ratio = ratio.times(factor)?
        }
        sign = if term.ends_with('/') { -1 } else { 1 };
    }
    if s.is_empty() || s.ends_with(['*', '/']) {
        return Err(UNKNOWN);
    }
    Ok(Measure {
        dimensions,
        currency,
        ratio,
        unit,
    })
}
pub const OPERATION: &str = "#TEMP_OP!";
fn temperature(s: &str) -> Option<(i128, Ratio)> {
    match s {
        "°C" => Some((27315 * (SCALE / 100), Ratio(1, 1))),
        "°F" => Some((45967 * (SCALE / 100), Ratio(5, 9))),
        "K" => Some((0, Ratio(1, 1))),
        _ => None,
    }
}
// Keep symbols case-sensitive. Spellings always resolve to the same units
// used by the picker, conversion dialog and subsequent calculations.
fn canonical(s: &str) -> &str {
    let s = s.trim();
    match s {
        "millimeter" | "millimeters" | "millimetres" => "mm",
        "centimeter" | "centimeters" | "centimetres" => "cm",
        "meter" | "meters" | "metre" | "metres" => "m",
        "kilometer" | "kilometers" | "kilometre" | "kilometres" => "km",
        "mile" | "miles" => "mi",
        "foot" | "feet" | "fot" => "ft",
        "inch" | "inches" | "tomme" | "tommer" => "in",
        "yard" | "yards" => "yd",
        "gram" | "grams" => "g",
        "kilogram" | "kilograms" | "kilo" => "kg",
        "pound" | "pounds" | "lbs" => "lb",
        "liter" | "liters" | "litre" | "litres" => "L",
        "milliliter" | "milliliters" | "ml" => "mL",
        "second" | "seconds" | "sekund" | "sekunder" | "sek" => "s",
        "minute" | "minutes" | "minutt" | "minutter" | "mins" => "min",
        "hour" | "hours" | "hr" | "hrs" | "time" | "timer" => "h",
        "day" | "days" | "dag" | "dager" | "døgn" => "d",
        "km/t" | "kph" => "km/h",
        "mph" => "mi/h",
        "celsius" | "Celsius" => "°C",
        "fahrenheit" | "Fahrenheit" => "°F",
        "kelvin" => "K",
        "krone" | "kroner" => "kr",
        _ => s,
    }
}

impl Unit {
    pub(super) fn absolute(self) -> bool {
        self.symbol().and_then(temperature).is_some()
    }
    pub(super) fn symbol(&self) -> Option<&str> {
        match self {
            Unit::Measure(sym) => Some(sym.as_str()),
            Unit::Metre(d) => Some(["", "m", "m²", "m³"][*d as usize]),
            Unit::Money("kr") => Some("NOK"),
            Unit::Money(c) => Some(c),
            Unit::Plain | Unit::Percent => None,
        }
    }
}

pub(super) fn validate(n: Number) -> Result<()> {
    if let Some((offset, _)) = n.unit.symbol().and_then(temperature)
        && n.raw < -offset
    {
        return Err(TEMPERATURE);
    }
    Ok(())
}

fn temp_unit(unit: &Unit) -> Option<(&str, bool)> {
    let s = unit.symbol()?;
    let base = s.trim_start_matches('Δ');
    temperature(base)?;
    Some((base, s != base))
}

pub(super) fn temperature_operation(a: Number, b: Number, op: u8) -> Option<Result<Number>> {
    let left = temp_unit(&a.unit);
    let right = temp_unit(&b.unit);
    if left.is_none() && right.is_none() {
        return None;
    }
    if !matches!(op, b'+' | b'-') {
        return (a.unit.absolute() || b.unit.absolute()).then_some(Err(OPERATION));
    }
    let (Some((x, dx)), Some((y, dy))) = (left, right) else {
        return Some(Err(MONEY));
    };
    if dx && !dy && op == b'+' {
        return Some(b.combine(a, op));
    }
    if !dy && (dx || op == b'+') {
        return Some(Err(OPERATION));
    }
    Some((|| {
        let rhs = convert(b, y, x)?;
        let raw = if op == b'+' {
            a.raw + rhs.raw
        } else {
            a.raw - rhs.raw
        };
        let unit = if dx || !dy {
            suffix(&format!("Δ{x}"))?
        } else {
            a.unit
        };
        let out = Number { raw, unit };
        validate(out)?;
        if raw.unsigned_abs() > 10u128.pow(25) {
            return Err(NUMBER);
        }
        Ok(out)
    })())
}

pub(super) fn convert_to(value: Number, to: &str) -> Result<Number> {
    let from = value.unit.symbol().ok_or(UNKNOWN)?;
    convert(value, from, to)
}

pub(super) fn for_addition(value: Number, unit: Unit) -> Result<Number> {
    let to = unit.symbol().ok_or(MONEY)?;
    // Absolute temperatures cannot be added by converting their zero points.
    if temperature(to).is_some()
        || value
            .unit
            .symbol()
            .is_some_and(|s| temperature(s).is_some())
    {
        return Err(MONEY);
    }
    convert_to(value, to)
}

// Preserve currency and the numerator's displayed scale. Cancellation is
// deliberately explicit: a percentage or an unrelated dimension never cancels.
pub(super) fn product(rate: Unit, quantity: Unit) -> Option<Unit> {
    let (top, bottom) = rate.symbol()?.split_once('/')?;
    (quantity.symbol()? == bottom)
        .then(|| suffix(top).ok())
        .flatten()
}
pub(super) fn quotient(a: Unit, b: Unit) -> Option<Unit> {
    let (a, b) = (a.symbol()?, b.symbol()?);
    if a.contains('/')
        || b.contains('/')
        || !(matches!(a, "kWh" | "Wh") && matches!(b, "kWp" | "kW" | "W")
            || matches!(suffix(a), Ok(Unit::Money(_))))
    {
        return None;
    }
    suffix(&format!("{a}/{b}")).ok()
}
pub(super) fn suffix(s: &str) -> Result<Unit> {
    let s = canonical(s);
    if temperature(s.strip_prefix('Δ').unwrap_or(s)).is_some() {
        Ok(Unit::Measure(Symbol::new(s)?))
    } else {
        Ok(parse(s)?.unit)
    }
}
/// The chooser uses the same conversion rules as a plain numeric operand.
/// Currency codes and incompatible dimensions must not imply exchange rates.
pub fn compatible(from: &str, to: &str) -> bool {
    convert(Number::plain(1), from, to).is_ok()
}

#[test]
fn chooser_respects_dimensions_and_temperatures() {
    assert!(compatible("km", "mi"));
    assert!(compatible("°C", "°F"));
    assert!(!compatible("km", "s"));
    assert!(!compatible("NOK", "USD"));
}

pub(super) fn convert(value: Number, from: &str, to: &str) -> Result<Number> {
    let from = canonical(from);
    let to = canonical(to);
    let check = |unit| {
        if value.unit == Unit::Plain || value.unit == unit {
            Ok(())
        } else {
            Err(MONEY)
        }
    };
    // Named differences retain their meaning even with ordinary unit names in convert().
    if let Some((offset, scale)) = temperature(from.strip_prefix('Δ').unwrap_or(from)) {
        let (target, factor) = temperature(to.strip_prefix('Δ').unwrap_or(to)).ok_or(MONEY)?;
        let delta = from.starts_with('Δ') || temp_unit(&value.unit).is_some_and(|(_, d)| d);
        if delta {
            let base = from.strip_prefix('Δ').unwrap_or(from);
            check(suffix(&format!("Δ{base}"))?)?;
            return Ok(Number {
                raw: scale.times(factor.inverse())?.apply(value.raw)?,
                unit: suffix(&format!("Δ{}", to.strip_prefix('Δ').unwrap_or(to)))?,
            });
        }
        if to.starts_with('Δ') {
            return Err(OPERATION);
        }
        check(suffix(from)?)?;
        let absolute = value.raw + offset;
        if absolute < 0 {
            return Err(TEMPERATURE);
        }
        return Ok(Number {
            raw: scale.times(factor.inverse())?.apply(absolute)? - target,
            unit: suffix(to)?,
        });
    }
    let a = parse(from)?;
    let b = parse(to)?;
    check(a.unit)?;
    if a.dimensions != b.dimensions || a.currency != b.currency {
        return Err(MONEY);
    }
    Ok(Number {
        raw: a.ratio.times(b.ratio.inverse())?.apply(value.raw)?,
        unit: b.unit,
    })
}
