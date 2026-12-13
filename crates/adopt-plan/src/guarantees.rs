//! The table of guarantees: what RachiOS promises and what holds on this
//! machine (spec 02.6, "План").

use crate::facts::{AdoptFacts, Bootloader, RootFilesystem};
use crate::takeover::BootDecision;
use crate::types::{Guarantee, GuaranteeId};

/// The subvolumes of our layout (spec 02.2). Root snapshots and root
/// rollback are promised only where all of them exist under these names.
pub const OUR_SUBVOLUMES: &[&str] = &["@", "@home", "@snapshots"];

pub(crate) fn has_our_layout(facts: &AdoptFacts) -> bool {
    facts.root.filesystem == RootFilesystem::Btrfs
        && OUR_SUBVOLUMES
            .iter()
            .all(|name| facts.root.subvolumes.iter().any(|found| found == name))
}

pub(crate) fn table(facts: &AdoptFacts, bootloader: &BootDecision) -> Vec<Guarantee> {
    vec![
        encryption(facts),
        root_snapshots(facts),
        package_rollback(),
        boot_counter(facts, bootloader),
        secure_boot_keys(facts),
    ]
}

fn row(id: GuaranteeId, what: &str, holds: bool, why: impl Into<String>) -> Guarantee {
    Guarantee {
        id,
        what: what.to_owned(),
        holds,
        why: why.into(),
    }
}

fn encryption(facts: &AdoptFacts) -> Guarantee {
    let what = "the disk is encrypted";
    if facts.root.on_luks {
        row(
            GuaranteeId::Encryption,
            what,
            true,
            "the root sits on LUKS; it is kept as it is and never converted",
        )
    } else {
        row(
            GuaranteeId::Encryption,
            what,
            false,
            "the root is not encrypted; adopt never encrypts a disk, so this is a warning only",
        )
    }
}

fn root_snapshots(facts: &AdoptFacts) -> Guarantee {
    let what = "snapshots and rollback of the root";
    let (holds, why) = match facts.root.filesystem {
        RootFilesystem::Btrfs if has_our_layout(facts) => (
            true,
            "the root is btrfs with our subvolumes @, @home and @snapshots".to_owned(),
        ),
        RootFilesystem::Btrfs => (
            false,
            format!(
                "the root is btrfs but its subvolumes ({}) are not ours (@, @home, @snapshots); \
                 a foreign layout is not converted, so packages and configs are rolled back \
                 from the record",
                subvolume_list(&facts.root.subvolumes)
            ),
        ),
        other => (
            false,
            format!(
                "the root is {}, not btrfs; packages and configs are rolled back from the record",
                filesystem_name(other)
            ),
        ),
    };
    row(GuaranteeId::RootSnapshots, what, holds, why)
}

fn package_rollback() -> Guarantee {
    row(
        GuaranteeId::PackageRollback,
        "rollback of packages and configs from the record",
        true,
        "the record in /var/lib/rachi/adopt keeps the packages before and a copy of every replaced file",
    )
}

fn boot_counter(facts: &AdoptFacts, bootloader: &BootDecision) -> Guarantee {
    let what = "boot counter, snapshot boot entries and the last good entry";
    let loader = match facts.boot.bootloader {
        Bootloader::Grub => "GRUB",
        Bootloader::SystemdBoot => "systemd-boot",
        Bootloader::Limine => "Limine",
        Bootloader::Unknown => "an unknown boot loader",
    };
    match bootloader {
        BootDecision::Takeover => row(
            GuaranteeId::BootCounter,
            what,
            true,
            format!(
                "Limine and a UKI are put beside their boot loader ({loader}), which stays as a                  fallback entry; the counter and the last good entry are on"
            ),
        ),
        BootDecision::KeepTheirs { reason } => row(
            GuaranteeId::BootCounter,
            what,
            false,
            format!(
                "the boot loader stays theirs ({loader}): {reason}; snapboot and the counter                  are off on an adopted system"
            ),
        ),
    }
}

fn secure_boot_keys(facts: &AdoptFacts) -> Guarantee {
    let why = if facts.secure_boot {
        "Secure Boot is on; its keys are never replaced"
    } else {
        "Secure Boot is off; keys are never created or replaced"
    };
    row(
        GuaranteeId::SecureBootKeys,
        "Secure Boot keys are left alone",
        true,
        why,
    )
}

fn filesystem_name(filesystem: RootFilesystem) -> &'static str {
    match filesystem {
        RootFilesystem::Btrfs => "btrfs",
        RootFilesystem::Ext4 => "ext4",
        RootFilesystem::Xfs => "xfs",
        RootFilesystem::Other => "another file system",
    }
}

fn subvolume_list(subvolumes: &[String]) -> String {
    if subvolumes.is_empty() {
        "none found".to_owned()
    } else {
        subvolumes.join(" ")
    }
}
