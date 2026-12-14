//! Time helpers shared by the providers and the views.

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::Timestamp;

/// Unix time of the first moment of `d` in the local zone. Where a DST change skips midnight,
/// the first hour that exists is used instead of dropping the event.
pub fn local_day_start(d: Date) -> Option<i64> {
    d.to_zoned_datetime(TimeZone::system()).ok().map(|z| z.timestamp().as_second())
}

/// Whether `[start, end)` touches `[from, to)`. A zero-length event counts as one second, so it
/// still belongs to the span it starts in.
pub fn overlaps(start: i64, end: i64, from: i64, to: i64) -> bool {
    start < to && end.max(start + 1) > from
}

/// "2026-06-11T09:30:00Z"
pub fn rfc3339(ts: i64) -> String {
    Timestamp::from_second(ts).unwrap_or(Timestamp::UNIX_EPOCH).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc3339_has_whole_seconds_and_a_z() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(1_781_170_200), "2026-06-11T09:30:00Z");
    }

    #[test]
    fn a_local_day_starts_before_the_next_one() {
        let a = local_day_start(jiff::civil::date(2026, 12, 11)).unwrap();
        let b = local_day_start(jiff::civil::date(2026, 12, 12)).unwrap();
        assert!((23 * 3600..=25 * 3600).contains(&(b - a)));
    }
}
