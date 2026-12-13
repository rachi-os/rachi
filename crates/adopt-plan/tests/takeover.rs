mod common;

use adopt_plan::{
    AdoptFacts, AdoptPlan, AdoptStep, AdoptWanted, BootDecision, Bootloader, FREE_BYTES_NEEDED,
    Firmware, GuaranteeId, decide, plan,
};
use common::{arch_btrfs, wanted, wanted_with_takeover};
use install_model::{ESP_MINIMUM, MIB};

fn reason_of(decision: BootDecision) -> String {
    match decision {
        BootDecision::KeepTheirs { reason } => reason,
        BootDecision::Takeover => panic!("expected their loader to stay"),
    }
}

fn kept(change: impl FnOnce(&mut AdoptFacts)) -> String {
    let mut facts = arch_btrfs();
    change(&mut facts);
    reason_of(decide(&facts.boot, facts.secure_boot))
}

#[test]
fn a_uefi_machine_with_room_on_a_fat_esp_gets_the_takeover() {
    let facts = arch_btrfs();
    assert_eq!(
        decide(&facts.boot, facts.secure_boot),
        BootDecision::Takeover
    );
}

#[test]
fn an_unknown_loader_does_not_stop_it_when_the_esp_checks_pass() {
    let mut facts = arch_btrfs();
    facts.boot.bootloader = Bootloader::Unknown;
    assert_eq!(
        decide(&facts.boot, facts.secure_boot),
        BootDecision::Takeover
    );
}

#[test]
fn systemd_boot_is_kept_as_the_fallback_not_replaced() {
    let mut facts = arch_btrfs();
    facts.boot.bootloader = Bootloader::SystemdBoot;
    assert_eq!(
        decide(&facts.boot, facts.secure_boot),
        BootDecision::Takeover
    );
}

#[test]
fn bios_keeps_theirs() {
    let why = kept(|facts| facts.boot.firmware = Firmware::Bios);
    assert!(why.contains("BIOS"), "{why}");
}

#[test]
fn secure_boot_keeps_theirs_and_says_keys_stay() {
    let why = kept(|facts| facts.secure_boot = true);
    assert!(why.contains("Secure Boot") && why.contains("keys"), "{why}");
}

#[test]
fn their_limine_is_not_overwritten() {
    let why = kept(|facts| facts.boot.bootloader = Bootloader::Limine);
    assert!(why.contains("Limine"), "{why}");
}

#[test]
fn no_esp_keeps_theirs() {
    let why = kept(|facts| facts.boot.esp = None);
    assert!(why.contains("no mounted boot partition"), "{why}");
}

#[test]
fn an_esp_that_is_not_fat_keeps_theirs() {
    let why = kept(|facts| facts.boot.esp.as_mut().unwrap().filesystem = "ext4".to_owned());
    assert!(why.contains("not FAT"), "{why}");
}

#[test]
fn an_esp_below_the_installers_minimum_keeps_theirs() {
    let why = kept(|facts| facts.boot.esp.as_mut().unwrap().size_bytes = ESP_MINIMUM - MIB);
    assert!(why.contains("at least 1024 MiB"), "{why}");
}

#[test]
fn too_little_free_room_keeps_theirs_and_the_edge_passes() {
    let why = kept(|facts| facts.boot.esp.as_mut().unwrap().free_bytes = FREE_BYTES_NEEDED - 1);
    assert!(why.contains("needs 512 MiB"), "{why}");
    let mut facts = arch_btrfs();
    facts.boot.esp.as_mut().unwrap().free_bytes = FREE_BYTES_NEEDED;
    assert_eq!(
        decide(&facts.boot, facts.secure_boot),
        BootDecision::Takeover
    );
}

#[test]
fn a_build_that_cannot_apply_the_takeover_keeps_theirs_whatever_the_esp_says() {
    let AdoptPlan::Plan {
        bootloader, steps, ..
    } = plan(
        &arch_btrfs(),
        &AdoptWanted {
            bootloader_takeover: false,
            ..wanted()
        },
    )
    else {
        panic!("expected a plan");
    };
    assert!(reason_of(bootloader).contains("does not take the boot loader over yet"));
    assert!(!steps.contains(&AdoptStep::BuildUki));
}

#[test]
fn the_wish_for_arch_takes_the_loader_over() {
    assert!(wanted().bootloader_takeover);
}

