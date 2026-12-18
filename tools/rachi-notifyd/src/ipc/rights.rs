//! Which `ipc` right a request to `rachi-notifyd` needs from a plugin service (05.4, ADR-0041).
//!
//! The topics that act (`notify.dismiss`, `notify.invoke_action`, `notify.set_dnd`, `notify.clear`,
//! `notify.seen`, `notify.forget`)
//! need a right to their own name; the read and every subscription need [`READ`]. A manifest
//! pattern `notify.*` covers both.

use rachi_plugin::gate::Right;
use rachi_plugin::ipc_gate::Policy;

use super::topics::{CLEAR, DISMISS, FORGET, INVOKE_ACTION, SEEN, SET_DND};

/// The right of everything that does not act.
pub const READ: &str = "notify.read";

const MUTATING: [&str; 6] = [DISMISS, INVOKE_ACTION, SET_DND, CLEAR, SEEN, FORGET];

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_need_their_own_right_and_reads_need_the_read_right() {
        let policy = policy();
        for topic in MUTATING {
            assert_eq!((policy.request)(topic), Right::Ipc(topic.to_owned()));
        }
        for topic in [
            super::super::topics::STATE,
            super::super::topics::EVENT,
            super::super::topics::VIEW,
        ] {
            assert_eq!((policy.request)(topic), Right::Ipc(READ.to_owned()));
        }
        assert_eq!(policy.subscription, Right::Ipc(READ.to_owned()));
    }
}
