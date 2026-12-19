//! The answer of `plan`: what `rachi adopt --dry-run` shows and `--json`
//! prints. Field and variant names are part of that output.

use schemars::JsonSchema;
use serde::Serialize;

use crate::facts::Bootloader;
use crate::takeover::BootDecision;

/// Why a system is not adopted; the id is stable and goes to scripts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub enum RefusalId {
    /// NixOS: a declarative system is not converted in place.
    #[serde(rename = "adopt.nixos")]
    Nixos,
    /// CachyOS waits for the answer on the order of the repositories.
    #[serde(rename = "adopt.cachyos_waits")]
    CachyosWaits,
    /// Any other system that is not Arch.
    #[serde(rename = "adopt.unsupported_distribution")]
    UnsupportedDistribution,
    /// The machine already carries the install record of RachiOS.
    #[serde(rename = "adopt.already_rachios")]
    AlreadyRachios,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Refusal {
    pub id: RefusalId,
    pub reason: String,
}

/// How the root and `/home` are protected before the first change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotKind {
    /// The administrator's own snapper configuration for the root.
    SnapperRoot,
    /// A btrfs snapshot of our subvolumes, taken by us.
    OurBtrfs,
    /// Nothing can be snapshotted; undo works from the record only.
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GuaranteeId {
    Encryption,
    RootSnapshots,
    PackageRollback,
    BootCounter,
    SecureBootKeys,
}

/// One row of the table the plan shows: a promise of RachiOS and whether it
/// holds on this machine.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Guarantee {
    pub id: GuaranteeId,
    pub what: String,
    pub holds: bool,
    pub why: String,
}

/// One step of the application. The list is closed on purpose: nothing here
/// partitions, formats or encrypts, so no plan can ask for it, and the boot
/// loader is touched only by the takeover steps, which a plan carries only
/// when its decision is `takeover`. Every step is written to the journal
/// before it runs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum AdoptStep {
    /// The snapshot of the root and `/home`; absent when none can be taken.
    TakeSnapshot {
        kind: SnapshotKind,
    },
    /// The record of the packages before, the files to replace and the journal.
    WriteRecord,
    /// Sets the user's own configuration aside; nothing is deleted.
    MoveUserConfigs {
        paths: Vec<String>,
    },
    InstallPackages {
        packages: Vec<String>,
    },
    /// Adds our session beside those of the display manager that is there.
    AddSession,
    LayDefaults {
        files: Vec<String>,
    },
    EnableServices {
        units: Vec<String>,
    },
    /// Modules enabled with `rachi module enable`, as the installer does.
    EnableModules {
        modules: Vec<String>,
    },
    /// User units of our session, enabled for every user.
    EnableUserUnits {
        units: Vec<String>,
    },
    /// The last step: `mode = "adopted"`. Until it is written the machine is
    /// not RachiOS, and an interrupted run leaves no half-adopted record.
    WriteInstallToml,
    /// Takeover: their loader stays reachable as a boot entry of the
    /// firmware, behind ours; the entry and the boot order are recorded.
    KeepTheirLoaderEntry {
        loader: Bootloader,
    },
    /// Takeover: Limine goes into its own directory of the boot partition.
    InstallLimine {
        esp_mount: String,
    },
    /// Takeover: the unified kernel image of the running kernel.
    BuildUki,
    /// Takeover: the boot counter and its units (ADR-0039).
    EnableBootCounter,
    /// Takeover: the entry with its own image that the counter falls back to
    /// (ADR-0050).
    WriteLastGoodEntry,
    /// Takeover, last of its steps: ours becomes the first in the boot
    /// order, so a cut before it leaves their loader the default.
    PutOursFirst,
}

/// What `plan` decided.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum AdoptPlan {
    Refused(Refusal),
    Plan {
        packages_to_add: Vec<String>,
        files_to_replace: Vec<String>,
        /// Paths below a user's home that are set aside when they exist.
        user_configs_to_move: Vec<String>,
        /// Modules enabled with `rachi module enable`.
        modules_to_enable: Vec<String>,
        /// User units of our session enabled for every user.
        user_units_to_enable: Vec<String>,
        snapshot: SnapshotKind,
        bootloader: BootDecision,
        guarantees: Vec<Guarantee>,
        steps: Vec<AdoptStep>,
    },
}
