//! `agentctl run <provider>/<account> -- <command>`: start a command under an account
//! without touching the live login. It needs a provider that activates through the
//! environment; Claude Code activates through its files only, so it is `module.unsupported`.

use agentctl_core::provider::{Provider as _, unsupported};
use agentctl_core::store::AccountId;
use agentctl_providers::claude_code::ClaudeCode;
use rachi_agent::{AgentError, Report};
use serde_json::Value;

use crate::context::Context;
use crate::providers::PROVIDER_IDS;

/// The command after `--` is parsed (and must be there) but never started: no adapter can
/// hand back an environment for it yet.
pub fn run(context: &Context, target: &str) -> Result<Report<Value>, AgentError> {
    let (provider, name) = target.split_once('/').ok_or_else(|| {
        AgentError::invalid_input("the target is <provider>/<account>, e.g. claude-code/work")
            .detail("argument", "target")
            .detail("value", target)
    })?;
    if !PROVIDER_IDS.contains(&provider) {
        return Err(
            AgentError::invalid_input(format!("unknown provider {provider:?}"))
                .detail("argument", "target")
                .detail("expected", PROVIDER_IDS.join(", ")),
        );
    }
    AccountId::new(provider, name)?;
    let claude = ClaudeCode::from_env(&context.environment, &context.home);
    Err(unsupported(claude.id(), "activate_env"))
}
