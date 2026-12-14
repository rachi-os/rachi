//! A blocking HTTP client with the repository's network rules: one throttle for every request, retries
//! with backoff that honour `Retry-After`, a pause for a host that keeps limiting us, a stop for an
//! exhausted download allowance, byte caps, a per-run download cap and `robots.txt`.

use std::collections::BTreeMap;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use rachi_wallpaper::store_download;
use ureq::Agent;
use ureq::http::Uri;
use ureq::tls::{TlsConfig, TlsProvider};

use crate::error::{ErrorKind, FetchError, HttpError};
use crate::quota::{QUOTA_PAUSE_SECONDS, quota_exhausted, read_quota, write_quota};
use crate::retry_after::parse_retry_after;
use crate::robots::Robots;
use crate::throttle::Throttle;

pub const REPOSITORY_URL: &str = "https://github.com/rachi-os/rachi-wallpapers";
pub const TIMEOUT: Duration = Duration::from_secs(30);
pub const MAX_DOWNLOAD_BYTES: u64 = 60 * 1024 * 1024;
pub const DEFAULT_GET_BYTES: u64 = 8 * 1024 * 1024;
pub const BACKOFF_SECONDS: [f64; 3] = [10.0, 30.0, 90.0];
const ROBOTS_BYTES: u64 = 512 * 1024;
const ERROR_BODY_BYTES: u64 = 8192;
const AGENT_TOKEN: &str = "rachi-wallpapers";
/// Hosts send odd types for images (zastavok.net: `attachment`), so only what is surely not an image
/// is refused; the callers sniff the bytes for the rest.
const REFUSED_TYPES: [&str; 6] = [
    "application/json",
    "application/xml",
    "application/xhtml+xml",
    "application/javascript",
    "application/pdf",
    "application/zip",
];

pub fn default_user_agent() -> String {
    format!(
        "{AGENT_TOKEN}/{} (+{REPOSITORY_URL})",
        env!("CARGO_PKG_VERSION")
    )
}

pub struct HttpOptions {
    pub user_agent: String,
    /// Seconds to wait before each retry; the number of retries is its length.
    pub backoff: Vec<f64>,
    /// The per-run download cap; `None` takes it from the throttle settings.
    pub max_downloads: Option<u32>,
    /// `quota.json`: where hosts with an exhausted allowance are remembered between runs.
    pub quota_file: Option<PathBuf>,
}

impl Default for HttpOptions {
    fn default() -> Self {
        Self {
            user_agent: default_user_agent(),
            backoff: BACKOFF_SECONDS.to_vec(),
            max_downloads: None,
            quota_file: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Downloaded {
    pub sha256: String,
    pub content_type: String,
}

pub struct Http {
    agent: Agent,
    throttle: Throttle,
    backoff: Vec<f64>,
    quota_file: Option<PathBuf>,
    robots: BTreeMap<String, Robots>,
    max_downloads: u32,
    downloads: u32,
}

/// TLS over `ring`: rustls marks that provider deprecated (no post-quantum key exchange), which does not
/// matter for reading public images, and the alternative `aws-lc-rs` needs a C toolchain to build.
#[allow(deprecated)]
fn build_agent(user_agent: &str) -> Agent {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let tls = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .unversioned_rustls_crypto_provider(provider)
        .build();
    Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(TIMEOUT))
        .user_agent(user_agent)
        .tls_config(tls)
        .build()
        .new_agent()
}

fn host_of(url: &str) -> Result<(Uri, String), HttpError> {
    let unsupported = || HttpError::new(ErrorKind::NotFound, url, "unsupported URL");
    let uri: Uri = url.parse().map_err(|_| unsupported())?;
    if !matches!(uri.scheme_str(), Some("http" | "https")) {
        return Err(unsupported());
    }
    let host = uri.host().ok_or_else(unsupported)?.to_owned();
    Ok((uri, host))
}

fn read_capped(reader: impl Read, limit: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn megabytes(bytes: u64) -> u64 {
    bytes / (1024 * 1024)
}

/// Fails with `io::Error` the moment more than `limit` bytes have been read, and says so.
struct CappedReader<R> {
    inner: R,
    limit: u64,
    total: u64,
    exceeded: bool,
}

impl<R: Read> Read for CappedReader<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let read = self.inner.read(buffer)?;
        self.total += read as u64;
        if self.total > self.limit {
            self.exceeded = true;
            return Err(io::Error::other("body over the size cap"));
        }
        Ok(read)
    }
}

impl Http {
    pub fn new(throttle: Throttle, options: HttpOptions) -> Self {
        let max_downloads = options
            .max_downloads
            .unwrap_or_else(|| throttle.max_downloads());
        let mut http = Self {
            agent: build_agent(&options.user_agent),
            throttle,
            backoff: options.backoff,
            quota_file: options.quota_file,
            robots: BTreeMap::new(),
            max_downloads,
            downloads: 0,
        };
        http.pause_hosts_from_quota_file();
        http
    }

