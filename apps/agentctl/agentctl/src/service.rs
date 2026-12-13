//! The service of Claude Code accounts with its real seams, and the key that opens it.

use agentctl_core::keys::key_source;
use agentctl_core::time::SystemClock;
use agentctl_providers::claude_code::ClaudeCode;
use agentctl_providers::claude_code::renew::Renewer;
use agentctl_providers::claude_code::service::{Notifier, PlanRunner, Seams, Service};
use agentctl_providers::claude_code::sessions::{Launcher, ProcFs};
use rachi_agent::AgentError;

use crate::context::Context;
use crate::real::{HttpFetch, NoRenewals, NoWindows, RefusePlans, StderrNotifier};

/// The seams that act on the outside world: what the daemon makes real and a one-shot
/// command leaves quiet.
pub struct Outside {
    pub runner: Box<dyn PlanRunner>,
    pub notifier: Box<dyn Notifier>,
    pub renewer: Box<dyn Renewer>,
}

impl Outside {
    /// Plans are refused, notices go to stderr, nothing is renewed.
    pub fn quiet() -> Self {
        Self {
            runner: Box::new(RefusePlans),
            notifier: Box::new(StderrNotifier),
            renewer: Box::new(NoRenewals),
        }
    }
}

/// A locked service: enough to read the status and the policy, and to change the policy.
pub fn service(context: &Context) -> Service {
    service_with(context, Outside::quiet())
}

/// A locked service with the given outside seams (the daemon's real ones).
pub fn service_with(context: &Context, outside: Outside) -> Service {
    let http = HttpFetch::from_env(&context.environment);
    let seams = Seams {
        usage: Box::new(http.clone()),
        profile: Box::new(http),
        runner: outside.runner,
        notifier: outside.notifier,
        renewer: outside.renewer,
        clock: Box::new(SystemClock),
        processes: Box::new(ProcFs),
        windows: Box::new(NoWindows),
        launcher: Launcher::detect(&context.environment),
    };
    Service::new(
        context.paths.clone(),
        ClaudeCode::from_env(&context.environment, &context.home),
        seams,
    )
}

/// A service holding the master key from the key source; it follows whoever is signed in.
pub fn unlocked(context: &Context) -> Result<Service, AgentError> {
    let mut service = service(context);
    service.unlock_from(key_source(&context.environment, &context.paths).as_ref())?;
    Ok(service)
}
