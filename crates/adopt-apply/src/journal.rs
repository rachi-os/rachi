//! The journal of a run: one JSON line per event, written before a step runs
//! and after it, so that a run that stopped anywhere shows where.

use std::path::Path;

use rachi_host::Host;
use rachi_snap::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::Result;

const FILE_MODE: u32 = 0o600;

/// Where a step is. `Started` is written before the first change of the step,
/// so a step whose last line is `Started` may have changed anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepState {
    Started,
    /// One change inside the step, written before it is made. What undo
    /// needs to put it back is in `detail`.
    Progress,
    Done,
    Failed,
}

/// One line of `journal.jsonl`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalEntry {
    /// The position of the step in `plan.steps`.
    pub index: usize,
    /// The tag of the step, as in the plan (`write_record`, `take_snapshot`...).
    pub step: String,
    pub state: StepState,
    pub at: Timestamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<Value>,
}

/// The lines of the journal text, oldest first. A line that is not an entry
/// is an error: the journal is written atomically, never in part.
pub fn parse(text: &str) -> Result<Vec<JournalEntry>> {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).map_err(Into::into))
        .collect()
}

/// Adds one line. The file is rewritten as a whole through `write_atomic`
/// (temporary file, flush, rename, flush of the directory), so a power cut
/// leaves the journal as it was or with the line, and the line is on the disk
/// when this returns.
pub fn append(host: &mut dyn Host, path: &Path, entry: &JournalEntry) -> Result<()> {
    let mut text = host
        .read(path)?
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default();
    text.push_str(&serde_json::to_string(entry)?);
    text.push('\n');
    host.write_atomic(path, text.as_bytes(), FILE_MODE)?;
    Ok(())
}

/// The steps whose last line is `Started` or `Progress`: those a run left
/// half done, in the order they started.
pub fn unfinished(entries: &[JournalEntry]) -> Vec<usize> {
    let mut unfinished: Vec<usize> = Vec::new();
    for entry in entries {
        match entry.state {
            StepState::Started | StepState::Progress => {
                if !unfinished.contains(&entry.index) {
                    unfinished.push(entry.index);
                }
            }
            StepState::Done | StepState::Failed => unfinished.retain(|open| *open != entry.index),
        }
    }
    unfinished
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(index: usize, state: StepState) -> JournalEntry {
        JournalEntry {
            index,
            step: "write_record".to_owned(),
            state,
            at: Timestamp::from_unix(0),
            detail: None,
        }
    }

    #[test]
    fn a_step_without_its_end_is_unfinished() {
        let lines = [
            entry(0, StepState::Started),
            entry(0, StepState::Done),
            entry(1, StepState::Started),
            entry(1, StepState::Progress),
            entry(2, StepState::Started),
            entry(2, StepState::Failed),
        ];
        assert_eq!(unfinished(&lines), [1]);
    }

    #[test]
    fn a_line_that_is_not_an_entry_is_an_error() {
        assert!(parse("{\"index\": 1").is_err());
        assert!(parse("").unwrap().is_empty());
    }
}
