use std::collections::HashMap;
use std::path::Path;

use rachi_wallpaper::store_download;

use crate::error::{ErrorKind, FetchError, HttpError};
use crate::fetch::Web;
use crate::http::Downloaded;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Call {
    Get,
    Robots,
    Download,
}

/// A [`Web`] that answers from a table and records every call; an address not in the table is gone (404).
#[derive(Default)]
pub struct FakeWeb {
    answers: HashMap<String, Vec<u8>>,
    forbidden: bool,
    forbidden_prefixes: Vec<String>,
    calls: Vec<(Call, String)>,
}

impl FakeWeb {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with(mut self, url: &str, body: impl Into<Vec<u8>>) -> Self {
        self.answers.insert(url.to_owned(), body.into());
        self
    }

    /// `robots.txt` forbids every address.
    pub fn with_robots_forbidding(mut self) -> Self {
        self.forbidden = true;
        self
    }

    /// `robots.txt` forbids the addresses that start with `prefix`.
    pub fn with_robots_forbidding_prefix(mut self, prefix: &str) -> Self {
        self.forbidden_prefixes.push(prefix.to_owned());
        self
    }

    pub fn calls(&self) -> &[(Call, String)] {
        &self.calls
    }

    pub fn count(&self, kind: Call) -> usize {
        self.calls.iter().filter(|(call, _)| *call == kind).count()
    }

    fn body(&self, url: &str) -> Result<&Vec<u8>, HttpError> {
        self.answers
            .get(url)
            .ok_or_else(|| HttpError::new(ErrorKind::NotFound, url, "HTTP 404"))
    }
}

impl Web for FakeWeb {
    fn get_text(&mut self, url: &str, _headers: &[(&str, &str)]) -> Result<String, HttpError> {
        self.calls.push((Call::Get, url.to_owned()));
        Ok(String::from_utf8_lossy(self.body(url)?).into_owned())
    }

    fn robots_allowed(&mut self, url: &str) -> Result<bool, HttpError> {
        self.calls.push((Call::Robots, url.to_owned()));
        Ok(!self.forbidden
            && !self
                .forbidden_prefixes
                .iter()
                .any(|prefix| url.starts_with(prefix.as_str())))
    }

    fn download(&mut self, url: &str, destination: &Path) -> Result<Downloaded, FetchError> {
        self.calls.push((Call::Download, url.to_owned()));
        let body = self.body(url)?.clone();
        let sha256 =
            store_download(&mut body.as_slice(), destination, None).map_err(FetchError::Store)?;
        Ok(Downloaded {
            sha256,
            content_type: "image/png".to_owned(),
        })
    }
}
