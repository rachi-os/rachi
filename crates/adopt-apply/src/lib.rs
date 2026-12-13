//! Protection before `rachi adopt` changes a machine someone else installed.
//!
//! [`protect`] makes a [`Record`] under `/var/lib/rachi/adopt/<stamp>/`: the
//! plan, the packages as they were, a copy of every file the plan replaces,
//! the snapshots taken, and a journal with one line before and one line after
//! each step. It then sets the user's own configuration aside. It never
//! deletes anything of the user's.
//!
//! The record is what the next steps stand on: the apply writes its steps to
//! the same journal, and undo reads the record from any point of it.

mod aside;
mod error;
mod files;
mod journal;
mod packages;
mod protect;
mod record;
mod snapshot;
mod stamp;
mod stat;

pub use aside::{HomeUser, MovedAside, home_users};
pub use error::{ApplyError, Result};
pub use files::ReplacedFile;
pub use journal::{JournalEntry, StepState, unfinished};
pub use packages::PackagesBefore;
pub use protect::protect;
pub use record::{JournalEntryAt, Record};
pub use snapshot::{SnapshotMethod, SnapshotRecord, TakenSnapshot};
pub use stamp::stamp;
pub use stat::{Ownership, ownership_of};
