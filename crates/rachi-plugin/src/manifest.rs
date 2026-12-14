//! The model of `manifest.json` (05.3). Parsing only; the rules are `validate`'s.

use std::collections::BTreeMap;

use rachi_agent::{AgentError, output_schema};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// What a plugin says about itself, as its package ships it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Manifest {
    pub schema_version: u32,
    pub id: String,
    pub version: String,
    /// The version of the plugin API the plugin is written for.
    pub api: String,
    /// The extension points taken, as written; an unknown one is a finding.
    pub kinds: Vec<String>,
    #[serde(default)]
    pub entry_points: EntryPoints,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bar_widget: Option<BarWidget>,
    #[serde(default)]
    pub services: Vec<Service>,
    /// The declared rights by name (`polkit`, `ipc`, ...), each a list of items.
    #[serde(default)]
    pub permissions: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub requires: Requires,
    /// File name of the JSON Schema of the plugin's settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings_schema: Option<String>,
}

/// The files of the extension points, by point.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EntryPoints {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bar_widget: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desktop_widget: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launcher_provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings_page: Option<String>,
}

/// How a bar widget presents itself (05.10, 16.1).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BarWidget {
    pub display_name: String,
    pub category: String,
    pub allow_multiple: bool,
    pub default_section: String,
    /// The priority of hiding when the bar is short of room; required for a
    /// bar widget, checked by `validate`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity: Option<Activity>,
}

/// Whether the widget can be quiet (05.10, «Тихие модули»).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Activity {
    Always,
    Transient,
}

/// A process the plugin starts with itself.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Service {
    pub exec: String,
    /// The kind of systemd unit, as written (`user`).
    pub unit: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Requires {
    /// Capabilities of 01.7 the plugin needs beyond the ones its kinds imply.
    #[serde(default)]
    pub caps: Vec<String>,
}

impl Manifest {
    /// Reads the text of a manifest.
    pub fn parse(text: &str) -> Result<Self, AgentError> {
        serde_json::from_str(text)
            .map_err(|cause| AgentError::invalid_input(format!("manifest.json: {cause}")))
    }
}

pub fn schema() -> Value {
    output_schema::<Manifest>()
}
