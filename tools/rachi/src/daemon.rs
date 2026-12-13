//! The connection of a command to the daemon of the user's session that
//! answers it: where its socket is, what a refusal or a broken line means.

use rachi_agent::{AgentError, ErrorEnvelope};
use rachi_ipc::client::{Client, ClientError};
use rachi_paths::UserPaths;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::Environment;

/// A daemon of the session by the name of its socket (`layout` is `layout.sock`).
pub struct Connection {
    client: Client,
    program: &'static str,
}

impl Connection {
    pub fn reach(
        environment: &Environment,
        service: &str,
        program: &'static str,
    ) -> Result<Self, AgentError> {
        if environment.relocated {
            return Err(AgentError::invalid_input(format!(
                "this command asks {program}, which works on the running session: \
                 --root cannot move it"
            ))
            .detail("argument", "--root"));
        }
        let socket = UserPaths::from_env()
            .and_then(|user| user.socket(service))
            .ok_or_else(|| {
                AgentError::internal(format!("{program} is not running: there is no session"))
            })?;
        Client::connect(&socket)
            .map(|client| Self { client, program })
            .map_err(|error| match error {
                ClientError::Connection(cause) => AgentError::internal(format!(
                    "{program} is not running ({}): {cause}",
                    socket.display()
                )),
                other => refusal(other, program),
            })
    }

    pub fn ask<Answer: DeserializeOwned>(
        &mut self,
        topic: &str,
        data: impl Serialize,
    ) -> Result<Answer, AgentError> {
        let data = serde_json::to_value(data).map_err(AgentError::internal)?;
        let answer = self
            .client
            .request(topic, data)
            .map_err(|error| refusal(error, self.program))?;
        serde_json::from_value(answer).map_err(AgentError::internal)
    }
}

fn refusal(error: ClientError, program: &str) -> AgentError {
    match error {
        ClientError::Refused(body) => {
            AgentError::from_envelope(ErrorEnvelope { error: body }, &crate::errors::catalog())
        }
        ClientError::Protocol(error) => error,
        ClientError::Closed => AgentError::internal(format!("{program} ended before it answered")),
        ClientError::Connection(cause) => {
            AgentError::internal(format!("the connection to {program} broke: {cause}"))
        }
    }
}
