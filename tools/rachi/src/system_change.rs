//! A change of a file of the system's configuration: under the guard of
//! `rachi-tx`, and in the open transaction when there is one.

use std::path::Path;

use rachi_agent::AgentError;
use rachi_snap::ConfigId;
use rachi_tx::{Condition, Transactions};

use crate::Environment;

/// The file joins the open transaction before it is written, so that a
/// rollback takes the change back.
pub fn guard_system(environment: &Environment, file: &Path) -> Result<(), AgentError> {
    let snapshots = environment.snapshots()?;
    let transactions = Transactions::new(&*snapshots, environment.host()?, &environment.system);
    transactions.guard_mutation()?;
    if matches!(transactions.condition()?, Condition::Open(_)) {
        transactions.track(&ConfigId::root(), &[file.to_path_buf()])?;
    }
    Ok(())
}
