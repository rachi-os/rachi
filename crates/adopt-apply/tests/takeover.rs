mod common;

use std::collections::BTreeMap;
use std::path::PathBuf;

use adopt_apply::{ApplyError, ApplyOptions, Record, StepState, UndoOptions, apply, undo, verify};
use common::{
    Arch, Firmware, KERNEL_COMMAND_LINE, PowerCut, esp, first_moment, second_moment, takeover_plan,
    their_loader, their_menu,
};
use rachi_host::{FakeHost, Host};
use rachi_paths::SystemPaths;
use rachi_snap::MemSnapshotFs;

fn paths() -> SystemPaths {
    SystemPaths::default()
}

fn adopt(host: &mut dyn Host) -> Result<Record, ApplyError> {
    apply(
        host,
        &MemSnapshotFs::new(),
        &paths(),
        &takeover_plan(),
        first_moment,
        &ApplyOptions::default(),
    )
}

fn take_back(host: &mut dyn Host) -> Result<adopt_apply::UndoReport, ApplyError> {
    let record = Record::latest(host, &paths()).unwrap().unwrap();
    undo(
        host,
        &MemSnapshotFs::new(),
        &paths(),
        &record,
        second_moment,
        &UndoOptions::default(),
    )
}

/// Every file and directory below the boot partition with its content.
fn boot_partition(host: &FakeHost) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let tree = host.tree();
    tree.paths()
        .filter(|path| path.starts_with(esp()))
        .map(|path| (path.to_path_buf(), tree.file(path).map(<[u8]>::to_vec)))
        .collect()
}

const OURS: [&str; 6] = [
    "EFI/rachi/limine/BOOTX64.EFI",
    "limine.conf",
    "EFI/Linux/rachios.efi",
    "EFI/Linux/rachios-last-good.efi",
    "EFI/rachi/bootcount/current+3",
    "EFI/rachi/last-good",
];

#[test]
fn the_takeover_puts_ours_beside_theirs_and_first_in_the_boot_order() {
    let machine = Arch::new().with_uefi_grub();
    let mut host = machine.host.clone();
    let before = boot_partition(&host);
    adopt(&mut host).unwrap();
    for path in OURS {
        assert!(host.tree().exists(&esp().join(path)), "{path}");
    }
    for (path, content) in &before {
        assert_eq!(
            &host.tree().file(path).map(<[u8]>::to_vec),
            content,
            "{} was touched",
            path.display()
        );
    }
    let firmware = machine.firmware();
    let ours = firmware.entries.last().unwrap();
    assert_eq!(ours.1, "RachiOS");
    assert_eq!(firmware.order, [ours.0.as_str(), "0001", "0000"]);
    assert_eq!(firmware.entries.len(), 3, "theirs are all still there");
    for unit in [
        "rachi-boot-check.service",
        "rachi-boot-bless.service",
        "rachi-boot-disarm.service",
    ] {
        assert!(machine.enabled(unit), "{unit}");
    }
    let command_lines = firmware.ukify_command_lines;
    let usual = "root=UUID=abc rw quiet";
    assert_eq!(
        command_lines[0], usual,
        "what the boot loader added is dropped"
    );
    assert_eq!(command_lines[1], format!("{usual} rachi.boot=last-good"));
    assert!(KERNEL_COMMAND_LINE.contains(usual));
}

#[test]
fn the_record_keeps_their_boot_menu_and_the_menu_names_both_images() {
    let machine = Arch::new().with_uefi_grub();
    let mut host = machine.host.clone();
    let record = adopt(&mut host).unwrap();
    let kept = host
        .read(&record.dir().join("boot-order.json"))
        .unwrap()
        .unwrap();
    let kept = String::from_utf8(kept).unwrap();
    assert!(kept.contains("0001") && kept.contains("Arch Linux") && !kept.contains("RachiOS"));
    let menu = String::from_utf8(host.read(&esp().join("limine.conf")).unwrap().unwrap()).unwrap();
    assert!(menu.contains("boot():/EFI/Linux/rachios.efi"));
    assert!(menu.contains("boot():/EFI/Linux/rachios-last-good.efi"));
}

