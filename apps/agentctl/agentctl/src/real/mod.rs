//! The real ends of the service's seams.
//!
//! The usage and profile endpoints are asked over HTTP (`http`), by the command line and the
//! daemon alike. What only a long-running daemon needs is real in `plan_runner`
//! (processes), `notify_send` (desktop notifications) and `claude_renewer` (`claude auth
//! status`); a one-shot command gets the quietest thing that does no harm (`quiet`).
//! The compositor's windows are not here yet: `wm.focus` comes with the window manager, so
//! the daemon knows no window (`NoWindows`) and a conversation is always opened in a new
//! terminal.

mod claude_renewer;
mod http;
mod notify_send;
mod plan_runner;
mod quiet;
mod search_path;
#[cfg(test)]
mod tests;

pub use claude_renewer::ClaudeRenewer;
pub use http::HttpFetch;
pub use notify_send::{NotifySend, Pressed};
pub use plan_runner::ProcessRunner;
pub use quiet::{NoRenewals, NoWindows, RefusePlans, StderrNotifier};
