//! The theme contract of RachiOS (05.6): the schema `Theme`, the builder of the base theme from
//! `design/tokens`, the whole-theme check every host runs, and the QML generated from the schema.
//! No Qt and no files of the system in here; see the README.

pub mod build;
pub mod check;
pub mod contrast;
pub mod error;
pub mod icons;
pub mod qml;
pub mod schema;
pub mod tokens;

pub use build::{Base, build, build_scheme};
pub use check::{check, flatten, leaf_of, parse};
pub use error::ThemeError;
pub use schema::{Key, Kind, json_schema, keys};
pub use tokens::TokenSet;
