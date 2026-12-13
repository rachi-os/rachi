//! What an adopted system does not promise, and the checks that stand aside for it.

mod common;

use std::path::PathBuf;

use common::Bare;

use rachi_doctor::checks::{
    Adopted, BootPartition, RootRollback, SnapshotConfig, StrayImage, Transaction,
};
use rachi_doctor::{Check, Context, Finding, Severity, run};
use rachi_host::{FakeHost, Output};
use rachi_paths::SystemPaths;
use rachi_snap::{ConfigId, MemSnapshotFs, SnapshotFs};

const STOCK_PRESET: &str = "ALL_kver=\"/boot/vmlinuz-linux\"\nPRESETS=('default')\n\
     default_image=\"/boot/initramfs-linux.img\"\n";
const EXT4_ROOT: &str =
    r#"{"filesystems":[{"fstype":"ext4","options":"rw,relatime","source":"/dev/sda2"}]}"#;
const BTRFS_ROOT: &str =
    r#"{"filesystems":[{"fstype":"btrfs","options":"rw,subvol=/@","source":"/dev/sda2"}]}"#;
const FOREIGN_BTRFS_ROOT: &str =
    r#"{"filesystems":[{"fstype":"btrfs","options":"rw,subvol=/root","source":"/dev/sda2"}]}"#;

fn paths() -> SystemPaths {
    SystemPaths::new(PathBuf::from("/fake-root"))
}

/// A stock Arch system after `rachi adopt`: its own preset, a boot loader of
/// its own and no snapshot configuration.
fn adopted(root_listing: &str, device_chain: &str) -> FakeHost {
    FakeHost::new()
        .with_file(paths().install_record(), "schema = 1\nmode = \"adopted\"\n")
        .with_file(paths().kernel_preset(), STOCK_PRESET)
        .with_reply("findmnt", Output::ok(root_listing))
        .with_reply("lsblk", Output::ok(device_chain))
}

fn without_root_config() -> Bare {
    Bare::new(vec![ConfigId::home()], 0, None)
}

fn look(check: &dyn Check, host: &FakeHost, fs: &dyn SnapshotFs) -> Vec<Finding> {
    let system = paths();
    let mut host = host.clone();
    let mut context = Context::new(&mut host, &system, fs);
    check.run(&mut context).expect("the check ran")
}

fn with_root_config() -> MemSnapshotFs {
    MemSnapshotFs::new().with_config(ConfigId::root())
}

fn ids(findings: &[Finding]) -> Vec<&'static str> {
    findings.iter().map(|finding| finding.id).collect()
}

#[test]
fn an_unencrypted_ext4_root_is_a_warning_and_two_facts_never_critical() {
    let host = adopted(EXT4_ROOT, "part\ndisk\n");
    let findings = look(&Adopted, &host, &without_root_config());
    assert_eq!(
        ids(&findings),
        [
            "adopt.no_encryption",
            "adopt.no_root_snapshots",
            "adopt.foreign_bootloader"
        ]
    );
    assert_eq!(findings[0].severity, Severity::Warning);
    assert_eq!(
        findings[0].evidence,
        "the root is not encrypted; adopt does not encrypt a running root"
    );
    assert_eq!(findings[1].severity, Severity::Info);
    assert_eq!(findings[2].severity, Severity::Info);
}

#[test]
fn an_encrypted_root_is_not_reported_as_unencrypted() {
    let host = adopted(EXT4_ROOT, "crypt\npart\ndisk\n");
    let findings = look(&Adopted, &host, &without_root_config());
    assert_eq!(
        ids(&findings),
        ["adopt.no_root_snapshots", "adopt.foreign_bootloader"]
    );
}

#[test]
fn a_foreign_btrfs_layout_has_no_root_snapshots_and_ours_with_a_config_has_them() {
    let foreign = adopted(FOREIGN_BTRFS_ROOT, "crypt\n");
    let findings = look(&Adopted, &foreign, &with_root_config());
    assert_eq!(
        ids(&findings),
        ["adopt.no_root_snapshots", "adopt.foreign_bootloader"]
    );
    let ours = adopted(BTRFS_ROOT, "crypt\n");
    let findings = look(&Adopted, &ours, &with_root_config());
    assert_eq!(ids(&findings), ["adopt.foreign_bootloader"]);
}

#[test]
fn a_system_that_was_not_adopted_has_nothing_to_report_here() {
    let host = FakeHost::new().with_file(paths().install_record(), "schema = 1\nmode = \"disk\"\n");
    assert_eq!(look(&Adopted, &host, &MemSnapshotFs::new()), []);
    assert_eq!(look(&Adopted, &FakeHost::new(), &MemSnapshotFs::new()), []);
}

#[test]
fn the_checks_that_assume_our_layout_stand_aside_on_an_adopted_system() {
    let host = adopted(EXT4_ROOT, "part\n");
    let fs = without_root_config();
    let checks: [&dyn Check; 5] = [
        &SnapshotConfig,
        &StrayImage,
        &RootRollback,
        &Transaction,
        &BootPartition,
    ];
    for check in checks {
        assert_eq!(look(check, &host, &fs), [], "{}", check.id());
    }
    let plain =
        FakeHost::new().with_file(paths().install_record(), "schema = 1\nmode = \"disk\"\n");
    let missing = look(&SnapshotConfig, &plain, &fs);
    assert_eq!(ids(&missing), ["snapshots.no_config"]);
    assert_eq!(missing[0].severity, Severity::Critical);
}

#[test]
fn no_check_of_an_adopted_machine_is_critical_for_what_adopt_does_not_promise() {
    let mut host = adopted(EXT4_ROOT, "part\n");
    let system = paths();
    let fs = without_root_config();
    let mut context = Context::new(&mut host, &system, &fs);
    let checks: Vec<Box<dyn Check>> = vec![
        Box::new(SnapshotConfig),
        Box::new(BootPartition),
        Box::new(Adopted),
    ];
    let report = run(&checks, &mut context, false);
    assert_eq!(report.summary.critical, 0, "{:?}", report.findings);
    assert_eq!(report.summary.warning, 1);
}

#[test]
fn the_device_of_a_btrfs_root_reaches_lsblk_without_its_subvolume() {
    let host = FakeHost::new()
        .with_file(paths().install_record(), "schema = 1\nmode = \"adopted\"\n")
        .with_file(paths().kernel_preset(), STOCK_PRESET);
    host.handle(Box::new(|_, argv, _| match argv.first() {
        Some(&"findmnt") => Some(Output::ok(if argv.contains(&"--nofsroot") {
            BTRFS_ROOT.to_owned()
        } else {
            BTRFS_ROOT.replace("/dev/sda2", "/dev/sda2[/@]")
        })),
        Some(&"lsblk") => Some(if argv.last().is_some_and(|device| device.contains('[')) {
            Output::failed(32, "lsblk: no such file or directory")
        } else {
            Output::ok("part\ndisk\n")
        }),
        _ => None,
    }));
    let findings = look(&Adopted, &host, &with_root_config());
    assert_eq!(
        ids(&findings),
        ["adopt.no_encryption", "adopt.foreign_bootloader"]
    );
}
