//! The compositors the system knows and the installed ones, as the module
//! registry has them.

use rachi_agent::{AgentError, ids};
use rachi_module::errors::NOT_INSTALLED;
use rachi_module::registry::{Installed, Registry};
use schemars::JsonSchema;
use serde::Serialize;

use crate::Environment;

/// The compositor with a module before v1.0 (spec 04.1).
pub const NIRI: &str = "niri";
/// Known and not built: after v1.0 (ADR-0030).
pub const HYPRLAND: &str = "hyprland";

const KIND: &str = "wm";

/// A compositor, as `rachi wm list` and `rachi wm info` print it.
#[derive(Serialize, JsonSchema)]
pub struct Compositor {
    pub id: String,
    /// `wm.<id>`
    pub address: String,
    /// The manifest's file, relative to the modules directory.
    pub path: String,
    /// The version of the `wm.*` contract it speaks.
    pub contract: u32,
    pub caps: Vec<String>,
    /// Whether the session starts it.
    pub default: bool,
}

impl Compositor {
    pub fn of(installed: &Installed, default: &str) -> Self {
        let manifest = &installed.manifest;
        Self {
            id: manifest.id.clone(),
            address: manifest.address(),
            path: installed.path.clone(),
            contract: manifest.contract,
            caps: manifest.caps.clone(),
            default: manifest.id == default,
        }
    }
}

/// The installed compositors, by id.
pub fn installed(environment: &Environment) -> Result<Vec<Installed>, AgentError> {
    let mut host = environment.reader();
    let mut found: Vec<Installed> = Registry::read(&mut host, &environment.system)?
        .modules
        .into_iter()
        .filter(|module| module.manifest.kind == KIND)
        .collect();
    found.sort_by(|first, second| first.manifest.id.cmp(&second.manifest.id));
    Ok(found)
}

pub fn not_installed(id: &str) -> AgentError {
    AgentError::new(NOT_INSTALLED, format!("wm.{id} is not installed"))
        .detail("module", format!("wm.{id}"))
}

/// The id a person typed (`niri` or `wm.niri`) as one this version can use:
/// a compositor that is deferred is code 6, one nobody knows is code 2.
pub fn resolve(text: &str) -> Result<&'static str, AgentError> {
    match text.strip_prefix("wm.").unwrap_or(text) {
        NIRI => Ok(NIRI),
        HYPRLAND => Err(
            AgentError::new(ids::MODULE_DEFERRED, "wm.hyprland comes after v1.0")
                .detail("module", "wm.hyprland"),
        ),
        _ => Err(
            AgentError::invalid_input(format!("`{text}` is not a compositor of RachiOS"))
                .detail("argument", "wm")
                .detail("value", text)
                .detail("expected", NIRI),
        ),
    }
}
