//! The step `put_ours_first`: the only change of the firmware's boot order.
//! It comes last, so a run that stops earlier leaves their loader the default.

use rachi_host::Host;
use serde_json::{Value, json};

use super::boot_state::BootState;
use super::failure;
use crate::error::Result;
use crate::step_run::StepRun;

pub(crate) fn run(host: &mut dyn Host, run: &StepRun<'_>) -> Result<Value> {
    let before = BootState::kept(host, run.record)?
        .ok_or_else(|| failure("put ours first", "the record has no copy of the boot menu"))?;
    let now = BootState::read(host)?;
    let ours = now
        .ours_since(&before)
        .first()
        .map(|entry| entry.number.clone())
        .ok_or_else(|| failure("put ours first", "the firmware has no entry of ours"))?;
    let others = now.order.iter().filter(|number| **number != ours).cloned();
    let order: Vec<String> = std::iter::once(ours.clone()).chain(others).collect();
    run.progress(
        host,
        json!({ "boot_order_changed": { "before": before.order } }),
    )?;
    let joined = order.join(",");
    let argv = ["efibootmgr", "--boot-order", joined.as_str()];
    host.run(&argv, None)?.checked(&argv)?;
    Ok(json!({ "boot_order": order }))
}
