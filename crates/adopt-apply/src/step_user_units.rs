//! The step `enable_user_units`: a user unit that is not enabled for every
//! user (`systemctl --global`) is enabled and recorded, so undo disables
//! exactly those.

use rachi_host::Host;
use serde_json::{Value, json};

use crate::error::Result;
use crate::step_run::StepRun;

pub(crate) fn run(host: &mut dyn Host, run: &StepRun<'_>, units: &[String]) -> Result<Value> {
    let mut enabled = Vec::new();
    let mut already = Vec::new();
    for unit in units {
        if is_enabled(host, unit)? {
            already.push(unit);
            continue;
        }
        run.progress(host, json!({ "enabled_user_unit": unit }))?;
        let argv = ["systemctl", "--global", "enable", unit.as_str()];
        host.run(&argv, None)?.checked(&argv)?;
        enabled.push(unit);
    }
    Ok(json!({ "enabled": enabled, "already_enabled": already }))
}

pub(crate) fn is_enabled(host: &mut dyn Host, unit: &str) -> Result<bool> {
    Ok(host
        .query(&["systemctl", "--global", "is-enabled", unit])?
        .success())
}
