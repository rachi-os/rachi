//! The compositor adapters: what turns the universal `wm.toml` into the
//! configuration of one compositor (ADR-0068).

use rachi_caps::CapSet;

use crate::bridge::{self, CAPS, CONFIG_FILE};
use crate::compositor::{Caps, Result};
use crate::setup::{GeneratedConfig, WmToml};

/// One compositor's generator and where its output lives.
pub struct Adapter {
    /// The compositor's name, `niri`.
    pub id: &'static str,
    /// The directory of its configuration under the user's configuration home.
    pub config_dir: &'static str,
    /// The generated file the compositor's own configuration includes.
    pub entry: &'static str,
    /// What the compositor can do; an option whose cap is missing is refused.
    pub caps: fn() -> Caps,
    /// `wm.toml` and `layouts.toml` to the files; the last argument names the module in errors.
    pub generate: fn(&WmToml, &Caps, &str) -> Result<GeneratedConfig>,
}

fn niri_caps() -> Caps {
    CapSet::of(&CAPS)
}

static NIRI: Adapter = Adapter {
    id: "niri",
    config_dir: "niri",
    entry: CONFIG_FILE,
    caps: niri_caps,
    generate: bridge::generate,
};

/// The adapter of a compositor, `None` for one that has none yet.
pub fn adapter(id: &str) -> Option<&'static Adapter> {
    [&NIRI].into_iter().find(|known| known.id == id)
}
