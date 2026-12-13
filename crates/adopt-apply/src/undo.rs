//! `rachi adopt --undo`: takes a run back, from its record or from its
//! snapshot, and journals itself in the same record.

use rachi_host::Host;
use rachi_paths::SystemPaths;
use rachi_snap::{SnapshotFs, Timestamp};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::change::{UNDO_STEP, newest_first};
use crate::error::Result;
use crate::journal::{JournalEntry, StepState};
use crate::record::{JournalEntryAt, Record};
use crate::reverse::{Machine, Outcome};
use crate::undo_snapshot;

/// Choices of one undo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UndoOptions {
    /// Go back to the snapshot taken before the run instead of reversing the
    /// journal. Only for a record whose snapshots are our own; it needs a
    /// restart, and the caller must hold the lock of the system.
    pub from_snapshot: bool,
}

/// How the run was taken back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UndoMethod {
    Record,
    Snapshot,
}

/// What an undo did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UndoReport {
    /// The directory of the record that was taken back.
    pub record: String,
    pub method: UndoMethod,
    /// What was put back, in the order it was.
    pub reversed: Vec<String>,
    /// What was left on purpose, and why; all of it belongs to the user.
    pub left: Vec<String>,
    /// The snapshot is in place for the next start; nothing is back before it.
    pub reboot_required: bool,
}

/// Takes the latest run back. The step `undo` is journaled in the record:
/// `started`, one `progress` line (`{"reversing": <the line of the change>}`)
/// before each reversal, then `done` or `failed`. A run that was cut off
/// anywhere is taken back by running this again: every reversal first looks
/// at what is there.
///
/// From the record the changes are reversed newest first, so nothing is
/// taken away from under a change that stood on it: services are disabled,
/// links and laid files removed, the packages the run added removed in one
/// call, the recorded files restored from their copies, `install.toml`
/// removed or restored, and the user's configs moved back where that place is
/// free. A package the package manager will not remove ends the undo with
/// [`ApplyError::PackagesInUse`]; the record is intact.
pub fn undo(
    host: &mut dyn Host,
    snapshots: &dyn SnapshotFs,
    paths: &SystemPaths,
    record: &Record,
    clock: fn() -> Timestamp,
    options: &UndoOptions,
) -> Result<UndoReport> {
    let entries = record.journal(host)?;
    let step = UndoStep {
        record,
        index: undo_index(&entries),
        clock,
    };
    step.log(host, StepState::Started, None)?;
    let outcome = if options.from_snapshot {
        undo_snapshot::run(host, snapshots, record, &step)
    } else {
        from_record(host, paths, record, &entries, &step)
    };
    match outcome {
        Ok(report) => {
            step.log(host, StepState::Done, Some(serde_json::to_value(&report)?))?;
            Ok(report)
        }
        Err(error) => {
            step.log(
                host,
                StepState::Failed,
                Some(json!({ "error": error.to_string() })),
            )?;
            Err(error)
        }
    }
}

/// Where undo writes its lines: the same record, after the steps of the plan,
/// and under the same index when it is run again.
pub(crate) struct UndoStep<'record> {
    record: &'record Record,
    index: usize,
    clock: fn() -> Timestamp,
}

impl UndoStep<'_> {
    fn log(&self, host: &mut dyn Host, state: StepState, detail: Option<Value>) -> Result<()> {
        let at = JournalEntryAt {
            index: self.index,
            step: UNDO_STEP,
            state,
            at: (self.clock)(),
        };
        self.record.log(host, at, detail)
    }

    /// Journals what is about to be reversed, before it is.
    pub(crate) fn reversing(&self, host: &mut dyn Host, detail: &Value) -> Result<()> {
        self.log(
            host,
            StepState::Progress,
            Some(json!({ "reversing": detail })),
        )
    }
}

fn undo_index(entries: &[JournalEntry]) -> usize {
    entries
        .iter()
        .find(|entry| entry.step == UNDO_STEP)
        .map(|entry| entry.index)
        .unwrap_or_else(|| {
            entries
                .iter()
                .map(|entry| entry.index + 1)
                .max()
                .unwrap_or(0)
        })
}

fn from_record(
    host: &mut dyn Host,
    paths: &SystemPaths,
    record: &Record,
    entries: &[JournalEntry],
    step: &UndoStep<'_>,
) -> Result<UndoReport> {
    let machine = Machine { record, paths };
    let mut report = UndoReport {
        record: record.dir().to_string_lossy().into_owned(),
        method: UndoMethod::Record,
        reversed: Vec::new(),
        left: Vec::new(),
        reboot_required: false,
    };
    for journaled in newest_first(entries) {
        step.reversing(host, &journaled.detail)?;
        let outcome = machine.reverse(host, &journaled.change)?;
        note(&mut report, outcome);
    }
    if host.exists(&record.files_index_path())? {
        for file in record.replaced_files(host)? {
            step.reversing(host, &json!({ "settled_file": file.path }))?;
            note(&mut report, machine.restore(host, &file)?);
        }
    }
    Ok(report)
}

fn note(report: &mut UndoReport, outcome: Outcome) {
    match outcome {
        Outcome::Reversed(text) => report.reversed.push(text),
        Outcome::Left(text) => report.left.push(text),
        Outcome::Nothing => {}
    }
}
