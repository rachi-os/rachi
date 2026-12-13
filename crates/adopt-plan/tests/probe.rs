mod common;

use adopt_plan::{Bootloader, EspFacts, Firmware, RootFilesystem, probe};
use common::{at, wanted};
use rachi_host::{FakeHost, Output};
use rachi_paths::SystemPaths;

const OS_RELEASE: &str =
    "NAME=\"Arch Linux\"\nPRETTY_NAME=\"Arch Linux\"\nID=arch\nBUILD_ID=rolling\n";
const SUBVOLUME_LIST: &str = "ID 256 gen 20 top level 5 path @\n\
ID 257 gen 20 top level 5 path @home\n\
ID 258 gen 18 top level 5 path @log\n\
ID 259 gen 18 top level 5 path @pkg\n\
ID 260 gen 18 top level 5 path @.snapshots\n";
const SECURE_BOOT_ON: [u8; 5] = [6, 0, 0, 0, 1];

fn machine() -> FakeHost {
    FakeHost::new()
        .with_file(at("etc/os-release"), OS_RELEASE)
        .with_dir(at("boot/EFI/GRUB"))
        .with_dir(at("usr/share/wayland-sessions"))
        .with_file(at("usr/share/wayland-sessions/plasma.desktop"), "")
        .with_file(at("usr/share/wayland-sessions/gnome.desktop"), "")
        .with_reply("findmnt", Output::ok("btrfs /dev/mapper/cryptroot\n"))
        .with_reply("btrfs subvolume list", Output::ok(SUBVOLUME_LIST))
        .with_reply("lsblk", Output::ok("crypt\npart\ndisk\n"))
        .with_reply("systemctl show", Output::ok("sddm.service\n"))
        .with_reply("pacman", Output::ok("linux\nbase\nniri\n"))
}

#[test]
fn an_archinstall_machine_is_read_into_facts() {
    let mut host = machine();
    let facts = probe(&mut host, &SystemPaths::default(), &wanted()).unwrap();
    assert_eq!(facts.os_release.id, "arch");
    assert!(!facts.rachi_record_present);
    assert_eq!(facts.root.filesystem, RootFilesystem::Btrfs);
    assert_eq!(
        facts.root.subvolumes,
        ["@", "@.snapshots", "@home", "@log", "@pkg"]
    );
    assert!(facts.root.on_luks);
    assert_eq!(facts.boot.firmware, Firmware::Bios);
    assert_eq!(
        facts.boot.esp.as_ref().map(|esp| esp.mount.as_str()),
        None,
        "findmnt has no answer for the boot partition here"
    );
    assert_eq!(facts.boot.bootloader, Bootloader::Grub);
    assert!(!facts.secure_boot);
    assert!(!facts.snapper_root_config);
    assert_eq!(facts.display_manager.as_deref(), Some("sddm.service"));
    assert_eq!(facts.wayland_sessions, ["gnome", "plasma"]);
    assert_eq!(facts.packages, ["base", "linux", "niri"]);
}

#[test]
fn probing_changes_nothing() {
    let mut host = machine();
    probe(&mut host, &SystemPaths::default(), &wanted()).unwrap();
    assert!(host.transcript().is_empty());
}

#[test]
fn ext4_has_no_subvolume_list_and_secure_boot_is_read_from_the_variable() {
    let mut host = machine()
        .with_reply("findmnt", Output::ok("ext4 /dev/vda2\n"))
        .with_reply("lsblk", Output::ok("part\ndisk\n"))
        .with_dir(at("etc/snapper/configs"))
        .with_file(at("etc/snapper/configs/root"), "")
        .with_file(
            at("sys/firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c"),
            SECURE_BOOT_ON,
        );
    let facts = probe(&mut host, &SystemPaths::default(), &wanted()).unwrap();
    assert_eq!(facts.root.filesystem, RootFilesystem::Ext4);
    assert!(facts.root.subvolumes.is_empty());
    assert!(!facts.root.on_luks);
    assert!(facts.secure_boot);
    assert!(facts.snapper_root_config);
}

