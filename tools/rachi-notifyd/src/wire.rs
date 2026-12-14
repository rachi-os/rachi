//! `Notify` arguments as the store wants them.

use std::collections::HashMap;

use rachi_notify_core::{Action, Expire, Hint, Hints, Incoming, Urgency};
use zbus::OwnedVariant;
use zbus::Variant;

/// Everything `Notify` carries.
pub struct NotifyArgs {
    pub app: String,
    pub replaces_id: u32,
    pub icon: String,
    pub summary: String,
    pub body: String,
    pub actions: Vec<String>,
    pub hints: HashMap<String, OwnedVariant>,
    pub expire_timeout: i32,
}

impl NotifyArgs {
    pub fn into_incoming(self) -> Incoming {
        let urgency = urgency_of(&self.hints);
        let mut hints = hints_of(&self.hints);
        if !self.icon.is_empty() {
            hints.insert("app-icon".to_owned(), Hint::Text(self.icon));
        }
        Incoming {
            replaces_id: (self.replaces_id != 0).then_some(self.replaces_id),
            app: self.app,
            summary: self.summary,
            body: self.body,
            urgency,
            actions: action_pairs(self.actions),
            expire: Expire::from_wire(self.expire_timeout),
            hints,
        }
    }
}

/// `urgency` is a byte, 0 low, 1 normal, 2 critical; absent or anything else is normal.
fn urgency_of(hints: &HashMap<String, OwnedVariant>) -> Urgency {
    match hints.get("urgency").map(|value| &**value) {
        Some(Variant::U8(0)) => Urgency::Low,
        Some(Variant::U8(2)) => Urgency::Critical,
        _ => Urgency::Normal,
    }
}

/// Flat `[key, label, key, label, …]`; a key without a label at the end is dropped.
fn action_pairs(flat: Vec<String>) -> Vec<Action> {
    let (pairs, _orphan) = flat.as_chunks::<2>();
    pairs
        .iter()
        .map(|[key, label]| Action {
            key: key.clone(),
            label: label.clone(),
        })
        .collect()
}

/// Booleans, integers and strings are kept; other kinds (image data, arrays) are not stored.
fn hints_of(wire: &HashMap<String, OwnedVariant>) -> Hints {
    wire.iter()
        .filter(|(name, _)| name.as_str() != "urgency")
        .filter_map(|(name, value)| Some((name.clone(), hint_of(value)?)))
        .collect()
}

fn hint_of(value: &Variant<'_>) -> Option<Hint> {
    Some(match value {
        Variant::Bool(flag) => Hint::Bool(*flag),
        Variant::U8(number) => Hint::Int(i64::from(*number)),
        Variant::I16(number) => Hint::Int(i64::from(*number)),
        Variant::U16(number) => Hint::Int(i64::from(*number)),
        Variant::I32(number) => Hint::Int(i64::from(*number)),
        Variant::U32(number) => Hint::Int(i64::from(*number)),
        Variant::I64(number) => Hint::Int(*number),
        Variant::Str(text) => Hint::Text(text.to_string()),
        _ => return None,
    })
}
