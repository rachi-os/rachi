//! The service: each read topic is one call of the compositor, `wm.event`
//! carries what the compositor announces, and the requests that act run on a
//! thread of their own.
//!
//! The state of `wm.event` is asked of the compositor at every subscription,
//! and `rachi-ipc` holds the events that come meanwhile until it is sent
//! (ADR-0033, rule 5). A subscriber that reads too slowly is closed by
//! `rachi-ipc` with `ipc.slow_consumer`; nothing here queues for it.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::thread;

use rachi_agent::AgentError;
use rachi_ipc::server::{Publisher, Reply, Request, Service};
use rachi_ipc::types::{Hello, PROTOCOL_VERSION};
use rachi_wm::{Compositor, FocusTarget};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::relay::{self, Timing};
use crate::topics::{self, ApplyLayoutData, WindowActionData, WmCaps, WmState};

/// The daemon as a service of `rachi-ipc`. Clones share one compositor.
#[derive(Clone)]
pub struct Wmd {
    compositor: Arc<dyn Compositor>,
}

impl Wmd {
    pub fn new(compositor: Box<dyn Compositor>) -> Self {
        Self::shared(Arc::from(compositor))
    }

    /// The same over a compositor that someone else also holds.
    pub fn shared(compositor: Arc<dyn Compositor>) -> Self {
        Self { compositor }
    }

    /// Sends the events of the compositor, as they come, to every subscriber
    /// of `wm.event`. The compositor is subscribed to before this returns, so
    /// nothing that happens after it is lost; nobody hears events before it
    /// is called. A stream that ends is asked for again (see [`relay`]).
    pub fn publish_through(&self, publisher: &Publisher) -> Result<(), AgentError> {
        self.publish_with(publisher, Timing::default())
    }

    /// [`Wmd::publish_through`] with the pauses given.
    pub fn publish_with(&self, publisher: &Publisher, timing: Timing) -> Result<(), AgentError> {
        let stream = self.compositor.events()?;
        let (publisher, compositor) = (publisher.clone(), Arc::clone(&self.compositor));
        thread::Builder::new()
            .name("wm-events".to_owned())
            .spawn(move || {
                relay::relay_events(
                    stream,
                    || compositor.events(),
                    |event| match serde_json::to_value(event) {
                        Ok(data) => {
                            let _ = publisher.publish(topics::EVENT, data);
                            true
                        }
                        Err(_) => true,
                    },
                    timing,
                );
            })
            .map(drop)
            .map_err(AgentError::internal)
    }

    /// Calls `on_gone` once when the compositor has not answered a read for
    /// `timing.gone_after`: its session is over for good.
    pub fn stop_when_gone(
        &self,
        timing: Timing,
        on_gone: impl FnOnce() + Send + 'static,
    ) -> Result<(), AgentError> {
        let compositor = Arc::clone(&self.compositor);
        thread::Builder::new()
            .name("wm-presence".to_owned())
            .spawn(move || {
                relay::watch_presence(|| compositor.workspaces().is_ok(), on_gone, timing);
            })
            .map(drop)
            .map_err(AgentError::internal)
    }

    fn answer(&self, request: &Request) -> Result<Value, AgentError> {
        let compositor = self.compositor.as_ref();
        match request.topic.as_str() {
            topics::WORKSPACES => json(&compositor.workspaces()?),
            topics::WINDOWS => json(&compositor.windows()?),
            topics::OUTPUTS => json(&compositor.outputs()?),
            topics::CAPS => json(&WmCaps::of(compositor)),
            topics::FOCUS => {
                let target: FocusTarget = data_of(request)?;
                done(compositor.focus(target))
            }
            topics::WINDOW_ACTION => {
                let data: WindowActionData = data_of(request)?;
                done(compositor.window_action(data.window, data.action))
            }
            topics::APPLY_LAYOUT => {
                let data: ApplyLayoutData = data_of(request)?;
                done(compositor.apply_layout(data.workspace, data.mode, &data.opts))
            }
            other => Err(
                AgentError::invalid_input(format!("`{other}` is not a request"))
                    .detail("argument", "topic")
                    .detail("value", other),
            ),
        }
    }
}

fn json(value: &impl Serialize) -> Result<Value, AgentError> {
    serde_json::to_value(value).map_err(AgentError::internal)
}

/// An action has no answer but that it was done.
fn done(result: rachi_wm::Result<()>) -> Result<Value, AgentError> {
    result.map(|()| Value::Null)
}

fn data_of<Data: DeserializeOwned>(request: &Request) -> Result<Data, AgentError> {
    serde_json::from_value(request.data.clone()).map_err(|cause| {
        AgentError::invalid_input(format!("the data of `{}`: {cause}", request.topic))
            .detail("argument", format!("{}.data", request.topic))
            .detail("value", request.data.to_string())
    })
}

impl Service for Wmd {
    fn hello(&self) -> Hello {
        Hello {
            proto: PROTOCOL_VERSION,
            service: topics::SERVICE.to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            topics: topics::ALL
                .iter()
                .map(|topic| (*topic).to_owned())
                .collect(),
        }
    }

    fn request(&self, request: Request, reply: Reply) {
        let wmd = self.clone();
        let spawned = thread::Builder::new()
            .name("wm-request".to_owned())
            .spawn(move || {
                let answer = catch_unwind(AssertUnwindSafe(|| wmd.answer(&request)));
                reply.send(answer.unwrap_or_else(|_| {
                    Err(AgentError::internal(format!(
                        "the daemon broke off `{}`",
                        request.topic
                    )))
                }));
            });
        // A thread that cannot start drops the reply, which answers the
        // client with `internal.error`.
        drop(spawned);
    }

    fn state(&self, topic: &str) -> Option<Value> {
        match topic {
            topics::EVENT => WmState::of(self.compositor.as_ref())
                .ok()
                .and_then(|state| json(&state).ok()),
            _ => None,
        }
    }
}
