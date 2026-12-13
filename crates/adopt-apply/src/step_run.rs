//! What a step of the apply knows about where it runs: the record, its own
//! place in the journal, and the way to write a `progress` line.

use rachi_host::Host;
use rachi_paths::SystemPaths;
use rachi_snap::Timestamp;
use serde_json::Value;

use crate::error::Result;
use crate::journal::StepState;
use crate::record::{JournalEntryAt, Record};

pub(crate) struct StepRun<'run> {
    pub record: &'run Record,
    pub paths: &'run SystemPaths,
    pub index: usize,
    pub name: &'static str,
    pub clock: fn() -> Timestamp,
}

impl StepRun<'_> {
    /// Journals one change that is about to be made, with what undo needs to
    /// put it back. It is on the disk when this returns, so it is written
    /// before the change and never after.
    pub fn progress(&self, host: &mut dyn Host, detail: Value) -> Result<()> {
        let at = JournalEntryAt {
            index: self.index,
            step: self.name,
            state: StepState::Progress,
            at: (self.clock)(),
        };
        self.record.log(host, at, Some(detail))
    }
}
