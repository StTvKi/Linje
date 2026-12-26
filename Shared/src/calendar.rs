//! Gregorian day numbers starting at 1 January, year 1.
pub(crate) const fn year_start(year: i32) -> i32 {
    let years = year - 1;
    years * 365 + years / 4 - years / 100 + years / 400
}

pub(crate) fn days_in_month(year: i32, month: i32) -> i32 {
    match month {
        2 if year % 400 == 0 || year % 4 == 0 && year % 100 != 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

pub(crate) fn date_parts(days: i32) -> (i32, i32, i32) {
    let mut lo = 1;
    let mut hi = 10_000;
    while lo + 1 < hi {
        let year = (lo + hi) / 2;
        if year_start(year) <= days {
            lo = year;
        } else {
            hi = year;
        }
    }
    let mut remaining = days - year_start(lo);
    let mut month = 1;
    while month < 12 && remaining >= days_in_month(lo, month) {
        remaining -= days_in_month(lo, month);
        month += 1;
    }
    (lo, month, remaining + 1)
}
