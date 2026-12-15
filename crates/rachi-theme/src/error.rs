//! What can be wrong with tokens or with a theme. Every variant names the key it is about.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThemeError {
    /// A file is not JSON, or its root is not an object.
    NotJson { file: String, reason: String },
    /// A token file that is not a nested `$value` map: a dotted key, or a value directly under a name.
    FlatMap { file: String, key: String },
    /// Two files define the same token.
    Duplicate { key: String },
    /// A `{reference}` to a token that does not exist.
    UnknownReference { key: String, reference: String },
    /// A chain of references that comes back to itself.
    ReferenceCycle { key: String },
    /// The token a key of the schema is built from does not exist.
    MissingToken { key: String, token: String },
    /// A value of another type than the schema names.
    WrongType { key: String, expected: String },
    /// A value of the right type outside what the schema allows.
    OutOfRange { key: String, expected: String },
    /// Keys of the schema a theme does not have (05.6 rule 1).
    MissingKeys(Vec<String>),
    /// An entry of `aliases.json` or `contract.json` that cannot be used.
    BadContract { key: String, reason: String },
    /// A file of the token directory cannot be read.
    Unreadable { file: String, reason: String },
}

impl ThemeError {
    /// The key the error is about; the first one when several are missing.
    pub fn key(&self) -> Option<&str> {
        match self {
            Self::NotJson { .. } | Self::Unreadable { .. } => None,
            Self::FlatMap { key, .. }
            | Self::Duplicate { key }
            | Self::UnknownReference { key, .. }
            | Self::ReferenceCycle { key }
            | Self::MissingToken { key, .. }
            | Self::WrongType { key, .. }
            | Self::OutOfRange { key, .. }
            | Self::BadContract { key, .. } => Some(key),
            Self::MissingKeys(keys) => keys.first().map(String::as_str),
        }
    }
}

impl fmt::Display for ThemeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotJson { file, reason } => {
                write!(formatter, "{file} is not a JSON object: {reason}")
            }
            Self::FlatMap { file, key } => write!(
                formatter,
                "{file} is not a nested token map: `{key}` must be a group or a token with `$value`"
            ),
            Self::Duplicate { key } => write!(formatter, "token defined twice: {key}"),
            Self::UnknownReference { key, reference } => {
                write!(
                    formatter,
                    "token {key} refers to {reference}, which does not exist"
                )
            }
            Self::ReferenceCycle { key } => write!(
                formatter,
                "token {key} refers to itself through its references"
            ),
            Self::MissingToken { key, token } => {
                write!(
                    formatter,
                    "theme key {key} needs the token {token}, which does not exist"
                )
            }
            Self::WrongType { key, expected } => write!(
                formatter,
                "theme key {key} has the wrong type: expected {expected}"
            ),
            Self::OutOfRange { key, expected } => write!(
                formatter,
                "theme key {key} is out of range: expected {expected}"
            ),
            Self::MissingKeys(keys) => write!(formatter, "theme key missing: {}", keys.join(", ")),
            Self::BadContract { key, reason } => write!(formatter, "{key}: {reason}"),
            Self::Unreadable { file, reason } => write!(formatter, "cannot read {file}: {reason}"),
        }
    }
}

impl std::error::Error for ThemeError {}
