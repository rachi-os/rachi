//! Times of limit snapshots: ISO 8601 text and epoch numbers to milliseconds
//! and back, without a date library.

use serde_json::Value;

const MS_PER_SECOND: i64 = 1000;
const MS_PER_DAY: i64 = 86_400_000;
/// An epoch number at or above this is milliseconds, below it seconds.
const MILLISECONDS_THRESHOLD: i64 = 1_000_000_000_000;

/// Days since 1970-01-01 of a proleptic Gregorian date.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let shifted_month = (month + 9) % 12;
    let day_of_year = (153 * shifted_month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The date of a day count since 1970-01-01, as `(year, month, day)`.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// Reads `count` ASCII digits at the start of `text`; returns the number and
/// the rest.
fn digits(text: &str, count: usize) -> Option<(i64, &str)> {
    let head = text.get(..count)?;
    if !head.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some((head.parse().ok()?, &text[count..]))
}

fn skip(text: &str, symbol: char) -> Option<&str> {
    text.strip_prefix(symbol)
}

/// The UTC offset in milliseconds of `Z`, `+HH:MM`, `+HHMM` or `+HH`; `None`
/// for anything else. An empty tail is UTC (a time without a zone is UTC).
fn offset_ms(tail: &str) -> Option<i64> {
    if tail.is_empty() || tail == "Z" {
        return Some(0);
    }
    let sign = match tail.chars().next()? {
        '+' => 1,
        '-' => -1,
        _ => return None,
    };
    let (hours, rest) = digits(&tail[1..], 2)?;
    let rest = skip(rest, ':').unwrap_or(rest);
    let minutes = if rest.is_empty() {
        0
    } else {
        digits(rest, 2)?.0
    };
    Some(sign * (hours * 60 + minutes) * 60 * MS_PER_SECOND)
}

/// Milliseconds of a fraction of a second written after the dot (`.5`,
/// `.123456`).
fn fraction_ms(text: &str) -> Option<(i64, &str)> {
    let Some(rest) = skip(text, '.') else {
        return Some((0, text));
    };
    let length = rest.bytes().take_while(u8::is_ascii_digit).count();
    if length == 0 {
        return None;
    }
    let mut milliseconds = 0;
    for position in 0..3 {
        let digit = rest
            .as_bytes()
            .get(position)
            .map_or(0, |byte| i64::from(byte - b'0'));
        milliseconds = milliseconds * 10 + digit;
    }
    Some((milliseconds, &rest[length..]))
}

/// ISO 8601 text (`2026-10-23T14:00:00Z`, with an offset, with fractions, a
/// date alone, or a space instead of `T`) to epoch milliseconds. `None` for
/// empty or unreadable text.
pub fn parse_time(text: &str) -> Option<i64> {
    let text = text.trim();
    let (year, rest) = digits(text, 4)?;
    let (month, rest) = digits(skip(rest, '-')?, 2)?;
    let (day, rest) = digits(skip(rest, '-')?, 2)?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let mut time_of_day = 0;
    let mut tail = rest;
    if let Some(after) = rest.strip_prefix(['T', ' ']) {
        let (hours, after) = digits(after, 2)?;
        let (minutes, after) = digits(skip(after, ':')?, 2)?;
        let (seconds, after) = match skip(after, ':') {
            Some(with_seconds) => digits(with_seconds, 2)?,
            None => (0, after),
        };
        let (milliseconds, after) = fraction_ms(after)?;
        if hours > 23 || minutes > 59 || seconds > 59 {
            return None;
        }
        time_of_day = ((hours * 60 + minutes) * 60 + seconds) * MS_PER_SECOND + milliseconds;
        tail = after;
    }
    let offset = offset_ms(tail)?;
    Some(days_from_civil(year, month, day) * MS_PER_DAY + time_of_day - offset)
}

/// Epoch milliseconds as ISO 8601 in UTC: `2026-10-23T14:00:00+00:00`
/// (with `.mmm` when the milliseconds are not zero).
pub fn format_time(milliseconds: i64) -> String {
    let (year, month, day) = civil_from_days(milliseconds.div_euclid(MS_PER_DAY));
    let in_day = milliseconds.rem_euclid(MS_PER_DAY);
    let seconds = in_day / MS_PER_SECOND;
    let fraction = match in_day % MS_PER_SECOND {
        0 => String::new(),
        part => format!(".{part:03}"),
    };
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}{fraction}+00:00",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60,
    )
}

/// A reset time as a provider reports it: digits are an epoch (seconds, or
/// milliseconds from 10^12), anything else is ISO text. `None` when missing
/// or unreadable.
pub fn reset_time(value: &Value) -> Option<i64> {
    let text = match value {
        Value::Number(number) => number.to_string(),
        Value::String(text) => text.trim().to_owned(),
        _ => return None,
    };
    if !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()) {
        let stamp: i64 = text.parse().ok()?;
        return Some(if stamp >= MILLISECONDS_THRESHOLD {
            stamp
        } else {
            stamp.checked_mul(MS_PER_SECOND)?
        });
    }
    parse_time(&text)
}
