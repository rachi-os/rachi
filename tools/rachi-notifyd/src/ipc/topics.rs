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
/// The topic of the shell (T63): its state and every event are a whole [`NotifyView`].
pub const VIEW: &str = "notify.view";
/// Everything in the view so far counts as seen: `unread` starts again from nothing.
pub const SEEN: &str = "notify.seen";
pub const FORGET: &str = "notify.forget";

pub const ALL: [&str; 9] = [
    STATE,
    EVENT,
    DISMISS,
    INVOKE_ACTION,
    SET_DND,
    CLEAR,
    VIEW,
    SEEN,
    FORGET,
];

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
    /// The same number for the same program: the colour the shell gives it.
    pub tone: u32,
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
    Forgotten {
        id: u32,
    },
}

/// One notification as the shell draws it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemView {
    pub id: u32,
    pub app: String,
    pub summary: String,
    pub body: String,
    /// `low`, `normal` or `critical`.
    pub urgency: String,
    pub actions: Vec<ActionView>,
    /// The `app-icon` hint, "" without one.
    pub icon: String,
    /// The same number for the same program: the colour the shell gives it.
    pub tone: u32,
    pub at: u64,
    /// Still on screen; a closed one has no action to offer.
    pub active: bool,
    /// The `value` hint, 0 to 100; null for a notification without progress.
    pub progress: Option<u8>,
}

/// The notifications of one program, newest first.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GroupView {
    pub app: String,
    pub items: Vec<ItemView>,
}

/// What the shell draws (T63), worked out here so the shell does no work over data: the history is
/// the active notifications and the ones that expired while nobody answered them, newest first and
/// grouped by program in the order of their newest; `toasts` are the active ones that pop (not held
/// by do-not-disturb, not low), oldest first; `unread` counts the history after the last
/// [`SEEN`], `urgent` says whether a critical one is among those.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NotifyView {
    pub dnd: bool,
    pub items: Vec<ItemView>,
    pub groups: Vec<GroupView>,
    pub count: usize,
    pub unread: usize,
    pub urgent: bool,
    pub toasts: Vec<ItemView>,
    /// A critical one is among `toasts`: the stack stays up until it is answered.
    pub pinned: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ForgetData {
    pub id: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Forgot {
    /// False when the notification is active or not in the history.
    pub forgotten: bool,
}

/// The data of [`CLEAR`]: with `active` the notifications on screen are dismissed first.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ClearData {
    #[serde(default)]
    pub active: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SeenData {
    /// The id the view counted up to.
    pub seen: u32,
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
            tone: tone_of(&notification.app),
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
            Change::Forgotten { id } => Self::Forgotten { id: *id },
        }
    }
}

fn tone_of(app: &str) -> u32 {
    app.bytes()
        .fold(0_u32, |sum, byte| sum.wrapping_add(u32::from(byte)))
}

impl ItemView {
    fn of(entry: &Entry) -> Self {
        let notification = &entry.notification;
        let icon = match notification.hints.get("app-icon") {
            Some(rachi_notify_core::Hint::Text(text)) => text.clone(),
            _ => String::new(),
        };
        Self {
            id: notification.id,
            app: notification.app.clone(),
            summary: notification.summary.clone(),
            body: notification.body.clone(),
            urgency: urgency_name(notification.urgency).to_owned(),
            actions: notification.actions.iter().map(ActionView::of).collect(),
            icon,
            tone: tone_of(&notification.app),
            at: notification.shown_at,
            active: entry.closed.is_none(),
            progress: notification.progress(),
        }
    }
}

