mod common;

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;

use adopt_apply::{ApplyError, ApplyOptions, Record, StepState, apply, unfinished};
use adopt_plan::AdoptPlan;
use common::{
    ENABLED_SERVICE, PowerCut, SERVICE, first_moment, full_plan, journal_of, machine, record_dir,
    replaced_absent, replaced_present, second_moment,
};
use rachi_host::{FakeHost, Host, Output};
use rachi_paths::SystemPaths;
use rachi_snap::MemSnapshotFs;

fn paths() -> SystemPaths {
    SystemPaths::default()
}

/// The machine of the protection tests with the answers the later steps ask.
fn full_machine() -> FakeHost {
    machine()
        .with_reply("readlink", Output::failed(1, ""))
        .with_reply("systemctl is-enabled", Output::failed(1, "disabled"))
        .with_reply(
            &format!("systemctl is-enabled {ENABLED_SERVICE}"),
            Output::ok("enabled\n"),
        )
}

fn run(host: &mut dyn Host) -> Result<Record, ApplyError> {
    apply(
        host,
        &MemSnapshotFs::new(),
        &paths(),
        &full_plan(),
        first_moment,
        &ApplyOptions::default(),
    )
}

fn names(entries: &[adopt_apply::JournalEntry], state: StepState) -> Vec<&str> {
    entries
        .iter()
        .filter(|entry| entry.state == state)
        .map(|entry| entry.step.as_str())
        .collect()
}

#[test]
fn every_step_is_journaled_in_the_order_of_the_plan() {
    let mut host = full_machine();
    let record = run(&mut host).unwrap();
    let entries = journal_of(&mut host, &record);
    let expected = [
        "take_snapshot",
        "write_record",
        "move_user_configs",
        "install_packages",
        "add_session",
        "lay_defaults",
        "enable_services",
        "write_install_toml",
    ];
    assert_eq!(names(&entries, StepState::Started), expected);
    assert_eq!(names(&entries, StepState::Done), expected);
    assert!(unfinished(&entries).is_empty());
}

#[test]
fn install_toml_says_adopted() {
    let mut host = full_machine();
    run(&mut host).unwrap();
    let text = host.file(paths().install_record()).unwrap();
    assert_eq!(text, b"schema = 1\nmode = \"adopted\"\n");
}

#[test]
fn pacman_gets_exactly_the_missing_packages_and_they_are_recorded() {
    let mut host = full_machine();
    let record = run(&mut host).unwrap();
    let transcript = host.transcript();
    let call = transcript
        .iter()
        .find(|line| line.contains("pacman --sync"))
        .unwrap();
    assert!(call.ends_with("rachi swaybg"), "{call}");
    assert!(call.contains("--needed --noconfirm"), "{call}");
    assert!(!call.contains("--config"), "{call}");
    let added = progress_of(&mut host, &record, "install_packages");
    assert_eq!(
        added,
        [serde_json::json!({ "added_packages": ["rachi", "swaybg"] })]
    );
}

fn progress_of(host: &mut FakeHost, record: &Record, step: &str) -> Vec<serde_json::Value> {
    journal_of(host, record)
        .into_iter()
        .filter(|entry| entry.step == step && entry.state == StepState::Progress)
        .filter_map(|entry| entry.detail)
        .collect()
}

#[test]
fn a_package_that_is_installed_is_not_in_added_packages() {
    let mut host = full_machine();
    let record = run(&mut host).unwrap();
    let added = progress_of(&mut host, &record, "install_packages");
    assert!(!added[0].to_string().contains("niri"));
}

