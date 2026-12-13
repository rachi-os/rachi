//! What the fetcher needs from the network: [`Http`] is the real one, tests bring a fake.

use std::path::Path;

use crate::error::{ErrorKind, FetchError, HttpError};
use crate::http::{DEFAULT_GET_BYTES, Downloaded, Http, MAX_DOWNLOAD_BYTES};

pub trait Web {
    /// The body of an answer as text, with extra request headers.
    fn get_text(&mut self, url: &str, headers: &[(&str, &str)]) -> Result<String, HttpError>;
    fn robots_allowed(&mut self, url: &str) -> Result<bool, HttpError>;
    /// The body of `url` stored at `destination`, hashed on the way.
    fn download(&mut self, url: &str, destination: &Path) -> Result<Downloaded, FetchError>;
}

impl Web for Http {
    fn get_text(&mut self, url: &str, headers: &[(&str, &str)]) -> Result<String, HttpError> {
        Ok(self.get_with(url, headers, DEFAULT_GET_BYTES)?.text())
    }

    fn robots_allowed(&mut self, url: &str) -> Result<bool, HttpError> {
        Http::robots_allowed(self, url)
    }

    fn download(&mut self, url: &str, destination: &Path) -> Result<Downloaded, FetchError> {
        Http::download(self, url, destination, None, MAX_DOWNLOAD_BYTES)
    }
}

/// An answer that is not the JSON the source promised.
pub fn not_json(url: &str) -> HttpError {
    HttpError::new(ErrorKind::Network, url, "not JSON")
}
