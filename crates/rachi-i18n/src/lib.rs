//! The translation catalogs of RachiOS (spec 23): one home for reading `.ftl`, for the check of the languages
//! against each other and for the catalog a host hands to `I18n` of `Rachi.Ui`. No Qt and no paths of the
//! system: the caller says where the catalogs are.

mod catalog;
mod check;
mod plural;
mod source;
mod tree;

pub use catalog::{Catalog, FORMAT, catalog, chain, normalize};
pub use check::{FULL_LANGUAGES, check};
pub use plural::{TABLE_LENGTH, plural_index, plural_table, plural_table_fits};
pub use source::{Message, Source, Text, parse};
pub use tree::{Problem, Tree};

/// The language every chain ends with (23.1).
pub const FALLBACK_LANGUAGE: &str = "en";
