//! `list`, `add`, `remove`, `use`, `status` and `config`: the service's account methods
//! as commands. Each returns the service's own `Status` as its JSON.

use agentctl_providers::claude_code::service::Status;
use rachi_agent::{AgentError, Report};
use serde_json::{Value, json};

use crate::context::Context;
use crate::render::{account_line, status_text};
use crate::service::{service, unlocked};

/// Why a one-shot command switches: the account was named by the person.
const REASON: &str = "by hand";

fn report(status: &Status) -> Result<Report<Value>, AgentError> {
    let data = serde_json::to_value(status).map_err(AgentError::internal)?;
    Ok(Report::ok(data, status_text(status)))
}

fn done(status: &Status, message: String) -> Result<Report<Value>, AgentError> {
    let data = serde_json::to_value(status).map_err(AgentError::internal)?;
    Ok(Report::ok(data, message))
}

/// The saved accounts; reads the store's notes only, no key and no network.
pub fn list(context: &Context) -> Result<Report<Value>, AgentError> {
    let status = service(context).status()?;
    let accounts: Vec<Value> = status
        .accounts
        .iter()
        .map(|account| {
            json!({
                "name": account.name,
                "active": account.active,
                "email": account.email,
                "plan": account.plan,
                "disabled": account.disabled,
            })
        })
        .collect();
    let lines: Vec<String> = status.accounts.iter().map(account_line).collect();
    let text = if lines.is_empty() {
        "no accounts".to_string()
    } else {
        lines.join("\n")
    };
    Ok(Report::ok(
        json!({ "active": status.active, "accounts": accounts }),
        text,
    ))
}

/// Saves the login Claude Code uses now as `name`, then reads its limits once.
pub fn add(context: &Context, name: &str, replace: bool) -> Result<Report<Value>, AgentError> {
    let status = unlocked(context)?.add(name, replace)?;
    done(&status, format!("saved {name}\n{}", status_text(&status)))
}

pub fn remove(context: &Context, name: &str) -> Result<Report<Value>, AgentError> {
    let status = unlocked(context)?.remove(name)?;
    done(&status, format!("removed {name}"))
}

pub fn use_account(context: &Context, name: &str) -> Result<Report<Value>, AgentError> {
    let status = unlocked(context)?.use_account(name, REASON)?;
    done(&status, format!("now using {name}"))
}

/// Accounts with fresh limits: asks the endpoints (at most once a minute per account).
pub fn status(context: &Context) -> Result<Report<Value>, AgentError> {
    let mut service = unlocked(context)?;
    let status = service.collect(None, false)?;
    report(&status)
}

/// No key: show the whole policy. A key: show it. A key and a value: change it.
pub fn config(
    context: &Context,
    key: Option<&str>,
    value: Option<&str>,
) -> Result<Report<Value>, AgentError> {
    let mut service = service(context);
    let status = match (key, value) {
        (Some(key), Some(value)) => service.set_config(&[(key, value)])?,
        _ => service.status()?,
    };
    let Some(key) = key else {
        return Ok(Report::ok(
            json!({ "config": status.config }),
            text_of_config(&status.config),
        ));
    };
    let value = status.config.get(key).cloned().ok_or_else(|| {
        AgentError::invalid_input(format!("no setting named {key:?}")).detail("argument", key)
    })?;
    Ok(Report::ok(
        json!({ "key": key, "value": value, "config": status.config }),
        format!("{key} = {}", text_of(&value)),
    ))
}

fn text_of_config(config: &Value) -> String {
    config
        .as_object()
        .into_iter()
        .flatten()
        .map(|(key, value)| format!("{key} = {}", text_of(value)))
        .collect::<Vec<_>>()
        .join("\n")
}

fn text_of(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_string)
}
