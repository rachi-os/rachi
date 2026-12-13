mod common;

use adopt_apply::{
    ApplyError, MovedAside, PackagesBefore, Record, SnapshotMethod, StepState, protect, stamp,
    unfinished,
};
use adopt_plan::{AdoptPlan, SnapshotKind};
use common::{
    PowerCut, first_moment, journal_of, machine, plan_with, record_dir, replaced_absent,
    replaced_present, second_moment, states,
};
use rachi_host::Host;
use rachi_paths::SystemPaths;
use rachi_snap::{ConfigId, MemSnapshotFs, SnapshotFs, Timestamp};
use std::path::Path;

fn paths() -> SystemPaths {
    SystemPaths::default()
}

const FIRST: &str = "20261210T043229Z";
const SECOND: &str = "20261211T090000Z";

#[test]
fn the_record_has_the_layout_and_the_contents_undo_needs() {
    let mut host = machine();
    let plan = plan_with(SnapshotKind::None);
    let record = protect(
        &mut host,
        &MemSnapshotFs::new(),
        &paths(),
        &plan,
        first_moment,
    )
    .unwrap();

    assert_eq!(record.dir(), record_dir(FIRST));
    let names = host.list(record.dir()).unwrap().unwrap();
    assert_eq!(
        names,
        [
            "files",
            "journal.jsonl",
            "packages-before.txt",
            "plan.json",
            "snapshots.json"
        ]
    );
    assert_eq!(
        record.plan(&mut host).unwrap(),
        serde_json::to_value(&plan).unwrap()
    );

    let packages = record.packages_before(&mut host).unwrap();
    assert_eq!(
        packages,
        PackagesBefore {
            explicit: vec!["base 3-1".into(), "niri 25.8-1".into()],
            installed: vec![
                "base 3-1".into(),
                "glibc 2.42-1".into(),
                "niri 25.8-1".into()
            ],
        }
    );

    let replaced = record.replaced_files(&mut host).unwrap();
    assert_eq!(replaced.len(), 2);
    let present = &replaced[0];
    assert!(present.existed);
    assert_eq!(present.ownership.unwrap().mode, 0o644);
    assert_eq!(
        host.read(&record.copy_of(&replaced_present()))
            .unwrap()
            .unwrap(),
        b"old hook\n"
    );
    let absent = &replaced[1];
    assert_eq!(
        (absent.path.as_str(), absent.existed),
        (replaced_absent().as_str(), false)
    );
    assert!(absent.ownership.is_none());
    assert!(!host.exists(&record.copy_of(&replaced_absent())).unwrap());
}

#[test]
fn every_step_is_started_before_it_is_done() {
    let mut host = machine();
    let plan = plan_with(SnapshotKind::None);
    let record = protect(
        &mut host,
        &MemSnapshotFs::new(),
        &paths(),
        &plan,
        first_moment,
    )
    .unwrap();
    let entries = journal_of(&mut host, &record);
    let names: Vec<&str> = entries.iter().map(|entry| entry.step.as_str()).collect();
    assert_eq!(names[0], "write_record");
    let lines = states(&entries);
    assert_eq!(
        lines,
        [
            (0, StepState::Started),
            (0, StepState::Done),
            (1, StepState::Started),
            (1, StepState::Done),
            (2, StepState::Started),
            (2, StepState::Progress),
            (2, StepState::Done),
        ]
    );
    assert!(unfinished(&entries).is_empty());
    let progress = entries[5].detail.clone().unwrap();
    let moved: MovedAside = serde_json::from_value(progress["moved_aside"].clone()).unwrap();
    assert_eq!(
        moved,
        MovedAside {
            user: "alice".into(),
            from: "/home/alice/.config/niri".into(),
            to: format!("/home/alice/.local/share/rachi/adopt-{FIRST}/.config/niri"),
            uid: 1000,
            gid: 100,
        }
    );
}

#[test]
fn a_power_cut_at_any_call_leaves_a_journal_that_shows_where() {
    let plan = plan_with(SnapshotKind::SnapperRoot);
    let mut interrupted = 0;
    for budget in 0..60 {
        let machine = machine();
        let mut dying = PowerCut::after(machine.clone(), budget);
        let result = protect(
            &mut dying,
            &MemSnapshotFs::new(),
            &paths(),
            &plan,
            first_moment,
        );
        let mut reader = machine.clone();
        let Some(record) = Record::latest(&mut reader, &paths()).unwrap() else {
            assert!(result.is_err(), "no record, no success: budget {budget}");
            continue;
        };
        let entries = journal_of(&mut reader, &record);
        let open = unfinished(&entries);
        assert!(open.len() <= 1, "budget {budget}: {open:?}");
        if result.is_ok() {
            assert!(open.is_empty());
            continue;
        }
        let done: Vec<usize> = entries
            .iter()
            .filter(|entry| entry.state == StepState::Done)
            .map(|entry| entry.index)
            .collect();
        let expected: Vec<usize> = (0..done.len()).collect();
        assert_eq!(
            done, expected,
            "budget {budget}: steps finish in plan order"
        );
        if !open.is_empty() {
            interrupted += 1;
            assert_eq!(
                open[0],
                done.len(),
                "budget {budget}: the step after the last done"
            );
        }
    }
    assert!(
        interrupted > 3,
        "the sweep saw the cut inside a step {interrupted} times"
    );
}

