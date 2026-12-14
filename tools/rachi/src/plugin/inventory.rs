//! The plugins installed in both scopes, each with what can be said of it (05.3): loadable, left
//! out because the host lacks something, changed after the install, or not vouched for at all.

use std::collections::BTreeSet;
use std::path::PathBuf;

use rachi_caps::CapSet;
use rachi_paths::{SystemPaths, UserPaths};
use rachi_plugin::host::{Verdict, compatibility};
use rachi_plugin::installed::{Inspected, InstalledPlugin, directories_of, inspect};
use schemars::JsonSchema;
use serde::Serialize;

use super::shell::ShellHost;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    User,
    System,
}

/// One of the two places plugins are installed to.
pub struct Place {
    pub scope: Scope,
    pub plugins_dir: PathBuf,
    pub receipts_dir: PathBuf,
}

/// The user's place first, then the system's.
pub fn places(user: Option<&UserPaths>, system: &SystemPaths) -> Vec<Place> {
    let mut places = Vec::new();
    if let Some(user) = user {
        places.push(Place {
            scope: Scope::User,
            plugins_dir: user.plugins_dir(),
            receipts_dir: user.plugin_receipts_dir(),
        });
    }
    places.push(Place {
        scope: Scope::System,
        plugins_dir: system.plugins_dir(),
        receipts_dir: system.plugin_receipts_dir(),
    });
    places
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Vouched for by its receipt and fit for the enabled shell.
    Ready,
    /// Not loaded: the enabled shell does not declare what the plugin needs (05.3). Not broken.
    Incompatible,
    /// A receipt is there, the files differ from it or the manifest cannot be read.
    Modified,
    /// A directory no usable receipt vouches for: none, or one that cannot be trusted.
    Unknown,
}

/// What `rachi plugin list` prints for one directory.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct Entry {
    /// The name of the directory, which is the plugin id.
    pub id: String,
    pub scope: Scope,
    /// From the receipt; absent for an unknown directory.
    pub version: Option<String>,
    pub status: Status,
    /// Whether the user enabled it.
    pub enabled: bool,
    /// The capabilities the enabled shell lacks (`incompatible`), else empty.
    pub missing: Vec<String>,
    /// The ids of the findings that keep it out (`modified`, `unknown`), else empty.
    pub findings: Vec<String>,
}

/// An entry with the plugin behind it, when it may be loaded.
pub struct Found {
    pub entry: Entry,
    pub plugin: Option<InstalledPlugin>,
}

pub fn inspect_all(
    places: &[Place],
    shell: Option<&ShellHost>,
    enabled: &BTreeSet<String>,
) -> Vec<Found> {
    let none = CapSet::new();
    let caps = shell.map_or(&none, |shell| &shell.caps);
    let mut found = Vec::new();
    for place in places {
        for directory in directories_of(&place.plugins_dir) {
            let inspected = inspect(&directory, &place.receipts_dir);
            found.push(describe(inspected, place.scope, caps, enabled));
        }
    }
    found
}

fn describe(
    inspected: Inspected,
    scope: Scope,
    caps: &CapSet,
    enabled: &BTreeSet<String>,
) -> Found {
    let blank = |id: String, status, findings| Entry {
        enabled: enabled.contains(&id),
        id,
        scope,
        version: None,
        status,
        missing: Vec::new(),
        findings,
    };
    match inspected {
        Inspected::Plugin(plugin) => {
            let mut entry = blank(plugin.id.clone(), Status::Ready, Vec::new());
            entry.version = Some(plugin.version.clone());
            if let Verdict::Incompatible { missing } = compatibility(&plugin.manifest, caps) {
                entry.status = Status::Incompatible;
                entry.missing = missing.iter().map(|cap| cap.name().to_owned()).collect();
            }
            Found {
                entry,
                plugin: Some(*plugin),
            }
        }
        Inspected::LeftOut {
            id,
            receipt,
            findings,
        } => {
            let status = if receipt {
                Status::Modified
            } else {
                Status::Unknown
            };
            let ids = findings.iter().map(|item| item.id.name()).collect();
            Found {
                entry: blank(id, status, ids),
                plugin: None,
            }
        }
    }
}
