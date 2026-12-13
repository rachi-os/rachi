//! The service: each read topic is one call of the compositor.

use rachi_agent::AgentError;
use rachi_ipc::server::{Reply, Request, Service};
use rachi_ipc::types::{Hello, PROTOCOL_VERSION};
use rachi_wm::Compositor;
use serde::Serialize;
use serde_json::Value;

use crate::topics::{self, WmCaps};

pub struct Wmd {
    compositor: Box<dyn Compositor>,
}

impl Wmd {
    pub fn new(compositor: Box<dyn Compositor>) -> Self {
        Self { compositor }
    }

    fn answer(&self, topic: &str) -> Result<Value, AgentError> {
        match topic {
            topics::WORKSPACES => json(&self.compositor.workspaces()?),
            topics::WINDOWS => json(&self.compositor.windows()?),
            topics::OUTPUTS => json(&self.compositor.outputs()?),
            topics::CAPS => json(&WmCaps::of(self.compositor.as_ref())),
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
        reply.send(self.answer(&request.topic));
    }

    fn state(&self, _topic: &str) -> Option<Value> {
        None
    }
}
