mod common;

use std::path::Path;

use adopt_apply::{
    ApplyError, ApplyOptions, Record, StepState, UndoMethod, UndoOptions, UndoReport, apply, undo,
    unfinished, verify,
};
use adopt_plan::SnapshotKind;
use common::{
    Arch, ENABLED_SERVICE, HOOK_MODE, HOOK_OWNER, PowerCut, SERVICE, first_moment, full_plan,
    full_plan_with, replaced_absent, replaced_present, second_moment,
};
use rachi_host::{FakeHost, Host, Output};
use rachi_paths::SystemPaths;
use rachi_snap::{ConfigId, MemSnapshotFs};

const CONFIG: &str = "/home/alice/.config/niri/config.kdl";
const LINK: &str = "/home/alice/.config/rachi/defaults";

fn paths() -> SystemPaths {
    SystemPaths::default()
}

fn adopt(host: &mut dyn Host) -> Result<Record, ApplyError> {
    apply(
        host,
        &MemSnapshotFs::new(),
        &paths(),
        &full_plan(),
        first_moment,
        &ApplyOptions::default(),
    )
}

fn take_back(host: &mut dyn Host) -> Result<UndoReport, ApplyError> {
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

fn latest(host: &mut dyn Host) -> Option<Record> {
    Record::latest(host, &paths()).unwrap()
}

fn assert_as_before(machine: &Arch, before: &[String]) {
    let mut host = machine.host.clone();
    assert_eq!(machine.installed(), before);
    assert_eq!(
        host.read(Path::new(CONFIG)).unwrap().unwrap(),
        b"alice's niri\n"
    );
    assert_eq!(host.read(&paths().install_record()).unwrap(), None);
    assert_eq!(host.read(Path::new(LINK)).unwrap(), None);
    let made_by_the_run = [
        paths().install_record().parent().unwrap().to_path_buf(),
        Path::new(LINK).parent().unwrap().to_path_buf(),
    ];
    for directory in made_by_the_run {
        assert!(
            !host.tree().exists(&directory),
            "{} stays",
            directory.display()
        );
    }
    assert!(!machine.enabled(SERVICE));
    assert!(machine.enabled(ENABLED_SERVICE));
    assert_eq!(
        host.read(Path::new(&replaced_present())).unwrap().unwrap(),
        b"old hook\n"
    );
    assert_eq!(host.read(Path::new(&replaced_absent())).unwrap(), None);
}

#[test]
fn undo_after_a_whole_apply_puts_everything_back() {
    let machine = Arch::new();
    let before = machine.installed();
    let mut host = machine.host.clone();
    adopt(&mut host).unwrap();
    assert_ne!(machine.installed(), before);

    let report = take_back(&mut host).unwrap();

    assert_eq!(report.method, UndoMethod::Record);
    assert!(!report.reboot_required);
    assert!(report.left.is_empty(), "{:?}", report.left);
    assert_eq!(machine.removals(), [["rachi", "waybar", "waybar-portal"]]);
    assert_as_before(&machine, &before);
    let hook = replaced_present();
    assert_eq!(host.tree().mode(Path::new(&hook)), Some(HOOK_MODE));
    assert_eq!(machine.owner_of(&hook), Some(HOOK_OWNER));
    let session = paths().wayland_sessions_dir().join("rachi.desktop");
    assert!(host.file(session).is_none());
    let record = latest(&mut host).unwrap();
    assert!(verify(&mut host, &record).unwrap().is_clean());
    let entries = record.journal(&mut host).unwrap();
    assert!(
        entries
            .iter()
            .any(|entry| entry.step == "undo" && entry.state == StepState::Done)
    );
    assert!(unfinished(&entries).is_empty());
}

#[test]
fn verify_lists_what_an_adopted_machine_has_changed() {
    let machine = Arch::new();
    let mut host = machine.host.clone();
    let record = adopt(&mut host).unwrap();
    let report = verify(&mut host, &record).unwrap();
    let subjects: Vec<&str> = report
        .differences
        .iter()
        .map(|difference| difference.subject.as_str())
        .collect();
    assert!(subjects.contains(&"rachi"));
    assert!(subjects.contains(&replaced_present().as_str()));
    assert!(subjects.contains(&replaced_absent().as_str()));
}

#[test]
fn the_machine_can_be_adopted_again_after_an_undo() {
    let machine = Arch::new();
    let mut host = machine.host.clone();
    adopt(&mut host).unwrap();
    take_back(&mut host).unwrap();
    let again = apply(
        &mut host,
        &MemSnapshotFs::new(),
        &paths(),
        &full_plan(),
        second_moment,
        &ApplyOptions::default(),
    );
    assert!(again.is_ok(), "{again:?}");
}

#[test]
fn undo_after_a_power_cut_at_every_point_of_the_apply() {
    let mut cuts = 0;
    for budget in 0..400 {
        let machine = Arch::new();
        let before = machine.installed();
        let mut cut = PowerCut::after(machine.host.clone(), budget);
        let finished = adopt(&mut cut).is_ok();
        let mut host = machine.host.clone();
        if latest(&mut host).is_some() {
            let report = take_back(&mut host);
            assert!(report.is_ok(), "budget {budget}: {report:?}");
            let record = latest(&mut host).unwrap();
            let verdict = verify(&mut host, &record).unwrap();
            assert!(verdict.is_clean(), "budget {budget}: {verdict:?}");
        }
        assert_as_before(&machine, &before);
        if finished {
            break;
        }
        cuts += 1;
    }
    assert!(cuts > 20, "the sweep saw only {cuts} cuts");
}

#[test]
fn an_undo_that_was_cut_is_finished_by_running_it_again() {
    let mut cuts = 0;
    for budget in 0..400 {
        let machine = Arch::new();
        let before = machine.installed();
        let mut host = machine.host.clone();
        adopt(&mut host).unwrap();
        let record = latest(&mut host).unwrap();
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
        }
        assert!(
            verify(&mut host, &record).unwrap().is_clean(),
            "budget {budget}"
        );
        assert_as_before(&machine, &before);
        let entries = record.journal(&mut host).unwrap();
        assert!(
            entries
                .iter()
                .any(|entry| entry.step == "undo" && entry.state == StepState::Done)
        );
        if first.is_ok() {
            break;
        }
        cuts += 1;
    }
    assert!(cuts > 10, "the sweep saw only {cuts} cuts");
}

