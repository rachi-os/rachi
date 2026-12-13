//! Every error id agentctl can print, gathered in one catalogue; `agentctl schema errors`
//! prints it. An id is declared where it is raised: this is the one place that lists them.

use agentctl_core::{crypto, daemon, keys, migrate, paths, provider, store};
use agentctl_providers::claude_code::service;
use rachi_agent::{AgentError, ErrorCatalog, errors_schema};
use serde_json::Value;

pub fn catalog() -> ErrorCatalog {
    ErrorCatalog::core()
        .with(crypto::errors::ALL)
        .with(store::errors::ALL)
        .with(paths::errors::ALL)
        .with(keys::errors::ALL)
        .with(migrate::ERRORS)
        .with(provider::errors::ALL)
        .with(service::ERRORS)
        .with(daemon::errors::ALL)
}

pub fn schema() -> Result<Value, AgentError> {
    Ok(errors_schema(&catalog()))
}
