//! The offline core of the wallpaper engine. See the README for the map of modules.

pub mod error;
pub mod files;
pub mod hash;

pub use error::{ALL as ERRORS, hash_mismatch, io_failure, net_unavailable};
pub use files::{store_download, write_json_atomic};
pub use hash::sha256_file;
