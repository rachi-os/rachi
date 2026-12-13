//! Doubles shared by the doctor's test files.

use std::path::PathBuf;

use rachi_snap::caps::CapSet;
use rachi_snap::{
    Change, ConfigId, Meta, MountPoint, RollbackOutcome, Settled, SnapKind, Snapshot, SnapshotFs,
    SnapshotId, Usage,
};

/// A snapshot store that has what a test gives it and nothing else.
pub struct Bare {
    caps: CapSet,
    configs: Vec<ConfigId>,
    usage: Usage,
}

impl Bare {
    pub fn new(configs: Vec<ConfigId>, used: u64, limit: Option<u64>) -> Self {
        Self {
            caps: CapSet::of(&[]),
            configs,
            usage: Usage {
                used,
                free: 0,
                limit,
            },
        }
    }
}

impl SnapshotFs for Bare {
    fn module(&self) -> &'static str {
        "fs.bare"
    }

    fn caps(&self) -> &CapSet {
        &self.caps
    }

    fn configs(&self) -> rachi_snap::Result<Vec<ConfigId>> {
        Ok(self.configs.clone())
    }

    fn create(&self, _: &ConfigId, _: SnapKind, _: &Meta) -> rachi_snap::Result<SnapshotId> {
        unreachable!("a check takes no snapshot")
    }

    fn list(&self, _: &ConfigId) -> rachi_snap::Result<Vec<Snapshot>> {
        Ok(Vec::new())
    }

    fn diff(&self, _: &SnapshotId, _: &SnapshotId) -> rachi_snap::Result<Vec<Change>> {
        Ok(Vec::new())
    }

    fn delete(&self, _: &SnapshotId) -> rachi_snap::Result<()> {
        unreachable!("a check deletes no snapshot")
    }

    fn mark(&self, _: &SnapshotId, _: &str, _: Option<&str>) -> rachi_snap::Result<()> {
        unreachable!("a check marks no snapshot")
    }

    fn mount_ro(&self, _: &SnapshotId) -> rachi_snap::Result<MountPoint> {
        unreachable!("a check mounts no snapshot")
    }

    fn rollback(&self, _: &SnapshotId) -> rachi_snap::Result<RollbackOutcome> {
        unreachable!("a check rolls nothing back")
    }

    fn restore_files(&self, _: &SnapshotId, _: &[PathBuf]) -> rachi_snap::Result<()> {
        unreachable!("a check restores no file")
    }

    fn usage(&self, _: &ConfigId) -> rachi_snap::Result<Usage> {
        Ok(self.usage)
    }

    fn descent(&self, _: &ConfigId) -> rachi_snap::Result<rachi_snap::Descent> {
        Ok(rachi_snap::Descent::default())
    }

    fn settle(&self) -> rachi_snap::Result<Settled> {
        Ok(Settled::Nothing)
    }
}
