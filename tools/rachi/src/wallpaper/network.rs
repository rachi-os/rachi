//! The network readers of `repo verify`: GitHub releases and the sources of a sample, on one throttled `Http`.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use rachi_agent::AgentError;
use rachi_wallpaper::object_store::LOCAL;
use rachi_wallpaper::{Store, WallConfig};
use rachi_wallpaper_net::{
    API_BASE, GithubReleases, Http, HttpOptions, HttpSourceHasher, SystemClock, Throttle,
    clock_seeded_source,
};

/// Overrides the GitHub API address; for the tests, which must never reach the real host.
const API_VARIABLE: &str = "RACHI_GITHUB_API";
/// A token for the API read side, when the environment has one. Public reads work without it; the keyring
/// comes with the commands that write.
const TOKEN_VARIABLE: &str = "GITHUB_TOKEN";
const QUOTA_FILE: &str = "quota.json";

pub struct Readers {
    pub releases: GithubReleases,
    pub hasher: HttpSourceHasher,
}

/// The readers of the clone at `root` for `store`: the throttle from its `wall.toml`, the quota memory in
/// `local/quota.json`.
pub fn open(root: &Path, store: &Store) -> Result<Readers, AgentError> {
    let config = WallConfig::load(root)?;
    let throttle = Throttle::new(
        config.throttle,
        false,
        Rc::new(SystemClock::new()),
        clock_seeded_source(),
    );
    let options = HttpOptions {
        quota_file: Some(root.join(LOCAL).join(QUOTA_FILE)),
        ..HttpOptions::default()
    };
    let http = Rc::new(RefCell::new(Http::new(throttle, options)));
    let api = std::env::var(API_VARIABLE).unwrap_or_else(|_| API_BASE.to_owned());
    let token = std::env::var(TOKEN_VARIABLE)
        .ok()
        .filter(|token| !token.is_empty());
    Ok(Readers {
        releases: GithubReleases::new(http.clone(), &api, &store.repo, token),
        hasher: HttpSourceHasher::new(http),
    })
}
