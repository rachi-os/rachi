//! The steps that turn the shell on: the modules and the session user units.

mod common;

use adopt_apply::{
    ApplyError, ApplyOptions, Record, StepState, UndoOptions, UndoReport, apply, undo, unfinished,
};
use adopt_plan::{AdoptPlan, AdoptStep};
use common::{Arch, first_moment, full_plan, journal_of, second_moment};
use rachi_host::Host;
use rachi_paths::SystemPaths;
use rachi_snap::MemSnapshotFs;
use serde_json::json;

const MODULE: &str = "shell.rachi";
const OTHER_MODULE: &str = "wm.niri";
const UNIT: &str = "rachi-shell.service";
const OTHER_UNIT: &str = "rachi-notifyd.service";

fn paths() -> SystemPaths {
    SystemPaths::default()
}

/// The plan of a whole adopt with both shell steps after the services.
fn shell_plan() -> AdoptPlan {
    let AdoptPlan::Plan {
        packages_to_add,
        files_to_replace,
        user_configs_to_move,
        snapshot,
        bootloader,
        guarantees,
        mut steps,
        ..
    } = full_plan()
    else {
        unreachable!()
    };
    let services = steps
        .iter()
        .position(|step| matches!(step, AdoptStep::EnableServices { .. }))
        .expect("the plan enables services");
    steps.insert(
        services + 1,
        AdoptStep::EnableModules {
            modules: vec![MODULE.to_owned(), OTHER_MODULE.to_owned()],
        },
    );
    steps.insert(
        services + 2,
        AdoptStep::EnableUserUnits {
            units: vec![UNIT.to_owned(), OTHER_UNIT.to_owned()],
        },
    );
    AdoptPlan::Plan {
        packages_to_add,
        files_to_replace,
        user_configs_to_move,
        modules_to_enable: vec![MODULE.to_owned(), OTHER_MODULE.to_owned()],
        user_units_to_enable: vec![UNIT.to_owned(), OTHER_UNIT.to_owned()],
        snapshot,
        bootloader,
        guarantees,
        steps,
    }
}

fn machine() -> Arch {
    Arch::new().with_module(MODULE).with_module(OTHER_MODULE)
}

fn adopt(host: &mut dyn Host) -> Result<Record, ApplyError> {
    apply(
        host,
        &MemSnapshotFs::new(),
        &paths(),
        &shell_plan(),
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

fn calls(machine: &Arch, needle: &str) -> Vec<String> {
    machine
        .host
        .transcript()
        .into_iter()
        .filter(|line| line.contains(needle))
        .collect()
}

fn progress_of(host: &mut impl Host, record: &Record, step: &str) -> Vec<serde_json::Value> {
    journal_of(host, record)
        .into_iter()
        .filter(|entry| entry.step == step && entry.state == StepState::Progress)
        .filter_map(|entry| entry.detail)
        .collect()
}

#[test]
fn modules_and_units_that_were_off_are_enabled_and_recorded() {
    let machine = machine();
    let mut host = machine.host.clone();
    let record = adopt(&mut host).unwrap();
    for module in [MODULE, OTHER_MODULE] {
        assert!(machine.module_on(module), "{module}");
    }
    for unit in [UNIT, OTHER_UNIT] {
        assert!(machine.global_unit_on(unit), "{unit}");
    }
    assert_eq!(
        progress_of(&mut host, &record, "enable_modules"),
        [
            json!({ "enabled_module": MODULE }),
            json!({ "enabled_module": OTHER_MODULE })
        ]
    );
    assert_eq!(
        progress_of(&mut host, &record, "enable_user_units"),
        [
            json!({ "enabled_user_unit": UNIT }),
            json!({ "enabled_user_unit": OTHER_UNIT })
        ]
    );
    assert!(unfinished(&journal_of(&mut host, &record)).is_empty());
}

#[test]
fn what_is_already_on_is_left_and_not_recorded() {
    let machine = machine();
    machine.turn_module_on(MODULE);
    machine.turn_global_unit_on(UNIT);
    let mut host = machine.host.clone();
    let record = adopt(&mut host).unwrap();
    assert_eq!(
        calls(&machine, "rachi module enable"),
        [format!("run: rachi module enable {OTHER_MODULE}")]
    );
    assert_eq!(
        calls(&machine, "systemctl --global enable"),
        [format!("run: systemctl --global enable {OTHER_UNIT}")]
    );
    assert_eq!(
        progress_of(&mut host, &record, "enable_modules"),
        [json!({ "enabled_module": OTHER_MODULE })]
    );
    take_back(&mut host).unwrap();
    assert!(machine.module_on(MODULE));
    assert!(machine.global_unit_on(UNIT));
    assert!(!machine.module_on(OTHER_MODULE));
    assert!(!machine.global_unit_on(OTHER_UNIT));
}

#[test]
fn undo_turns_off_what_the_run_turned_on() {
    let machine = machine();
    let mut host = machine.host.clone();
    adopt(&mut host).unwrap();
    take_back(&mut host).unwrap();
    for module in [MODULE, OTHER_MODULE] {
        assert!(!machine.module_on(module), "{module}");
    }
    for unit in [UNIT, OTHER_UNIT] {
        assert!(!machine.global_unit_on(unit), "{unit}");
    }
}

#[test]
fn undo_twice_does_the_changes_once() {
    let machine = machine();
    let mut host = machine.host.clone();
    adopt(&mut host).unwrap();
    take_back(&mut host).unwrap();
    take_back(&mut host).unwrap();
    assert_eq!(calls(&machine, "rachi module disable").len(), 2);
    assert_eq!(calls(&machine, "systemctl --global disable").len(), 2);
}

#[test]
fn a_cut_after_progress_leaves_undo_nothing_to_do() {
    let machine = machine();
    machine.host.fail_on("run: rachi module enable");
    let mut host = machine.host.clone();
    let error = adopt(&mut host).unwrap_err();
    assert!(
        matches!(
            error,
            ApplyError::Step {
                step: "enable_modules",
                ..
            }
        ),
        "{error}"
    );
    let record = Record::latest(&mut host, &paths()).unwrap().unwrap();
    assert_eq!(
        progress_of(&mut host, &record, "enable_modules"),
        [json!({ "enabled_module": MODULE })]
    );
    take_back(&mut host).unwrap();
    assert!(calls(&machine, "rachi module disable").is_empty());
    assert!(calls(&machine, "systemctl --global disable").is_empty());
}

#[test]
fn a_cut_before_the_units_leaves_the_modules_to_undo() {
    let machine = machine();
    machine.host.fail_on("run: systemctl --global enable");
    let mut host = machine.host.clone();
    adopt(&mut host).unwrap_err();
    assert!(machine.module_on(MODULE));
    take_back(&mut host).unwrap();
    assert!(!machine.module_on(MODULE));
    assert!(!machine.module_on(OTHER_MODULE));
    assert!(calls(&machine, "systemctl --global disable").is_empty());
}