#[test]
fn a_failed_step_is_journaled_as_failed_and_the_error_comes_back() {
    let mut host = machine().with_reply(
        "snapper --config root create",
        rachi_host::Output::failed(1, "no config"),
    );
    let plan = plan_with(SnapshotKind::SnapperRoot);
    let error = protect(
        &mut host,
        &MemSnapshotFs::new(),
        &paths(),
        &plan,
        first_moment,
    )
    .unwrap_err();
    assert!(error.to_string().contains("no config"), "{error}");
    let record = Record::latest(&mut host, &paths()).unwrap().unwrap();
    let entries = journal_of(&mut host, &record);
    assert_eq!(
        states(&entries),
        [
            (0, StepState::Started),
            (0, StepState::Done),
            (1, StepState::Started),
            (1, StepState::Failed),
        ]
    );
    assert!(unfinished(&entries).is_empty());
}

#[test]
fn snapper_takes_pre_snapshots_with_the_description_of_the_run() {
    let mut host = machine().with_file(paths().snapper_config("home"), "");
    let plan = plan_with(SnapshotKind::SnapperRoot);
    let record = protect(
        &mut host,
        &MemSnapshotFs::new(),
        &paths(),
        &plan,
        first_moment,
    )
    .unwrap();
    let snapper: Vec<String> = host
        .transcript()
        .into_iter()
        .filter(|line| line.contains("snapper"))
        .collect();
    assert_eq!(
        snapper,
        [
            "run: snapper --config root create --type pre --print-number --description rachi adopt 2026-12-10T04:32:29Z",
            "run: snapper --config home create --type pre --print-number --description rachi adopt 2026-12-10T04:32:29Z",
        ]
    );
    let taken = record.snapshots(&mut host).unwrap().unwrap();
    assert_eq!(taken.method, SnapshotMethod::SnapperRoot);
    let ids: Vec<(&str, &str)> = taken
        .taken
        .iter()
        .map(|snapshot| (snapshot.config.as_str(), snapshot.id.as_str()))
        .collect();
    assert_eq!(ids, [("root", "root/17"), ("home", "home/18")]);
}

#[test]
fn snapper_asks_only_for_the_configurations_the_administrator_has() {
    let mut host = machine();
    let plan = plan_with(SnapshotKind::SnapperRoot);
    let record = protect(
        &mut host,
        &MemSnapshotFs::new(),
        &paths(),
        &plan,
        first_moment,
    )
    .unwrap();
    let taken = record.snapshots(&mut host).unwrap().unwrap();
    assert_eq!(taken.taken.len(), 1);
    assert_eq!(taken.taken[0].config, "root");
}

#[test]
fn our_btrfs_snapshots_go_through_rachi_snap() {
    let mut host = machine();
    let snapshots = MemSnapshotFs::new().with_config(ConfigId::home());
    let plan = plan_with(SnapshotKind::OurBtrfs);
    let record = protect(&mut host, &snapshots, &paths(), &plan, first_moment).unwrap();
    assert!(
        host.transcript()
            .iter()
            .all(|line| !line.contains("snapper"))
    );
    assert_eq!(
        snapshots.transcript(),
        ["create root single", "create home single"]
    );
    let taken = record.snapshots(&mut host).unwrap().unwrap();
    assert_eq!(taken.method, SnapshotMethod::OurBtrfs);
    assert_eq!(taken.taken.len(), 2);
    let listed = snapshots.list(&ConfigId::root()).unwrap();
    assert_eq!(listed[0].meta["rachi-adopt"], FIRST);
    assert_eq!(
        taken
            .taken
            .iter()
            .find(|one| one.config == "root")
            .unwrap()
            .id,
        "root/1"
    );
}

#[test]
fn without_snapshots_nothing_is_called_and_the_record_says_none() {
    let mut host = machine();
    let snapshots = MemSnapshotFs::new();
    let plan = plan_with(SnapshotKind::None);
    let record = protect(&mut host, &snapshots, &paths(), &plan, first_moment).unwrap();
    assert!(
        host.transcript()
            .iter()
            .all(|line| !line.contains("snapper"))
    );
    assert!(snapshots.transcript().is_empty());
    let taken = record.snapshots(&mut host).unwrap().unwrap();
    assert_eq!((taken.method, taken.taken.len()), (SnapshotMethod::None, 0));
}

