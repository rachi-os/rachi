//! What one fetch came to.

use rachi_agent::AgentError;
use serde_json::{Map, Value, json};

use crate::sources::Item;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    New,
    Skipped,
    Failed,
}

impl Status {
    fn word(self) -> &'static str {
        match self {
            Self::New => "new",
            Self::Skipped => "skipped",
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug)]
pub struct FetchResult {
    pub status: Status,
    pub url: Option<String>,
    pub source: Option<String>,
    pub slug: Option<String>,
    pub page_url: Option<String>,
    /// The readable name of the entry (without the source folder).
    pub name: Option<String>,
    pub sha256: Option<String>,
    pub reason: Option<String>,
    pub failure: Option<AgentError>,
}

impl FetchResult {
    fn blank(status: Status) -> Self {
        Self {
            status,
            url: None,
            source: None,
            slug: None,
            page_url: None,
            name: None,
            sha256: None,
            reason: None,
            failure: None,
        }
    }

    pub fn for_url(url: &str) -> Self {
        Self {
            url: Some(url.to_owned()),
            ..Self::blank(Status::Failed)
        }
    }

    pub fn for_item(item: &Item) -> Self {
        Self {
            source: Some(item.source.clone()),
            slug: Some(item.slug.clone()),
            page_url: Some(item.page_url.clone()),
            ..Self::blank(Status::New)
        }
    }

    /// A search result not resolved yet: only its source and slug are known.
    pub fn for_candidate(source: &str, slug: &str) -> Self {
        Self {
            source: Some(source.to_owned()),
            slug: Some(slug.to_owned()),
            ..Self::blank(Status::New)
        }
    }

    pub fn skipped(mut self, reason: impl Into<String>) -> Self {
        self.status = Status::Skipped;
        self.reason = Some(reason.into());
        self
    }

    pub fn failed(mut self, failure: AgentError) -> Self {
        self.status = Status::Failed;
        self.failure = Some(failure);
        self
    }

    pub fn stored(mut self, name: &str, sha256: &str, reason: Option<&str>) -> Self {
        self.status = Status::New;
        self.name = Some(name.to_owned());
        self.sha256 = Some(sha256.to_owned());
        self.reason = reason.map(str::to_owned);
        self
    }

    pub fn with_url(mut self, url: &str) -> Self {
        self.url = Some(url.to_owned());
        self
    }

    pub fn with_name(mut self, name: &str) -> Self {
        self.name = Some(name.to_owned());
        self
    }

    pub fn with_source(mut self, source: &str) -> Self {
        self.source = Some(source.to_owned());
        self
    }

    /// The row of a `maint fetch --json` result list; absent parts are left out.
    pub fn to_json(&self) -> Value {
        let mut row = Map::new();
        row.insert("status".into(), json!(self.status.word()));
        let parts = [
            ("url", &self.url),
            ("source", &self.source),
            ("slug", &self.slug),
            ("page_url", &self.page_url),
            ("name", &self.name),
            ("sha256", &self.sha256),
            ("reason", &self.reason),
        ];
        for (key, value) in parts {
            if let Some(text) = value {
                row.insert(key.into(), json!(text));
            }
        }
        if let Some(failure) = &self.failure {
            row.insert("error".into(), json!(failure.message()));
            row.insert("code".into(), json!(u8::from(failure.code())));
        }
        Value::Object(row)
    }
}
