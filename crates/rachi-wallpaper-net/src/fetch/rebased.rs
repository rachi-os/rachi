//! A [`Web`] that sends the addresses of some hosts elsewhere: how the tests keep the API addresses of the
//! sources on a local port.

use std::path::Path;

use super::web::Web;
use crate::error::{FetchError, HttpError};
use crate::http::Downloaded;

pub struct Rebased<Network: Web> {
    inner: Network,
    rules: Vec<(String, String)>,
}

impl<Network: Web> Rebased<Network> {
    pub fn new(inner: Network) -> Self {
        Self {
            inner,
            rules: Vec::new(),
        }
    }

    /// An address that starts with `from` is requested at `to` followed by the rest.
    pub fn rebase(mut self, from: &str, to: &str) -> Self {
        self.rules
            .push((from.to_owned(), to.trim_end_matches('/').to_owned()));
        self
    }

    pub fn inner(&self) -> &Network {
        &self.inner
    }

    fn target(&self, url: &str) -> String {
        self.rules
            .iter()
            .find_map(|(from, to)| {
                url.strip_prefix(from.as_str())
                    .map(|rest| format!("{to}{rest}"))
            })
            .unwrap_or_else(|| url.to_owned())
    }
}

impl<Network: Web> Web for Rebased<Network> {
    fn get_text(&mut self, url: &str, headers: &[(&str, &str)]) -> Result<String, HttpError> {
        let target = self.target(url);
        self.inner.get_text(&target, headers)
    }

    fn robots_allowed(&mut self, url: &str) -> Result<bool, HttpError> {
        let target = self.target(url);
        self.inner.robots_allowed(&target)
    }

    fn download(&mut self, url: &str, destination: &Path) -> Result<Downloaded, FetchError> {
        let target = self.target(url);
        self.inner.download(&target, destination)
    }

    fn cap_reached(&self) -> bool {
        self.inner.cap_reached()
    }

    fn notes(&self) -> Vec<String> {
        self.inner.notes()
    }
}
