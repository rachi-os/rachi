//! The `launcher.*` topics and what they carry. The wire types are the daemon's own, not those of
//! `rachi-launcher-core`, so the core can change without the shell noticing.

use rachi_agent::output_schema;
use rachi_launcher_core::Item;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::engine::QueryEvent;

/// The name of the service, as in its socket `launcher.sock`.
pub const SERVICE: &str = "launcher";

/// Starts a search ([`QueryData`]) and answers [`QueryAccepted`] at once; the rows come on [`EVENT`].
pub const QUERY: &str = "launcher.query";
/// Counts the choice of a row ([`RunData`]) for its frecency; answers [`Ran`].
pub const RUN: &str = "launcher.run";
/// The event topic: its state is [`LauncherState`], its events are [`LauncherEvent`].
pub const EVENT: &str = "launcher.event";

pub const ALL: [&str; 3] = [QUERY, RUN, EVENT];

/// The longest `query_id` taken, in bytes.
pub const MAX_QUERY_ID: usize = 128;
/// The longest query text taken, in bytes.
pub const MAX_TEXT: usize = 512;
/// The longest `action_id` taken, in bytes.
pub const MAX_ACTION_ID: usize = 1024;

/// The state of `launcher.event`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LauncherState {
    /// The names of the providers, as they are in the events.
    pub providers: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct QueryData {
    /// Chosen by the client; every event of the search carries it.
    pub query_id: String,
    /// The raw text, with the prefix of its mode (`=`, `/`, `@`, ...).
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct QueryAccepted {
    pub query_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RunData {
    pub action_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Ran {
    pub recorded: bool,
}

/// One row of the result list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ItemView {
    /// `app`, `command`, `file`, `calculation`, `window`, `package`, `emoji` or `other`.
    pub kind: String,
    pub title: String,
    pub subtitle: String,
    pub icon_name: String,
    pub action_id: String,
}

impl ItemView {
    fn of(item: &Item) -> Self {
        let kind = serde_json::to_value(item.kind)
            .ok()
            .and_then(|value| value.as_str().map(str::to_owned))
            .unwrap_or_else(|| "other".to_owned());
        Self {
            kind,
            title: item.title.clone(),
            subtitle: item.subtitle.clone(),
            icon_name: item.icon_name.clone(),
            action_id: item.action_id.clone(),
        }
    }
}

/// The events of a search. Every one carries the `query_id` of the search; a client ignores the
/// ones that are not its latest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LauncherEvent {
    /// The ranked rows of one provider.
    Results {
        query_id: String,
        provider: String,
        items: Vec<ItemView>,
    },
    /// The provider is not there now or missed its deadline.
    Unavailable {
        query_id: String,
        provider: String,
        reason: String,
    },
    /// The provider tried and failed.
    Failed {
        query_id: String,
        provider: String,
        reason: String,
    },
    /// Every provider of the search is settled.
    Done { query_id: String },
}

impl LauncherEvent {
    pub fn of(event: QueryEvent) -> Self {
        match event {
            QueryEvent::Results {
                query_id,
                provider,
                items,
            } => Self::Results {
                query_id,
                provider,
                items: items.iter().map(ItemView::of).collect(),
            },
            QueryEvent::Unavailable {
                query_id,
                provider,
                reason,
            } => Self::Unavailable {
                query_id,
                provider,
                reason,
            },
            QueryEvent::Failed {
                query_id,
                provider,
                reason,
            } => Self::Failed {
                query_id,
                provider,
                reason,
            },
            QueryEvent::Done { query_id } => Self::Done { query_id },
        }
    }
}

/// The JSON Schemas of the launcher topics: the state, the events, the data and answers of the requests.
pub fn schemas() -> Value {
    let mut schemas = Map::new();
    schemas.insert(EVENT.to_owned(), output_schema::<LauncherEvent>());
    schemas.insert(format!("{EVENT}.state"), output_schema::<LauncherState>());
    schemas.insert(QUERY.to_owned(), output_schema::<QueryData>());
    schemas.insert(format!("{QUERY}.answer"), output_schema::<QueryAccepted>());
    schemas.insert(RUN.to_owned(), output_schema::<RunData>());
    schemas.insert(format!("{RUN}.answer"), output_schema::<Ran>());
    Value::Object(schemas)
}
