use std::fmt;

/// Why the xkb data could not answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum XkbError {
    /// A file of the data directory is missing or unreadable.
    Unreadable { path: String, cause: String },
    /// The layout is not in the list.
    UnknownLayout { layout: String },
    /// The layout exists, the variant is not one of its variants.
    UnknownVariant { layout: String, variant: String },
}

impl fmt::Display for XkbError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable { path, cause } => write!(formatter, "cannot read {path}: {cause}"),
            Self::UnknownLayout { layout } => {
                write!(formatter, "unknown keyboard layout {layout:?}")
            }
            Self::UnknownVariant { layout, variant } => {
                write!(formatter, "layout {layout:?} has no variant {variant:?}")
            }
        }
    }
}

impl std::error::Error for XkbError {}
