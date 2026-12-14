//! Which `ipc` right a request to `rachi-wmd` needs from a plugin service (05.4, ADR-0041).
//!
//! The topics that act on the session need a right to their own name: `wm.focus`, `wm.window_action`,
//! `wm.apply_layout`. Everything that only looks (the reads, and every subscription) needs
//! [`READ`], so a plugin that shows windows declares `wm.read` and cannot close one. A manifest
//! pattern `wm.*` covers both.

use rachi_plugin::gate::Right;
use rachi_plugin::ipc_gate::Policy;

use crate::topics::{APPLY_LAYOUT, FOCUS, WINDOW_ACTION};

/// The right of everything that does not act.
pub const READ: &str = "wm.read";

const MUTATING: [&str; 3] = [FOCUS, WINDOW_ACTION, APPLY_LAYOUT];

fn request_right(topic: &str) -> Right {
    if MUTATING.contains(&topic) {
        Right::Ipc(topic.to_owned())
    } else {
        Right::Ipc(READ.to_owned())
    }
}

/// What the daemon asks of its plugin peers.
pub fn policy() -> Policy {
    Policy {
        subscription: Right::Ipc(READ.to_owned()),
        request: request_right,
    }
}
