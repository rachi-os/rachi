//! Protection before any change: the record, the snapshots, the user configs
//! set aside, each step journaled before it runs and after.

use adopt_plan::{AdoptPlan, AdoptStep};
use rachi_host::Host;
use rachi_paths::SystemPaths;
use rachi_snap::{SnapshotFs, Timestamp};
use serde_json::{Value, json};

use crate::error::{ApplyError, Result};
use crate::logged::run_logged;
use crate::names::{is_protection, step_name};
use crate::packages::PackagesBefore;
use crate::record::Record;
use crate::stamp::stamp;

/// Runs the protection steps of `plan`, in the order the plan has them:
/// `write_record`, `take_snapshot`, `move_user_configs`. A step that is not
/// one of these ends the walk: the steps that change the system come after
/// the protection and belong to the apply.
///
/// The record is made first, with the plan and an empty journal, so that
/// even the first step is journaled. `clock` gives the name of the run and
/// the time of every journal line. `snapshots` is used for the kind
/// `OurBtrfs` only.
///
/// A step that fails gets a `failed` line and the error is returned; the
/// record stays, and so does what the steps before it did.
pub fn protect(
    host: &mut dyn Host,
    snapshots: &dyn SnapshotFs,
    paths: &SystemPaths,
    plan: &AdoptPlan,
    clock: fn() -> Timestamp,
) -> Result<Record> {
    protect_steps(host, snapshots, paths, plan, clock).map(|(record, _)| record)
}

/// [`protect`] that also says how many steps of the plan it took, so that
/// the apply goes on from the next one.
pub(crate) fn protect_steps(
    host: &mut dyn Host,
    snapshots: &dyn SnapshotFs,
    paths: &SystemPaths,
    plan: &AdoptPlan,
    clock: fn() -> Timestamp,
) -> Result<(Record, usize)> {
    let AdoptPlan::Plan {
        files_to_replace,
        steps,
        ..
    } = plan
    else {
        return Err(ApplyError::NothingToProtect);
    };
    let started = clock();
    let plan_json = serde_json::to_value(plan)?;
    let record = Record::create(host, paths, &stamp(started), &plan_json)?;
    let mut taken = 0;
    for (index, step) in steps.iter().enumerate() {
        if !is_protection(step) {
            break;
        }
        let record_ref = &record;
        run_logged(
            host,
            &record,
            (index, step_name(step)),
            clock,
            |host| match step {
                AdoptStep::WriteRecord => write_record(record_ref, host, files_to_replace),
                AdoptStep::TakeSnapshot { kind } => record_ref
                    .take_snapshots(host, snapshots, paths, *kind, started)
                    .and_then(|done| Ok(serde_json::to_value(done)?)),
                AdoptStep::MoveUserConfigs { paths: configs } => record_ref
                    .move_user_configs(host, paths, index, configs, clock)
                    .map(|moved| json!({ "moved": moved.len() })),
                _ => unreachable!("only protection steps get here"),
            },
        )?;
        taken += 1;
    }
    Ok((record, taken))
}

fn write_record(record: &Record, host: &mut dyn Host, replaced: &[String]) -> Result<Value> {
    let packages = PackagesBefore::read(host)?;
    record.write(host, "packages-before.txt", packages.to_text().as_bytes())?;
    let kept = record.keep_files(host, replaced)?;
    Ok(json!({
        "explicit": packages.explicit.len(),
        "installed": packages.installed.len(),
        "files": kept.len(),
    }))
}
