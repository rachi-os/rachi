//! The readers of the network checks until `rachi-wallpaper-net` exists: they all answer `net.unavailable`.

use rachi_agent::AgentError;
use rachi_wallpaper::error::NET_UNAVAILABLE;
use rachi_wallpaper::releases::{Asset, ReleaseSource};
use rachi_wallpaper::sample::SourceHasher;

pub struct NoNetwork;

fn unavailable() -> AgentError {
    AgentError::new(
        NET_UNAVAILABLE,
        "network checks come with rachi-wallpaper-net",
    )
    .detail("reason", "rachi-wallpaper-net is not built yet")
}

impl ReleaseSource for NoNetwork {
    fn assets(&self, _tag: &str) -> Result<Option<Vec<Asset>>, AgentError> {
        Err(unavailable())
    }
}

impl SourceHasher for NoNetwork {
    fn sha256_of_source(&self, _source: &str) -> Result<String, AgentError> {
        Err(unavailable())
    }
}

/// The error of a run whose sample could not read its sources.
pub fn sample_unavailable() -> AgentError {
    unavailable()
}
