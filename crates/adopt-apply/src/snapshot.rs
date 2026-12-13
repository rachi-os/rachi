//! The snapshots of the root and `/home` before the first change.

use adopt_plan::SnapshotKind;
use rachi_host::Host;
use rachi_paths::SystemPaths;
use rachi_snap::{ConfigId, Meta, SnapKind, SnapshotFs, Timestamp};
use serde::{Deserialize, Serialize};

use crate::error::{ApplyError, Result};
use crate::record::Record;

const ROOT: &str = "root";
const HOME: &str = "home";
const META_RUN: &str = "rachi-adopt";

/// How the snapshots were taken: what undo has to use to go back to them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotMethod {
    /// `snapper create --type pre` on the administrator's configurations.
    SnapperRoot,
    /// Read-only btrfs snapshots through `rachi-snap`.
    OurBtrfs,
    /// Nothing could be taken; undo works from the record alone.
    None,
}

impl From<SnapshotKind> for SnapshotMethod {
    fn from(kind: SnapshotKind) -> Self {
        match kind {
            SnapshotKind::SnapperRoot => Self::SnapperRoot,
            SnapshotKind::OurBtrfs => Self::OurBtrfs,
            SnapshotKind::None => Self::None,
        }
    }
}

/// One snapshot taken: the configuration (`root`, `home`) and the id as
/// `<config>/<key>`, the form `rachi-snap` reads back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TakenSnapshot {
    pub config: String,
    pub id: String,
}

/// The content of `snapshots.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotRecord {
    pub method: SnapshotMethod,
    pub taken: Vec<TakenSnapshot>,
}

impl Record {
    /// What `snapshots.json` says; `None` before the snapshot step ran.
    pub fn snapshots(&self, host: &mut dyn Host) -> Result<Option<SnapshotRecord>> {
        match host.read(&self.snapshots_path())? {
            Some(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
            None => Ok(None),
        }
    }

    /// Takes the snapshots of `kind`, writing `snapshots.json` after each,
    /// so a snapshot that exists is in the record even when the next fails.
    pub fn take_snapshots(
        &self,
        host: &mut dyn Host,
        snapshots: &dyn SnapshotFs,
        paths: &SystemPaths,
        kind: SnapshotKind,
        started: Timestamp,
    ) -> Result<SnapshotRecord> {
        let mut record = SnapshotRecord {
            method: kind.into(),
            taken: Vec::new(),
        };
        self.save_snapshots(host, &record)?;
        let description = format!("rachi adopt {started}");
        let configs: &[&str] = &[ROOT, HOME];
        for config in configs {
            let id = match kind {
                SnapshotKind::SnapperRoot => snapper_pre(host, paths, config, &description)?,
                SnapshotKind::OurBtrfs => our_btrfs(snapshots, config, &self.stamp())?,
                SnapshotKind::None => None,
            };
            if let Some(id) = id {
                record.taken.push(TakenSnapshot {
                    config: (*config).to_owned(),
                    id,
                });
                self.save_snapshots(host, &record)?;
            }
        }
        Ok(record)
    }

    fn save_snapshots(&self, host: &mut dyn Host, record: &SnapshotRecord) -> Result<()> {
        self.write(host, "snapshots.json", &serde_json::to_vec_pretty(record)?)
    }
}

/// A pre snapshot in the administrator's own configuration. `root` is always
/// asked; any other configuration only when the administrator has one.
fn snapper_pre(
    host: &mut dyn Host,
    paths: &SystemPaths,
    config: &str,
    description: &str,
) -> Result<Option<String>> {
    if config != ROOT && !host.exists(&paths.snapper_config(config))? {
        return Ok(None);
    }
    let argv = [
        "snapper",
        "--config",
        config,
        "create",
        "--type",
        "pre",
        "--print-number",
        "--description",
        description,
    ];
    let output = host.run(&argv, None)?.checked(&argv)?;
    let number = output.stdout_text().trim().to_owned();
    if number.is_empty() || !number.chars().all(|digit| digit.is_ascii_digit()) {
        return Err(ApplyError::Snapshot(format!(
            "snapper printed `{number}` instead of the number of the snapshot of {config}"
        )));
    }
    Ok(Some(format!("{config}/{number}")))
}

/// A snapshot of one of our configurations, when the file system has it.
fn our_btrfs(snapshots: &dyn SnapshotFs, config: &str, stamp: &str) -> Result<Option<String>> {
    let config = ConfigId::new(config);
    let known = snapshots
        .configs()
        .map_err(|error| ApplyError::Snapshot(error.to_string()))?;
    if !known.contains(&config) {
        return Ok(None);
    }
    let meta = Meta::from([(META_RUN.to_owned(), stamp.to_owned())]);
    let id = snapshots
        .create(&config, SnapKind::Single, &meta)
        .map_err(|error| ApplyError::Snapshot(error.to_string()))?;
    Ok(Some(id.to_string()))
}
