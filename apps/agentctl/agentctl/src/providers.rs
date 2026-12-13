//! The providers agentctl knows, and the `--provider` flag every account command takes.

use agentctl_core::provider::{Caps, Provider};
use agentctl_providers::claude_code::ClaudeCode;
use clap::Args;
use rachi_agent::{AgentError, Report};
use serde_json::{Value, json};

use crate::context::Context;

/// The provider of the accounts a command works on. One is built in; the others join with
/// their adapters, and this list with them.
pub const PROVIDER_IDS: [&str; 1] = ["claude-code"];

#[derive(Args)]
pub struct ProviderFlag {
    /// The provider whose accounts to use
    #[arg(long, default_value = "claude-code", value_parser = PROVIDER_IDS)]
    pub provider: String,
}

/// `agentctl providers`: every adapter and what it can do.
pub fn run(context: &Context) -> Result<Report<Value>, AgentError> {
    let claude = ClaudeCode::from_env(&context.environment, &context.home);
    let providers = vec![describe(&claude)];
    let text: Vec<String> = providers
        .iter()
        .map(|entry| {
            let capabilities: Vec<&str> = entry["caps"]
                .as_object()
                .into_iter()
                .flatten()
                .filter(|(_, enabled)| enabled.as_bool() == Some(true))
                .map(|(name, _)| name.as_str())
                .collect();
            format!(
                "{}  {}",
                entry["id"].as_str().unwrap_or(""),
                capabilities.join(", ")
            )
        })
        .collect();
    Ok(Report::ok(
        json!({ "providers": providers }),
        text.join("\n"),
    ))
}

fn describe(provider: &dyn Provider) -> Value {
    let Caps {
        login,
        usage,
        refresh,
        activate_file,
        activate_env,
    } = provider.caps();
    json!({
        "id": provider.id(),
        "caps": {
            "login": login,
            "usage": usage,
            "refresh": refresh,
            "activate_file": activate_file,
            "activate_env": activate_env,
        },
    })
}