#[test]
fn a_config_goes_back_only_where_its_place_is_free() {
    let machine = Arch::new();
    let mut host = machine.host.clone();
    adopt(&mut host).unwrap();
    host.tree_mut(|tree| tree.put_file("/home/alice/.config/niri/new.kdl", "made since\n", 0o644));

    let report = take_back(&mut host).unwrap();

    assert_eq!(report.left.len(), 1, "{:?}", report.left);
    assert!(report.left[0].contains("/home/alice/.config/niri"));
    assert_eq!(
        host.file("/home/alice/.config/niri/new.kdl").unwrap(),
        b"made since\n"
    );
    let aside = host
        .tree()
        .paths()
        .filter(|path| path.ends_with(".config/niri/config.kdl"))
        .count();
    assert_eq!(aside, 1, "the config set aside is still there");
    assert!(host.file(CONFIG).is_none());
}

#[test]
fn a_package_that_cannot_be_removed_stops_the_undo_and_names_it() {
    let machine = Arch::new();
    let mut host = machine.host.clone();
    let record = adopt(&mut host).unwrap();
    machine.refuse_removal_of("waybar");

    let error = take_back(&mut host).unwrap_err();

    let ApplyError::PackagesInUse { packages, .. } = &error else {
        panic!("{error}");
    };
    assert_eq!(packages, &["rachi", "waybar", "waybar-portal"]);
    assert!(error.to_string().contains("waybar"));
    let entries = record.journal(&mut host).unwrap();
    let last = entries.last().unwrap();
    assert_eq!(
        (last.step.as_str(), last.state),
        ("undo", StepState::Failed)
    );
    assert!(
        !entries
            .iter()
            .any(|entry| entry.step == "undo" && entry.state == StepState::Done)
    );
    assert!(host.file(record.plan_path()).is_some());
    assert!(host.file(record.files_index_path()).is_some());
    assert!(
        machine
            .installed()
            .iter()
            .any(|line| line.starts_with("waybar"))
    );

    machine.allow_removals();
    take_back(&mut host).unwrap();
    assert!(verify(&mut host, &record).unwrap().is_clean());
}

