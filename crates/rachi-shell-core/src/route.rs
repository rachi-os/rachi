//! From a topic of `rachi-ipc` to the call on the host: the one home of the
//! topic names the shell listens to.

use rachi_agent::AgentError;
use rachi_caps::shell;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::host::{Result, ShellHost};
use crate::model::{DesktopUpdate, Notification, OsdEvent, OsdKind};

pub const NOTIFY_STATE: &str = "notify.state";
pub const NOTIFY_EVENT: &str = "notify.event";
pub const WM_WORKSPACES: &str = "wm.workspaces";
pub const WM_WINDOWS: &str = "wm.windows";
pub const WM_OUTPUTS: &str = "wm.outputs";

/// The topics the shell takes the desktop from; every one is a `wm.*` topic.
pub const DESKTOP_TOPICS: [&str; 3] = [WM_WORKSPACES, WM_WINDOWS, WM_OUTPUTS];

/// What became of a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Routed {
    Applied,
    /// The shell does not listen to this topic; nothing changed.
    Ignored,
}

/// Hands a message of `topic` to the host.
///
/// # Errors
/// `input.invalid` when the payload is not what the topic carries;
/// `module.unsupported` (code 6) when the host lacks the capability that
/// shows it.
pub fn route_topic(host: &dyn ShellHost, topic: &str, payload: &Value) -> Result<Routed> {
    match topic {
        NOTIFY_STATE => {
            host.caps().require(shell::NOTIFICATIONS_UI, host.id())?;
            host.show_notifications(&parse::<Vec<Notification>>(topic, payload)?)?;
        }
        NOTIFY_EVENT => {
            host.caps().require(shell::NOTIFICATIONS_UI, host.id())?;
            host.show_notification(&parse::<Notification>(topic, payload)?)?;
        }
        WM_WORKSPACES => {
            host.update_desktop(DesktopUpdate::Workspaces(parse(topic, payload)?))?;
        }
        WM_WINDOWS => host.update_desktop(DesktopUpdate::Windows(parse(topic, payload)?))?,
        WM_OUTPUTS => host.update_desktop(DesktopUpdate::Outputs(parse(topic, payload)?))?,
        other => {
            let Some(kind) = OsdKind::of_topic(other) else {
                return Ok(Routed::Ignored);
            };
            host.caps().require(shell::OSD, host.id())?;
            host.show_osd(&OsdEvent {
                kind,
                payload: payload.clone(),
            })?;
        }
    }
    Ok(Routed::Applied)
}

fn parse<Payload: DeserializeOwned>(topic: &str, payload: &Value) -> Result<Payload> {
    serde_json::from_value(payload.clone())
        .map_err(|error| AgentError::invalid_input(format!("{topic}: {error}")))
}