#[test]
fn the_repository_comes_before_the_repositories_of_the_system() {
    let mut host = full_machine().with_file(
        paths().package_manager_config(),
        "[options]\nArchitecture = auto\n\n[core]\nInclude = /etc/pacman.d/mirrorlist\n\n[extra]\nInclude = /etc/pacman.d/mirrorlist\n",
    );
    let options = ApplyOptions {
        repository: Some("/srv/repo".into()),
    };
    let record = apply(
        &mut host,
        &MemSnapshotFs::new(),
        &paths(),
        &full_plan(),
        first_moment,
        &options,
    )
    .unwrap();
    let config_path = record.dir().join("pacman-repository.conf");
    let text = String::from_utf8(host.file(&config_path).unwrap()).unwrap();
    let ours = text.find("[rachi-adopt]").unwrap();
    assert!(text.find("[options]").unwrap() < ours, "{text}");
    assert!(ours < text.find("[core]").unwrap(), "{text}");
    assert!(text.contains("Architecture = auto"), "{text}");
    assert!(text.contains("[extra]"), "{text}");
}

#[test]
fn a_repository_adds_a_config_with_it_and_nothing_else_does() {
    let mut host = full_machine();
    let options = ApplyOptions {
        repository: Some("/srv/repo".into()),
    };
    let record = apply(
        &mut host,
        &MemSnapshotFs::new(),
        &paths(),
        &full_plan(),
        first_moment,
        &options,
    )
    .unwrap();
    let config_path = record.dir().join("pacman-repository.conf");
    let text = String::from_utf8(host.file(&config_path).unwrap()).unwrap();
    assert!(text.contains("[rachi-adopt]"), "{text}");
    assert!(text.contains("SigLevel = Optional TrustAll"), "{text}");
    assert!(text.contains("Server = file:///srv/repo"), "{text}");
    let call = host
        .transcript()
        .into_iter()
        .find(|line| line.contains("pacman --sync"))
        .unwrap();
    assert!(
        call.contains(&format!("--config {}", config_path.display())),
        "{call}"
    );
}

#[test]
fn replaced_files_are_copied_before_pacman_may_overwrite_them() {
    let copy_was_there = Rc::new(Cell::new(false));
    let host = full_machine();
    let seen = Rc::clone(&copy_was_there);
    host.handle(Box::new(move |tree, argv, _| {
        if argv.starts_with(&["pacman", "--sync"]) {
            let copy = record_dir("20261210T043229Z")
                .join("files")
                .join(replaced_present().trim_start_matches('/'));
            seen.set(tree.file(&copy) == Some(b"old hook\n".as_slice()));
        }
        argv.first()
            .filter(|program| **program == "stat")
            .map(|_| Output::ok("644 0 0\n"))
    }));
    let mut host = host;
    run(&mut host).unwrap();
    assert!(copy_was_there.get());
    let call = host
        .transcript()
        .into_iter()
        .find(|line| line.contains("pacman --sync"))
        .unwrap();
    assert!(
        call.contains(&format!("--overwrite {}", replaced_present())),
        "{call}"
    );
}

#[test]
fn the_session_file_is_laid_when_the_package_did_not_bring_it() {
    let mut host = full_machine();
    let record = run(&mut host).unwrap();
    let session = paths().wayland_sessions_dir().join("rachi.desktop");
    assert!(host.file(&session).is_some());
    let progress = progress_of(&mut host, &record, "add_session");
    assert_eq!(progress.len(), 1);
    let index = record.replaced_files(&mut host).unwrap();
    assert!(
        index
            .iter()
            .any(|file| file.path == session.to_string_lossy() && !file.existed)
    );
}

#[test]
fn a_session_the_package_brought_records_nothing_to_undo() {
    let mut host = full_machine();
    host.tree_mut(|tree| {
        tree.put_file(
            paths().wayland_sessions_dir().join("niri.desktop"),
            "",
            0o644,
        );
    });
    let record = run(&mut host).unwrap();
    assert!(progress_of(&mut host, &record, "add_session").is_empty());
    assert!(
        host.file(paths().wayland_sessions_dir().join("rachi.desktop"))
            .is_none()
    );
}

