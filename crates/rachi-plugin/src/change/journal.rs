//! The journal of one update, rollback or uninstall: `.<id>.change-journal.json` next to the
//! receipt, written ahead of every step and removed last.
//!
//! **Which way a crash is settled** (`recover`). Every step is a `rename` or the creation of a
//! file, so each can be taken back, and the journal lists them in order:
//!
//! - **Before the revision is raised** (`raised` is false): the change is *undone*, in reverse
//!   order. Nobody has seen it (the shell rereads on a new revision), so going back is free, and
//!   going forward would need the source, which `recover` does not have. A step the journal names
//!   but that never ran is skipped: a move is taken back only when its target is there and its
//!   origin is not.
//! - **After the revision is raised** (`raised` is true): the change is *finished*: what was
//!   moved aside to be dropped (`discard`) is deleted. Going back would raise the revision a
//!   second time for nothing, and everything that matters is already in place.
//! - A crash between the raise and the journal noting it is settled as "before": the counter is
//!   one too high, which is harmless (the shell rereads and finds the same set).
//!
//! `recover` can itself be interrupted and run again: every action checks the disk first.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::install::Layout;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Update,
    Rollback,
    Uninstall,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    Move { from: PathBuf, to: PathBuf },
    Create { path: PathBuf },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeJournal {
    pub id: String,
    pub kind: Kind,
    /// The steps taken or about to be, in order; each is recorded before it is done.
    pub ops: Vec<Op>,
    /// Paths deleted when the change is finished, never before.
    pub discard: Vec<PathBuf>,
    /// The revision was raised: the change settles forward.
    pub raised: bool,
}

impl ChangeJournal {
    pub fn new(id: &str, kind: Kind, discard: Vec<PathBuf>) -> Self {
        Self {
            id: id.to_owned(),
            kind,
            ops: Vec::new(),
            discard,
            raised: false,
        }
    }

    /// Writes the journal whole or not at all.
    pub fn write(&self, layout: &Layout) -> io::Result<()> {
        fs::create_dir_all(&layout.receipts_dir)?;
        let temp = layout.change_journal_temp(&self.id);
        let mut file = File::create(&temp)?;
        file.write_all(&serde_json::to_vec_pretty(self).map_err(io::Error::other)?)?;
        file.sync_all()?;
        fs::rename(&temp, layout.change_journal_path(&self.id))
    }

    pub fn read(layout: &Layout, id: &str) -> io::Result<Option<Self>> {
        match fs::read(layout.change_journal_path(id)) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map(Some)
                .map_err(io::Error::other),
            Err(cause) if cause.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(cause) => Err(cause),
        }
    }

    pub fn remove(layout: &Layout, id: &str) -> io::Result<()> {
        ignore_missing(fs::remove_file(layout.change_journal_temp(id)))?;
        ignore_missing(fs::remove_file(layout.change_journal_path(id)))
    }

    /// Takes every recorded step back, last first, skipping what never ran.
    pub fn undo(&self) -> io::Result<()> {
        for op in self.ops.iter().rev() {
            match op {
                Op::Move { from, to } if exists(to) && !exists(from) => fs::rename(to, from)?,
                Op::Move { .. } => {}
                Op::Create { path } => remove_any(path)?,
            }
        }
        Ok(())
    }

    /// Deletes what the change moved aside to drop.
    pub fn finish(&self) -> io::Result<()> {
        self.discard.iter().try_for_each(|path| remove_any(path))
    }
}

pub(super) fn exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

pub(super) fn remove_any(path: &Path) -> io::Result<()> {
    let result = match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(cause) => Err(cause),
    };
    ignore_missing(result)
}

fn ignore_missing(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(cause) if cause.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}
