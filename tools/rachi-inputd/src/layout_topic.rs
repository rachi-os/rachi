//! The `input.layout` topic of `rachi-ipc`: the active layout for the bar and the OSD.
//!
//! The topic is the source of the layout for the shell: `WmEvent` has no layout event and niri does
//! not declare `wm.keymap` (04.6, gap 2). A subscriber gets the state first, then every change; a
//! request for the topic answers the state. The payload is the one `rachi-osd-core` shows:
//! `{name, short}`.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use rachi_agent::AgentError;
use rachi_ipc::server::{Publisher, Reply, Request, Service};
use rachi_ipc::types::{Hello, PROTOCOL_VERSION};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::engine::{DEFAULT_LAYOUT, LayoutSink};

pub const SERVICE: &str = "input";
pub const LAYOUT: &str = "input.layout";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutView {
    /// The xkb name, as in `input.toml`: `us`, `ru`.
    pub name: String,
    /// The label the display shows: `US`, `RU`.
    pub short: String,
}

impl LayoutView {
    pub fn of(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            short: name.chars().take(2).collect::<String>().to_uppercase(),
        }
    }
}

struct Shared {
    current: LayoutView,
    publisher: Option<Publisher>,
}

/// Clones share one state.
#[derive(Clone)]
pub struct LayoutService {
    shared: Arc<Mutex<Shared>>,
}

impl Default for LayoutService {
    fn default() -> Self {
        Self {
            shared: Arc::new(Mutex::new(Shared {
                current: LayoutView::of(DEFAULT_LAYOUT),
                publisher: None,
            })),
        }
    }
}

impl LayoutService {
    fn shared(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// From now on every change goes to the subscribers.
    pub fn publish_through(&self, publisher: &Publisher) {
        self.shared().publisher = Some(publisher.clone());
    }

    pub fn current(&self) -> LayoutView {
        self.shared().current.clone()
    }

    fn value(&self) -> Option<Value> {
        serde_json::to_value(self.current()).ok()
    }
}

impl LayoutSink for LayoutService {
    /// The state changes and the event goes out under one lock, so a subscriber that reads the
    /// state meanwhile gets the old state and then the event, or the new state and no event.
    fn layout_changed(&self, layout: &str) {
        let mut shared = self.shared();
        shared.current = LayoutView::of(layout);
        if let (Some(publisher), Ok(data)) = (
            shared.publisher.as_ref(),
            serde_json::to_value(&shared.current),
        ) {
            let _ = publisher.publish(LAYOUT, data);
        }
    }
}

impl Service for LayoutService {
    fn hello(&self) -> Hello {
        Hello {
            proto: PROTOCOL_VERSION,
            service: SERVICE.to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            topics: vec![LAYOUT.to_owned()],
        }
    }

    fn request(&self, request: Request, reply: Reply) {
        reply.send(match (request.topic.as_str(), self.value()) {
            (LAYOUT, Some(value)) => Ok(value),
            (other, _) => Err(
                AgentError::invalid_input(format!("`{other}` is not a request"))
                    .detail("argument", "topic")
                    .detail("value", other),
            ),
        });
    }

    fn state(&self, topic: &str) -> Option<Value> {
        (topic == LAYOUT).then(|| self.value()).flatten()
    }
}
