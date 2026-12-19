//! The pure function: facts and wishes in, plan or refusal out.

use crate::facts::{AdoptFacts, OsRelease};
use crate::guarantees::{has_our_layout, table};
use crate::takeover::{BootDecision, decide, takeover_packages};
use crate::types::{AdoptPlan, AdoptStep, Refusal, RefusalId, SnapshotKind};
use crate::wanted::AdoptWanted;

/// Decides what adopting this machine would do. Nothing is read or changed
/// here: the same facts give the same plan.
pub fn plan(facts: &AdoptFacts, wanted: &AdoptWanted) -> AdoptPlan {
    if let Some(refusal) = refusal(facts) {
        return AdoptPlan::Refused(refusal);
    }
    let snapshot = snapshot_kind(facts);
    let bootloader = bootloader_decision(facts, wanted);
    let packages_to_add = missing_packages(facts, wanted, &bootloader);
    let files_to_replace: Vec<String> = wanted
        .system_files
        .iter()
        .filter(|file| facts.present_files.contains(file))
        .cloned()
        .collect();
    let steps = steps(snapshot, &packages_to_add, wanted, &bootloader, facts);
    AdoptPlan::Plan {
        packages_to_add,
        files_to_replace,
        user_configs_to_move: wanted.user_configs.clone(),
        modules_to_enable: wanted.modules.clone(),
        user_units_to_enable: wanted.user_units.clone(),
        snapshot,
        guarantees: table(facts, &bootloader),
        bootloader,
        steps,
    }
}

fn refusal(facts: &AdoptFacts) -> Option<Refusal> {
    let (id, reason) = if is_rachios(facts) {
        (
            RefusalId::AlreadyRachios,
            "this machine already has the install record of RachiOS; adopting it again would \
             overwrite the record of the first run, use `rachi adopt --undo` to go back"
                .to_owned(),
        )
    } else {
        distribution_refusal(&facts.os_release)?
    };
    Some(Refusal { id, reason })
}

fn is_rachios(facts: &AdoptFacts) -> bool {
    facts.rachi_record_present || facts.os_release.id == "rachios"
}

fn distribution_refusal(os_release: &OsRelease) -> Option<(RefusalId, String)> {
    match os_release.id.as_str() {
        "arch" => None,
        "nixos" => Some((
            RefusalId::Nixos,
            "NixOS is declarative: a system cannot be converted in place without breaking its \
             configuration. A module for your configuration (the RachiOS NixOS module, spec \
             25.4) is planned instead"
                .to_owned(),
        )),
        "cachyos" => Some((
            RefusalId::CachyosWaits,
            "CachyOS is adopted after the question of repository priority is answered (spec \
             25.2): until then the guarantee of package versions cannot be kept"
                .to_owned(),
        )),
        other => Some((
            RefusalId::UnsupportedDistribution,
            format!(
                "`{other}` is not supported: adopt accepts Arch only for now (ID_LIKE: {})",
                like_list(&os_release.id_like)
            ),
        )),
    }
}

fn like_list(id_like: &[String]) -> String {
    if id_like.is_empty() {
        "none".to_owned()
    } else {
        id_like.join(" ")
    }
}

/// Snapper wins where it is configured: the administrator already trusts it.
/// Otherwise we snapshot only a layout that is ours.
fn snapshot_kind(facts: &AdoptFacts) -> SnapshotKind {
    use crate::facts::RootFilesystem::Btrfs;
    if facts.root.filesystem == Btrfs && facts.snapper_root_config {
        SnapshotKind::SnapperRoot
    } else if has_our_layout(facts) {
        SnapshotKind::OurBtrfs
    } else {
        SnapshotKind::None
    }
}

fn bootloader_decision(facts: &AdoptFacts, wanted: &AdoptWanted) -> BootDecision {
    if wanted.bootloader_takeover {
        decide(&facts.boot, facts.secure_boot)
    } else {
        BootDecision::KeepTheirs {
            reason: "this version of adopt does not take the boot loader over yet".to_owned(),
        }
    }
}

fn missing_packages(
    facts: &AdoptFacts,
    wanted: &AdoptWanted,
    bootloader: &BootDecision,
) -> Vec<String> {
    let tools = match bootloader {
        BootDecision::Takeover => takeover_packages(),
        BootDecision::KeepTheirs { .. } => Vec::new(),
    };
    let mut missing: Vec<String> = wanted
        .packages
        .iter()
        .chain(&tools)
        .filter(|name| !facts.packages.contains(name))
        .cloned()
        .collect();
    missing.sort();
    missing.dedup();
    missing
}

/// The protection comes first, then the record, then every change, and the
/// install record last.
fn steps(
    snapshot: SnapshotKind,
    packages: &[String],
    wanted: &AdoptWanted,
    bootloader: &BootDecision,
    facts: &AdoptFacts,
) -> Vec<AdoptStep> {
    let mut steps = Vec::new();
    if snapshot != SnapshotKind::None {
        steps.push(AdoptStep::TakeSnapshot { kind: snapshot });
    }
    steps.push(AdoptStep::WriteRecord);
    steps.push(AdoptStep::MoveUserConfigs {
        paths: wanted.user_configs.clone(),
    });
    steps.push(AdoptStep::InstallPackages {
        packages: packages.to_vec(),
    });
    steps.push(AdoptStep::AddSession);
    steps.push(AdoptStep::LayDefaults {
        files: wanted.system_files.clone(),
    });
    steps.push(AdoptStep::EnableServices {
        units: wanted.services.clone(),
    });
    steps.push(AdoptStep::EnableModules {
        modules: wanted.modules.clone(),
    });
    steps.push(AdoptStep::EnableUserUnits {
        units: wanted.user_units.clone(),
    });
    steps.extend(takeover_steps(bootloader, facts));
    steps.push(AdoptStep::WriteInstallToml);
    steps
}

/// Their loader is registered as the fallback before ours is laid, and ours
/// goes first in the boot order only after everything of it is in place.
fn takeover_steps(bootloader: &BootDecision, facts: &AdoptFacts) -> Vec<AdoptStep> {
    let (BootDecision::Takeover, Some(esp)) = (bootloader, &facts.boot.esp) else {
        return Vec::new();
    };
    vec![
        AdoptStep::KeepTheirLoaderEntry {
            loader: facts.boot.bootloader,
        },
        AdoptStep::InstallLimine {
            esp_mount: esp.mount.clone(),
        },
        AdoptStep::BuildUki,
        AdoptStep::EnableBootCounter,
        AdoptStep::WriteLastGoodEntry,
        AdoptStep::PutOursFirst,
    ]
}
