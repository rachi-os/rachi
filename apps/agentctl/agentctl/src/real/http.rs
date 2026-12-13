//! The HTTP client of the usage and profile endpoints: blocking, rustls, no async runtime.

use std::collections::HashMap;
use std::time::Duration;

use agentctl_providers::claude_code::profile::{FetchError, ProfileFetch, ProfileRequest};
use agentctl_providers::claude_code::usage::{UsageFetch, UsageRequest};
use serde_json::Value;

/// The host the adapter's requests name; `AGENTCTL_ANTHROPIC_URL` replaces it, so tests and
/// proxies can point agentctl somewhere else.
const DEFAULT_BASE: &str = "https://api.anthropic.com";
const OVERRIDE_VARIABLE: &str = "AGENTCTL_ANTHROPIC_URL";
/// One request may take this long altogether; a hung server must not hang a command.
const TIMEOUT: Duration = Duration::from_secs(15);

/// Sends the GET requests of the adapter and reads the answer as JSON.
#[derive(Clone)]
pub struct HttpFetch {
    agent: ureq::Agent,
    base: Option<String>,
}

impl HttpFetch {
    pub fn from_env(environment: &HashMap<String, String>) -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .http_status_as_error(false)
            .build();
        Self {
            agent: ureq::Agent::new_with_config(config),
            base: environment
                .get(OVERRIDE_VARIABLE)
                .filter(|text| !text.is_empty())
                .map(|text| text.trim_end_matches('/').to_string()),
        }
    }

    fn address(&self, url: &str) -> String {
        match (&self.base, url.strip_prefix(DEFAULT_BASE)) {
            (Some(base), Some(path)) => format!("{base}{path}"),
            _ => url.to_string(),
        }
    }

    fn get(&self, url: &str, headers: &[(String, String)]) -> Result<Value, FetchError> {
        let mut request = self.agent.get(self.address(url));
        for (name, value) in headers {
            request = request.header(name, value);
        }
        let mut response = request
            .call()
            .map_err(|cause| FetchError::Unreachable(cause.to_string()))?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(FetchError::Http(status));
        }
        let body = response
            .body_mut()
            .read_to_string()
            .map_err(|cause| FetchError::Unreachable(cause.to_string()))?;
        serde_json::from_str(&body)
            .map_err(|cause| FetchError::Unreachable(format!("the answer is not JSON: {cause}")))
    }
}

impl UsageFetch for HttpFetch {
    fn fetch(&self, request: &UsageRequest) -> Result<Value, FetchError> {
        self.get(&request.url, &request.headers)
    }
}

impl ProfileFetch for HttpFetch {
    fn fetch(&self, request: &ProfileRequest) -> Result<Value, FetchError> {
        self.get(&request.url, &request.headers)
    }
}
