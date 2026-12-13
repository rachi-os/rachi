//! The record of one run: a directory that holds everything undo needs.
//!
//! ```text
//! /var/lib/rachi/adopt/<stamp>/
//!   plan.json            the plan, as it was shown
//!   packages-before.txt  explicit and all installed packages with versions
//!   files/               a copy of every file the plan replaces, and index.json
//!   snapshots.json       the snapshots taken, with the method
//!   journal.jsonl        one line per event of a step, before and after
//! ```

use std::path::{Path, PathBuf};

use rachi_host::Host;
use rachi_paths::SystemPaths;
use rachi_snap::Timestamp;
use serde_json::Value;

use crate::error::{ApplyError, Result};
use crate::journal::{self, JournalEntry, StepState};
use crate::packages::PackagesBefore;

const PLAN_FILE: &str = "plan.json";
const PACKAGES_FILE: &str = "packages-before.txt";
const FILES_DIR: &str = "files";
const FILES_INDEX: &str = "index.json";
const SNAPSHOTS_FILE: &str = "snapshots.json";
const JOURNAL_FILE: &str = "journal.jsonl";
const FILE_MODE: u32 = 0o600;

/// The directory of one run. It holds paths only; every read and write goes
/// through the host that is passed in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    dir: PathBuf,
}

impl Record {
    /// Makes the directory of the run `stamp` and writes the plan and an
    /// empty journal into it. A record that is already there is never
    /// touched: that is an error.
    pub fn create(
        host: &mut dyn Host,
        paths: &SystemPaths,
        stamp: &str,
        plan: &Value,
    ) -> Result<Self> {
        let dir = paths.adopt_records_dir().join(stamp);
        if host.exists(&dir)? {
            return Err(ApplyError::RecordExists(stamp.to_owned()));
        }
        host.create_dir(&dir.join(FILES_DIR))?;
        let record = Self { dir };
        record.write(host, JOURNAL_FILE, b"")?;
        record.write(host, PLAN_FILE, &serde_json::to_vec_pretty(plan)?)?;
        Ok(record)
    }

    /// The record in `dir`; an error when there is no such directory. A
    /// directory a power cut left before its journal was written has an empty
    /// journal: nothing was changed.
    pub fn open(host: &mut dyn Host, dir: &Path) -> Result<Self> {
        if !host.exists(dir)? {
            return Err(ApplyError::Record(format!(
                "{} is not there",
                dir.display()
            )));
        }
        Ok(Self {
            dir: dir.to_path_buf(),
        })
    }

    /// The latest run: the greatest stamp. `None` when nothing was adopted.
    pub fn latest(host: &mut dyn Host, paths: &SystemPaths) -> Result<Option<Self>> {
        let root = paths.adopt_records_dir();
        let Some(mut names) = host.list(&root)? else {
            return Ok(None);
        };
        names.sort();
        match names.pop() {
            Some(name) => Self::open(host, &root.join(name)).map(Some),
            None => Ok(None),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The name of the run: the stamp of the moment it started.
    pub fn stamp(&self) -> String {
        self.dir
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    pub fn plan_path(&self) -> PathBuf {
        self.dir.join(PLAN_FILE)
    }

    pub fn packages_path(&self) -> PathBuf {
        self.dir.join(PACKAGES_FILE)
    }

    pub fn files_dir(&self) -> PathBuf {
        self.dir.join(FILES_DIR)
    }

    pub fn files_index_path(&self) -> PathBuf {
        self.files_dir().join(FILES_INDEX)
    }

    pub fn snapshots_path(&self) -> PathBuf {
        self.dir.join(SNAPSHOTS_FILE)
    }

    pub fn journal_path(&self) -> PathBuf {
        self.dir.join(JOURNAL_FILE)
    }

    /// The plan as JSON; the plan type is written only, so it stays a value.
    pub fn plan(&self, host: &mut dyn Host) -> Result<Value> {
        let bytes = self.read(host, &self.plan_path())?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    pub fn packages_before(&self, host: &mut dyn Host) -> Result<PackagesBefore> {
        let bytes = self.read(host, &self.packages_path())?;
        Ok(PackagesBefore::from_text(&String::from_utf8_lossy(&bytes)))
    }

    /// Every line of the journal, oldest first.
    pub fn journal(&self, host: &mut dyn Host) -> Result<Vec<JournalEntry>> {
        let bytes = host.read(&self.journal_path())?.unwrap_or_default();
        journal::parse(&String::from_utf8_lossy(&bytes))
    }

    /// Adds a line to the journal and has it on the disk before returning.
    pub fn log(
        &self,
        host: &mut dyn Host,
        entry: JournalEntryAt<'_>,
        detail: Option<Value>,
    ) -> Result<()> {
        let line = JournalEntry {
            index: entry.index,
            step: entry.step.to_owned(),
            state: entry.state,
            at: entry.at,
            detail,
        };
        journal::append(host, &self.journal_path(), &line)
    }

    /// Writes a file of the record: all of it, or the old content.
    pub(crate) fn write(&self, host: &mut dyn Host, name: &str, content: &[u8]) -> Result<()> {
        host.write_atomic(&self.dir.join(name), content, FILE_MODE)?;
        Ok(())
    }

    pub(crate) fn read(&self, host: &mut dyn Host, path: &Path) -> Result<Vec<u8>> {
        host.read(path)?.ok_or_else(|| {
            ApplyError::Record(format!("{} is missing from the record", path.display()))
        })
    }
}

/// Where a journal line belongs: the step, its place in the plan, the state
/// and the moment.
#[derive(Clone, Copy, Debug)]
pub struct JournalEntryAt<'name> {
    pub index: usize,
    pub step: &'name str,
    pub state: StepState,
    pub at: Timestamp,
}