    pub fn throttle(&self) -> &Throttle {
        &self.throttle
    }

    pub fn throttle_mut(&mut self) -> &mut Throttle {
        &mut self.throttle
    }

    pub fn downloads(&self) -> u32 {
        self.downloads
    }

    pub fn cap_reached(&self) -> bool {
        self.downloads >= self.max_downloads
    }

    fn pause_hosts_from_quota_file(&mut self) {
        let Some(path) = self.quota_file.clone() else {
            return;
        };
        let now = self.throttle.clock().unix();
        for (host, until) in read_quota(&path) {
            let remaining = until - now;
            if remaining > 0.0 {
                let minutes = (remaining / 60.0) as u64 + 1;
                self.throttle.pause(
                    &host,
                    remaining,
                    format!("{host}: download quota used up, left alone for {minutes} more min"),
                );
            }
        }
    }

    fn record_quota(&mut self, host: &str) {
        self.throttle.pause(
            host,
            QUOTA_PAUSE_SECONDS,
            format!(
                "{host}: download quota used up, left alone for {} h",
                (QUOTA_PAUSE_SECONDS / 3600.0) as u64
            ),
        );
        let Some(path) = self.quota_file.clone() else {
            return;
        };
        let mut quota = read_quota(&path);
        quota.insert(
            host.to_owned(),
            self.throttle.clock().unix() + QUOTA_PAUSE_SECONDS,
        );
        if let Err(error) = write_quota(&path, &quota) {
            self.throttle
                .notes
                .push(format!("{host}: quota.json not written: {error}"));
        }
    }

    fn open_checked(
        &mut self,
        url: &str,
        headers: &[(&str, &str)],
    ) -> Result<ureq::http::Response<ureq::Body>, HttpError> {
        let (_, host) = host_of(url)?;
        for attempt in 0..=self.backoff.len() {
            let paused = self.throttle.paused_for(&host);
            if paused > 0.0 {
                return Err(HttpError::new(
                    ErrorKind::Network,
                    url,
                    format!(
                        "{host} is paused for another {} min after repeated rate limits",
                        (paused / 60.0) as u64 + 1
                    ),
                ));
            }
            self.throttle.wait(&host);
            let mut request = self.agent.get(url).header("Accept", "*/*");
            for (name, value) in headers {
                request = request.header(*name, *value);
            }
            let response = request.call().map_err(|error| {
                HttpError::new(ErrorKind::Network, url, format!("cannot reach it: {error}"))
            })?;
            let status = response.status().as_u16();
            let header = |name: &str| {
                response
                    .headers()
                    .get(name)
                    .and_then(|value| value.to_str().ok())
                    .map(str::to_owned)
            };
            self.throttle.observe_headers(&host, &header);
            if status < 400 {
                self.throttle.record_ok(&host);
                return Ok(response);
            }
            if matches!(status, 429 | 503) {
                if status == 429 {
                    self.throttle.record_limited(&host);
                }
                if let Some(&fallback) = self.backoff.get(attempt) {
                    let wait = header("Retry-After")
                        .and_then(|value| parse_retry_after(&value, self.throttle.clock().unix()))
                        .map_or(fallback, |seconds| seconds as f64);
                    self.throttle.delay(&host, wait);
                    continue;
                }
                return Err(HttpError::new(
                    ErrorKind::Network,
                    url,
                    format!("HTTP {status}, gave up after {} tries", attempt + 1),
                ));
            }
            return Err(self.refused(url, &host, status, response));
        }
        Err(HttpError::new(
            ErrorKind::Network,
            url,
            "rate limited, gave up",
        ))
    }

    fn refused(
        &mut self,
        url: &str,
        host: &str,
        status: u16,
        response: ureq::http::Response<ureq::Body>,
    ) -> HttpError {
        if matches!(status, 403 | 404 | 410) {
            let page = read_capped(response.into_body().into_reader(), ERROR_BODY_BYTES)
                .unwrap_or_default();
            if quota_exhausted(&page) {
                self.record_quota(host);
                return HttpError::new(
                    ErrorKind::Quota,
                    url,
                    format!("{host}: download quota used up, stopping this source until it resets"),
                );
            }
        }
        if matches!(status, 404 | 410) {
            return HttpError::new(
                ErrorKind::NotFound,
                url,
                format!("not found (HTTP {status})"),
            );
        }
        HttpError::new(ErrorKind::Network, url, format!("HTTP {status}"))
    }

    pub fn get(&mut self, url: &str) -> Result<Response, HttpError> {
        self.get_with(url, &[], DEFAULT_GET_BYTES)
    }

