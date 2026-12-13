mod common;

use adopt_plan::{
    AdoptFacts, AdoptPlan, AdoptStep, Bootloader, RootFilesystem, SnapshotKind, plan,
};
use common::{arch_btrfs, strings, wanted};
use proptest::prelude::*;

fn facts_strategy() -> impl Strategy<Value = AdoptFacts> {
    let filesystem = prop_oneof![
        Just(RootFilesystem::Btrfs),
        Just(RootFilesystem::Ext4),
        Just(RootFilesystem::Xfs),
        Just(RootFilesystem::Other),
    ];
    let loader = prop_oneof![
        Just(Bootloader::Grub),
        Just(Bootloader::SystemdBoot),
        Just(Bootloader::Limine),
        Just(Bootloader::Unknown),
    ];
    let subvolumes = proptest::sample::subsequence(
        strings(&["@", "@home", "@snapshots", "@log", "@pkg", "@.snapshots"]),
        0..=6,
    );
    (
        filesystem,
        loader,
        subvolumes,
        any::<(bool, bool, bool)>(),
        proptest::sample::select(strings(&["arch", "nixos", "cachyos", "fedora", "rachios"])),
        proptest::collection::vec("[a-z]{1,8}", 0..8),
    )
        .prop_map(
            |(filesystem, bootloader, subvolumes, flags, id, packages)| {
                let mut facts = arch_btrfs();
                facts.root.filesystem = filesystem;
                facts.root.subvolumes = subvolumes;
                facts.boot.bootloader = bootloader;
                (
                    facts.root.on_luks,
                    facts.secure_boot,
                    facts.snapper_root_config,
                ) = flags;
                facts.os_release.id = id;
                facts.packages = packages;
                facts
            },
        )
}

proptest! {
    #[test]
    fn every_plan_protects_first_and_ends_with_the_install_record(facts in facts_strategy()) {
        let AdoptPlan::Plan { steps, snapshot, .. } = plan(&facts, &wanted()) else {
            return Ok(());
        };
        let record = steps
            .iter()
            .position(|step| *step == AdoptStep::WriteRecord)
            .expect("a record step");
        let expected_record = usize::from(snapshot != SnapshotKind::None);
        prop_assert_eq!(record, expected_record);
        if snapshot != SnapshotKind::None {
            prop_assert_eq!(&steps[0], &AdoptStep::TakeSnapshot { kind: snapshot });
        }
        prop_assert_eq!(steps.last(), Some(&AdoptStep::WriteInstallToml));
        prop_assert_eq!(
            steps.iter().filter(|step| **step == AdoptStep::WriteInstallToml).count(),
            1
        );
    }

    #[test]
    fn only_arch_without_our_record_is_planned(facts in facts_strategy()) {
        let planned = matches!(plan(&facts, &wanted()), AdoptPlan::Plan { .. });
        prop_assert_eq!(planned, facts.os_release.id == "arch");
    }

    #[test]
    fn the_same_facts_give_the_same_plan(facts in facts_strategy()) {
        prop_assert_eq!(plan(&facts, &wanted()), plan(&facts, &wanted()));
    }
}
