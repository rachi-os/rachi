//! The `notify.*` topics and what they carry. The wire types are the daemon's own, not those of
//! `rachi-notify-core`, so the store can change without the shell noticing.

use rachi_agent::output_schema;
use rachi_notify_core::{Action, CloseReason, Entry, Notification, Urgency};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::change::Change;

/// The name of the service, as in its socket `notify.sock`.
pub const SERVICE: &str = "notify";

/// A read: answers [`NotifyState`], the same a subscription to [`EVENT`] starts with.
pub const STATE: &str = "notify.state";
/// The event topic: its state is [`NotifyState`], its events are [`NotifyEvent`].
pub const EVENT: &str = "notify.event";
pub const DISMISS: &str = "notify.dismiss";
pub const INVOKE_ACTION: &str = "notify.invoke_action";
pub const SET_DND: &str = "notify.set_dnd";
pub const CLEAR: &str = "notify.clear";

pub const ALL: [&str; 6] = [STATE, EVENT, DISMISS, INVOKE_ACTION, SET_DND, CLEAR];

/// How many closed notifications the state carries; `history_count` says how many there are.
pub const RECENT: usize = 50;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ActionView {
    pub key: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NotificationView {
    pub id: u32,
    pub app: String,
    pub summary: String,
    pub body: String,
    /// `low`, `normal` or `critical`.
    pub urgency: String,
    pub actions: Vec<ActionView>,
    /// The hints the daemon kept, by name.
    pub hints: Value,
    /// Milliseconds since the Unix epoch, when it was shown last.
    pub shown_at: u64,
    /// Do-not-disturb holds it: listed, but no toast.
    pub held: bool,
}

/// A notification that is closed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ClosedView {
    pub notification: NotificationView,
    /// `expired`, `dismissed`, `closed_by_call` or `undefined`.
    pub reason: String,
    /// The code of `NotificationClosed`, 1 to 4.
    pub code: u32,
    pub at: u64,
}

/// The state of `notify.event`, which a subscriber gets before any event: what is on screen and
/// what came while nobody looked.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NotifyState {
    pub dnd: bool,
    /// Every active notification, oldest first; the toasts are those that are not `held`.
    pub active: Vec<NotificationView>,
    /// How many entries the history holds, active ones included.
    pub history_count: usize,
    /// The last [`RECENT`] closed ones, oldest first.
    pub recent: Vec<ClosedView>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum NotifyEvent {
    Posted {
        notification: NotificationView,
        replaced: bool,
        toast: bool,
    },
    Closed {
        id: u32,
        reason: String,
        code: u32,
    },
    DndChanged {
        on: bool,
    },
    Cleared {
        removed: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DismissData {
    pub id: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct InvokeActionData {
    pub id: u32,
    pub key: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SetDndData {
    pub on: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Dismissed {
    /// False when the notification was not active.
    pub dismissed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Invoked {
    /// False when the notification is not active or has no such action; nothing was sent then.
    pub invoked: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DndSet {
    pub dnd: bool,
    pub changed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Cleared {
    pub removed: usize,
}

fn urgency_name(urgency: Urgency) -> &'static str {
    match urgency {
        Urgency::Low => "low",
        Urgency::Normal => "normal",
        Urgency::Critical => "critical",
    }
}

fn reason_name(reason: CloseReason) -> &'static str {
    match reason {
        CloseReason::Expired => "expired",
        CloseReason::Dismissed => "dismissed",
        CloseReason::ClosedByCall => "closed_by_call",
        CloseReason::Undefined => "undefined",
    }
}

impl NotificationView {
    fn of(notification: &Notification, held: bool) -> Self {
        Self {
            id: notification.id,
            app: notification.app.clone(),
            summary: notification.summary.clone(),
            body: notification.body.clone(),
            urgency: urgency_name(notification.urgency).to_owned(),
            actions: notification.actions.iter().map(ActionView::of).collect(),
            hints: serde_json::to_value(&notification.hints).unwrap_or(Value::Null),
            shown_at: notification.shown_at,
            held,
        }
    }
}

impl ActionView {
    fn of(action: &Action) -> Self {
        Self {
            key: action.key.clone(),
            label: action.label.clone(),
        }
    }
}

impl ClosedView {
    fn of(entry: &Entry) -> Option<Self> {
        let closed = entry.closed?;
        Some(Self {
            notification: NotificationView::of(&entry.notification, entry.held),
            reason: reason_name(closed.reason).to_owned(),
            code: closed.reason.code(),
            at: closed.at,
        })
    }
}

impl NotifyState {
    pub fn of(store: &rachi_notify_core::NotificationStore) -> Self {
        let closed: Vec<ClosedView> = store.history().iter().filter_map(ClosedView::of).collect();
        let skipped = closed.len().saturating_sub(RECENT);
        Self {
            dnd: store.dnd(),
            active: store
                .active()
                .map(|entry| NotificationView::of(&entry.notification, entry.held))
                .collect(),
            history_count: store.history().len(),
            recent: closed.into_iter().skip(skipped).collect(),
        }
    }
}

impl NotifyEvent {
    pub fn of(change: &Change) -> Self {
        match change {
            Change::Posted {
                entry,
                replaced,
                toast,
            } => Self::Posted {
                notification: NotificationView::of(&entry.notification, entry.held),
                replaced: *replaced,
                toast: *toast,
            },
            Change::Closed(closed) => Self::Closed {
                id: closed.id,
                reason: reason_name(closed.reason).to_owned(),
                code: closed.reason.code(),
            },
            Change::DndChanged { on } => Self::DndChanged { on: *on },
            Change::HistoryCleared { removed } => Self::Cleared { removed: *removed },
        }
    }
}

/// The JSON Schemas of the notify topics: the state, the events, the data and answers of the commands.
pub fn schemas() -> Value {
    let mut schemas = Map::new();
    schemas.insert(STATE.to_owned(), output_schema::<NotifyState>());
    schemas.insert(EVENT.to_owned(), output_schema::<NotifyEvent>());
    schemas.insert(DISMISS.to_owned(), output_schema::<DismissData>());
    schemas.insert(format!("{DISMISS}.answer"), output_schema::<Dismissed>());
    schemas.insert(
        INVOKE_ACTION.to_owned(),
        output_schema::<InvokeActionData>(),
    );
    schemas.insert(
        format!("{INVOKE_ACTION}.answer"),
        output_schema::<Invoked>(),
    );
    schemas.insert(SET_DND.to_owned(), output_schema::<SetDndData>());
    schemas.insert(format!("{SET_DND}.answer"), output_schema::<DndSet>());
    schemas.insert(format!("{CLEAR}.answer"), output_schema::<Cleared>());
    Value::Object(schemas)
}
