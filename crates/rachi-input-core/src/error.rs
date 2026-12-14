use std::fmt;

/// Why an `input.toml` is refused. Entries are counted from 0 in file order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The text is not TOML of the schema (syntax, a missing field, an unknown key).
    Parse(String),
    /// Two entries carry the same match.
    DuplicateMatch { first: usize, second: usize },
    /// Entries share `vendor:product`, so each of them needs its own `phys`.
    PhysRequired { index: usize, other: usize },
    /// An entry lists no layout.
    NoLayouts { index: usize },
    /// A layout, variant or option is not an xkb name.
    BadName {
        index: usize,
        field: &'static str,
        value: String,
    },
    /// `phys` is present and empty.
    EmptyPhys { index: usize },
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse(message) => write!(formatter, "input.toml is not valid: {message}"),
            Self::DuplicateMatch { first, second } => {
                write!(
                    formatter,
                    "keyboard[{second}] has the same match as keyboard[{first}]"
                )
            }
            Self::PhysRequired { index, other } => write!(
                formatter,
                "keyboard[{index}] shares vendor:product with keyboard[{other}], so both need a different phys"
            ),
            Self::NoLayouts { index } => write!(formatter, "keyboard[{index}] has no layouts"),
            Self::BadName {
                index,
                field,
                value,
            } => {
                write!(
                    formatter,
                    "keyboard[{index}] {field} {value:?} is not an xkb name"
                )
            }
            Self::EmptyPhys { index } => write!(formatter, "keyboard[{index}] has an empty phys"),
        }
    }
}

impl std::error::Error for Error {}