    /// GET with extra request headers; an answer over `max_bytes` is refused.
    pub fn get_with(
        &mut self,
        url: &str,
        headers: &[(&str, &str)],
        max_bytes: u64,
    ) -> Result<Response, HttpError> {
        let too_large = || {
            HttpError::new(
                ErrorKind::NotFound,
                url,
                format!("answer larger than {} MB", megabytes(max_bytes)),
            )
        };
        let response = self.open_checked(url, headers)?;
        if declared_length(&response).is_some_and(|length| length > max_bytes) {
            return Err(too_large());
        }
        let status = response.status().as_u16();
        let collected = collect_headers(&response);
        let body = read_capped(response.into_body().into_reader(), max_bytes).map_err(|error| {
            HttpError::new(ErrorKind::Network, url, format!("read failed: {error}"))
        })?;
        if body.len() as u64 > max_bytes {
            return Err(too_large());
        }
        Ok(Response {
            status,
            headers: collected,
            body,
        })
    }

    /// Streams the body to `destination` through `<destination>.part` (renamed when whole), hashing it.
    /// With `expected` the sha256 must match, else the file is thrown away.
    pub fn download(
        &mut self,
        url: &str,
        destination: &Path,
        expected: Option<&str>,
        max_bytes: u64,
    ) -> Result<Downloaded, FetchError> {
        self.download_with(url, &[], destination, expected, max_bytes)
    }

    /// [`Http::download`] with extra request headers.
    pub fn download_with(
        &mut self,
        url: &str,
        headers: &[(&str, &str)],
        destination: &Path,
        expected: Option<&str>,
        max_bytes: u64,
    ) -> Result<Downloaded, FetchError> {
        if self.cap_reached() {
            return Err(HttpError::new(
                ErrorKind::DownloadCap,
                url,
                format!(
                    "download cap of {} per run reached (--max-downloads)",
                    self.max_downloads
                ),
            )
            .into());
        }
        let response = self.open_checked(url, headers)?;
        self.downloads += 1;
        let content_type = response
            .headers()
            .get("content-type")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(';').next())
            .unwrap_or("")
            .trim()
            .to_lowercase();
        let not_found =
            |reason: String| FetchError::Http(HttpError::new(ErrorKind::NotFound, url, reason));
        if content_type.starts_with("text/") || REFUSED_TYPES.contains(&content_type.as_str()) {
            return Err(not_found(format!(
                "not an image (Content-Type {content_type})"
            )));
        }
        let too_large = || not_found(format!("file larger than {} MB", megabytes(max_bytes)));
        if declared_length(&response).is_some_and(|length| length > max_bytes) {
            return Err(too_large());
        }
        let mut reader = CappedReader {
            inner: response.into_body().into_reader(),
            limit: max_bytes,
            total: 0,
            exceeded: false,
        };
        match store_download(&mut reader, destination, expected) {
            Ok(sha256) => Ok(Downloaded {
                sha256,
                content_type,
            }),
            Err(_) if reader.exceeded => Err(too_large()),
            Err(error) => Err(FetchError::Store(error)),
        }
    }

    /// Whether `robots.txt` of the URL's host lets us fetch it. A host without the file allows everything.
    pub fn robots_allowed(&mut self, url: &str) -> Result<bool, HttpError> {
        let (uri, _) = host_of(url)?;
        let origin = format!(
            "{}://{}",
            uri.scheme_str().unwrap_or("https"),
            uri.authority().map_or("", |authority| authority.as_str())
        );
        if !self.robots.contains_key(&origin) {
            let robots = match self.get_with(&format!("{origin}/robots.txt"), &[], ROBOTS_BYTES) {
                Ok(answer) => Robots::parse(&answer.text(), AGENT_TOKEN),
                Err(error) if error.kind == ErrorKind::NotFound => Robots::allow_all(),
                Err(error) => return Err(error),
            };
            self.robots.insert(origin.clone(), robots);
        }
        let path = uri.path_and_query().map_or("/", |path| path.as_str());
        Ok(self
            .robots
            .get(&origin)
            .is_none_or(|robots| robots.allows(path)))
    }

    /// `get`, but only after `robots.txt` allowed the address: a forbidden address is never requested.
    pub fn get_allowed(&mut self, url: &str) -> Result<Response, HttpError> {
        if !self.robots_allowed(url)? {
            return Err(HttpError::new(
                ErrorKind::RobotsDisallowed,
                url,
                "robots.txt does not allow this address",
            ));
        }
        self.get(url)
    }
}

fn declared_length<T>(response: &ureq::http::Response<T>) -> Option<u64> {
    response
        .headers()
        .get("content-length")?
        .to_str()
        .ok()?
        .trim()
        .parse()
        .ok()
}

fn collect_headers<T>(response: &ureq::http::Response<T>) -> Vec<(String, String)> {
    response
        .headers()
        .iter()
        .filter_map(|(name, value)| {
            Some((name.as_str().to_owned(), value.to_str().ok()?.to_owned()))
        })
        .collect()
}
