//! The step `enable_modules`: a module that is off is turned on with `rachi
//! module enable` and recorded, so undo turns off exactly those.

use rachi_host::Host;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::error::{ApplyError, Result};
use crate::step_run::StepRun;

const LIST: [&str; 4] = ["rachi", "module", "list", "--json"];

#[derive(Deserialize)]
struct Listing {
    modules: Vec<Listed>,
}

#[derive(Deserialize)]
struct Listed {
    address: String,
    enabled: bool,
}

/// The addresses `rachi module list --json` says are enabled.
pub(crate) fn enabled_modules(host: &mut dyn Host) -> Result<Vec<String>> {
    let output = host.query(&LIST)?.checked(&LIST)?;
    let listing: Listing = serde_json::from_slice(&output.stdout)
        .map_err(|error| ApplyError::Record(format!("`rachi module list --json`: {error}")))?;
    Ok(listing
        .modules
        .into_iter()
        .filter(|listed| listed.enabled)
        .map(|listed| listed.address)
        .collect())
}

pub(crate) fn run(host: &mut dyn Host, run: &StepRun<'_>, modules: &[String]) -> Result<Value> {
    let on_now = enabled_modules(host)?;
    let mut enabled = Vec::new();
    let mut already = Vec::new();
    for module in modules {
        if on_now.contains(module) {
            already.push(module);
            continue;
        }
        run.progress(host, json!({ "enabled_module": module }))?;
        let argv = ["rachi", "module", "enable", module.as_str()];
        host.run(&argv, None)?.checked(&argv)?;
        enabled.push(module);
    }
    Ok(json!({ "enabled": enabled, "already_enabled": already }))
}
