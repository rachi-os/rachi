//! One step run the way the journal wants it: a `started` line before, then
//! `done` with the outcome or `failed` with the cause.

use rachi_host::Host;
use rachi_snap::Timestamp;
use serde_json::{Value, json};

use crate::error::{ApplyError, Result};
use crate::journal::StepState;
use crate::record::{JournalEntryAt, Record};

/// Runs `body` as step `index` called `name`. A failure is journaled and
/// comes back as [`ApplyError::Step`], which names the record; the record
/// and everything the steps before did stay as they are.
pub(crate) fn run_logged(
    host: &mut dyn Host,
    record: &Record,
    (index, name): (usize, &'static str),
    clock: fn() -> Timestamp,
    body: impl FnOnce(&mut dyn Host) -> Result<Value>,
) -> Result<()> {
    let entry = |state| JournalEntryAt {
        index,
        step: name,
        state,
        at: clock(),
    };
    record.log(host, entry(StepState::Started), None)?;
    match body(host) {
        Ok(detail) => record.log(host, entry(StepState::Done), Some(detail)),
        Err(error) => {
            let detail = json!({ "error": error.to_string() });
            record.log(host, entry(StepState::Failed), Some(detail))?;
            Err(ApplyError::Step {
                step: name,
                record: record.dir().to_string_lossy().into_owned(),
                cause: Box::new(error),
            })
        }
    }
}