#[test]
fn defaults_are_linked_for_every_user_and_noted_before() {
    let mut host = full_machine();
    let record = run(&mut host).unwrap();
    let links: Vec<String> = host
        .transcript()
        .into_iter()
        .filter(|line| line.contains("ln --symbolic --no-dereference"))
        .collect();
    assert_eq!(links.len(), 1, "only alice has a home: {links:?}");
    let expected = format!(
        "{} /home/alice/.config/rachi/defaults",
        paths().defaults_dir().display()
    );
    assert!(links[0].ends_with(&expected), "{}", links[0]);
    let progress = progress_of(&mut host, &record, "lay_defaults");
    assert_eq!(progress[0]["defaults_link"]["user"], "alice");
    assert_eq!(progress[0]["defaults_link"]["uid"], 1000);
}

#[test]
fn a_defaults_link_of_the_user_is_left_alone() {
    let mut host = full_machine().with_reply("readlink", Output::ok("/elsewhere\n"));
    let record = run(&mut host).unwrap();
    assert!(progress_of(&mut host, &record, "lay_defaults").is_empty());
    assert!(
        !host
            .transcript()
            .iter()
            .any(|line| line.contains("ln --symbolic --no-dereference"))
    );
}

#[test]
fn only_the_services_that_were_off_are_enabled_and_recorded() {
    let mut host = full_machine();
    let record = run(&mut host).unwrap();
    let enables: Vec<String> = host
        .transcript()
        .into_iter()
        .filter(|line| line.contains("systemctl enable"))
        .collect();
    assert_eq!(enables, [format!("run: systemctl enable {SERVICE}")]);
    let progress = progress_of(&mut host, &record, "enable_services");
    assert_eq!(
        progress,
        [serde_json::json!({ "enabled_service": SERVICE })]
    );
}

#[test]
fn a_failing_pacman_stops_the_run_and_leaves_the_record() {
    let mut host = full_machine().with_reply("pacman --sync", Output::failed(1, "boom"));
    let error = run(&mut host).unwrap_err();
    let ApplyError::Step { step, record, .. } = &error else {
        panic!("{error}");
    };
    assert_eq!(*step, "install_packages");
    let record = Record::open(&mut host, Path::new(record)).unwrap();
    let entries = journal_of(&mut host, &record);
    let last = entries.last().unwrap();
    assert_eq!(
        (last.step.as_str(), last.state),
        ("install_packages", StepState::Failed)
    );
    assert!(last.detail.as_ref().unwrap().to_string().contains("boom"));
    assert!(unfinished(&entries).is_empty());
    assert!(!entries.iter().any(|entry| entry.step == "add_session"));
    assert!(host.file(paths().install_record()).is_none());
    assert!(host.file(record.plan_path()).is_some());
}

