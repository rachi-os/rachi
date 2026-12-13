//! `rachi adopt` without `--dry-run`: probe, plan, apply, and what is printed
//! of it.

use std::path::PathBuf;

use adopt_apply::{ApplyError, ApplyOptions, JournalEntry, Record, StepState, apply};
use adopt_plan::{AdoptPlan, AdoptWanted};
use rachi_agent::{AgentError, Report, ids};
use rachi_snap::Timestamp;
use schemars::JsonSchema;
use serde::Serialize;

use super::{errors, from_host, refusal_error};
use crate::Environment;

/// What `rachi adopt --json` prints after a run: where the record is and the
/// steps that finished, in the order they did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Applied {
    /// The directory of the record: the journal and everything `--undo` needs.
    pub record: String,
    pub steps_done: Vec<String>,
}

fn steps_done(entries: &[JournalEntry]) -> Vec<String> {
    entries
        .iter()
        .filter(|entry| entry.state == StepState::Done)
        .map(|entry| entry.step.clone())
        .collect()
}

fn text(applied: &Applied) -> String {
    format!(
        "this machine is now adopted by RachiOS\nrecord: {}\nsteps done: {}",
        applied.record,
        applied.steps_done.join(", ")
    )
}

/// The error a failed apply is: ours get their own ids, the machine's
/// refusals are `auth.required`, anything else is internal.
fn failure(error: ApplyError) -> AgentError {
    let message = error.to_string();
    match error {
        ApplyError::Interrupted { record } => {
            AgentError::new(errors::INTERRUPTED, message).detail("record", record)
        }
        ApplyError::Step {
            step,
            record,
            cause,
        } => AgentError::new(errors::STEP_FAILED, message)
            .detail("step", step)
            .detail("record", record)
            .detail("cause", cause.to_string()),
        ApplyError::Host(error) => from_host(error),
        other => AgentError::internal(other),
    }
}

pub fn run(
    environment: &Environment,
    repository: Option<PathBuf>,
) -> Result<Report<Applied>, AgentError> {
    let mut host = environment.host()?;
    let snapshots = environment.snapshots()?;
    let wanted = AdoptWanted::arch(&environment.system);
    let facts = adopt_plan::probe(&mut *host, &environment.system, &wanted).map_err(from_host)?;
    let plan = adopt_plan::plan(&facts, &wanted);
    if let AdoptPlan::Refused(refusal) = plan {
        return Err(refusal_error(refusal));
    }
    let options = ApplyOptions { repository };
    let record = apply(
        &mut *host,
        &*snapshots,
        &environment.system,
        &plan,
        Timestamp::now,
        &options,
    )
    .map_err(failure)?;
    let applied = summary(&mut *host, &record)?;
    let message = text(&applied);
    Ok(Report::ok(applied, message))
}

fn summary(host: &mut dyn rachi_host::Host, record: &Record) -> Result<Applied, AgentError> {
    let entries = record
        .journal(host)
        .map_err(|error| AgentError::new(ids::INTERNAL, error.to_string()))?;
    Ok(Applied {
        record: record.dir().to_string_lossy().into_owned(),
        steps_done: steps_done(&entries),
    })
}
