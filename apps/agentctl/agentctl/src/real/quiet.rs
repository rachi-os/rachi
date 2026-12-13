//! Seams a one-shot command has no use for: they refuse or do nothing, and never harm.

use std::path::Path;

use agentctl_core::provider::unsupported;
use agentctl_providers::claude_code::renew::Renewer;
use agentctl_providers::claude_code::service::{Ask, Notifier, PlanRunner, Urgency};
use agentctl_providers::claude_code::sessions::{Step, Window, Windows};
use rachi_agent::AgentError;

/// Tells the person on stderr; a command's stdout stays its own document.
pub struct StderrNotifier;

impl Notifier for StderrNotifier {
    fn send(&self, title: &str, body: &str, _urgency: Urgency) {
        eprintln!("{title}: {body}");
    }

    fn ask(&self, ask: Ask) {
        eprintln!("{}: {}", ask.title, ask.body);
    }
}

/// Plans (continuing or opening a conversation) are run by the daemon, which owns the
/// terminals and the compositor; a one-shot command does not use them.
pub struct RefusePlans;

impl PlanRunner for RefusePlans {
    fn run(&self, _steps: &[Step]) -> Result<(), AgentError> {
        Err(unsupported("claude-code", "plans"))
    }
}

/// Renewing inactive logins is a job of the daemon's loop; here it does nothing and says so.
pub struct NoRenewals;

impl Renewer for NoRenewals {
    fn run(&self, _config_dir: &Path) -> String {
        "renewing logins is done by the daemon".to_string()
    }
}

/// No compositor is asked: no window is known.
pub struct NoWindows;

impl Windows for NoWindows {
    fn windows(&self) -> Vec<Window> {
        Vec::new()
    }
}
