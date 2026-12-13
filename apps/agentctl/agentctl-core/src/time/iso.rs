//! Reading ISO 8601 text to epoch milliseconds.

use super::MS_PER_DAY;
use super::MS_PER_SECOND;
use super::calendar::{days_from_civil, days_in_month};

/// Reads `count` ASCII digits at the start of `text`; returns the number and
/// the rest.
fn digits(text: &str, count: usize) -> Option<(i64, &str)> {
    let head = text.get(..count)?;
    if !head.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some((head.parse().ok()?, &text[count..]))
}

/// The UTC offset in milliseconds of `Z`, `+HH:MM`, `+HHMM` or `+HH`; `None`
/// for anything else. An empty tail is UTC (a time without a zone is UTC).
fn offset_ms(tail: &str) -> Option<i64> {
    if tail.is_empty() || tail.eq_ignore_ascii_case("z") {
        return Some(0);
    }
    let sign = match tail.chars().next()? {
        '+' => 1,
        '-' => -1,
        _ => return None,
    };
    let (hours, rest) = digits(&tail[1..], 2)?;
    let rest = rest.strip_prefix(':').unwrap_or(rest);
    let minutes = if rest.is_empty() {
        0
    } else {
        digits(rest, 2)?.0
    };
    Some(sign * (hours * 60 + minutes) * 60 * MS_PER_SECOND)
}

/// Milliseconds of a fraction of a second written after the dot (`.5`,
/// `.123456`; digits past the third are cut).
fn fraction_ms(text: &str) -> Option<(i64, &str)> {
    let Some(rest) = text.strip_prefix('.') else {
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

/// Milliseconds of the clock part (`14:00`, `14:00:05.25`) and the rest.
fn clock_ms(text: &str) -> Option<(i64, &str)> {
    let (hours, after) = digits(text, 2)?;
    let (minutes, after) = digits(after.strip_prefix(':')?, 2)?;
    let (seconds, after) = match after.strip_prefix(':') {
        Some(with_seconds) => digits(with_seconds, 2)?,
        None => (0, after),
    };
    let (milliseconds, after) = fraction_ms(after)?;
    if hours > 23 || minutes > 59 || seconds > 59 {
        return None;
    }
    let time = ((hours * 60 + minutes) * 60 + seconds) * MS_PER_SECOND + milliseconds;
    Some((time, after))
}

/// ISO 8601 text (`2026-10-23T14:00:00Z`, with an offset, with fractions, a
/// date alone, or a space instead of `T`) to epoch milliseconds. `None` for
/// empty, unreadable or impossible (`2026-02-30`) text.
pub(super) fn parse_millis(text: &str) -> Option<i64> {
    let text = text.trim();
    let (year, rest) = digits(text, 4)?;
    let (month, rest) = digits(rest.strip_prefix('-')?, 2)?;
    let (day, rest) = digits(rest.strip_prefix('-')?, 2)?;
    if !(1..=12).contains(&month) || !(1..=days_in_month(year, month)).contains(&day) {
        return None;
    }
    let (time_of_day, tail) = match rest.strip_prefix(['T', ' ']) {
        Some(after) => clock_ms(after)?,
        None => (0, rest),
    };
    let offset = offset_ms(tail)?;
    Some(days_from_civil(year, month, day) * MS_PER_DAY + time_of_day - offset)
}
