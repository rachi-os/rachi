//! Usage limits from Anthropic's OAuth usage endpoint: this crate says which
//! request to make and how to read the answer into the neutral
//! `agentctl_core::usage::Limit`s; the HTTP client plugs in from outside, like
//! the profile's (`FetchError` is shared with it).

mod parse;
#[cfg(test)]
mod tests;

use serde_json::Value;

use agentctl_core::usage::Limit;

use super::oauth::oauth_headers;
use super::profile::FetchError;

pub use parse::parse;

pub const USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";

/// The GET the endpoint wants. Built per call from the access token.
#[derive(Clone, PartialEq, Eq)]
pub struct UsageRequest {
    pub url: String,
    pub headers: Vec<(String, String)>,
}

impl UsageRequest {
    pub fn new(access_token: &str) -> Self {
        Self {
            url: USAGE_URL.to_string(),
            headers: oauth_headers(access_token),
        }
    }
}

impl std::fmt::Debug for UsageRequest {
    /// Header values are left out: one of them is the token.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("UsageRequest")
            .field("url", &self.url)
            .finish_non_exhaustive()
    }
}

/// Sends a `UsageRequest` and returns the JSON body. Any closure of the right
/// shape is one, so tests need no type of their own.
pub trait UsageFetch {
    fn fetch(&self, request: &UsageRequest) -> Result<Value, FetchError>;
}

impl<F> UsageFetch for F
where
    F: Fn(&UsageRequest) -> Result<Value, FetchError>,
{
    fn fetch(&self, request: &UsageRequest) -> Result<Value, FetchError> {
        self(request)
    }
}

/// What `probe` found.
#[derive(Clone, Debug, PartialEq)]
pub enum UsageProbe {
    Found(Vec<Limit>),
    /// `auth` is true when the token is the problem (expired or revoked).
    Failed {
        auth: bool,
        error: String,
    },
}

/// Asks the endpoint and turns every failure into text for the user. An
/// answer without a single readable limit is a failure too.
pub fn probe(access_token: &str, fetcher: &dyn UsageFetch) -> UsageProbe {
    let payload = match fetcher.fetch(&UsageRequest::new(access_token)) {
        Ok(payload) => payload,
        Err(error) => {
            let (auth, text) = error.explain();
            return UsageProbe::Failed { auth, error: text };
        }
    };
    let limits = parse(&payload);
    if limits.is_empty() {
        return UsageProbe::Failed {
            auth: false,
            error: "the server returned no limits".to_string(),
        };
    }
    UsageProbe::Found(limits)
}
