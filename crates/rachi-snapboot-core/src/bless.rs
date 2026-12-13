//! The confirmation of a start: the system came up and was found sound.

use rachi_agent::AgentError;
use rachi_doctor::checks::{self, NO_CONFIG};
use rachi_doctor::{Check, Context, Severity};
use rachi_host::{Host, Result};
use rachi_paths::SystemPaths;
use rachi_snap::btrfs::good::GOOD_MARK;
use rachi_snap::{ConfigId, Meta, SnapKind, Snapshot, SnapshotFs, SnapshotId};

use crate::counting;

/// A snapshot with this mark is never removed by itself.
pub const PIN_MARK: &str = "rachi-pin";
/// The one before the last stays: the last may have been taken of a system
/// whose fault shows only at the next start.
const KEPT: usize = 2;

/// The value of a mark that is there.
pub const YES: &str = "true";

/// Puts the counter back; `false` when there was nothing to do: the counter
/// is full, or the system runs from a snapshot, where a start says nothing
/// about the usual system.
pub fn confirm<H: Host>(host: &mut H, paths: &SystemPaths) -> Result<bool> {
    if host.exists(&paths.snapboot_flag())? {
        return Ok(false);
    }
    let boot = counting::boot_partition(host, paths)?;
    counting::confirm(host, &boot)
}

/// Whether a snapshot carries the mark.
pub fn marked(snapshot: &Snapshot, mark: &str) -> bool {
    snapshot.meta.get(mark).is_some_and(|value| value == YES)
}

/// The critical findings about the system: one is enough for it not to be
/// kept as good. They do not take the confirmation away: a full disk is no
/// reason to start from a snapshot.
///
/// A system without the snapshot configuration of the root (an adopted one
/// that keeps its own layout) is a known state, not a failure: it is named
/// here, so that no snapshot is tried. A configuration that cannot be read
/// is not named: the snapshot then fails loudly.
pub fn faults(
    host: &mut dyn Host,
    paths: &SystemPaths,
    snapshots: &dyn SnapshotFs,
    checks: &[Box<dyn Check>],
) -> Vec<&'static str> {
    let mut context = Context::new(host, paths, snapshots);
    let mut found: Vec<&'static str> = rachi_doctor::run(checks, &mut context, false)
        .findings
        .iter()
        .filter(|finding| finding.severity == Severity::Critical)
        .map(|finding| finding.id)
        .collect();
    let without_root = snapshots
        .configs()
        .is_ok_and(|configs| !configs.contains(&ConfigId::root()));
    if without_root && !found.contains(&NO_CONFIG) {
        found.push(NO_CONFIG);
    }
    found
}

/// [`faults`] by every check there is.
pub fn all_faults(
    host: &mut dyn Host,
    paths: &SystemPaths,
    snapshots: &dyn SnapshotFs,
) -> Vec<&'static str> {
    faults(host, paths, snapshots, &checks::all())
}

/// Keeps the running system as the last good one.
pub fn mark_good(snapshots: &dyn SnapshotFs) -> std::result::Result<SnapshotId, AgentError> {
    let meta = Meta::from([(GOOD_MARK.to_owned(), YES.to_owned())]);
    snapshots.create(&ConfigId::root(), SnapKind::Single, &meta)
}

/// Lets go of the older good snapshots and names them. Only after the last
/// good image was renewed: until then that image holds the kernel of an
/// older one.
pub fn let_go_of_older(
    snapshots: &dyn SnapshotFs,
) -> std::result::Result<Vec<SnapshotId>, AgentError> {
    let config = ConfigId::root();
    let good: Vec<Snapshot> = snapshots
        .list(&config)?
        .into_iter()
        .filter(|snapshot| marked(snapshot, GOOD_MARK) && !marked(snapshot, PIN_MARK))
        .collect();
    let mut removed = Vec::new();
    for old in &good[..good.len().saturating_sub(KEPT)] {
        snapshots.delete(&old.id)?;
        removed.push(old.id.clone());
    }
    Ok(removed)
}
