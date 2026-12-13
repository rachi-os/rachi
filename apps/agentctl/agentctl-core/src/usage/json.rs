//! Limits as plain JSON, for the account meta that keeps the last reading.

use serde_json::{Value, json};

use super::{Limit, WindowKind};

impl WindowKind {
    /// The word the meta and the status carry.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Session => "session",
            Self::Weekly => "weekly",
            Self::Scoped => "scoped",
        }
    }

    fn from_word(word: &str) -> Option<Self> {
        match word {
            "session" => Some(Self::Session),
            "weekly" => Some(Self::Weekly),
            "scoped" => Some(Self::Scoped),
            _ => None,
        }
    }
}

impl Limit {
    /// `{kind, label, used, resetsAtMs, aged}`; the reset time is `null` when unknown.
    pub fn to_json(&self) -> Value {
        json!({
            "kind": self.kind.as_str(),
            "label": self.label,
            "used": self.used,
            "resetsAtMs": self.resets_at_ms,
            "aged": self.aged,
        })
    }

    /// The inverse of `to_json`; `None` for anything that is not a limit.
    pub fn from_json(value: &Value) -> Option<Limit> {
        Some(Limit {
            kind: WindowKind::from_word(value.get("kind")?.as_str()?)?,
            label: value.get("label")?.as_str()?.to_owned(),
            used: value.get("used")?.as_f64()?,
            resets_at_ms: value.get("resetsAtMs").and_then(Value::as_i64),
            aged: value.get("aged").and_then(Value::as_bool).unwrap_or(false),
        })
    }
}

/// Every readable limit of a stored JSON list; a missing list is empty.
pub fn limits_from_json(value: Option<&Value>) -> Vec<Limit> {
    value
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Limit::from_json).collect())
        .unwrap_or_default()
}
