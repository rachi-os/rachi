//! `--from-snapshot`: ask the snapshot layer to make the snapshot taken
//! before the run the root of the next start. The running root is not
//! touched.

use std::str::FromStr;

use rachi_host::Host;
use rachi_snap::{RollbackOutcome, SnapshotFs, SnapshotId};
use serde_json::json;

use crate::error::{ApplyError, Result};
use crate::record::Record;
use crate::snapshot::SnapshotMethod;
use crate::undo::{UndoMethod, UndoReport, UndoStep};

const ROOT: &str = "root";

/// Only the snapshots of `OurBtrfs` are ours to roll back (`SnapshotFs::
/// rollback`, the call of `rachi snap` and `rachi tx rollback`). A snapshot
/// of snapper's is in the administrator's layout of subvolumes, whose
/// rollback is theirs to make, so that case is refused and the record way
/// stays.
pub(crate) fn run(
    host: &mut dyn Host,
    snapshots: &dyn SnapshotFs,
    record: &Record,
    step: &UndoStep<'_>,
) -> Result<UndoReport> {
    let unavailable = |why: &str| ApplyError::SnapshotUndoUnavailable(why.to_owned());
    let Some(kept) = record.snapshots(host)? else {
        return Err(unavailable("the record has no snapshot of the root"));
    };
    match kept.method {
        SnapshotMethod::OurBtrfs => {}
        SnapshotMethod::SnapperRoot => {
            return Err(unavailable(
                "the snapshot is snapper's: its rollback depends on the layout of the \
                 administrator's subvolumes, so undo from the record instead",
            ));
        }
        SnapshotMethod::None => {
            return Err(unavailable("no snapshot was taken; undo from the record"));
        }
    }
    let Some(root) = kept.taken.iter().find(|taken| taken.config == ROOT) else {
        return Err(unavailable("the record has no snapshot of the root"));
    };
    let id =
        SnapshotId::from_str(&root.id).map_err(|error| ApplyError::Snapshot(error.to_string()))?;
    step.reversing(host, &json!({ "snapshot_rollback": root.id }))?;
    let outcome = snapshots
        .rollback(&id)
        .map_err(|error| ApplyError::Snapshot(error.to_string()))?;
    Ok(UndoReport {
        record: record.dir().to_string_lossy().into_owned(),
        method: UndoMethod::Snapshot,
        reversed: vec![format!("{id} is the root of the next start")],
        left: Vec::new(),
        reboot_required: outcome == RollbackOutcome::NeedsReboot,
    })
}
