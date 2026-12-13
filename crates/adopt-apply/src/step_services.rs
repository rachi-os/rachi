//! The step `enable_services`: a unit that was not enabled is enabled and
//! recorded, so undo disables exactly those.

use rachi_host::Host;
use serde_json::{Value, json};

use crate::error::Result;
use crate::step_run::StepRun;

pub(crate) fn run(host: &mut dyn Host, run: &StepRun<'_>, units: &[String]) -> Result<Value> {
    let mut enabled = Vec::new();
    let mut already = Vec::new();
    for unit in units {
        if host.query(&["systemctl", "is-enabled", unit])?.success() {
            already.push(unit);
            continue;
        }
        run.progress(host, json!({ "enabled_service": unit }))?;
        let argv = ["systemctl", "enable", unit.as_str()];
        host.run(&argv, None)?.checked(&argv)?;
        enabled.push(unit);
    }
    Ok(json!({ "enabled": enabled, "already_enabled": already }))
}
