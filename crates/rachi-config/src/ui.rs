use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// `ui.toml`: how much the shell shows and how it moves (spec 05.5).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Ui {
    pub effects: Effects,
    pub motion: Motion,
    pub tempo: Tempo,
    pub theme_transition: ThemeTransition,
}

/// The level of visual effects the user asks for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Effects {
    /// The system picks the level from what it finds (renderer, power, compositor).
    #[default]
    Auto,
    /// Blur, shadows, spring animations, shaders.
    Full,
    /// Shadows and short transitions; no blur, no shaders.
    Reduced,
    /// No animation and no effect.
    None,
}

/// How things move; independent of the effects level.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Motion {
    /// The motion tokens as they are.
    #[default]
    Normal,
    /// No travel and no scale: opacity only, short.
    Reduced,
    /// Every change is instant.
    None,
}

/// The pace of every duration and delay of the motion tokens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Tempo {
    /// Times 0.6.
    Quick,
    /// Times 1.
    #[default]
    Standard,
    /// Times 1.5.
    Calm,
}

impl Tempo {
    /// What every `motion.duration.*` and `motion.delay.*` is multiplied by.
    pub const fn multiplier(self) -> f64 {
        match self {
            Self::Quick => 0.6,
            Self::Standard => 1.0,
            Self::Calm => 1.5,
        }
    }
}

/// How the shell passes from the old theme to the new one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ThemeTransition {
    #[default]
    Crossfade,
    Reveal,
    Wipe,
    Instant,
}
