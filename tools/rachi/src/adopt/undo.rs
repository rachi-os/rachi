//! `rachi adopt --undo`: takes the latest run back from its record (or, with
//! `--from-snapshot`, from the snapshot taken before it), then checks the
//! machine against the record.

use adopt_apply::{
    ApplyError, Difference, Record, UndoMethod, UndoOptions, UndoReport, undo, verify,
};
use rachi_agent::{AgentError, Report};
use rachi_snap::Timestamp;
use schemars::JsonSchema;
use serde::Serialize;

use super::{errors, from_host};
use crate::Environment;

/// What `rachi adopt --undo --json` prints.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Undone {
    /// The directory of the record that was taken back.
    pub record: String,
    /// `record`: the journal was reversed; `snapshot`: the snapshot is made
    /// the root of the next start.
    pub method: String,
    /// What was put back, in the order it was.
    pub reversed: Vec<String>,
    /// What was left on purpose, and why; it is all the user's.
    pub left: Vec<String>,
    /// The snapshot takes effect at the next start, so nothing is checked yet.
    pub reboot_required: bool,
}

impl From<UndoReport> for Undone {
    fn from(report: UndoReport) -> Self {
        let method = match report.method {
            UndoMethod::Record => "record",
            UndoMethod::Snapshot => "snapshot",
        };
        Self {
            record: report.record,
            method: method.to_owned(),
            reversed: report.reversed,
            left: report.left,
            reboot_required: report.reboot_required,
        }
    }
}

fn text(undone: &Undone) -> String {
    let mut lines = vec![format!("the run {} is taken back", undone.record)];
    lines.extend(undone.reversed.iter().map(|line| format!("  {line}")));
    for line in &undone.left {
        lines.push(format!("  left: {line}"));
    }
    if undone.reboot_required {
        lines.push("restart the system: the snapshot becomes the root then".to_owned());
    }
    lines.join("\n")
}

fn describe(difference: &Difference) -> String {
    format!(
        "{} {}: expected {}, found {}",
        difference.what, difference.subject, difference.expected, difference.found
    )
}

/// The error a failed undo is. The record is kept in every case; a failure
/// of the machine's own refusal is `auth.required`.
fn failure(error: ApplyError, record: &Record) -> AgentError {
    let message = error.to_string();
    let dir = record.dir().to_string_lossy().into_owned();
    match error {
        ApplyError::SnapshotUndoUnavailable(reason) => {
            AgentError::new(errors::SNAPSHOT_UNDO_UNAVAILABLE, message).detail("reason", reason)
        }
        ApplyError::PackagesInUse { packages, cause } => {
            AgentError::new(errors::UNDO_FAILED, message)
                .detail("record", dir)
                .detail("cause", cause)
                .detail("packages", packages)
        }
        ApplyError::Host(error) if error.is_denied() => from_host(error),
        other => AgentError::new(errors::UNDO_FAILED, message)
            .detail("record", dir)
            .detail("cause", other.to_string()),
    }
}

pub fn run(environment: &Environment, from_snapshot: bool) -> Result<Report<Undone>, AgentError> {
    let mut host = environment.host()?;
    let snapshots = environment.snapshots()?;
    let record = Record::latest(&mut *host, &environment.system)
        .map_err(AgentError::internal)?
        .ok_or_else(|| AgentError::new(errors::NO_RECORD, "no run of `rachi adopt` is recorded"))?;
    // Taken only once there is something to undo: no record, no change.
    let _lock = rachi_tx::lock_system(&mut *host, &environment.system)?;
    let options = UndoOptions { from_snapshot };
    let report = undo(
        &mut *host,
        &*snapshots,
        &environment.system,
        &record,
        Timestamp::now,
        &options,
    )
    .map_err(|error| failure(error, &record))?;
    if !report.reboot_required {
        let verdict = verify(&mut *host, &record).map_err(AgentError::internal)?;
        if !verdict.is_clean() {
            let lines: Vec<String> = verdict.differences.iter().map(describe).collect();
            return Err(AgentError::new(
                errors::UNDO_INCOMPLETE,
                format!("the machine is not as it was: {}", lines.join("; ")),
            )
            .detail("record", report.record)
            .detail("differences", lines));
        }
    }
    let undone = Undone::from(report);
    let message = text(&undone);
    Ok(Report::ok(undone, message))
}
