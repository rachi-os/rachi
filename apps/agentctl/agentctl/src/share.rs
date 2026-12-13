//! `agentctl share --for dev`: hands the dev session its own tokens, never a copy of the
//! main login (spec 10.1, 21.2: refresh tokens rotate, so a copy would break the main sign-in).
//!
//! What is settled is the contract: the target must be `dev`, and the main tokens are never
//! printed or copied. Issuing a dev token needs `claude setup-token` (an interactive sign-in)
//! and the share store of dev mode (21), which has no home yet; until they exist the command
//! is `module.unsupported` (6, cap `dev_token`) after checking its arguments.

use agentctl_core::provider::{Provider as _, unsupported};
use agentctl_providers::claude_code::ClaudeCode;
use clap::Args;
use rachi_agent::{AgentError, Report};
use serde_json::Value;

use crate::context::Context;

/// The places agentctl can hand tokens to; `dev` is the only one in the spec.
const TARGETS: [&str; 1] = ["dev"];

#[derive(Args)]
pub struct Arguments {
    /// Who gets the tokens
    #[arg(long = "for", value_name = "TARGET", value_parser = TARGETS)]
    target: String,
}

pub fn run(context: &Context, _arguments: &Arguments) -> Result<Report<Value>, AgentError> {
    let claude = ClaudeCode::from_env(&context.environment, &context.home);
    Err(unsupported(claude.id(), "dev_token"))
}
