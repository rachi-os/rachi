//! The profile endpoint as a seam: this crate says which request to make and
//! how to read the answer; the HTTP client that sends it plugs in from outside.

use serde_json::Value;

use super::Snapshot;

pub const PROFILE_URL: &str = "https://api.anthropic.com/api/oauth/profile";

/// The GET the endpoint wants. Built per call from the access token.
#[derive(Clone, PartialEq, Eq)]
pub struct ProfileRequest {
    pub url: String,
    pub headers: Vec<(String, String)>,
}

impl ProfileRequest {
    pub fn new(access_token: &str) -> Self {
        let header = |name: &str, value: &str| (name.to_string(), value.to_string());
        Self {
            url: PROFILE_URL.to_string(),
            headers: vec![
                header("Authorization", &format!("Bearer {access_token}")),
                header("anthropic-beta", "oauth-2025-04-20"),
                header("Accept", "application/json"),
                header("User-Agent", "agentctl"),
            ],
        }
    }
}

impl std::fmt::Debug for ProfileRequest {
    /// Header values are left out: one of them is the token.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ProfileRequest")
            .field("url", &self.url)
            .finish_non_exhaustive()
    }
}

/// Why the answer did not arrive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FetchError {
    /// The server answered with this status.
    Http(u16),
    /// No connection, a timeout, or a body that is not JSON.
    Unreachable(String),
}

/// Sends a `ProfileRequest` and returns the JSON body. Any closure of the
/// right shape is one, so tests need no type of their own.
pub trait ProfileFetch {
    fn fetch(&self, request: &ProfileRequest) -> Result<Value, FetchError>;
}

impl<F> ProfileFetch for F
where
    F: Fn(&ProfileRequest) -> Result<Value, FetchError>,
{
    fn fetch(&self, request: &ProfileRequest) -> Result<Value, FetchError> {
        self(request)
    }
}

/// What `probe` found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Probe {
    Found(Box<Snapshot>),
    /// `auth` is true when the token is the problem (expired or revoked).
    Failed {
        auth: bool,
        error: String,
    },
}

/// Asks the endpoint and turns every failure into text for the user.
pub fn probe(access_token: &str, fetcher: &dyn ProfileFetch) -> Probe {
    let payload = match fetcher.fetch(&ProfileRequest::new(access_token)) {
        Ok(payload) => payload,
        Err(FetchError::Http(401 | 403)) => return failed(true, "вход истёк или отозван"),
        Err(FetchError::Http(code)) => return failed(false, &format!("сервер ответил {code}")),
        Err(FetchError::Unreachable(reason)) => {
            return failed(false, &format!("нет связи: {reason}"));
        }
    };
    let snapshot = Snapshot::parse(&payload);
    if snapshot.plan.is_empty() && snapshot.started_at.is_empty() {
        return failed(false, "сервер не вернул сведений о подписке");
    }
    Probe::Found(Box::new(snapshot))
}

fn failed(auth: bool, error: &str) -> Probe {
    Probe::Failed {
        auth,
        error: error.to_string(),
    }
}
