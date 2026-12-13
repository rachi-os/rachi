//! What can go wrong with a request, as the callers need to tell it apart.

use std::fmt;

use rachi_agent::AgentError;
use rachi_wallpaper::net_unavailable;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// The address is gone (404, 410), unsupported, too big or not an image: skip it and go on.
    NotFound,
    /// The host says the download allowance is used up: stop using this source for now.
    Quota,
    /// The host or the connection failed, or the host is paused after repeated limits.
    Network,
    /// The per-run download cap is reached: stop the run.
    DownloadCap,
    /// `robots.txt` forbids the address for us: nothing was fetched.
    RobotsDisallowed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpError {
    pub kind: ErrorKind,
    pub url: String,
    pub reason: String,
}

impl HttpError {
    pub fn new(kind: ErrorKind, url: &str, reason: impl fmt::Display) -> Self {
        Self {
            kind,
            url: url.to_owned(),
            reason: reason.to_string(),
        }
    }
}

impl fmt::Display for HttpError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.reason, self.url)
    }
}

impl std::error::Error for HttpError {}

/// Every kind reaches the user as `net.unavailable`; the kind matters to the code that fetches.
impl From<HttpError> for AgentError {
    fn from(error: HttpError) -> Self {
        net_unavailable(&error.url, error.reason)
    }
}

/// A download that failed on the network side or while storing the file.
#[derive(Debug)]
pub enum FetchError {
    Http(HttpError),
    /// Writing or checking the file failed (`wallpaper.hash_mismatch` among others).
    Store(AgentError),
}

impl From<HttpError> for FetchError {
    fn from(error: HttpError) -> Self {
        Self::Http(error)
    }
}

impl From<FetchError> for AgentError {
    fn from(error: FetchError) -> Self {
        match error {
            FetchError::Http(error) => error.into(),
            FetchError::Store(error) => error,
        }
    }
}
