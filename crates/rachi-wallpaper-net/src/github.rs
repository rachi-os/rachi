//! The GitHub REST read side: the assets of a release and the digests GitHub computed for them.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use rachi_agent::AgentError;
use rachi_wallpaper::{Asset, ReleaseSource, net_unavailable};
use serde_json::Value;

use crate::error::{ErrorKind, FetchError};
use crate::http::Http;

pub const API_BASE: &str = "https://api.github.com";
const CATALOG_ASSET: &str = "catalog.json";
const MAX_CATALOG_BYTES: u64 = 32 * 1024 * 1024;
const PAGE_SIZE: usize = 100;
const ACCEPT: (&str, &str) = ("Accept", "application/vnd.github+json");
const API_VERSION: (&str, &str) = ("X-GitHub-Api-Version", "2022-11-28");

/// An asset with the address it downloads from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteAsset {
    pub name: String,
    pub digest: Option<String>,
    pub download_url: String,
    /// Bytes, as GitHub lists them; 0 when it does not say
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub id: u64,
    pub assets: Vec<RemoteAsset>,
}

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

    fn asset_page(&self, release_id: u64, page: usize) -> Result<Vec<RemoteAsset>, AgentError> {
        let path = format!("releases/{release_id}/assets?per_page={PAGE_SIZE}&page={page}");
        let rows = self.get_json(&path)?.unwrap_or(Value::Null);
        let rows = rows.as_array().map_or(&[][..], Vec::as_slice);
        Ok(rows
            .iter()
            .filter_map(|row| {
                Some(RemoteAsset {
                    name: row.get("name")?.as_str()?.to_owned(),
                    digest: row.get("digest").and_then(Value::as_str).map(str::to_owned),
                    download_url: row
                        .get("browser_download_url")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                    size: row.get("size").and_then(Value::as_u64).unwrap_or_default(),
                })
            })
            .collect())
    }

    /// The release with this tag and all its assets, or `None` when there is no such release.
    pub fn release(&self, tag: &str) -> Result<Option<Release>, AgentError> {
        let Some(release) = self.get_json(&format!("releases/tags/{tag}"))? else {
            return Ok(None);
        };
        let id = release
            .get("id")
            .and_then(Value::as_u64)
            .ok_or_else(|| net_unavailable(&self.api_base, format!("release {tag} has no id")))?;
        let mut assets = Vec::new();
        for page in 1.. {
            let found = self.asset_page(id, page)?;
            let full = found.len() == PAGE_SIZE;
            assets.extend(found);
            if !full {
                break;
            }
        }
        Ok(Some(Release { id, assets }))
    }

    /// The download address of one asset of a release, or `None` when the release or the asset is missing.
    pub fn asset_download_url(&self, tag: &str, name: &str) -> Result<Option<String>, AgentError> {
        Ok(self.release(tag)?.and_then(|release| {
            release
                .assets
                .into_iter()
                .find(|asset| asset.name == name)
                .map(|asset| asset.download_url)
        }))
    }

    /// The newest `set-YYYY.MM` release tag among the first page of releases.
    pub fn latest_set_tag(&self) -> Result<Option<String>, AgentError> {
        let rows = self
            .get_json(&format!("releases?per_page={PAGE_SIZE}&page=1"))?
            .unwrap_or(Value::Null);
        let rows = rows.as_array().map_or(&[][..], Vec::as_slice);
        Ok(rows
            .iter()
            .filter_map(|row| row.get("tag_name")?.as_str())
            .filter_map(|tag| Some((set_month(tag)?, tag)))
            .max()
            .map(|(_, tag)| tag.to_owned()))
    }

    /// `catalog.json` of the latest set release; `None` when there is no set release or no such asset.
    pub fn latest_catalog(&self) -> Result<Option<Value>, AgentError> {
        let Some(tag) = self.latest_set_tag()? else {
            return Ok(None);
        };
        self.catalog(&tag)
    }

    /// `catalog.json` of the release `tag`; `None` when there is no such release or asset.
    pub fn catalog(&self, tag: &str) -> Result<Option<Value>, AgentError> {
        let Some(url) = self.asset_download_url(tag, CATALOG_ASSET)? else {
            return Ok(None);
        };
        let answer = self.with_authorization(|headers| {
            self.http
                .borrow_mut()
                .get_with(&url, headers, MAX_CATALOG_BYTES)
        })?;
        serde_json::from_slice(&answer.body)
            .map(Some)
            .map_err(|error| net_unavailable(&url, format!("not JSON: {error}")))
    }

    /// Downloads an asset to `destination` (through `.part`); with `expected` a different sha256 throws
    /// the file away (`wallpaper.hash_mismatch`).
    pub fn download(
        &self,
        url: &str,
        destination: &Path,
        expected: Option<&str>,
        max_bytes: u64,
    ) -> Result<(), FetchError> {
        self.with_authorization(|headers| {
            self.http
                .borrow_mut()
                .download_with(url, headers, destination, expected, max_bytes)
                .map(|_| ())
        })
    }

    /// Runs `request` with the `Authorization` header when this reader holds a token.
    fn with_authorization<T>(&self, request: impl FnOnce(&[(&str, &str)]) -> T) -> T {
        let authorization = self.token.as_ref().map(|token| format!("Bearer {token}"));
        match authorization.as_deref() {
            Some(value) => request(&[("Authorization", value)]),
            None => request(&[]),
        }
    }
}

/// `set-YYYY.MM` as `(year, month)`; anything else is not a set tag.
fn set_month(tag: &str) -> Option<(u32, u32)> {
    let (year, month) = tag.strip_prefix("set-")?.split_once('.')?;
    let well_formed = year.len() == 4 && month.len() == 2;
    let (year, month) = (year.parse().ok()?, month.parse().ok()?);
    (well_formed && (1..=12).contains(&month)).then_some((year, month))
}

impl ReleaseSource for GithubReleases {
    fn assets(&self, tag: &str) -> Result<Option<Vec<Asset>>, AgentError> {
        Ok(self.release(tag)?.map(|release| {
            release
                .assets
                .into_iter()
                .map(|asset| Asset {
                    name: asset.name,
                    digest: asset.digest,
                })
                .collect()
        }))
    }
}
