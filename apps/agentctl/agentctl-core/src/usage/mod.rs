//! The provider-neutral model of usage limits, and the arithmetic every
//! provider's limits share. Parsing a provider's own payload (Anthropic's
//! `five_hour`, `seven_day`, ...) belongs to its adapter; here is only what
//! the policy and the status output need.
//!
//! Times are milliseconds since the Unix epoch (`i64`, see `crate::time::Moment`), shares are `0.0..=1.0`.

mod json;
mod reset;

use serde_json::Value;

pub use json::limits_from_json;
pub use reset::reset_time;

/// What a window limits. Providers map their own windows onto these kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowKind {
    /// The short rolling window (Anthropic: five hours).
    Session,
    /// The weekly window; it decides which account is "least used".
    Weekly,
    /// A limit of one model or feature, next to the two above.
    Scoped,
}

/// One limit window of one account at the time it was read.
#[derive(Clone, Debug, PartialEq)]
pub struct Limit {
    pub kind: WindowKind,
    /// Human text for status output, e.g. `5 hours`.
    pub label: String,
    /// The used share, `0.0..=1.0`.
    pub used: f64,
    /// When the window empties again; `None` when unknown.
    pub resets_at_ms: Option<i64>,
    /// Set by `age`: the reset time passed, so `used` is no longer measured.
    pub aged: bool,
}

/// A window whose reset time has passed is empty again; its next reset is
/// unknown. Snapshots are old by the time they are compared, so every reader
/// ages them first.
pub fn age(limits: &[Limit], now_ms: i64) -> Vec<Limit> {
    limits
        .iter()
        .map(|limit| match limit.resets_at_ms {
            Some(resets) if resets <= now_ms => Limit {
                used: 0.0,
                resets_at_ms: None,
                aged: true,
                ..limit.clone()
            },
            _ => limit.clone(),
        })
        .collect()
}

/// The first window of `kind`.
pub fn window(limits: &[Limit], kind: WindowKind) -> Option<&Limit> {
    limits.iter().find(|limit| limit.kind == kind)
}

/// The fullest window: the one an account would hit first.
pub fn peak(limits: &[Limit]) -> f64 {
    limits.iter().map(|limit| limit.used).fold(0.0, f64::max)
}

/// A number from a JSON value that may be a number or text such as `"37%"`.
/// `None` when it is neither.
pub fn number(value: &Value) -> Option<f64> {
    let parsed = match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().replace('%', "").parse::<f64>().ok(),
        _ => None,
    };
    parsed.filter(|number| number.is_finite())
}

/// A reported value as a share `0.0..=1.0`. One payload uses one scale:
/// `percent_scale` says it is percents (any value of the payload reached 1 or
/// more); a value above 1 is read as percents in any case. `None` for a
/// missing, negative or unreadable value.
pub fn normalize(value: &Value, percent_scale: bool) -> Option<f64> {
    let reported = number(value).filter(|reported| *reported >= 0.0)?;
    let share = if percent_scale || reported > 1.0 {
        reported / 100.0
    } else {
        reported
    };
    Some(share.min(1.0))
}

#[cfg(test)]
mod tests;
