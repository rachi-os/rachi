//! The confirmation of a start and the deadline it was under.

use std::fs;

use rachi_doctor::checks::NO_CONFIG;
use rachi_doctor::{Check, CheckError, Context, Finding, Severity};
use rachi_host::FakeHost;
use rachi_paths::SystemPaths;
use rachi_snap::btrfs::good::GOOD_MARK;
use rachi_snap::{ConfigId, MemSnapshotFs, Meta, SnapKind, SnapshotFs, SnapshotId};
use rachi_snapboot_core::bless::{PIN_MARK, confirm, faults, let_go_of_older, mark_good};
use rachi_snapboot_core::watchdog::{self, Armed};

fn system(preset: &str, counter: &str) -> (FakeHost, SystemPaths) {
    let paths = SystemPaths::new("/machine");
    let host = FakeHost::new()
        .with_file(paths.kernel_preset(), preset)
        .with_file(counter, "");
    (host, paths)
}

#[test]
fn the_counter_is_put_back_on_the_partition_of_the_layout() {
    for (preset, mount) in [
        ("default_uki=\"x.efi\"\n", "efi"),
        ("default_image=\"x.img\"\n", "boot"),
    ] {
        let directory = format!("/machine/{mount}/EFI/rachi/bootcount");
        let (host, paths) = system(preset, &format!("{directory}/current+1"));
        assert_eq!(confirm(&mut host.clone(), &paths), Ok(true));
        assert!(host.file(format!("{directory}/current+3")).is_some());
        assert!(host.file(format!("{directory}/current+1")).is_none());
        let written = host.transcript().len();
        assert_eq!(confirm(&mut host.clone(), &paths), Ok(false));
        assert_eq!(host.transcript().len(), written, "written twice");
    }
}

#[test]
fn a_start_from_a_snapshot_confirms_nothing() {
    let counter = "/machine/efi/EFI/rachi/bootcount/current+0";
    let (host, paths) = system("default_uki=\"x.efi\"\n", counter);
    let host = host.with_file(paths.snapboot_flag(), "{}");
    assert_eq!(confirm(&mut host.clone(), &paths), Ok(false));
    assert_eq!(host.transcript(), Vec::<String>::new());
}

#[test]
fn a_system_of_somebody_else_is_left_alone() {
    let (host, paths) = system("", "/machine/efi/EFI/rachi/bootcount/current+0");
    assert!(confirm(&mut host.clone(), &paths).is_err());
    assert_eq!(host.transcript(), Vec::<String>::new());
}

fn ids(snapshots: &MemSnapshotFs) -> Vec<SnapshotId> {
    let listed = snapshots.list(&ConfigId::root()).unwrap();
    listed.into_iter().map(|snapshot| snapshot.id).collect()
}

#[test]
fn two_good_snapshots_are_kept_and_those_of_others_too() {
    let snapshots = MemSnapshotFs::new();
    let yes = || "true".to_owned();
    let root = ConfigId::root();
    let other = snapshots
        .create(&root, SnapKind::Single, &Meta::new())
        .unwrap();
    let pinned = Meta::from([(GOOD_MARK.to_owned(), yes()), (PIN_MARK.to_owned(), yes())]);
    let pinned = snapshots.create(&root, SnapKind::Single, &pinned).unwrap();
    let first = mark_good(&snapshots).unwrap();
    let second = mark_good(&snapshots).unwrap();
    assert_eq!(let_go_of_older(&snapshots).unwrap(), []);
    let third = mark_good(&snapshots).unwrap();
    assert_eq!(let_go_of_older(&snapshots).unwrap(), [first]);
    assert_eq!(ids(&snapshots), [other, pinned, second, third]);
}

#[test]
fn a_watchdog_is_used_only_when_it_waits_long_enough() {
    let paths = SystemPaths::new("/machine");
    let asked = |host: &FakeHost| watchdog::prepare(&mut host.clone(), &paths).unwrap();
    assert_eq!(asked(&FakeHost::new()), Armed::Missing);
    let with = |seconds: &str| {
        FakeHost::new()
            .with_file(paths.watchdog(), "")
            .with_file(paths.watchdog_timeout(), seconds)
    };
    assert_eq!(asked(&with("180\n")), Armed::Yes(180));
    assert_eq!(asked(&with("30\n")), Armed::TooShort);
    assert_eq!(asked(&with("")), Armed::TooShort);
    assert_eq!(
        with("180").transcript(),
        Vec::<String>::new(),
        "asking starts nothing"
    );
}

#[test]
fn the_watchdog_is_started_and_stopped_with_its_own_words() {
    let root = tempfile::tempdir().unwrap();
    let paths = SystemPaths::new(root.path());
    watchdog::stop(&paths).expect("no watchdog, nothing to stop");
    assert!(watchdog::start(&paths).is_err());
    fs::create_dir(root.path().join("dev")).unwrap();
    fs::write(paths.watchdog(), "").unwrap();
    watchdog::start(&paths).unwrap();
    assert_eq!(fs::read(paths.watchdog()).unwrap(), b"1");
    watchdog::stop(&paths).unwrap();
    assert_eq!(fs::read(paths.watchdog()).unwrap(), b"V");
}

struct Finds(&'static str, Severity);

impl Check for Finds {
    fn id(&self) -> &'static str {
        self.0
    }

    fn run(&self, _: &mut Context) -> Result<Vec<Finding>, CheckError> {
        Ok(vec![Finding {
            id: self.0,
            severity: self.1,
            evidence: String::new(),
            fix: None,
        }])
    }
}

#[test]
fn only_a_critical_finding_keeps_a_system_from_being_good() {
    let paths = SystemPaths::new("/machine");
    let checks: Vec<Box<dyn Check>> = vec![
        Box::new(Finds("boot.broken", Severity::Critical)),
        Box::new(Finds("space.low", Severity::Warning)),
    ];
    let found = |checks| {
        let mut host = FakeHost::new();
        faults(&mut host, &paths, &MemSnapshotFs::new(), checks)
    };
    assert_eq!(found(&checks), ["boot.broken"]);
    assert_eq!(found(&checks[1..]), Vec::<&str>::new());
}

fn without_configs() -> MemSnapshotFs {
    let mut dump = MemSnapshotFs::new().dump();
    dump["trees"] = serde_json::json!([]);
    MemSnapshotFs::restore(dump).expect("a dump without configurations")
}

#[test]
fn a_system_without_the_snapshot_configuration_is_not_kept_as_good() {
    let paths = SystemPaths::new("/machine");
    let mut host = FakeHost::new();
    assert_eq!(
        faults(&mut host, &paths, &without_configs(), &[]),
        ["snapshots.no_config"]
    );
    assert_eq!(
        faults(&mut host, &paths, &MemSnapshotFs::new(), &[]),
        Vec::<&str>::new()
    );
}

#[test]
fn the_missing_configuration_is_named_once_when_a_check_names_it_too() {
    let paths = SystemPaths::new("/machine");
    let mut host = FakeHost::new();
    let checks: Vec<Box<dyn Check>> = vec![Box::new(Finds(NO_CONFIG, Severity::Critical))];
    assert_eq!(
        faults(&mut host, &paths, &without_configs(), &checks),
        [NO_CONFIG]
    );
}
