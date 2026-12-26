// FILETIME counts 100 ns intervals from 1601. FileTimeToSystemTime
// accepts only values below 2^63.
pub(super) fn file_ticks(unix_seconds: u64) -> Option<u64> {
    unix_seconds
        .checked_add(11_644_473_600)?
        .checked_mul(10_000_000)
        .filter(|ticks| *ticks <= i64::MAX as u64)
}

pub(super) fn date(year: u16, month: u16, day: u16) -> String {
    format!("{year:04}-{month:02}-{day:02}")
}

pub(super) fn timestamp(
    year: u16,
    month: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
) -> String {
    format!(
        "{} {hour:02}:{minute:02}:{second:02}",
        date(year, month, day)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_time_range_and_epoch() {
        assert_eq!(file_ticks(0), Some(116_444_736_000_000_000));
        assert_eq!(file_ticks(1), Some(116_444_736_010_000_000));
        assert!(file_ticks(910_692_730_085).is_some());
        assert_eq!(file_ticks(910_692_730_086), None);
        assert_eq!(file_ticks(u64::MAX), None);
    }

    #[test]
    fn local_fields_keep_iso_format() {
        assert_eq!(date(2026, 1, 3), "2026-01-03");
        assert_eq!(timestamp(2024, 2, 29, 7, 3, 0), "2024-02-29 07:03:00");
    }
}
