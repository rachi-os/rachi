//! The `Retry-After` header: delta-seconds or an HTTP date, never more than 15 minutes.

pub const MAX_RETRY_AFTER: u64 = 900;

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Seconds to wait: the number as is, or the time until the date, both capped at [`MAX_RETRY_AFTER`].
/// `None` when the value is neither. `now_unix` is the current Unix time in seconds.
pub fn parse_retry_after(value: &str, now_unix: f64) -> Option<u64> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    if value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Some(
            value
                .parse::<u64>()
                .map_or(MAX_RETRY_AFTER, |seconds| seconds.min(MAX_RETRY_AFTER)),
        );
    }
    let moment = parse_http_date(value)?;
    let wait = (moment - now_unix)
        .trunc()
        .clamp(0.0, MAX_RETRY_AFTER as f64);
    Some(wait as u64)
}

/// `Thu, 01 Jan 2026 12:00:42 GMT` (the form HTTP servers send) as Unix seconds.
fn parse_http_date(value: &str) -> Option<f64> {
    let rest = value.split_once(',').map_or(value, |(_, tail)| tail);
    let mut parts = rest.split_whitespace();
    let day: i64 = parts.next()?.parse().ok()?;
    let month_name = parts.next()?;
    let month = MONTHS
        .iter()
        .position(|name| name.eq_ignore_ascii_case(month_name))?;
    let year: i64 = parts.next()?.parse().ok()?;
    let mut clock = parts.next()?.split(':');
    let hours: i64 = clock.next()?.parse().ok()?;
    let minutes: i64 = clock.next()?.parse().ok()?;
    let seconds: i64 = clock.next()?.parse().ok()?;
    if !(1..=31).contains(&day) || hours > 23 || minutes > 59 || seconds > 60 {
        return None;
    }
    let days = days_from_civil(year, i64::try_from(month).ok()? + 1, day);
    Some((days * 86_400 + hours * 3600 + minutes * 60 + seconds) as f64)
}

/// Days since 1970-01-01 of a proleptic Gregorian date.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let shifted_month = (month + 9) % 12;
    let day_of_year = (153 * shifted_month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEW_YEAR_NOON: f64 = 1_767_268_800.0;

    #[test]
    fn retry_after_date_and_seconds() {
        assert_eq!(
            parse_retry_after("Thu, 01 Jan 2026 12:00:42 GMT", NEW_YEAR_NOON),
            Some(42)
        );
        assert_eq!(parse_retry_after("120", NEW_YEAR_NOON), Some(120));
        assert_eq!(parse_retry_after(" 17 ", NEW_YEAR_NOON), Some(17));
        assert_eq!(parse_retry_after("soon", NEW_YEAR_NOON), None);
        assert_eq!(parse_retry_after("", NEW_YEAR_NOON), None);
    }

    #[test]
    fn retry_after_is_capped_and_never_negative() {
        assert_eq!(parse_retry_after("86400", NEW_YEAR_NOON), Some(900));
        assert_eq!(
            parse_retry_after("99999999999999999999999", NEW_YEAR_NOON),
            Some(900)
        );
        assert_eq!(
            parse_retry_after("Fri, 02 Jan 2026 12:00:00 GMT", NEW_YEAR_NOON),
            Some(900)
        );
        assert_eq!(
            parse_retry_after("Thu, 01 Jan 2026 11:00:00 GMT", NEW_YEAR_NOON),
            Some(0)
        );
    }

    #[test]
    fn civil_dates_match_unix_time() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
        assert_eq!(
            days_from_civil(2026, 1, 1) * 86_400 + 43_200,
            NEW_YEAR_NOON as i64
        );
    }
}
