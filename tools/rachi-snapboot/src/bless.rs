//! The confirmation of a start: the system came up and was found sound.

use rachi_agent::AgentError;
use rachi_boot::BootLayout;
use rachi_doctor::{Check, Context, Severity, checks};
use rachi_host::{Host, HostError, Result};
use rachi_paths::SystemPaths;
use rachi_snap::btrfs::good::GOOD_MARK;
use rachi_snap::{ConfigId, Meta, SnapKind, Snapshot, SnapshotFs, SnapshotId};

use crate::counting;

/// A snapshot with this mark is never removed by itself.
pub const PIN_MARK: &str = "rachi-pin";
/// The one before the last stays: the last may have been taken of a system
/// whose fault shows only at the next start.
const KEPT: usize = 2;

const YES: &str = "true";

/// Puts the counter back; `false` when there was nothing to do: the counter
/// is full, or the system runs from a snapshot, where a start says nothing
/// about the usual system.
pub fn confirm<H: Host>(host: &mut H, paths: &SystemPaths) -> Result<bool> {
    if host.exists(&paths.snapboot_flag())? {
        return Ok(false);
    }
    let preset = host.read(&paths.kernel_preset())?.unwrap_or_default();
    let layout = BootLayout::from_preset(&String::from_utf8_lossy(&preset)).ok_or_else(|| {
        HostError::new(
            "find the boot partition",
            "the kernel preset does not tell how this system starts",
        )
    })?;
    counting::confirm(host, &paths.root().join(layout.mount))
}

fn marked(snapshot: &Snapshot, mark: &str) -> bool {
    snapshot.meta.get(mark).is_some_and(|value| value == YES)
}

/// The critical findings about the system: one is enough for it not to be
/// kept as good. They do not take the confirmation away: a full disk is no
/// reason to start from a snapshot.
pub fn faults(
    host: &mut dyn Host,
    paths: &SystemPaths,
    snapshots: &dyn SnapshotFs,
    checks: &[Box<dyn Check>],
) -> Vec<&'static str> {
    let mut context = Context::new(host, paths, snapshots);
    rachi_doctor::run(checks, &mut context, false)
        .findings
        .iter()
        .filter(|finding| finding.severity == Severity::Critical)
        .map(|finding| finding.id)
        .collect()
}

/// [`faults`] by every check there is.
pub fn all_faults(
    host: &mut dyn Host,
    paths: &SystemPaths,
    snapshots: &dyn SnapshotFs,
) -> Vec<&'static str> {
    faults(host, paths, snapshots, &checks::all())
}

/// What [`mark_good`] did.
#[derive(Debug, PartialEq, Eq)]
pub struct Marked {
    pub made: SnapshotId,
    pub removed: Vec<SnapshotId>,
}

/// Keeps the running system as the last good one and lets go of the older
/// good ones. The new one is there before an old one goes.
pub fn mark_good(snapshots: &dyn SnapshotFs) -> std::result::Result<Marked, AgentError> {
    let config = ConfigId::root();
    let meta = Meta::from([(GOOD_MARK.to_owned(), YES.to_owned())]);
    let made = snapshots.create(&config, SnapKind::Single, &meta)?;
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
    Ok(Marked { made, removed })
}
