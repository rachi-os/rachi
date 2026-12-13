//! The windows saved at logout and restored after the next login (04.1).
//! A session holds no title and no content: a title can carry what is private.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::model::{LayoutMode, Rect};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SessionWindow {
    pub app_id: String,
    /// How to start it again, from its `.desktop` file; absent when none is known.
    pub command: Option<Vec<String>>,
    /// The workspace by name.
    pub workspace: Option<String>,
    pub output: Option<String>,
    pub mode: LayoutMode,
    /// Only for a floating window.
    pub geometry: Option<Rect>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WindowSession {
    pub schema_version: u32,
    pub windows: Vec<SessionWindow>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SkippedWindow {
    pub app_id: String,
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RestoreReport {
    /// The `app_id` of every window that came back to its place.
    pub restored: Vec<String>,
    pub skipped: Vec<SkippedWindow>,
}
