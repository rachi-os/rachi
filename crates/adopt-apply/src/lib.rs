//! Protection before `rachi adopt` changes a machine someone else installed.
//!
//! [`protect`] makes a [`Record`] under `/var/lib/rachi/adopt/<stamp>/`: the
//! plan, the packages as they were, a copy of every file the plan replaces,
//! the snapshots taken, and a journal with one line before and one line after
//! each step. It then sets the user's own configuration aside. It never
//! deletes anything of the user's.
//!
//! The record is what the next steps stand on: the apply writes its steps to
//! the same journal, and [`undo`] reads the record from any point of it and
//! takes the run back; [`verify`] says whether the machine is as it was.

mod apply;
mod aside;
mod change;
mod error;
mod files;
mod hooks;
mod journal;
mod logged;
mod names;
mod packages;
mod protect;
mod record;
mod reverse;
mod snapshot;
mod stamp;
mod stat;
mod step_defaults;
mod step_install_toml;
mod step_modules;
mod step_packages;
mod step_run;
mod step_services;
mod step_session;
mod step_user_units;
mod takeover;
mod undo;
mod undo_snapshot;
mod verify;

pub use apply::apply;
pub use aside::{HomeUser, MovedAside, home_users};
pub use error::{ApplyError, Result};
pub use files::ReplacedFile;
pub use hooks::INITRAMFS_HOOK;
pub use journal::{JournalEntry, StepState, unfinished};
pub use packages::PackagesBefore;
pub use protect::protect;
pub use record::{JournalEntryAt, Record};
pub use snapshot::{SnapshotMethod, SnapshotRecord, TakenSnapshot};
pub use stamp::stamp;
pub use stat::{Ownership, ownership_of};
pub use step_packages::ApplyOptions;
pub use undo::{UndoMethod, UndoOptions, UndoReport, undo};
pub use verify::{Difference, VerifyReport, verify};