fn from_snapshot(host: &mut FakeHost, snapshots: &MemSnapshotFs) -> Result<UndoReport, ApplyError> {
    let record = Record::latest(host, &paths()).unwrap().unwrap();
    undo(
        host,
        snapshots,
        &paths(),
        &record,
        second_moment,
        &UndoOptions {
            from_snapshot: true,
        },
    )
}

#[test]
fn our_own_snapshot_is_rolled_back_for_the_next_start() {
    let machine = Arch::new();
    let mut host = machine.host.clone();
    let snapshots = MemSnapshotFs::new().with_config(ConfigId::root());
    apply(
        &mut host,
        &snapshots,
        &paths(),
        &full_plan_with(SnapshotKind::OurBtrfs),
        first_moment,
        &ApplyOptions::default(),
    )
    .unwrap();

    let report = from_snapshot(&mut host, &snapshots).unwrap();

    assert_eq!(report.method, UndoMethod::Snapshot);
    assert!(
        snapshots
            .transcript()
            .iter()
            .any(|line| line.starts_with("rollback root/")),
        "{:?}",
        snapshots.transcript()
    );
    assert!(machine.removals().is_empty(), "the record is not used");
    let record = latest(&mut host).unwrap();
    let entries = record.journal(&mut host).unwrap();
    assert!(
        entries
            .iter()
            .any(|entry| entry.step == "undo" && entry.state == StepState::Done)
    );
}

#[test]
fn a_snapper_snapshot_is_not_ours_to_roll_back() {
    let machine = Arch::new();
    let mut host = machine.host.clone();
    adopt(&mut host).unwrap();
    let error = from_snapshot(&mut host, &MemSnapshotFs::new()).unwrap_err();
    assert!(
        matches!(error, ApplyError::SnapshotUndoUnavailable(_)),
        "{error}"
    );
    let record = latest(&mut host).unwrap();
    let entries = record.journal(&mut host).unwrap();
    let last = entries.last().unwrap();
    assert_eq!(
        (last.step.as_str(), last.state),
        ("undo", StepState::Failed)
    );
}

#[test]
fn the_removal_runs_with_the_initramfs_hook_turned_off() {
    let machine = Arch::new();
    let mut host = machine.host.clone();
    let record = adopt(&mut host).unwrap();
    host.tree_mut(|tree| tree.remove(&record.dir().join("pacman-hooks")));

    take_back(&mut host).unwrap();

    let call = host
        .transcript()
        .into_iter()
        .find(|line| line.contains("pacman --remove"))
        .unwrap();
    let mask = record.dir().join("pacman-hooks");
    assert!(
        call.contains(&format!("--hookdir {}/", mask.display())),
        "{call}"
    );
    assert!(
        host.tree().exists(&mask.join(adopt_apply::INITRAMFS_HOOK)),
        "undo lays the mask again when it is gone"
    );
}

#[test]
fn after_a_cut_package_step_everything_it_brought_goes_explicit_or_not() {
    let machine = Arch::new();
    let before = machine.installed();
    let mut host = machine.host.clone();
    machine.cut_the_next_install(&["libxcb", "fontconfig"]);
    adopt(&mut host).unwrap_err();
    assert_ne!(machine.installed(), before);

    let lock = paths().package_db_lock();
    assert!(host.tree().exists(&lock), "the cut left the lock");

    let report = take_back(&mut host).unwrap();

    assert_eq!(machine.removals(), [["fontconfig", "libxcb"]]);
    assert_eq!(machine.installed(), before);
    assert!(!host.tree().exists(&lock));
    assert!(
        report
            .reversed
            .iter()
            .any(|line| line.contains("removed the lock")),
        "{:?}",
        report.reversed
    );
}

#[test]
fn the_lock_stays_while_a_package_manager_runs() {
    let machine = Arch::new();
    let mut host = machine.host.clone();
    machine.cut_the_next_install(&["libxcb"]);
    adopt(&mut host).unwrap_err();
    host.handle(Box::new(|_, argv, _| {
        (argv == ["pgrep", "--exact", "pacman"]).then(|| Output::ok("4242\n"))
    }));

    take_back(&mut host).unwrap_err();

    assert!(host.tree().exists(&paths().package_db_lock()));
    assert!(machine.removals().is_empty());
}
