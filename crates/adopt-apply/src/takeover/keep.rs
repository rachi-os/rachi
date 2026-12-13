//! The step `keep_their_loader_entry`: the boot menu as it is goes into the
//! record. Nothing of theirs is edited or deleted; undo puts the order back
//! from this copy.

use adopt_plan::Bootloader;
use rachi_host::Host;
use serde_json::{Value, json};

use super::boot_state::BootState;
use crate::error::Result;
use crate::step_run::StepRun;

pub(crate) fn run(host: &mut dyn Host, run: &StepRun<'_>, loader: Bootloader) -> Result<Value> {
    let state = BootState::read(host)?;
    state.keep(host, run.record)?;
    Ok(json!({ "loader": loader, "boot_order": state.order, "entries": state.entries.len() }))
}
