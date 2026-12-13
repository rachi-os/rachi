//! `verify --sample`: the sha256 of what a source URL serves now, taken in memory.

use std::cell::RefCell;
use std::rc::Rc;

use rachi_agent::AgentError;
use rachi_wallpaper::SourceHasher;
use rachi_wallpaper::hash::hex;
use sha2::{Digest, Sha256};

use crate::http::{Http, MAX_DOWNLOAD_BYTES};

/// Hashes the bytes behind the entry's source address. Resolving a source *page* to its image address
/// comes with the source parsers; until then the address must serve the image itself.
pub struct HttpSourceHasher {
    http: Rc<RefCell<Http>>,
}

impl HttpSourceHasher {
    pub fn new(http: Rc<RefCell<Http>>) -> Self {
        Self { http }
    }
}

impl SourceHasher for HttpSourceHasher {
    fn sha256_of_source(&self, source: &str) -> Result<String, AgentError> {
        let answer = self
            .http
            .borrow_mut()
            .get_with(source, &[], MAX_DOWNLOAD_BYTES)?;
        Ok(hex(&Sha256::digest(&answer.body)))
    }
}
