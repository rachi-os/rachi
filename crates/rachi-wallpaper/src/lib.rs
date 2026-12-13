//! The offline core of the wallpaper engine. See the README for the map of modules.

pub mod error;
pub mod files;
pub mod hash;
pub mod licences;
pub mod sources;
pub mod stores;
pub mod wall_config;

pub use error::{ALL as ERRORS, hash_mismatch, io_failure, net_unavailable};
pub use files::{store_download, write_json_atomic};
pub use hash::sha256_file;
pub use licences::{Finding, LicenceReport, check_licences};
pub use sources::{Image, SourcesFile, Withdrawn};
pub use stores::{Policy, Store, Visibility, get_store, load_stores};
pub use wall_config::{Filter, Throttle, WallConfig};