#[test]
fn user_configs_move_with_their_bytes_and_nothing_is_deleted() {
    let mut host = machine();
    let plan = plan_with(SnapshotKind::None);
    protect(
        &mut host,
        &MemSnapshotFs::new(),
        &paths(),
        &plan,
        first_moment,
    )
    .unwrap();
    let aside = format!("/home/alice/.local/share/rachi/adopt-{FIRST}");

    assert_eq!(
        host.file(format!("{aside}/.config/niri/config.kdl"))
            .unwrap(),
        b"alice's niri\n"
    );
    assert!(!host.tree().exists(Path::new("/home/alice/.config/niri")));
    assert_eq!(
        host.file("/home/alice/.config/other/keep").unwrap(),
        b"untouched\n"
    );
    assert!(
        !host
            .tree()
            .exists(Path::new(&format!("{aside}/.config/quickshell")))
    );
    assert!(!host.tree().exists(Path::new("/home/bob")));
    assert!(
        host.transcript()
            .iter()
            .all(|line| !line.starts_with("remove:"))
    );
    assert!(
        host.transcript().iter().any(
            |line| line == &format!("rename: /home/alice/.config/niri -> {aside}/.config/niri")
        )
    );
    let chowns: Vec<String> = host
        .transcript()
        .into_iter()
        .filter(|line| line.starts_with("run: chown"))
        .collect();
    assert_eq!(chowns.len(), 5);
    assert!(
        chowns
            .iter()
            .all(|line| line.starts_with("run: chown 1000:1000 /home/alice/.local"))
    );
}

#[test]
fn across_file_systems_the_config_is_copied_with_its_owner_and_then_removed() {
    let mut host = machine();
    host.fail_on("rename: /home/alice/.config/niri");
    let plan = plan_with(SnapshotKind::None);
    protect(
        &mut host,
        &MemSnapshotFs::new(),
        &paths(),
        &plan,
        first_moment,
    )
    .unwrap();
    let lines = host.transcript();
    let copy = lines
        .iter()
        .position(|line| line.starts_with("run: cp --archive"))
        .unwrap();
    let removal = lines
        .iter()
        .position(|line| line.starts_with("run: rm --recursive"))
        .unwrap();
    assert!(copy < removal);
    assert!(lines[copy].ends_with(&format!(
        "/home/alice/.config/niri /home/alice/.local/share/rachi/adopt-{FIRST}/.config/niri"
    )));
}

#[test]
fn a_second_run_at_another_moment_does_not_overwrite_the_first() {
    let mut host = machine();
    let plan = plan_with(SnapshotKind::None);
    let snapshots = MemSnapshotFs::new();
    let first = protect(&mut host, &snapshots, &paths(), &plan, first_moment).unwrap();
    let plan_before = host.read(&first.plan_path()).unwrap().unwrap();
    let journal_before = host.read(&first.journal_path()).unwrap().unwrap();

    let second = protect(&mut host, &snapshots, &paths(), &plan, second_moment).unwrap();
    assert_eq!(second.dir(), record_dir(SECOND));
    assert_eq!(host.read(&first.plan_path()).unwrap().unwrap(), plan_before);
    assert_eq!(
        host.read(&first.journal_path()).unwrap().unwrap(),
        journal_before
    );
    assert_eq!(
        host.list(paths().adopt_records_dir().as_path())
            .unwrap()
            .unwrap(),
        [FIRST, SECOND]
    );
    assert_eq!(
        Record::latest(&mut host, &paths()).unwrap().unwrap(),
        second
    );
    assert_eq!(second.stamp(), stamp(second_moment()));
}

#[test]
fn a_run_at_the_same_moment_is_refused_and_the_first_stays() {
    let mut host = machine();
    let plan = plan_with(SnapshotKind::None);
    let snapshots = MemSnapshotFs::new();
    let first = protect(&mut host, &snapshots, &paths(), &plan, first_moment).unwrap();
    let journal_before = host.read(&first.journal_path()).unwrap().unwrap();
    let error = protect(&mut host, &snapshots, &paths(), &plan, first_moment).unwrap_err();
    assert!(matches!(error, ApplyError::RecordExists(_)));
    assert_eq!(
        host.read(&first.journal_path()).unwrap().unwrap(),
        journal_before
    );
}

#[test]
fn a_refusal_has_nothing_to_protect_and_leaves_no_record() {
    let mut host = machine();
    let refusal = AdoptPlan::Refused(adopt_plan::Refusal {
        id: adopt_plan::RefusalId::Nixos,
        reason: "no".into(),
    });
    let error = protect(
        &mut host,
        &MemSnapshotFs::new(),
        &paths(),
        &refusal,
        first_moment,
    )
    .unwrap_err();
    assert!(matches!(error, ApplyError::NothingToProtect));
    assert!(host.transcript().is_empty());
    assert!(Record::latest(&mut host, &paths()).unwrap().is_none());
    let _: Timestamp = first_moment();
}
