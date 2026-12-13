//! The methods of the socket, one topic each, and the answer of each.
//!
//! A request is `{topic: "agentctl.<method>", data: {...}}` in the envelope of `rachi-ipc`;
//! the answer is the method's JSON, or the refusal with the error envelope the command line
//! prints under `--json` (same ids, same exit codes). Camel-case names, as in the status.

use std::collections::BTreeMap;

use agentctl_providers::claude_code::service::Status;
use rachi_agent::AgentError;
use rachi_ipc::server::{Reply, Request, Service};
use rachi_ipc::types::{Hello, PROTOCOL_VERSION};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::shared::{Daemon, STATUS_TOPIC, followup_of};
use crate::accounts::list_data;

pub const SERVICE_NAME: &str = "agentctl";
/// Why a change over the socket is logged as it is.
const REASON: &str = "by hand";
const SOURCE: &str = "socket";

const LIST: &str = "agentctl.list";
const USE: &str = "agentctl.use";
const ADD: &str = "agentctl.add";
const REMOVE: &str = "agentctl.remove";
const SET_ENABLED: &str = "agentctl.set_enabled";
const COLLECT: &str = "agentctl.collect";
const SESSIONS: &str = "agentctl.sessions";
const CONTINUE: &str = "agentctl.continue";
const OPEN: &str = "agentctl.open";
const RESUME: &str = "agentctl.resume";
const CONFIG: &str = "agentctl.config";
const FOLLOW_UP: &str = "agentctl.follow_up";
const LOCK: &str = "agentctl.lock";
const UNLOCK: &str = "agentctl.unlock";

/// Every topic of the service.
pub const TOPICS: &[&str] = &[
    STATUS_TOPIC,
    LIST,
    USE,
    ADD,
    REMOVE,
    SET_ENABLED,
    COLLECT,
    SESSIONS,
    CONTINUE,
    OPEN,
    RESUME,
    CONFIG,
    FOLLOW_UP,
    LOCK,
    UNLOCK,
];

/// The topics that change something: their status goes out as an event after them.
const CHANGING: &[&str] = &[
    USE,
    ADD,
    REMOVE,
    SET_ENABLED,
    COLLECT,
    CONTINUE,
    RESUME,
    CONFIG,
    FOLLOW_UP,
    LOCK,
    UNLOCK,
];

#[derive(Deserialize)]
struct Named {
    name: String,
}

#[derive(Deserialize)]
struct UseData {
    name: String,
    reason: Option<String>,
}

#[derive(Deserialize)]
struct AddData {
    name: String,
    #[serde(default)]
    replace: bool,
}

#[derive(Deserialize)]
struct EnabledData {
    name: String,
    on: bool,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct CollectData {
    names: Vec<String>,
    force: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ContinueData {
    session_id: String,
    message: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OpenData {
    session_id: String,
    #[serde(default)]
    new_window: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResumeData {
    session_id: String,
    on: Option<bool>,
    message: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ConfigData {
    changes: BTreeMap<String, Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FollowUpData {
    action: String,
    session_id: Option<String>,
    choice: Option<String>,
}

/// The data of a request as `T`; no data at all is an empty object.
fn read<T: DeserializeOwned>(data: Value) -> Result<T, AgentError> {
    let data = if data.is_null() { json!({}) } else { data };
    serde_json::from_value(data)
        .map_err(|cause| AgentError::invalid_input(format!("bad request data: {cause}")))
}

fn json_of(status: &Status) -> Result<Value, AgentError> {
    serde_json::to_value(status).map_err(AgentError::internal)
}

/// A setting's value as the text `policy.toml` setting takes: strings as they are.
fn setting_text(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_string)
}

impl Daemon {
    /// The answer to one request.
    pub fn answer(&self, topic: &str, data: Value) -> Result<Value, AgentError> {
        let answer = self.dispatch(topic, data);
        if answer.is_ok() && CHANGING.contains(&topic) {
            self.publish_status();
        }
        answer
    }

    fn dispatch(&self, topic: &str, data: Value) -> Result<Value, AgentError> {
        let mut service = self.service();
        match topic {
            STATUS_TOPIC => json_of(&service.status()?),
            LIST => Ok(list_data(&service.status()?)),
            USE => {
                let data: UseData = read(data)?;
                let reason = data.reason.as_deref().unwrap_or(REASON);
                json_of(&service.use_account(&data.name, reason)?)
            }
            ADD => {
                let data: AddData = read(data)?;
                json_of(&service.add(&data.name, data.replace)?)
            }
            REMOVE => json_of(&service.remove(&read::<Named>(data)?.name)?),
            SET_ENABLED => {
                let data: EnabledData = read(data)?;
                json_of(&service.set_enabled(&data.name, data.on)?)
            }
            COLLECT => {
                let data: CollectData = read(data)?;
                let names: Vec<&str> = data.names.iter().map(String::as_str).collect();
                json_of(&service.collect(Some(&names), data.force)?)
            }
            SESSIONS => {
                let rows = service.sessions()?;
                Ok(json!({ "sessions": rows.iter().map(|row| row.brief()).collect::<Vec<_>>() }))
            }
            CONTINUE => {
                let data: ContinueData = read(data)?;
                let session =
                    service.continue_session(&data.session_id, data.message.as_deref(), SOURCE)?;
                Ok(json!({ "sessionId": session.session_id, "name": session.name }))
            }
            OPEN => {
                let data: OpenData = read(data)?;
                let opened = service.open_session(&data.session_id, data.new_window)?;
                Ok(json!({
                    "sessionId": opened.session.session_id,
                    "name": opened.session.name,
                    "focused": opened.focused,
                }))
            }
            RESUME => {
                let data: ResumeData = read(data)?;
                let row = service.resume_after_reset(
                    &data.session_id,
                    data.on.unwrap_or(true),
                    data.message.as_deref(),
                )?;
                Ok(row.brief())
            }
            CONFIG => {
                let data: ConfigData = read(data)?;
                let pairs: Vec<(String, String)> = data
                    .changes
                    .iter()
                    .map(|(key, value)| (key.clone(), setting_text(value)))
                    .collect();
                if pairs.is_empty() {
                    return json_of(&service.status()?);
                }
                let borrowed: Vec<(&str, &str)> = pairs
                    .iter()
                    .map(|(key, value)| (key.as_str(), value.as_str()))
                    .collect();
                json_of(&service.set_config(&borrowed)?)
            }
            FOLLOW_UP => {
                let data: FollowUpData = read(data)?;
                let followup = followup_of(&data.action, data.session_id)?;
                service.follow_up(&followup, data.choice.as_deref().unwrap_or(&data.action))?;
                Ok(json!({ "done": true }))
            }
            LOCK => json_of(&service.lock()?),
            UNLOCK => {
                drop(service);
                json_of(&self.unlock_from_source()?)
            }
            other => Err(AgentError::invalid_input(format!("no method {other}"))),
        }
    }
}

impl Service for Daemon {
    fn hello(&self) -> Hello {
        Hello {
            proto: PROTOCOL_VERSION,
            service: SERVICE_NAME.to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            topics: TOPICS.iter().map(ToString::to_string).collect(),
        }
    }

    /// Answered on the connection's own thread: the next request of that connection waits,
    /// the others go on (they meet the service's lock).
    fn request(&self, request: Request, reply: Reply) {
        reply.send(self.answer(&request.topic, request.data));
    }

    fn state(&self, topic: &str) -> Option<Value> {
        (topic == STATUS_TOPIC)
            .then(|| self.status_value().ok())
            .flatten()
    }
}
