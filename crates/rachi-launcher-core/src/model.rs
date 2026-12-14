//! What a provider gives back.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    App,
    Command,
    File,
    Calculation,
    Window,
    Package,
    Emoji,
    Other,
}

/// One row of the result list. `action_id` is what the shell runs (through `rachi summon` for apps and
/// windows) and also the key of the frecency of the row; it is stable across runs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub kind: ItemKind,
    pub title: String,
    pub subtitle: String,
    pub icon_name: String,
    pub action_id: String,
}
