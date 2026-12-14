//! Which `ipc` right a request to `rachi-launcherd` needs from a plugin service (05.4, ADR-0041).
//!
//! `launcher.query` asks for a search and for the rows of every search, since the events go to all
//! subscribers: the right to subscribe is the right to query. `launcher.run` writes the frecency and
//! has its own name. A manifest pattern `launcher.*` covers both.

use rachi_plugin::gate::Right;
use rachi_plugin::ipc_gate::Policy;

use super::topics::{QUERY, RUN};

fn request_right(topic: &str) -> Right {
    Right::Ipc(if topic == RUN { RUN } else { QUERY }.to_owned())
}

/// What the daemon asks of its plugin peers.
pub fn policy() -> Policy {
    Policy {
        subscription: Right::Ipc(QUERY.to_owned()),
        request: request_right,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::topics::EVENT;

    #[test]
    fn run_needs_its_own_right_and_the_rest_the_query_right() {
        let policy = policy();
        assert_eq!((policy.request)(RUN), Right::Ipc(RUN.to_owned()));
        for topic in [QUERY, EVENT] {
            assert_eq!((policy.request)(topic), Right::Ipc(QUERY.to_owned()));
        }
        assert_eq!(policy.subscription, Right::Ipc(QUERY.to_owned()));
    }
}