fn packages_of(facts: &AdoptFacts, wanted: &AdoptWanted) -> Vec<String> {
    let AdoptPlan::Plan {
        packages_to_add,
        steps,
        ..
    } = plan(facts, wanted)
    else {
        panic!("expected a plan");
    };
    let installed = steps.iter().find_map(|step| match step {
        AdoptStep::InstallPackages { packages } => Some(packages.clone()),
        _ => None,
    });
    assert_eq!(installed.as_ref(), Some(&packages_to_add));
    packages_to_add
}

#[test]
fn the_takeover_adds_the_tools_it_needs_that_are_missing() {
    let mut facts = arch_btrfs();
    facts.packages.push("efibootmgr".to_owned());
    let added = packages_of(&facts, &wanted_with_takeover());
    assert!(added.contains(&"limine".to_owned()));
    assert!(added.contains(&"systemd-ukify".to_owned()));
    assert!(!added.contains(&"efibootmgr".to_owned()));
}

#[test]
fn keeping_theirs_adds_none_of_the_takeover_tools() {
    let mut facts = arch_btrfs();
    facts.secure_boot = true;
    let added = packages_of(&facts, &wanted_with_takeover());
    for tool in ["limine", "systemd-ukify", "efibootmgr"] {
        assert!(!added.contains(&tool.to_owned()), "{tool} in {added:?}");
    }
}

#[test]
fn the_tools_are_installed_before_the_takeover_steps() {
    let AdoptPlan::Plan { steps, .. } = plan(&arch_btrfs(), &wanted_with_takeover()) else {
        panic!("expected a plan");
    };
    let position = |wanted: &AdoptStep| steps.iter().position(|step| step == wanted).unwrap();
    assert!(
        position(&AdoptStep::BuildUki)
            > steps
                .iter()
                .position(|step| matches!(step, AdoptStep::InstallPackages { .. }))
                .unwrap()
    );
}

#[test]
fn takeover_steps_come_before_the_install_record_and_ours_goes_first_last() {
    let AdoptPlan::Plan {
        bootloader, steps, ..
    } = plan(&arch_btrfs(), &wanted_with_takeover())
    else {
        panic!("expected a plan");
    };
    assert_eq!(bootloader, BootDecision::Takeover);
    let tail: Vec<&AdoptStep> = steps.iter().rev().take(7).rev().collect();
    assert_eq!(
        tail,
        [
            &AdoptStep::KeepTheirLoaderEntry {
                loader: Bootloader::Grub
            },
            &AdoptStep::InstallLimine {
                esp_mount: "/boot".to_owned()
            },
            &AdoptStep::BuildUki,
            &AdoptStep::EnableBootCounter,
            &AdoptStep::WriteLastGoodEntry,
            &AdoptStep::PutOursFirst,
            &AdoptStep::WriteInstallToml,
        ]
    );
}

fn counter_row(facts: &AdoptFacts, wanted: &AdoptWanted) -> (bool, String) {
    let AdoptPlan::Plan { guarantees, .. } = plan(facts, wanted) else {
        panic!("expected a plan");
    };
    let found = guarantees
        .into_iter()
        .find(|row| row.id == GuaranteeId::BootCounter)
        .unwrap();
    (found.holds, found.why)
}

#[test]
fn the_guarantee_holds_with_the_takeover_and_names_the_reason_without_it() {
    let (holds, why) = counter_row(&arch_btrfs(), &wanted_with_takeover());
    assert!(holds);
    assert!(
        why.contains("fallback entry") && why.contains("GRUB"),
        "{why}"
    );
    let mut secure = arch_btrfs();
    secure.secure_boot = true;
    let (holds, why) = counter_row(&secure, &wanted_with_takeover());
    assert!(!holds);
    assert!(
        why.contains("stays theirs (GRUB)") && why.contains("Secure Boot"),
        "{why}"
    );
}

#[test]
fn the_json_carries_the_decision_and_the_steps_by_name() {
    let taken = serde_json::to_value(plan(&arch_btrfs(), &wanted_with_takeover())).unwrap();
    assert_eq!(taken["bootloader"]["decision"], "takeover");
    let names: Vec<&str> = taken["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| step["step"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"keep_their_loader_entry"));
    assert!(names.contains(&"put_ours_first"));
    let install = taken["steps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|step| step["step"] == "install_limine")
        .unwrap();
    assert_eq!(install["esp_mount"], "/boot");
    let mut secure = arch_btrfs();
    secure.secure_boot = true;
    let kept = serde_json::to_value(plan(&secure, &wanted_with_takeover())).unwrap();
    assert_eq!(kept["bootloader"]["decision"], "keep_theirs");
    assert!(
        kept["bootloader"]["reason"]
            .as_str()
            .unwrap()
            .contains("Secure Boot")
    );
}
