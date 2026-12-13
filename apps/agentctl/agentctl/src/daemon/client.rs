//! The command line as a client of the daemon.

use std::path::Path;

use rachi_agent::{AgentError, ErrorEnvelope};
use rachi_ipc::client::{Client, ClientError};
use serde_json::Value;

use crate::errors::catalog;
use agentctl_core::daemon::errors::NOT_RUNNING;

/// One request to the daemon on `socket`. A refusal comes back as the error the daemon
/// meant (same id and exit code); nobody answering is `daemon.not_running`.
pub fn request(socket: &Path, topic: &str, data: Value) -> Result<Value, AgentError> {
    let mut client = Client::connect(socket).map_err(|cause| not_running(socket, &cause))?;
    client.request(topic, data).map_err(|cause| match cause {
        ClientError::Refused(body) => {
            AgentError::from_envelope(ErrorEnvelope { error: body }, &catalog())
        }
        other => not_running(socket, &other),
    })
}

fn not_running(socket: &Path, cause: &ClientError) -> AgentError {
    AgentError::new(
        NOT_RUNNING,
        format!("no daemon answers on {}: {cause}", socket.display()),
    )
    .detail("socket", socket.display().to_string())
}
