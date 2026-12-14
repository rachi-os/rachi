//! `rachi plugin install` and `rachi plugin update`: a plugin from a package of our repository
//! (ADR-0038). The source is checked first, so a foreign one is refused before anything is read.

use std::path::Path;

use rachi_agent::{AgentError, Report};
use rachi_plugin::change::{self, Changed, Downgrade};
use rachi_plugin::install::{self, check_source};
use serde_json::Value;

use super::transaction::{Action, layout_of, report, user};
use crate::Environment;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Put {
    Install,
    Update,
}

pub fn run(
    put: Put,
    source: &Path,
    policy: Downgrade,
    dry_run: bool,
    environment: &Environment,
) -> Result<Report<Value>, AgentError> {
    let user = user(environment)?;
    let layout = layout_of(&user);
    check_source(source, &environment.system.plugin_packages_dir())
        .map_err(install::InstallError::into_agent_error)?;
    let changed: Result<Changed, _> = match (put, dry_run) {
        (Put::Install, true) => change::check_install(source, &layout),
        (Put::Update, true) => change::check_update_with_policy(source, &layout, policy),
        (Put::Install, false) => install::install(source, &layout).map(|installed| Changed {
            id: installed.id,
            version: Some(installed.version),
            replaced: None,
            changed: true,
        }),
        (Put::Update, false) => {
            change::update_with_policy(source, &layout, policy, &mut |_| Ok(()))
        }
    };
    let changed = changed.map_err(install::InstallError::into_agent_error)?;
    let action = match put {
        Put::Install => Action::Install,
        Put::Update => Action::Update,
    };
    report(action, changed, dry_run, &user)
}
