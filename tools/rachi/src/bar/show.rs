//! `rachi bar show`: what the shell asks at start to draw the bar (spec 05.10): the look and the
//! lanes as the layers give them, and the sockets of the daemons its modules listen to. The shell
//! holds no path of its own: where a daemon serves is known here, from `rachi-paths`.

use rachi_agent::{AgentError, Report};
use std::collections::BTreeMap;

use rachi_config::{Config, Lanes, Resolved};
use rachi_paths::UserPaths;
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use super::report::resolved;
use crate::Environment;

/// The sockets of the daemons a module of the bar subscribes to (`rachi-ipc`). Null outside a
/// session; a socket nobody serves is still named, the shell waits for it.
#[derive(Serialize, JsonSchema)]
pub struct Sources {
    /// `rachi-wmd`: workspaces, topic `wm.event`.
    pub desktop: Option<String>,
    /// `rachi-inputd`: the keyboard layout in force, topic `input.layout`.
    pub layout: Option<String>,
    /// `agentctl daemon`: the limits of AI agents, topic `agentctl.status`.
    pub agents: Option<String>,
    /// `rachi-notifyd`: do not disturb, topic `notify.event`.
    pub notify: Option<String>,
}

/// What `rachi bar show` prints.
#[derive(Serialize, JsonSchema)]
pub struct Shown {
    /// The bar as the shell draws it, with the warnings of the settings its archetype ignores and of
    /// every edit of the lanes the shell leaves out, the edits of the monitors included.
    pub resolved: Resolved,
    /// The lanes of every monitor that has an override of its own, by connector; the other monitors
    /// show the lanes of `resolved`.
    pub monitors: BTreeMap<String, Lanes>,
    pub sources: Sources,
}

fn text(path: std::path::PathBuf) -> String {
    path.display().to_string()
}

pub fn run(config: &Config, environment: &Environment) -> Result<Report<Value>, AgentError> {
    let user = UserPaths::from_env();
    let socket = |service: &str| {
        user.as_ref()
            .and_then(|user| user.socket(service))
            .map(text)
    };
    let bar = config.bar()?;
    let monitors = bar
        .monitor
        .keys()
        .map(|connector| (connector.clone(), resolved(&bar, Some(connector)).lanes))
        .collect();
    let mut main = resolved(&bar, None);
    main.warnings.extend(
        bar.undrawn(&Lanes::standard())
            .into_iter()
            .filter(|warning| warning.key.starts_with("bar.monitor.")),
    );
    let shown = Shown {
        resolved: main,
        monitors,
        sources: Sources {
            desktop: socket("wm"),
            layout: Some(text(environment.system.input_socket())),
            agents: socket("agentctl"),
            notify: socket("notify"),
        },
    };
    let look = &shown.resolved.look;
    let summary = format!("{:?} {:?} {:?}", look.preset, look.position, look.size).to_lowercase();
    let data = serde_json::to_value(&shown).map_err(AgentError::internal)?;
    Ok(Report::ok(data, summary))
}
