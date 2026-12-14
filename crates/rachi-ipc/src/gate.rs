//! The hook of a daemon that wants to know who asks: called with the pid of the peer, taken from
//! the credentials of its socket, for every request and every subscription, before the service sees
//! them. It lives here as a trait so that this crate depends on nobody: the daemon wires its own
//! policy in (`rachi-plugin` has one for plugin services).

use rachi_agent::AgentError;

/// Decides whether a peer may ask. A refusal is the error the client gets; it should be
/// `auth.required` (code 3) with the right it lacked in its details.
pub trait Gate: Send + Sync + 'static {
    /// May process `pid` send a request to `topic`?
    fn admit_request(&self, pid: u32, topic: &str) -> Result<(), AgentError>;

    /// May process `pid` subscribe to `topics` (the topics of the service the subscription means)?
    fn admit_subscription(&self, pid: u32, topics: &[&str]) -> Result<(), AgentError>;
}
