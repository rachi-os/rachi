//! Ported from ccswitch's `test_service.py` (every test except `test_socket_roundtrip`,
//! which belongs to the daemon): a fake API of closures, a recorder for notifications and
//! plans, temp dirs, and a plain test key. Nothing of the real Claude Code or keyring.

mod accounts;
mod autoswitch;
mod plans;
mod renewals;
mod subscription;
mod support;

use support::*;
