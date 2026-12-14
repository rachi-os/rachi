//! The network readers of `repo verify`: GitHub releases and the sources of a sample, on one throttled `Http`.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use rachi_agent::AgentError;
use rachi_wallpaper::object_store::LOCAL;
use rachi_wallpaper::repos::{Kind, Repo};
use rachi_wallpaper::{Filter, Store, WallConfig};
use rachi_wallpaper_net::sources::{PEXELS_API, WALLHAVEN_API};
use rachi_wallpaper_net::token::{EnvToken, Token, TokenResolver, TokenSource};
use rachi_wallpaper_net::{
    API_BASE, GithubReleases, Http, HttpOptions, HttpSourceHasher, Rebased, SystemClock, Throttle,
    clock_seeded_source,
};

/// Overrides the GitHub API address; for the tests, which must never reach the real host.
const API_VARIABLE: &str = "RACHI_GITHUB_API";
/// Replace the Wallhaven and Pexels API addresses; for the tests, which must never reach the real hosts.
const WALLHAVEN_VARIABLE: &str = "RACHI_WALLHAVEN_API";
const PEXELS_VARIABLE: &str = "RACHI_PEXELS_API";
/// Replaces `https://zastavok.net` (and `www.`) with a local address; for the tests, which must never reach it.
const ZASTAVOK_VARIABLE: &str = "RACHI_ZASTAVOK_BASE";
const ZASTAVOK_HOSTS: [&str; 2] = ["https://zastavok.net", "https://www.zastavok.net"];
const QUOTA_FILE: &str = "quota.json";

/// The token the environment holds, if any; never printed. Public reads work without it; the commands that
/// write get theirs through `guard_write`.
pub fn env_token() -> Option<Token> {
    EnvToken.find("").ok().flatten()
}

/// The token to read `repo` with: a private repository needs one (`auth.required` without), a public one
/// uses the environment's when there is one.
pub fn read_token(repo: &Repo, resolver: &TokenResolver) -> Result<Option<String>, AgentError> {
    Ok(match repo.kind {
        Kind::Private => Some(resolver.resolve(&repo.url, false)?.expose().to_owned()),
        Kind::Public => env_token().map(|token| token.expose().to_owned()),
    })
}

pub struct WebOptions {
    pub slow: bool,
    pub max_downloads: Option<u32>,
}

pub struct Readers {
    pub releases: GithubReleases,
    pub hasher: HttpSourceHasher,
}

fn http_of(root: &Path, config: &WallConfig, slow: bool, max_downloads: Option<u32>) -> Http {
    let throttle = Throttle::new(
        config.throttle.clone(),
        slow,
        Rc::new(SystemClock::new()),
        clock_seeded_source(),
    );
    let options = HttpOptions {
        quota_file: Some(root.join(LOCAL).join(QUOTA_FILE)),
        max_downloads,
        ..HttpOptions::default()
    };
    Http::new(throttle, options)
}

/// The network of the download commands for the clone at `root`, with the content filter of its `wall.toml`.
pub fn open_web(root: &Path, options: &WebOptions) -> Result<(Rebased<Http>, Filter), AgentError> {
    let config = WallConfig::load(root)?;
    let http = http_of(root, &config, options.slow, options.max_downloads);
    let mut web = Rebased::new(http);
    for (variable, from) in [
        (WALLHAVEN_VARIABLE, WALLHAVEN_API),
        (PEXELS_VARIABLE, PEXELS_API),
    ] {
        if let Ok(to) = std::env::var(variable) {
            web = web.rebase(from, &to);
        }
    }
    if let Ok(to) = std::env::var(ZASTAVOK_VARIABLE) {
        for from in ZASTAVOK_HOSTS {
            web = web.rebase(from, &to);
        }
    }
    Ok((web, config.filter))
}

/// The readers of the clone at `root` for `store`: the throttle from its `wall.toml`, the quota memory in
/// `local/quota.json`.
pub fn open(root: &Path, store: &Store) -> Result<Readers, AgentError> {
    let config = WallConfig::load(root)?;
    let http = Rc::new(RefCell::new(http_of(root, &config, false, None)));
    let api = std::env::var(API_VARIABLE).unwrap_or_else(|_| API_BASE.to_owned());
    Ok(Readers {
        releases: GithubReleases::new(
            http.clone(),
            &api,
            &store.repo,
            env_token().map(|token| token.expose().to_owned()),
        ),
        hasher: HttpSourceHasher::new(http),
    })
}

/// The GitHub reader of one repository (`owner/name`) outside any clone: default throttle, no quota memory.
pub fn open_repo(repo: &str, token: Option<String>) -> GithubReleases {
    let throttle = Throttle::new(
        rachi_wallpaper::Throttle::default(),
        false,
        Rc::new(SystemClock::new()),
        clock_seeded_source(),
    );
    let http = Rc::new(RefCell::new(Http::new(throttle, HttpOptions::default())));
    let api = std::env::var(API_VARIABLE).unwrap_or_else(|_| API_BASE.to_owned());
    GithubReleases::new(http, &api, repo, token)
}

/// The politeness of `repo sync`: it talks to GitHub's own file servers, one request every quarter second.
const SYNC_INTERVAL_SECONDS: f64 = 0.25;

/// The readers of one repository and its mirror (`owner/name`) on one `Http`; `repo sync` sends the token
/// to both: they are on GitHub.
pub fn open_sync(
    repo: &str,
    mirror: Option<&str>,
    token: Option<&str>,
) -> (GithubReleases, Option<GithubReleases>) {
    let config = rachi_wallpaper::Throttle {
        default: SYNC_INTERVAL_SECONDS,
        hosts: std::collections::BTreeMap::new(),
        max_downloads: u32::MAX,
        ..rachi_wallpaper::Throttle::default()
    };
    let throttle = Throttle::new(
        config,
        false,
        Rc::new(SystemClock::new()),
        clock_seeded_source(),
    );
    let http = Rc::new(RefCell::new(Http::new(throttle, HttpOptions::default())));
    let api = std::env::var(API_VARIABLE).unwrap_or_else(|_| API_BASE.to_owned());
    let reader =
        |slug: &str| GithubReleases::new(http.clone(), &api, slug, token.map(str::to_owned));
    (reader(repo), mirror.map(reader))
}
