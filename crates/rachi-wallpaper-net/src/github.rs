//! The GitHub REST read side: the assets of a release and the digests GitHub computed for them.

use std::cell::RefCell;
use std::rc::Rc;

use rachi_agent::AgentError;
use rachi_wallpaper::{Asset, ReleaseSource, net_unavailable};
use serde_json::Value;

use crate::error::ErrorKind;
use crate::http::Http;

pub const API_BASE: &str = "https://api.github.com";
const PAGE_SIZE: usize = 100;
const ACCEPT: (&str, &str) = ("Accept", "application/vnd.github+json");
const API_VERSION: (&str, &str) = ("X-GitHub-Api-Version", "2022-11-28");

pub struct GithubReleases {
    http: Rc<RefCell<Http>>,
    api_base: String,
    repo: String,
    token: Option<String>,
}

impl GithubReleases {
    /// `repo` is `owner/name`; `api_base` is [`API_BASE`] except in tests.
    pub fn new(http: Rc<RefCell<Http>>, api_base: &str, repo: &str, token: Option<String>) -> Self {
        Self {
            http,
            api_base: api_base.trim_end_matches('/').to_owned(),
            repo: repo.to_owned(),
            token,
        }
    }

    fn get_json(&self, path: &str) -> Result<Option<Value>, AgentError> {
        let url = format!("{}/repos/{}/{path}", self.api_base, self.repo);
        let authorization = self.token.as_ref().map(|token| format!("Bearer {token}"));
        let mut headers = vec![ACCEPT, API_VERSION];
        if let Some(value) = authorization.as_deref() {
            headers.push(("Authorization", value));
        }
        let answer = match self
            .http
            .borrow_mut()
            .get_with(&url, &headers, 8 * 1024 * 1024)
        {
            Ok(answer) => answer,
            Err(error) if error.kind == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        serde_json::from_slice(&answer.body)
            .map(Some)
            .map_err(|error| net_unavailable(&url, format!("not JSON: {error}")))
    }

    fn asset_page(&self, release_id: u64, page: usize) -> Result<Vec<Asset>, AgentError> {
        let path = format!("releases/{release_id}/assets?per_page={PAGE_SIZE}&page={page}");
        let rows = self.get_json(&path)?.unwrap_or(Value::Null);
        let rows = rows.as_array().map_or(&[][..], Vec::as_slice);
        Ok(rows
            .iter()
            .filter_map(|row| {
                Some(Asset {
                    name: row.get("name")?.as_str()?.to_owned(),
                    digest: row.get("digest").and_then(Value::as_str).map(str::to_owned),
                })
            })
            .collect())
    }
}

impl ReleaseSource for GithubReleases {
    fn assets(&self, tag: &str) -> Result<Option<Vec<Asset>>, AgentError> {
        let Some(release) = self.get_json(&format!("releases/tags/{tag}"))? else {
            return Ok(None);
        };
        let release_id = release
            .get("id")
            .and_then(Value::as_u64)
            .ok_or_else(|| net_unavailable(&self.api_base, format!("release {tag} has no id")))?;
        let mut assets = Vec::new();
        for page in 1.. {
            let found = self.asset_page(release_id, page)?;
            let full = found.len() == PAGE_SIZE;
            assets.extend(found);
            if !full {
                break;
            }
        }
        Ok(Some(assets))
    }
}
