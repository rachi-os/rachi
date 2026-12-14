//! The network side of the wallpaper engine: throttled HTTP, robots, the GitHub read client and the
//! hasher of sources. Only this crate reaches the network.

pub mod clock;
pub mod error;
pub mod fetch;
pub mod gh;
pub mod github;
pub mod http;
pub mod mirror;
pub mod publish;
pub mod quota;
pub mod retry_after;
pub mod robots;
pub mod source_hasher;
pub mod sources;
pub mod sync;
pub mod throttle;
pub mod token;

#[cfg(feature = "testing")]
pub mod testing;

pub use clock::{Clock, SystemClock};
pub use error::{ErrorKind, FetchError, HttpError};
pub use fetch::{
    Candidate, FetchOptions, FetchResult, Fetcher, GenreSummary, Known, MAX_LISTING_PAGES,
    PullOptions, PullSummary, Rebased, Status, Web, ZastavokWalk, check_size, search_candidates,
};
pub use gh::{GhCli, GhOutput, GhRunner};
pub use github::{API_BASE, GithubReleases, Release, RemoteAsset};
pub use http::{Downloaded, Http, HttpOptions, Response, default_user_agent};
pub use publish::{UPLOAD_HOST, UPLOAD_INTERVAL_SECONDS, apply as apply_publish, upload_throttle};
pub use quota::{QUOTA_PAUSE_SECONDS, quota_exhausted, read_quota, write_quota};
pub use retry_after::{MAX_RETRY_AFTER, parse_retry_after};
pub use robots::Robots;
pub use source_hasher::HttpSourceHasher;
pub use throttle::{
    PAUSE_AFTER_CONSECUTIVE_429, PAUSE_SECONDS, Throttle, UnitSource, clock_seeded_source,
};
