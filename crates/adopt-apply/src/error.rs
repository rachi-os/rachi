//! What stops a protection step, in one type so that the journal can name it.

use std::fmt;

use rachi_host::HostError;

pub type Result<T> = std::result::Result<T, ApplyError>;

#[derive(Debug)]
pub enum ApplyError {
    /// A request to the machine was not carried out.
    Host(HostError),
    /// The snapshot tool refused, or printed something unexpected.
    Snapshot(String),
    /// A file of the record is not what this version wrote.
    Record(String),
    /// The plan was a refusal: there is nothing to protect.
    NothingToProtect,
    /// A record for this moment is already there; the first is never replaced.
    RecordExists(String),
    /// The latest record is of a run that was cut off or failed and was not
    /// undone: a second run on top of it would take the half-changed
    /// machine for the original.
    Interrupted { record: String },
    /// The package manager would not remove the packages the run added,
    /// most likely because something installed since depends on them. The
    /// record is intact and `--undo` can be run again once that is settled.
    PackagesInUse {
        packages: Vec<String>,
        cause: String,
    },
    /// `--from-snapshot` cannot be done with what the record holds, or the
    /// way the snapshots were taken has no rollback this crate may start.
    SnapshotUndoUnavailable(String),
    /// A step of the apply stopped. `record` is the directory of the run, in
    /// which the journal has a `failed` line for it.
    Step {
        step: &'static str,
        record: String,
        cause: Box<ApplyError>,
    },
}

impl fmt::Display for ApplyError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Host(error) => error.fmt(formatter),
            Self::Snapshot(cause) => write!(formatter, "snapshot: {cause}"),
            Self::Record(cause) => write!(formatter, "record: {cause}"),
            Self::NothingToProtect => formatter.write_str("the plan is a refusal"),
            Self::RecordExists(name) => {
                write!(formatter, "the record {name} is already there")
            }
            Self::Interrupted { record } => write!(
                formatter,
                "the run {record} did not finish; take it back with `rachi adopt --undo` first"
            ),
            Self::PackagesInUse { packages, cause } => write!(
                formatter,
                "the package manager refuses to remove {}: {cause}",
                packages.join(", ")
            ),
            Self::SnapshotUndoUnavailable(why) => formatter.write_str(why),
            Self::Step { step, cause, .. } => write!(formatter, "step {step} failed: {cause}"),
        }
    }
}

impl std::error::Error for ApplyError {}

impl From<HostError> for ApplyError {
    fn from(error: HostError) -> Self {
        Self::Host(error)
    }
}

impl From<serde_json::Error> for ApplyError {
    fn from(error: serde_json::Error) -> Self {
        Self::Record(error.to_string())
    }
}
