//! The service: `launcher.query` starts a search on the engine, `launcher.run` records a choice,
//! `launcher.event` carries the rows as the providers deliver them.
//!
//! The events go to every subscriber with the `query_id` of the search; a search that is replaced by a
//! newer one sends nothing more (see `engine`). With no client connected the events go nowhere.

use std::sync::{Arc, OnceLock};

use rachi_agent::AgentError;
use rachi_ipc::server::{Publisher, Reply, Request, Service};
use rachi_ipc::types::{Hello, PROTOCOL_VERSION};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::topics::{
    self, LauncherEvent, LauncherState, MAX_ACTION_ID, MAX_QUERY_ID, MAX_TEXT, QueryAccepted,
    QueryData, Ran, RunData,
};
use crate::engine::{Engine, QueryEvent, Sink};

/// The engine as a service of `rachi-ipc`. Clones share one engine.
#[derive(Clone)]
pub struct LauncherService {
    engine: Arc<Engine>,
    publisher: Arc<OnceLock<Publisher>>,
}

impl LauncherService {
    pub fn new(engine: Arc<Engine>) -> Self {
        Self {
            engine,
            publisher: Arc::new(OnceLock::new()),
        }
    }

    /// Sends the events of every search to the subscribers of `launcher.event`.
    pub fn publish_through(&self, publisher: &Publisher) {
        let _ = self.publisher.set(publisher.clone());
    }

    fn sink(&self) -> Sink {
        let publisher = Arc::clone(&self.publisher);
        Arc::new(move |event: QueryEvent| {
            let Some(publisher) = publisher.get() else {
                return;
            };
            if let Ok(data) = serde_json::to_value(LauncherEvent::of(event)) {
                let _ = publisher.publish(topics::EVENT, data);
            }
        })
    }

    fn answer(&self, request: &Request) -> Result<Value, AgentError> {
        match request.topic.as_str() {
            topics::QUERY => {
                let data: QueryData = data_of(request)?;
                check_length(request, "query_id", &data.query_id, MAX_QUERY_ID, true)?;
                check_length(request, "text", &data.text, MAX_TEXT, false)?;
                self.engine.start(&data.query_id, &data.text, self.sink());
                json(&QueryAccepted {
                    query_id: data.query_id,
                })
            }
            topics::RUN => {
                let data: RunData = data_of(request)?;
                check_length(request, "action_id", &data.action_id, MAX_ACTION_ID, true)?;
                self.engine
                    .record_use(&data.action_id)
                    .map_err(AgentError::internal)?;
                json(&Ran { recorded: true })
            }
            other => Err(
                AgentError::invalid_input(format!("`{other}` is not a request"))
                    .detail("argument", "topic")
                    .detail("value", other),
            ),
        }
    }
}

fn check_length(
    request: &Request,
    field: &str,
    value: &str,
    limit: usize,
    required: bool,
) -> Result<(), AgentError> {
    let wrong = if required && value.is_empty() {
        Some("is empty")
    } else if value.len() > limit {
        Some("is too long")
    } else {
        None
    };
    match wrong {
        Some(why) => Err(AgentError::invalid_input(format!(
            "`{field}` of `{}` {why} (at most {limit} bytes)",
            request.topic
        ))
        .detail("argument", format!("{}.{field}", request.topic))),
        None => Ok(()),
    }
}

fn json(value: &impl Serialize) -> Result<Value, AgentError> {
    serde_json::to_value(value).map_err(AgentError::internal)
}

fn data_of<Data: DeserializeOwned>(request: &Request) -> Result<Data, AgentError> {
    serde_json::from_value(request.data.clone()).map_err(|cause| {
        AgentError::invalid_input(format!("the data of `{}`: {cause}", request.topic))
            .detail("argument", format!("{}.data", request.topic))
            .detail("value", request.data.to_string())
    })
}

impl Service for LauncherService {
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

    /// Both requests are quick (a search only starts its workers), so they answer on the spot.
    fn request(&self, request: Request, reply: Reply) {
        reply.send(self.answer(&request));
    }

    fn state(&self, topic: &str) -> Option<Value> {
        match topic {
            topics::EVENT => json(&LauncherState {
                providers: self.engine.provider_names(),
            })
            .ok(),
            _ => None,
        }
    }
}