#[test]
fn undo_takes_back_only_what_the_record_says_we_made() {
    let machine = Arch::new().with_uefi_grub();
    let mut host = machine.host.clone();
    let (partition, firmware) = (boot_partition(&host), machine.firmware());
    adopt(&mut host).unwrap();
    take_back(&mut host).unwrap();
    assert_eq!(boot_partition(&host), partition);
    assert_eq!(machine.firmware().order, firmware.order);
    assert_eq!(machine.firmware().entries, firmware.entries);
    assert!(!machine.enabled("rachi-boot-bless.service"));
    let record = Record::latest(&mut host, &paths()).unwrap().unwrap();
    assert!(verify(&mut host, &record).unwrap().is_clean());
}

#[test]
fn undo_after_a_cut_at_any_change_leaves_their_loader_as_it_was() {
    let mut cuts = 0;
    let mut cut_before_ours_first = 0;
    for budget in 0..600 {
        let machine = Arch::new().with_uefi_grub();
        let host = machine.host.clone();
        let (partition, firmware) = (boot_partition(&host), machine.firmware());
        let mut cut = PowerCut::after(host.clone(), budget);
        let finished = adopt(&mut cut).is_ok();
        let mut host = machine.host.clone();
        if let Some(record) = Record::latest(&mut host, &paths()).unwrap() {
            let entries = record.journal(&mut host).unwrap();
            let moved_order = entries
                .iter()
                .any(|entry| entry.step == "put_ours_first" && entry.state == StepState::Progress);
            if !finished && !moved_order {
                assert_eq!(machine.firmware().order, firmware.order, "budget {budget}");
                cut_before_ours_first += 1;
            }
            let report = take_back(&mut host);
            assert!(report.is_ok(), "budget {budget}: {report:?}");
        }
        assert_eq!(boot_partition(&host), partition, "budget {budget}");
        assert_eq!(
            machine.firmware().entries,
            firmware.entries,
            "budget {budget}"
        );
        assert_eq!(machine.firmware().order, firmware.order, "budget {budget}");
        assert!(
            !machine.enabled("rachi-boot-bless.service"),
            "budget {budget}"
        );
        if finished {
            break;
        }
        cuts += 1;
    }
    assert!(cuts > 40, "the sweep saw only {cuts} cuts");
    assert!(cut_before_ours_first > 30);
}

#[test]
fn a_file_of_theirs_on_a_name_of_ours_stops_the_step_and_stays() {
    let machine = Arch::new().with_uefi_grub();
    let mut host = machine.host.clone();
    host.tree_mut(|tree| tree.put_file(esp().join("limine.conf"), b"their limine".to_vec(), 0o644));
    let error = adopt(&mut host).unwrap_err();
    assert!(matches!(
        error,
        ApplyError::Step {
            step: "install_limine",
            ..
        }
    ));
    assert_eq!(
        host.file(esp().join("limine.conf")).unwrap(),
        b"their limine"
    );
    assert!(!host.tree().exists(&esp().join("EFI/rachi")));
    take_back(&mut host).unwrap();
    assert_eq!(
        host.file(esp().join("limine.conf")).unwrap(),
        b"their limine"
    );
    assert_eq!(host.file(their_loader()).unwrap(), b"grub program");
    assert_eq!(host.file(their_menu()).unwrap(), b"their menu");
    assert_eq!(machine.firmware().order, Firmware::theirs().order);
}

#[test]
fn an_undo_that_was_cut_is_finished_by_running_it_again() {
    let mut cuts = 0;
    for budget in 0..200 {
        let machine = Arch::new().with_uefi_grub();
        let mut host = machine.host.clone();
        let (partition, firmware) = (boot_partition(&host), machine.firmware());
        adopt(&mut host).unwrap();
        let record = Record::latest(&mut host, &paths()).unwrap().unwrap();
        let mut cut = PowerCut::after(host.clone(), budget);
        let first = undo(
            &mut cut,
            &MemSnapshotFs::new(),
            &paths(),
            &record,
            second_moment,
            &UndoOptions::default(),
        );
        if first.is_err() {
            take_back(&mut host).unwrap();
            cuts += 1;
        }
        assert_eq!(boot_partition(&host), partition, "budget {budget}");
        assert_eq!(
            machine.firmware().entries,
            firmware.entries,
            "budget {budget}"
        );
        assert_eq!(machine.firmware().order, firmware.order, "budget {budget}");
        if first.is_ok() {
            break;
        }
    }
    assert!(cuts > 10, "the sweep saw only {cuts} cuts");
}
