//! The offline core of the wallpaper engine. See the README for the map of modules.

pub mod add;
pub mod bulk;
pub mod catalog;
pub mod clock;
pub mod content_filter;
pub mod entries;
pub mod error;
pub mod files;
pub mod hash;
pub mod imaging;
pub mod library;
pub mod licences;
pub mod local_share;
pub mod names;
pub mod object_store;
pub mod publish;
pub mod queries;
pub mod rejected;
pub mod releases;
pub mod report;
pub mod repos;
pub mod review;
pub mod sample;
pub mod scaffold;
pub mod sets;
pub mod sources;
pub mod stores;
pub mod verify;
pub mod wall_config;

#[cfg(test)]
mod test_inbox;

pub use content_filter::{ContentFilter, TagHit, is_vertical};
pub use error::{ALL as ERRORS, hash_mismatch, image_unusable, io_failure, net_unavailable};
pub use files::{read_json_lenient, store_download, write_json_atomic, write_text_atomic};
pub use hash::sha256_file;
pub use imaging::{Imaging, Magick, Sniffed, hamming, sniff};
pub use licences::{Finding, LicenceReport, check_licences};
pub use object_store::{Index, ObjectPaths, has_object, object_paths, unreferenced_objects};
pub use publish::{Action, Decision, Plan, PublishReport, Upload, decide, plan as publish_plan};
pub use queries::{Query, load_queries};
pub use rejected::{Record, Rejected, add_record, load_records, read_names};
pub use releases::{
    Asset, Promise, ReleaseReport, ReleaseSource, check_promises, check_releases, release_tag,
};
pub use report::VerifyReport;
pub use sample::{SampleReport, SourceHasher, check_sample};
pub use sources::{Image, SourcesFile, Withdrawn};
pub use stores::{Policy, Store, Visibility, get_store, load_stores};
pub use verify::{Checks, run as run_verify, run_catalog, verify_licences};
pub use wall_config::{Filter, Throttle, WallConfig};