#[test]
fn a_run_that_did_not_finish_blocks_the_next_one_until_undone() {
    let mut host = full_machine().with_reply("pacman --sync", Output::failed(1, "boom"));
    run(&mut host).unwrap_err();
    let error = apply(
        &mut host,
        &MemSnapshotFs::new(),
        &paths(),
        &full_plan(),
        second_moment,
        &ApplyOptions::default(),
    )
    .unwrap_err();
    assert!(matches!(error, ApplyError::Interrupted { .. }), "{error}");
    assert_eq!(
        host.list(&paths().adopt_records_dir())
            .unwrap()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn an_undone_run_does_not_block() {
    let mut host = full_machine().with_reply("pacman --sync", Output::failed(1, "boom"));
    let record = run(&mut host).unwrap_err_record(&mut host);
    record
        .log(
            &mut host,
            adopt_apply::JournalEntryAt {
                index: 0,
                step: "undo",
                state: StepState::Done,
                at: first_moment(),
            },
            None,
        )
        .unwrap();
    let again = apply(
        &mut host,
        &MemSnapshotFs::new(),
        &paths(),
        &full_plan(),
        second_moment,
        &ApplyOptions::default(),
    );
    assert!(matches!(again, Err(ApplyError::Step { .. })), "{again:?}");
}

trait ErrRecord {
    fn unwrap_err_record(self, host: &mut FakeHost) -> Record;
}

impl ErrRecord for Result<Record, ApplyError> {
    fn unwrap_err_record(self, host: &mut FakeHost) -> Record {
        let ApplyError::Step { record, .. } = self.unwrap_err() else {
            panic!("a step error was expected");
        };
        Record::open(host, Path::new(&record)).unwrap()
    }
}

#[test]
fn a_refusal_of_the_plan_applies_nothing() {
    let mut host = full_machine();
    let refusal = AdoptPlan::Refused(adopt_plan::Refusal {
        id: adopt_plan::RefusalId::Nixos,
        reason: String::new(),
    });
    let error = apply(
        &mut host,
        &MemSnapshotFs::new(),
        &paths(),
        &refusal,
        first_moment,
        &ApplyOptions::default(),
    )
    .unwrap_err();
    assert!(matches!(error, ApplyError::NothingToProtect));
}

#[test]
fn a_power_cut_at_any_call_leaves_a_journal_with_at_most_one_open_step() {
    let mut interrupted = 0;
    let mut finished = false;
    for budget in 0..400 {
        let machine = full_machine();
        let mut dying = PowerCut::after(machine.clone(), budget);
        let result = run(&mut dying);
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
            finished = true;
            continue;
        }
        if !open.is_empty() {
            interrupted += 1;
        }
        let blocked = apply(
            &mut reader,
            &MemSnapshotFs::new(),
            &paths(),
            &full_plan(),
            second_moment,
            &ApplyOptions::default(),
        );
        assert!(
            matches!(blocked, Err(ApplyError::Interrupted { .. })) || entries.is_empty(),
            "budget {budget}: {blocked:?}"
        );
    }
    assert!(finished, "a large enough budget finishes the run");
    assert!(
        interrupted > 10,
        "the cut fell inside a step {interrupted} times"
    );
}

#[test]
fn files_the_plan_did_not_know_are_not_in_the_index_unless_laid() {
    let mut host = full_machine();
    let record = run(&mut host).unwrap();
    let index = record.replaced_files(&mut host).unwrap();
    let paths_in_index: Vec<&str> = index.iter().map(|file| file.path.as_str()).collect();
    assert!(paths_in_index.contains(&replaced_present().as_str()));
    assert!(paths_in_index.contains(&replaced_absent().as_str()));
    let install_record = paths().install_record();
    assert!(paths_in_index.contains(&install_record.to_str().unwrap()));
}

#[test]
fn pacman_runs_with_the_initramfs_hook_turned_off_and_the_hooks_of_the_administrator() {
    let administrator = paths().package_manager_user_hooks_dir();
    let mut host = full_machine();
    host.tree_mut(|tree| tree.put_dir(&administrator));
    let record = run(&mut host).unwrap();
    let mask = record.dir().join("pacman-hooks");
    let call = pacman_sync_call(&host);
    let directories = format!(
        "--hookdir {}/ --hookdir {}/",
        administrator.display(),
        mask.display()
    );
    assert!(call.contains(&directories), "{call}");
    let link = host
        .transcript()
        .into_iter()
        .find(|line| line.contains(adopt_apply::INITRAMFS_HOOK))
        .unwrap();
    assert!(
        link.ends_with(&format!(
            "ln --symbolic --force {} {}",
            paths().null_device().display(),
            mask.join(adopt_apply::INITRAMFS_HOOK).display()
        )),
        "{link}"
    );
}

#[test]
fn a_missing_hook_directory_of_the_administrator_is_not_passed() {
    let mut host = full_machine();
    let record = run(&mut host).unwrap();
    let call = pacman_sync_call(&host);
    let administrator = paths().package_manager_user_hooks_dir();
    assert!(
        !call.contains(&administrator.display().to_string()),
        "{call}"
    );
    let mask = record.dir().join("pacman-hooks");
    assert!(
        call.contains(&format!("--hookdir {}/", mask.display())),
        "{call}"
    );
}

fn pacman_sync_call(host: &FakeHost) -> String {
    host.transcript()
        .into_iter()
        .find(|line| line.contains("pacman --sync"))
        .unwrap()
}
