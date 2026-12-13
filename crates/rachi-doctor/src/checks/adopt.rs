use rachi_snap::ConfigId;
use rachi_state::installed_record;
use serde::Deserialize;

use crate::{Check, CheckError, Context, Finding, Severity};

pub const NO_ENCRYPTION: &str = "adopt.no_encryption";
pub const NO_ROOT_SNAPSHOTS: &str = "adopt.no_root_snapshots";
pub const FOREIGN_BOOTLOADER: &str = "adopt.foreign_bootloader";

const LIST_ROOT: &[&str] = &[
    "findmnt",
    "--json",
    "--nofsroot",
    "--output",
    "FSTYPE,OPTIONS,SOURCE",
];
const LIST_DEVICE_CHAIN: &[&str] = &["lsblk", "--inverse", "--noheadings", "--output", "TYPE"];
const ENCRYPTED_TYPE: &str = "crypt";
const SNAPSHOT_FS: &str = "btrfs";
/// The subvolume the installer mounts as the root (02.2); a root of another
/// name is not one the snapshot layer can roll back.
const ROOT_SUBVOLUME: &str = "@";

/// Whether the system was taken over in place by `rachi adopt`.
///
/// The checks that rest on the installer's layout (the boot partition, the
/// snapshots of the root) ask this first: on such a system a missing
/// guarantee is a fact [`Adopted`] reports once, not a failure.
pub fn is_adopted(context: &mut Context) -> bool {
    installed_record(&mut *context.host, context.paths).is_some_and(|install| install.is_adopted())
}

/// Whether this is an adopted system without root snapshots: the checks
/// about snapshots, transactions and rollbacks have nothing to look at
/// there, and [`Adopted`] says why in one `adopt.no_root_snapshots`.
pub fn adopted_without_snapshots(context: &mut Context) -> Result<bool, CheckError> {
    Ok(is_adopted(context) && !has_root_config(context))
}

/// Whether the snapshot layer has a configuration for the root. On an
/// adopted system a layer that cannot answer (the tool of a file system the
/// root is not on) is the same as having none.
fn has_root_config(context: &mut Context) -> bool {
    context
        .fs
        .configs()
        .is_ok_and(|configs| configs.contains(&ConfigId::root()))
}

#[derive(Deserialize)]
struct MountListing {
    filesystems: Vec<Mount>,
}

#[derive(Deserialize)]
struct Mount {
    fstype: String,
    options: String,
    source: String,
}

impl Mount {
    fn subvolume(&self) -> Option<&str> {
        self.options
            .split(',')
            .find_map(|option| option.strip_prefix("subvol="))
            .map(|path| path.trim_start_matches('/'))
    }
}

/// What an adopted system does not promise, said once and never as a
/// failure: the disk and the boot loader were there before RachiOS, and
/// `rachi adopt` neither repartitions nor re-encrypts a running root.
///
/// A system that was not adopted has nothing to say here.
pub struct Adopted;

impl Adopted {
    fn root_mount(context: &mut Context) -> Result<Mount, CheckError> {
        let target = context.paths.root().to_string_lossy().into_owned();
        let mut argv = LIST_ROOT.to_vec();
        argv.push(&target);
        let output = context.host.query(&argv)?.checked(&argv)?;
        let listing: MountListing = serde_json::from_str(&output.stdout_text())
            .map_err(|cause| CheckError::new(format!("{}: {cause}", argv.join(" "))))?;
        listing
            .filesystems
            .into_iter()
            .next()
            .ok_or_else(|| CheckError::new(format!("{}: no file system is listed", argv.join(" "))))
    }

    /// Whether a layer of encryption lies under the device the root is on.
    fn is_encrypted(context: &mut Context, source: &str) -> Result<bool, CheckError> {
        let mut argv = LIST_DEVICE_CHAIN.to_vec();
        argv.push(source);
        let output = context.host.query(&argv)?.checked(&argv)?;
        Ok(output
            .stdout_text()
            .lines()
            .any(|kind| kind.trim() == ENCRYPTED_TYPE))
    }
}

impl Check for Adopted {
    fn id(&self) -> &'static str {
        "adopt"
    }

    fn run(&self, context: &mut Context) -> Result<Vec<Finding>, CheckError> {
        if !is_adopted(context) {
            return Ok(Vec::new());
        }
        let mount = Self::root_mount(context)?;
        let mut findings = Vec::new();
        if !Self::is_encrypted(context, &mount.source)? {
            findings.push(Finding {
                id: NO_ENCRYPTION,
                severity: Severity::Warning,
                evidence: "the root is not encrypted; adopt does not encrypt a running root"
                    .to_owned(),
                fix: None,
            });
        }
        let ours = mount.fstype == SNAPSHOT_FS && mount.subvolume() == Some(ROOT_SUBVOLUME);
        if !ours || !has_root_config(context) {
            findings.push(Finding {
                id: NO_ROOT_SNAPSHOTS,
                severity: Severity::Info,
                evidence: format!(
                    "the root is {} on `{}`, not btrfs with the subvolume `{ROOT_SUBVOLUME}` and a \
                     snapshot configuration: the root is not snapshotted and cannot be rolled \
                     back; packages and configuration are rolled back from the adopt record",
                    mount.fstype,
                    mount.subvolume().unwrap_or("its top level")
                ),
                fix: None,
            });
        }
        findings.push(Finding {
            id: FOREIGN_BOOTLOADER,
            severity: Severity::Info,
            evidence: "the boot loader is the one the system had: the boot counter and the last \
                       good entry are off, and the boot partition is not checked"
                .to_owned(),
            fix: None,
        });
        Ok(findings)
    }
}