#[test]
fn the_boot_loader_is_told_by_the_directory_on_the_esp() {
    for (esp, loader_directory, expected) in [
        ("efi", "limine", Bootloader::Limine),
        ("efi", "systemd", Bootloader::SystemdBoot),
        ("boot/efi", "grub", Bootloader::Grub),
    ] {
        let mut host = machine().with_dir(at(esp).join("EFI").join(loader_directory));
        let facts = probe(&mut host, &SystemPaths::default(), &wanted()).unwrap();
        assert_eq!(facts.boot.bootloader, expected);
    }
}

#[test]
fn a_machine_without_an_esp_but_with_grub_files_is_grub() {
    let mut host = FakeHost::new()
        .with_file(at("etc/os-release"), OS_RELEASE)
        .with_dir(at("boot/grub"))
        .with_reply("findmnt", Output::ok("ext4 /dev/sda1\n"))
        .with_reply("lsblk", Output::ok("part\ndisk\n"))
        .with_reply("pacman", Output::ok("base\n"));
    let facts = probe(&mut host, &SystemPaths::default(), &wanted()).unwrap();
    assert_eq!(facts.boot.esp, None);
    assert_eq!(facts.boot.bootloader, Bootloader::Grub);
    assert_eq!(facts.display_manager, None);
    assert!(facts.wayland_sessions.is_empty());
}

#[test]
fn a_missing_os_release_is_an_error() {
    let mut host = FakeHost::new();
    assert!(probe(&mut host, &SystemPaths::default(), &wanted()).is_err());
}

#[test]
fn os_release_with_id_like_is_parsed_through_the_probe() {
    let mut host = machine().with_file(
        at("etc/os-release"),
        "ID=endeavouros\nID_LIKE=\"arch\"\nVERSION_ID=\"2026\"\n",
    );
    let facts = probe(&mut host, &SystemPaths::default(), &wanted()).unwrap();
    assert_eq!(facts.os_release.id, "endeavouros");
    assert_eq!(facts.os_release.id_like, ["arch"]);
    assert_eq!(facts.os_release.version_id.as_deref(), Some("2026"));
}

fn esp_line(mount: &str, fstype: &str) -> String {
    format!("{mount} /dev/nvme0n1p1 {fstype} 1073741824 891289600\n")
}

#[test]
fn the_boot_partition_is_read_with_its_device_size_and_free_bytes() {
    let esp = at("boot");
    let mut host = machine().with_dir(at("sys/firmware/efi")).with_reply(
        "findmnt --target",
        Output::ok(esp_line(esp.to_str().unwrap(), "vfat")),
    );
    let facts = probe(&mut host, &SystemPaths::default(), &wanted()).unwrap();
    assert_eq!(facts.boot.firmware, Firmware::Uefi);
    assert_eq!(
        facts.boot.esp,
        Some(EspFacts {
            mount: esp.to_str().unwrap().to_owned(),
            device: "/dev/nvme0n1p1".to_owned(),
            filesystem: "vfat".to_owned(),
            size_bytes: 1_073_741_824,
            free_bytes: 891_289_600,
        })
    );
}

#[test]
fn an_efi_directory_on_a_directory_of_the_root_is_no_boot_partition() {
    let mut host = machine().with_dir(at("sys/firmware/efi")).with_reply(
        "findmnt --target",
        Output::ok(esp_line(at("").to_str().unwrap(), "btrfs")),
    );
    let facts = probe(&mut host, &SystemPaths::default(), &wanted()).unwrap();
    assert_eq!(facts.boot.esp, None);
    let mut failing = machine().with_reply("findmnt --target", Output::failed(1, ""));
    let facts = probe(&mut failing, &SystemPaths::default(), &wanted()).unwrap();
    assert_eq!(facts.boot.esp, None);
}

#[test]
fn the_size_of_the_boot_partition_is_the_partition_not_its_file_system() {
    let esp = at("boot");
    let mut host = machine()
        .with_dir(at("sys/firmware/efi"))
        .with_reply(
            "findmnt --target",
            Output::ok(format!(
                "{} /dev/vda1 vfat 1071628288 891289600\n",
                esp.to_str().unwrap()
            )),
        )
        .with_reply("lsblk --bytes --nodeps", Output::ok("1073741824\n"));
    let facts = probe(&mut host, &SystemPaths::default(), &wanted()).unwrap();
    assert_eq!(facts.boot.esp.unwrap().size_bytes, 1_073_741_824);
}
