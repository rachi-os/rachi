//! What the shell is told to show.

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};

/// The highest level: a level is a whole percent of the device's range.
const MAXIMUM: u8 = 100;

/// A level of a device in whole percent, 0 to 100.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct Percent(u8);

impl JsonSchema for Percent {
    fn schema_name() -> Cow<'static, str> {
        "Percent".into()
    }

    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "A level of a device in whole percent.",
            "type": "integer",
            "minimum": 0,
            "maximum": MAXIMUM,
        })
    }
}

impl Percent {
    /// `None` above 100.
    pub fn new(level: u8) -> Option<Self> {
        (level <= MAXIMUM).then_some(Self(level))
    }

    pub fn get(self) -> u8 {
        self.0
    }
}

impl TryFrom<u8> for Percent {
    type Error = String;

    fn try_from(level: u8) -> Result<Self, String> {
        Self::new(level).ok_or_else(|| format!("{level} is not a level: 0 to {MAXIMUM}"))
    }
}

impl From<Percent> for u8 {
    fn from(percent: Percent) -> Self {
        percent.0
    }
}

/// What an event is about; each kind has its own window in the limiter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Volume,
    Brightness,
    Layout,
}

/// One event of `osd.event`: the new value of one thing, whole (a subscriber needs no earlier
/// event to read it).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum OsdEvent {
    Volume {
        level: Percent,
        muted: bool,
        /// The output the level is of; absent for the default one.
        #[serde(default)]
        device: Option<String>,
    },
    Brightness {
        level: Percent,
        /// The backlight; absent for the default one.
        #[serde(default)]
        device: Option<String>,
    },
    Layout {
        /// The name of the layout, as in `input.toml`: `us`, `ru`.
        name: String,
        /// The short label the display shows: `EN`, `RU`.
        short: String,
    },
}

impl OsdEvent {
    pub fn kind(&self) -> Kind {
        match self {
            Self::Volume { .. } => Kind::Volume,
            Self::Brightness { .. } => Kind::Brightness,
            Self::Layout { .. } => Kind::Layout,
        }
    }
}

/// The state of `osd.event`, which a subscriber gets before any event: the last event of each
/// kind, or nothing where nothing happened yet.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OsdState {
    pub volume: Option<OsdEvent>,
    pub brightness: Option<OsdEvent>,
    pub layout: Option<OsdEvent>,
}

impl OsdState {
    pub fn apply(&mut self, event: &OsdEvent) {
        let slot = match event.kind() {
            Kind::Volume => &mut self.volume,
            Kind::Brightness => &mut self.brightness,
            Kind::Layout => &mut self.layout,
        };
        *slot = Some(event.clone());
    }
}
