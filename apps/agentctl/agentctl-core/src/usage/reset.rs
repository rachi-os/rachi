//! Reading a reset time as a provider reports it.

use serde_json::Value;

use crate::time::Moment;

/// A reset time as a provider reports it: digits are an epoch (seconds, or
/// milliseconds from 10^12), anything else is ISO text. Epoch milliseconds;
/// `None` when missing or unreadable.
pub fn reset_time(value: &Value) -> Option<i64> {
    let text = match value {
        Value::Number(number) => number.to_string(),
        Value::String(text) => text.trim().to_owned(),
        _ => return None,
    };
    let moment = if !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()) {
        Moment::from_epoch(text.parse().ok()?)?
    } else {
        Moment::parse(&text)?
    };
    Some(moment.millis())
}
