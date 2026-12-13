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
