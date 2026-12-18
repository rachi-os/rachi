mod common;

use adopt_plan::{AdoptPlan, AdoptStep, GuaranteeId, RefusalId, SnapshotKind, plan};
use common::{arch_btrfs, strings, wanted, with_distribution};

fn refusal(facts: &adopt_plan::AdoptFacts) -> (RefusalId, String) {
    match plan(facts, &wanted()) {
        AdoptPlan::Refused(refusal) => (refusal.id, refusal.reason),
        AdoptPlan::Plan { .. } => panic!("expected a refusal"),
    }
}

fn holds(plan: &AdoptPlan, id: GuaranteeId) -> (bool, String) {
    let AdoptPlan::Plan { guarantees, .. } = plan else {
        panic!("expected a plan");
    };
    let row = guarantees.iter().find(|row| row.id == id).expect("a row");
    (row.holds, row.why.clone())
}

fn snapshot_of(plan: &AdoptPlan) -> SnapshotKind {
    match plan {
        AdoptPlan::Plan { snapshot, .. } => *snapshot,
        AdoptPlan::Refused(_) => panic!("expected a plan"),
    }
}

#[test]
fn nixos_is_refused_and_the_reason_names_the_module() {
    let (id, reason) = refusal(&with_distribution("nixos", &[]));
    assert_eq!(id, RefusalId::Nixos);
    assert!(reason.contains("module"), "{reason}");
}

#[test]
fn cachyos_waits_for_the_repository_priority() {
    let (id, reason) = refusal(&with_distribution("cachyos", &["arch"]));
    assert_eq!(id, RefusalId::CachyosWaits);
    assert!(reason.contains("priority"), "{reason}");
}

#[test]
fn another_distribution_is_unsupported_even_when_it_is_like_arch() {
    for (id, like) in [("fedora", &[][..]), ("endeavouros", &["arch"][..])] {
        let (refusal_id, reason) = refusal(&with_distribution(id, like));
        assert_eq!(refusal_id, RefusalId::UnsupportedDistribution);
        assert!(reason.contains(id), "{reason}");
    }
}

#[test]
fn a_machine_with_our_install_record_is_already_rachios() {
    let mut facts = arch_btrfs();
    facts.rachi_record_present = true;
    assert_eq!(refusal(&facts).0, RefusalId::AlreadyRachios);
    let rachios = with_distribution("rachios", &["arch"]);
    assert_eq!(refusal(&rachios).0, RefusalId::AlreadyRachios);
}

#[test]
fn our_subvolumes_give_our_snapshot_and_root_rollback() {
    let result = plan(&arch_btrfs(), &wanted());
    assert_eq!(snapshot_of(&result), SnapshotKind::OurBtrfs);
    assert!(holds(&result, GuaranteeId::RootSnapshots).0);
}

#[test]
fn snapper_is_used_when_it_is_configured() {
    let mut facts = arch_btrfs();
    facts.snapper_root_config = true;
    let result = plan(&facts, &wanted());
    assert_eq!(snapshot_of(&result), SnapshotKind::SnapperRoot);
    assert!(holds(&result, GuaranteeId::RootSnapshots).0);
}

#[test]
fn the_archinstall_layout_has_no_root_rollback_and_says_why() {
    let mut facts = arch_btrfs();
    facts.root.subvolumes = strings(&["@", "@home", "@log", "@pkg", "@.snapshots"]);
    let result = plan(&facts, &wanted());
    let (holds_it, why) = holds(&result, GuaranteeId::RootSnapshots);
    assert!(!holds_it);
    assert!(why.contains("not ours"), "{why}");
    assert!(why.contains("@.snapshots"), "{why}");
    assert_eq!(snapshot_of(&result), SnapshotKind::None);
    assert!(holds(&result, GuaranteeId::PackageRollback).0);
}

#[test]
fn the_archinstall_layout_with_snapper_is_snapshotted_but_not_rolled_back() {
    let mut facts = arch_btrfs();
    facts.root.subvolumes = strings(&["@", "@home", "@log", "@pkg", "@.snapshots"]);
    facts.snapper_root_config = true;
    let result = plan(&facts, &wanted());
    assert_eq!(snapshot_of(&result), SnapshotKind::SnapperRoot);
    assert!(!holds(&result, GuaranteeId::RootSnapshots).0);
}

#[test]
fn ext4_has_no_snapshot_and_no_first_step_but_the_record() {
    let mut facts = arch_btrfs();
    facts.root.filesystem = adopt_plan::RootFilesystem::Ext4;
    facts.root.subvolumes = Vec::new();
    facts.snapper_root_config = true;
    let result = plan(&facts, &wanted());
    assert_eq!(snapshot_of(&result), SnapshotKind::None);
    assert!(!holds(&result, GuaranteeId::RootSnapshots).0);
    let AdoptPlan::Plan { steps, .. } = result else {
        panic!("expected a plan");
    };
    assert_eq!(steps.first(), Some(&AdoptStep::WriteRecord));
}

#[test]
fn luks_is_a_guarantee_that_holds_and_its_absence_one_that_does_not() {
    let mut facts = arch_btrfs();
    assert!(!holds(&plan(&facts, &wanted()), GuaranteeId::Encryption).0);
    facts.root.on_luks = true;
    assert!(holds(&plan(&facts, &wanted()), GuaranteeId::Encryption).0);
}

#[test]
fn a_foreign_boot_loader_switches_the_counter_off_and_secure_boot_keys_stay() {
    let mut facts = arch_btrfs();
    facts.secure_boot = true;
    let result = plan(&facts, &wanted());
    let (counter, why) = holds(&result, GuaranteeId::BootCounter);
    assert!(!counter);
    assert!(why.contains("GRUB"), "{why}");
    assert!(holds(&result, GuaranteeId::SecureBootKeys).0);
}

#[test]
fn only_missing_packages_are_added_and_replaced_files_are_the_present_ones() {
    let mut facts = arch_btrfs();
    let wanted = wanted();
    facts.present_files = vec![wanted.system_files[0].clone()];
    let AdoptPlan::Plan {
        packages_to_add,
        files_to_replace,
        ..
    } = plan(&facts, &wanted)
    else {
        panic!("expected a plan");
    };
    assert!(!packages_to_add.contains(&"niri".to_owned()));
    assert!(packages_to_add.contains(&"rachi".to_owned()));
    assert!(packages_to_add.contains(&"rachi-mod-wm-niri".to_owned()));
    assert!(packages_to_add.contains(&"rachi-mod-shell-rachi".to_owned()));
    assert_eq!(files_to_replace, vec![wanted.system_files[0].clone()]);
}

#[test]
fn the_plan_serialises_with_stable_names() {
    let refused = serde_json::to_value(plan(&with_distribution("nixos", &[]), &wanted())).unwrap();
    assert_eq!(refused["outcome"], "refused");
    assert_eq!(refused["id"], "adopt.nixos");
    let planned = serde_json::to_value(plan(&arch_btrfs(), &wanted())).unwrap();
    assert_eq!(planned["outcome"], "plan");
    assert_eq!(planned["snapshot"], "our_btrfs");
    assert_eq!(planned["steps"][0]["step"], "take_snapshot");
    assert_eq!(planned["guarantees"][0]["id"], "encryption");
}
