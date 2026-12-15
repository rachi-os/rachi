//! `rachi plugin loads`: what the shell host runs when it starts and whenever a `revision.json` changes
//! (05.3). It reads both places, makes a new generation `g<N>` when a revision moved, and prints the QML
//! files of the enabled, loadable plugins by their path in the newest generation, with the files the
//! host must watch. `--release <N>` removes an old generation once the host no longer uses it.
//!
//! One run is one command: the state of the generations lives in the loads directory
//! (`Generations::open`), so the host needs no daemon of its own.

use std::collections::BTreeSet;
use std::path::PathBuf;

use rachi_agent::{AgentError, Report};
use rachi_plugin::generations::Generations;
use rachi_plugin::installed::{InstalledPlugin, Scan};
use rachi_plugin::loads::{qml_entries, revision_key};
use rachi_plugin::revision::{self, PlaceState};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use super::enable::enabled_ids;
use super::inventory::{Place, Status, inspect_all, places};
use super::shell::enabled_shell;
use super::user_paths;
use crate::Environment;

/// One QML file the host loads.
#[derive(Serialize, JsonSchema)]
pub struct Entry {
    pub plugin: String,
    /// The extension point (`bar-widget`, `desktop-widget`, ...).
    pub point: String,
    /// The file, inside the generation directory.
    pub file: String,
}

/// What the command prints.
#[derive(Serialize, JsonSchema)]
pub struct Loads {
    /// The number of the newest generation.
    pub generation: u64,
    /// A generation was made by this run.
    pub changed: bool,
    /// The `revision.json` files that exist; a change of one makes the host run this again.
    pub watch: Vec<String>,
    /// Some `revision.json` does not exist yet, and a file watch cannot see one appear: the host asks again
    /// from time to time until this is false.
    pub pending: bool,
    /// The ids of the plugins in the generation, in load order.
    pub plugins: Vec<String>,
    pub entries: Vec<Entry>,
    /// The generations this run removed.
    pub released: Vec<u64>,
}

struct Trusted {
    state: PlaceState,
    place: Place,
}

fn loadable(
    environment: &Environment,
    trusted: &[Trusted],
    enabled: &BTreeSet<String>,
) -> Result<Vec<InstalledPlugin>, AgentError> {
    let user = user_paths(environment);
    let mut host = environment.reader();
    let shell = enabled_shell(&mut host, &environment.system, user.as_ref())?;
    let usable: Vec<Place> = trusted
        .iter()
        .filter(|place| !matches!(place.state, PlaceState::Unknown(_)))
        .map(|place| Place {
            scope: place.place.scope,
            plugins_dir: place.place.plugins_dir.clone(),
            receipts_dir: place.place.receipts_dir.clone(),
        })
        .collect();
    let mut seen = BTreeSet::new();
    Ok(inspect_all(&usable, shell.as_ref(), enabled)
        .into_iter()
        .filter(|found| found.entry.status == Status::Ready && found.entry.enabled)
        .filter_map(|found| found.plugin)
        .filter(|plugin| seen.insert(plugin.id.clone()))
        .collect())
}

pub fn run(release: &[u64], environment: &Environment) -> Result<Report<Value>, AgentError> {
    let user = user_paths(environment);
    let loads_dir = user
        .as_ref()
        .and_then(|paths| paths.plugin_loads_dir())
        .ok_or_else(|| AgentError::invalid_input("there is no session runtime directory"))?;
    let revision_files: Vec<PathBuf> = [
        user.as_ref().map(|paths| paths.plugin_revision_file()),
        Some(environment.system.plugin_revision_file()),
    ]
    .into_iter()
    .flatten()
    .collect();
    let trusted: Vec<Trusted> = places(user.as_ref(), &environment.system)
        .into_iter()
        .zip(&revision_files)
        .map(|(place, file)| Trusted {
            state: revision::read(file),
            place,
        })
        .collect();
    let states: Vec<PlaceState> = trusted.iter().map(|place| place.state.clone()).collect();
    let enabled = enabled_ids(user.as_ref()).unwrap_or_default();
    let plugins = loadable(environment, &trusted, &enabled)?;

    let mut generations = Generations::open(&loads_dir).map_err(AgentError::internal)?;
    let scan = Scan {
        loaded: plugins,
        findings: Vec::new(),
    };
    let changed = generations
        .advance(revision_key(&states), &scan)
        .map_err(AgentError::internal)?
        .is_some();
    let mut released = Vec::new();
    for number in release {
        if generations.release(*number).map_err(AgentError::internal)? {
            released.push(*number);
        }
    }
    let generation = generations
        .current()
        .ok_or_else(|| AgentError::internal("no generation was made"))?;
    let entries: Vec<Entry> = scan
        .loaded
        .iter()
        .flat_map(|plugin| {
            let root = generations.path_of(generation, &plugin.id);
            qml_entries(&plugin.manifest)
                .into_iter()
                .map(move |(point, file)| Entry {
                    plugin: plugin.id.clone(),
                    point: point.to_owned(),
                    file: root.join(file).display().to_string(),
                })
        })
        .collect();
    let report = Loads {
        generation,
        changed,
        watch: revision_files
            .iter()
            .zip(&states)
            .filter(|(_, state)| !matches!(state, PlaceState::Absent))
            .map(|(file, _)| file.display().to_string())
            .collect(),
        pending: states
            .iter()
            .any(|state| matches!(state, PlaceState::Absent)),
        plugins: scan.loaded.iter().map(|plugin| plugin.id.clone()).collect(),
        entries,
        released,
    };
    let text = format!(
        "generation g{generation}: {} plugin(s), {} file(s)",
        report.plugins.len(),
        report.entries.len()
    );
    let data = serde_json::to_value(&report).map_err(AgentError::internal)?;
    Ok(Report::ok(data, text))
}
