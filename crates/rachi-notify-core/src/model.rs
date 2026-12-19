//! The notification as the store keeps it. Hints are a small typed map, not bus types.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The id of a notification; never 0 (the specification reserves 0 for «none»).
pub type NotificationId = u32;

/// Milliseconds since the Unix epoch, given by the caller.
pub type Timestamp = u64;

/// How long a toast of low or normal urgency stays when the sender says «server decides» (-1).
pub const DEFAULT_TIMEOUT_MS: u64 = 5_000;

/// The hint a sender puts its progress in (0 to 100).
pub const VALUE_HINT: &str = "value";

/// The progress at which the work is done.
pub const PROGRESS_DONE: u8 = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Urgency {
    Low,
    Normal,
    Critical,
}

/// `expire_timeout` of the specification: -1 server decides, 0 never, n milliseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Expire {
    Default,
    Never,
    After(u32),
}

impl Expire {
    /// From the signed wire value: negative is «default», 0 is «never».
    pub fn from_wire(timeout: i32) -> Self {
        match timeout {
            ..=-1 => Self::Default,
            0 => Self::Never,
            other => Self::After(other.unsigned_abs()),
        }
    }
}

/// One button: the key the sender gets back and the label shown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Action {
    pub key: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Hint {
    Bool(bool),
    Int(i64),
    Text(String),
}

pub type Hints = BTreeMap<String, Hint>;

/// What a sender asks for (`Notify`).
#[derive(Clone, Debug, PartialEq)]
pub struct Incoming {
    /// An active notification to replace in place; anything else makes a new one.
    pub replaces_id: Option<NotificationId>,
    pub app: String,
    pub summary: String,
    pub body: String,
    pub urgency: Urgency,
    pub actions: Vec<Action>,
    pub expire: Expire,
    pub hints: Hints,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Notification {
    pub id: NotificationId,
    pub app: String,
    pub summary: String,
    pub body: String,
    pub urgency: Urgency,
    pub actions: Vec<Action>,
    pub expire: Expire,
    pub hints: Hints,
    /// When it was shown last (a replacement starts the time again).
    pub shown_at: Timestamp,
}

impl Notification {
    /// The `value` hint as a progress, 0 to 100; `None` without an integer one.
    pub fn progress(&self) -> Option<u8> {
        match self.hints.get(VALUE_HINT) {
            Some(Hint::Int(number)) => Some(clamp_progress(*number)),
            _ => None,
        }
    }

    /// When it expires by itself; `None` is never. Critical, and one with actions (a visible button
    /// always works), never expires unless the sender asked for a time; `Never` always wins.
    pub fn deadline(&self) -> Option<Timestamp> {
        let lifetime = match (self.expire, self.urgency) {
            (Expire::Never, _) | (Expire::Default, Urgency::Critical) => return None,
            (Expire::Default, _) if !self.actions.is_empty() => return None,
            (Expire::Default, _) if self.progress().is_some_and(|value| value < PROGRESS_DONE) => {
                return None;
            }
            (Expire::Default, _) => DEFAULT_TIMEOUT_MS,
            (Expire::After(millis), _) => u64::from(millis),
        };
        Some(self.shown_at.saturating_add(lifetime))
    }
}

pub(crate) fn clamp_progress(number: i64) -> u8 {
    u8::try_from(number.clamp(0, i64::from(PROGRESS_DONE))).unwrap_or(PROGRESS_DONE)
}

/// Why a notification left the active list; the codes are those of `NotificationClosed`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CloseReason {
    Expired,
    Dismissed,
    ClosedByCall,
    Undefined,
}

impl CloseReason {
    pub fn code(self) -> u32 {
        match self {
            Self::Expired => 1,
            Self::Dismissed => 2,
            Self::ClosedByCall => 3,
            Self::Undefined => 4,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClosedAt {
    pub reason: CloseReason,
    pub at: Timestamp,
}

/// One line of the list: active while `closed` is empty, history afterwards.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub notification: Notification,
    /// Do-not-disturb was on when it arrived: no toast, but it is listed.
    pub held: bool,
    pub closed: Option<ClosedAt>,
}

/// What `notify` did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Posted {
    pub id: NotificationId,
    pub replaced: bool,
    /// A toast should appear (false while do-not-disturb holds it).
    pub toast: bool,
}

/// A notification that just left the active list (for `NotificationClosed`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Closed {
    pub id: NotificationId,
    pub reason: CloseReason,
}
