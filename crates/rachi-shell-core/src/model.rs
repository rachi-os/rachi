//! What a shell is shown and what it shows: plain data, no GUI.

use rachi_wm::{Output, Window, Workspace};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One notification as the notification daemon holds it. The shell draws it;
/// the id is the daemon's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notification {
    pub id: u32,
    pub app: String,
    pub summary: String,
    pub body: String,
}

/// One line of the launcher's answer; search and ranking are the launcher daemon's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LauncherResult {
    pub title: String,
    pub subtitle: String,
    /// The id of the entry of the action registry that running the result calls.
    pub action_id: String,
}

/// What an on-screen indicator shows about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OsdKind {
    Volume,
    Brightness,
    Layout,
}

impl OsdKind {
    pub const ALL: [OsdKind; 3] = [OsdKind::Volume, OsdKind::Brightness, OsdKind::Layout];

    /// The `rachi-ipc` topic that carries the events of this indicator.
    pub const fn topic(self) -> &'static str {
        match self {
            OsdKind::Volume => "audio.volume",
            OsdKind::Brightness => "display.brightness",
            OsdKind::Layout => "input.layout",
        }
    }

    pub fn of_topic(topic: &str) -> Option<OsdKind> {
        Self::ALL.into_iter().find(|kind| kind.topic() == topic)
    }
}

/// One indicator to show; the payload is what the topic carried, untouched.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OsdEvent {
    pub kind: OsdKind,
    pub payload: Value,
}

/// What the shell knows of the desktop; it comes from `wm.*` topics only.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Desktop {
    pub workspaces: Vec<Workspace>,
    pub windows: Vec<Window>,
    pub outputs: Vec<Output>,
}

/// One part of the desktop state, as a `wm.*` topic delivers it.
#[derive(Clone, Debug, PartialEq)]
pub enum DesktopUpdate {
    Workspaces(Vec<Workspace>),
    Windows(Vec<Window>),
    Outputs(Vec<Output>),
}
