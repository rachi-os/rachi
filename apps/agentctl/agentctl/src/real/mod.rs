//! The real ends of the service's seams, as far as a one-shot command needs them.
//!
//! The usage and profile endpoints are asked over HTTP (`http`). Everything that only a
//! long-running daemon needs (running a plan, renewing an inactive login, knowing the
//! compositor's windows) is the quietest thing that does no harm (`quiet`); the daemon
//! (task T13) brings the real ones. Notifications go to stderr.

mod http;
mod quiet;

pub use http::HttpFetch;
pub use quiet::{NoRenewals, NoWindows, RefusePlans, StderrNotifier};
