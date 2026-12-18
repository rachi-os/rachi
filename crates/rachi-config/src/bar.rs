//! `bar.toml`: the bar of the shell (spec 05.10). The file holds the user's
//! layer: scalars that differ from the defaults and lane edits, never a
//! whole set of modules. `resolve` lays the layer over a base.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The look of the bar: the orthogonal parameters of 05.10. The numbers are
/// layout units of the shell; `0` is "not set" for `inset`, `radius` and
/// `segmentGap`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct Look {
    pub preset: Preset,
    pub position: Position,
    pub size: Size,
    /// How many islands the `islands` archetype has (D-007).
    pub islands: Islands,
    /// Where a notification pops (T63).
    pub notifications: Notifications,
    pub background: Background,
    pub opacity: f64,
    pub auto_hide: AutoHide,
    /// Distance from the edge of the screen.
    pub inset: f64,
    pub radius: f64,
    /// Gap between segments.
    pub segment_gap: f64,
    pub scale: f64,
}

/// The defaults of 05.10 (D-005, D-006): islands at the top, size `m`, the base surface at 90 %
/// without blur.
impl Default for Look {
    fn default() -> Self {
        Self {
            preset: Preset::Islands,
            position: Position::Top,
            size: Size::M,
            islands: Islands::Small,
            notifications: Notifications::Center,
            background: Background::Clear,
            opacity: 0.9,
            auto_hide: AutoHide::Off,
            inset: 0.0,
            radius: 0.0,
            segment_gap: 0.0,
            scale: 1.0,
        }
    }
}

/// `bar.toml` as the user's layer sees it: the look, the lane edits over the
/// base and the overrides of single monitors, each under its own key.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct Bar {
    #[serde(flatten)]
    pub look: Look,
    /// Edits of the base's lanes, replayed in order; empty means the base as it is.
    pub edits: Vec<Edit>,
    /// `monitor.<connector>`: an override for one monitor.
    pub monitor: BTreeMap<String, MonitorBar>,
}

/// The override of one monitor: edits laid over the lanes of the main bar.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct MonitorBar {
    pub edits: Vec<Edit>,
}

/// One change of the lanes. A module is placed after another module of the
/// lane (`after`), not at an index, so the place survives a changed base;
/// without `after` it goes first in the lane, and when the anchor is gone
/// from the lane it goes last.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum Edit {
    Add {
        id: String,
        lane: Lane,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after: Option<String>,
    },
    /// Takes the module out of whatever lane has it.
    Remove { id: String },
    Move {
        id: String,
        lane: Lane,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after: Option<String>,
    },
}

/// The names of the archetypes (05.10); how each looks is the shell's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Preset {
    Fixed,
    Floating,
    Islands,
    Blobs,
    IslandLauncher,
    MorphIsland,
    Rail,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Position {
    Top,
    Bottom,
    Start,
    End,
}

/// Density.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Size {
    S,
    M,
    L,
}

/// D-007: small islands that stand apart are the default; one central island with nothing at the
/// sides is a setting. Only the `islands` archetype reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Islands {
    Small,
    One,
}

/// Where a notification pops (owner, 2026-12-18): through the central island (the default), out of the
/// notifications island, or as cards under the bar at the end side. The first two need islands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Notifications {
    Center,
    Island,
    Cards,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Background {
    Opaque,
    Glass,
    Clear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum AutoHide {
    Off,
    /// Hides while a window under the bar is maximised.
    Smart,
    Always,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Lane {
    Start,
    Center,
    End,
}

/// The modules of the three lanes, in the order on the screen.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Lanes {
    pub start: Vec<String>,
    pub center: Vec<String>,
    pub end: Vec<String>,
}

/// What the shell draws, and what was set but is not honoured.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct Resolved {
    pub look: Look,
    pub lanes: Lanes,
    pub warnings: Vec<Warning>,
}

/// A setting the archetype cannot honour, or an edit of the lanes the shell does not draw: ignored,
/// never an error.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Warning {
    /// The key at fault, such as `bar.inset`, or the edit by its place in its list, such as
    /// `bar.edits[2]`.
    pub key: String,
    /// Not localised.
    pub message: String,
}
