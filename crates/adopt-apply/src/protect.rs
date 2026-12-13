//! Protection before any change: the record, the snapshots, the user configs
//! set aside, each step journaled before it runs and after.

use adopt_plan::{AdoptPlan, AdoptStep};
use rachi_host::Host;
use rachi_paths::SystemPaths;
use rachi_snap::{SnapshotFs, Timestamp};
use serde_json::{Value, json};

use crate::error::{ApplyError, Result};
use crate::journal::StepState;
use crate::packages::PackagesBefore;
use crate::record::{JournalEntryAt, Record};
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
    for (index, step) in steps.iter().enumerate() {
        let Some(name) = protection_name(step) else {
            break;
        };
        let entry = |state| JournalEntryAt {
            index,
            step: name,
            state,
            at: clock(),
        };
        record.log(host, entry(StepState::Started), None)?;
        let outcome = match step {
            AdoptStep::WriteRecord => write_record(&record, host, files_to_replace),
            AdoptStep::TakeSnapshot { kind } => record
                .take_snapshots(host, snapshots, paths, *kind, started)
                .and_then(|taken| Ok(serde_json::to_value(taken)?)),
            AdoptStep::MoveUserConfigs { paths: configs } => record
                .move_user_configs(host, paths, index, configs, clock)
                .map(|moved| json!({ "moved": moved.len() })),
            _ => unreachable!("only protection steps get here"),
        };
        match outcome {
            Ok(detail) => record.log(host, entry(StepState::Done), Some(detail))?,
            Err(error) => {
                let detail = json!({ "error": error.to_string() });
                record.log(host, entry(StepState::Failed), Some(detail))?;
                return Err(error);
            }
        }
    }
    Ok(record)
}

/// The tag the plan gives a protection step; `None` for any other step.
fn protection_name(step: &AdoptStep) -> Option<&'static str> {
    match step {
        AdoptStep::WriteRecord => Some("write_record"),
        AdoptStep::TakeSnapshot { .. } => Some("take_snapshot"),
        AdoptStep::MoveUserConfigs { .. } => Some("move_user_configs"),
        _ => None,
    }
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