impl NotifyView {
    /// `seen` is the id of the newest notification the user has seen, 0 for none.
    pub fn of(store: &rachi_notify_core::NotificationStore, seen: u32) -> Self {
        let items: Vec<ItemView> = store
            .history()
            .iter()
            .rev()
            .filter(|entry| {
                entry
                    .closed
                    .is_none_or(|closed| closed.reason == CloseReason::Expired)
            })
            .map(ItemView::of)
            .collect();
        let mut groups: Vec<GroupView> = Vec::new();
        for item in &items {
            match groups.iter_mut().find(|group| group.app == item.app) {
                Some(group) => group.items.push(item.clone()),
                None => groups.push(GroupView {
                    app: item.app.clone(),
                    items: vec![item.clone()],
                }),
            }
        }
        let unread: Vec<&ItemView> = items.iter().filter(|item| item.id > seen).collect();
        let toasts: Vec<ItemView> = store
            .toasts()
            .filter(|entry| entry.notification.urgency != Urgency::Low)
            .map(ItemView::of)
            .collect();
        Self {
            dnd: store.dnd(),
            count: items.len(),
            unread: unread.len(),
            urgent: unread.iter().any(|item| item.urgency == "critical"),
            pinned: toasts.iter().any(|item| item.urgency == "critical"),
            toasts,
            groups,
            items,
        }
    }

    /// The newest id in the view: what [`SEEN`] counts up to.
    pub fn newest(&self) -> u32 {
        self.items.iter().map(|item| item.id).max().unwrap_or(0)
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
    schemas.insert(CLEAR.to_owned(), output_schema::<ClearData>());
    schemas.insert(format!("{CLEAR}.answer"), output_schema::<Cleared>());
    schemas.insert(VIEW.to_owned(), output_schema::<NotifyView>());
    schemas.insert(format!("{SEEN}.answer"), output_schema::<SeenData>());
    schemas.insert(FORGET.to_owned(), output_schema::<ForgetData>());
    schemas.insert(format!("{FORGET}.answer"), output_schema::<Forgot>());
    Value::Object(schemas)
}

#[cfg(test)]
mod tests {
    use rachi_notify_core::{
        Expire, Hint, Incoming, NotificationStore, PROGRESS_DONE, Urgency, VALUE_HINT,
    };
    use rachi_paths::UserPaths;

    use super::NotifyView;

    fn step(replaces_id: Option<u32>, value: Option<i64>) -> Incoming {
        let mut hints = rachi_notify_core::Hints::new();
        if let Some(number) = value {
            hints.insert(VALUE_HINT.to_owned(), Hint::Int(number));
        }
        Incoming {
            replaces_id,
            app: "copy".to_owned(),
            summary: "Copying".to_owned(),
            body: String::new(),
            urgency: Urgency::Normal,
            actions: Vec::new(),
            expire: Expire::Default,
            hints,
        }
    }

    fn store(home: &tempfile::TempDir) -> NotificationStore {
        let root = home.path().to_owned();
        let paths =
            UserPaths::from_lookup(|name| (name == "HOME").then(|| root.clone().into_os_string()))
                .unwrap();
        NotificationStore::open(paths.notify_history_file(), 10).unwrap()
    }

    #[test]
    fn the_item_carries_the_progress_or_null() {
        let home = tempfile::tempdir().unwrap();
        let mut store = store(&home);
        store.notify(step(None, Some(62)), 0).unwrap();
        store.notify(step(None, None), 0).unwrap();
        store.notify(step(None, Some(900)), 0).unwrap();
        let view = NotifyView::of(&store, 0);
        let progress: Vec<Option<u8>> = view.items.iter().map(|item| item.progress).collect();
        assert_eq!(progress, [Some(PROGRESS_DONE), None, Some(62)]);
        let json = serde_json::to_value(&view.items[1]).unwrap();
        assert!(json["progress"].is_null());
    }

    #[test]
    fn a_progress_step_does_not_become_unread_again() {
        let home = tempfile::tempdir().unwrap();
        let mut store = store(&home);
        let first = store.notify(step(None, Some(10)), 0).unwrap();
        let seen = NotifyView::of(&store, 0).newest();
        store.notify(step(Some(first.id), Some(50)), 100).unwrap();
        let view = NotifyView::of(&store, seen);
        assert_eq!(view.unread, 0);
        assert_eq!(view.items[0].progress, Some(50));
        assert_eq!(view.items[0].at, 0);
    }
}
