//! Anthropic's usage payload to neutral limits: `five_hour` is the session,
//! `seven_day_oauth_apps` (else `seven_day`) the week, and `limits[]` entries
//! with a model scope are the per-model windows.

use std::collections::HashSet;

use agentctl_core::usage::{Limit, WindowKind, normalize, number, reset_time};
use serde_json::{Map, Value};

/// A payload member that is a non-empty object.
fn bucket<'payload>(payload: &'payload Value, key: &str) -> Option<&'payload Map<String, Value>> {
    payload
        .get(key)?
        .as_object()
        .filter(|fields| !fields.is_empty())
}

/// The window's text from the kind a `limits[]` entry reports (`weekly_scoped`,
/// `five_hour`, `monthly`); empty when it says nothing known.
fn window_label(kind: &str) -> &'static str {
    let lower = kind.to_lowercase();
    if lower.contains("month") {
        "month"
    } else if lower.contains("week") || lower.contains("day") {
        "week"
    } else if lower.contains("hour") || lower.contains("session") {
        "5 hours"
    } else {
        ""
    }
}

/// Trimmed text of a JSON string; empty for anything else.
fn text(value: Option<&Value>) -> &str {
    value.and_then(Value::as_str).map_or("", str::trim)
}

/// The model a `limits[]` entry is scoped to: its display name, else its id.
fn model_name(entry: &Value) -> &str {
    let model = entry.get("scope").and_then(|scope| scope.get("model"));
    let Some(model) = model.filter(|model| model.is_object()) else {
        return "";
    };
    match text(model.get("display_name")) {
        "" => text(model.get("id")),
        name => name,
    }
}

fn limit_from(
    kind: WindowKind,
    label: String,
    used: Option<f64>,
    resets_at: Option<&Value>,
) -> Option<Limit> {
    Some(Limit {
        kind,
        label,
        used: used?,
        resets_at_ms: resets_at.and_then(reset_time),
        aged: false,
    })
}

/// Limits of a usage payload: session, week, then the model-scoped windows
/// (each model and window once). One payload uses one scale: when any value
/// reaches 1 it is percents for all, otherwise fractions. Unreadable or
/// negative values are left out.
pub fn parse(payload: &Value) -> Vec<Limit> {
    let session = bucket(payload, "five_hour");
    let weekly = bucket(payload, "seven_day_oauth_apps").or_else(|| bucket(payload, "seven_day"));
    let entries: Vec<&Value> = payload
        .get("limits")
        .and_then(Value::as_array)
        .map(|list| list.iter().filter(|entry| entry.is_object()).collect())
        .unwrap_or_default();
    let reported = [session, weekly]
        .into_iter()
        .flatten()
        .filter_map(|fields| fields.get("utilization"))
        .chain(entries.iter().filter_map(|entry| entry.get("percent")));
    let percent_scale = reported.filter_map(number).any(|reported| reported >= 1.0);

    let mut limits = Vec::new();
    for (kind, label, fields) in [
        (WindowKind::Session, "5 hours", session),
        (WindowKind::Weekly, "Week", weekly),
    ] {
        let Some(fields) = fields else { continue };
        let used = fields
            .get("utilization")
            .and_then(|value| normalize(value, percent_scale));
        limits.extend(limit_from(
            kind,
            label.to_string(),
            used,
            fields.get("resets_at"),
        ));
    }

    let mut seen = HashSet::new();
    for entry in entries {
        let name = model_name(entry);
        let window = text(entry.get("kind"));
        let used = entry
            .get("percent")
            .and_then(|value| normalize(value, percent_scale));
        if name.is_empty() || used.is_none() || !seen.insert((name, window)) {
            continue;
        }
        let label = format!("{name} · {}", window_label(window))
            .trim_matches([' ', '·'])
            .to_string();
        limits.extend(limit_from(
            WindowKind::Scoped,
            label,
            used,
            entry.get("resets_at"),
        ));
    }
    limits
}
