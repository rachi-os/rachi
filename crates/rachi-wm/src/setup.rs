//! What a compositor is configured with, and the session it can start.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::model::{Mode, Point, Transform};

/// The settings of one output; what is `None` stays as it is.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct OutputSetting {
    pub name: String,
    pub mode: Option<Mode>,
    pub scale: Option<f64>,
    pub transform: Option<Transform>,
    pub position: Option<Point>,
    pub enabled: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct OutputsConfig {
    pub outputs: Vec<OutputSetting>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct KeymapConfig {
    /// XKB layouts in the order of switching.
    pub layouts: Vec<String>,
    pub options: Option<String>,
}

/// `wm.toml` as read from the user's configuration, with the `layouts.toml`
/// that goes with it, before the compositor's own file is made from them.
/// Both are raw text; an empty `layouts` means the defaults.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WmToml {
    pub text: String,
    #[serde(default)]
    pub layouts: String,
}

/// The files of a compositor's own configuration, by name relative to its
/// configuration directory.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GeneratedConfig {
    pub files: BTreeMap<String, String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum IssueLevel {
    Warning,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Issue {
    pub level: IssueLevel,
    pub message: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SessionOpts {
    /// Variables the session starts with.
    pub env: BTreeMap<String, String>,
}

/// A started session, to be given back to `stop_session`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct SessionHandle(pub u64);
