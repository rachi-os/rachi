//! Why a conversation stopped (a limit, an expired sign-in) and what it is
//! doing now.

use serde_json::Value;

/// Claude Code's synthetic error entry that stopped a conversation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stop {
    pub uuid: String,
    pub text: String,
    /// The entry's timestamp as written, ISO 8601.
    pub at: String,
}

/// What a conversation does now, in the order the UI lists them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Activity {
    Working,
    /// Stopped at a usage limit.
    Limit,
    /// Stopped because the sign-in expired.
    Login,
    /// Needs the person.
    Waiting,
    #[default]
    Idle,
}

const LIMIT_PHRASES: [&str; 12] = [
    "usage limit",
    "hit your limit",
    "hit your session limit",
    "hit your weekly limit",
    "limit reached",
    "limit will reset",
    "rate limit",
    "rate_limit",
    "rate-limit",
    "ratelimit",
    "out of usage",
    "out of extra usage",
];
const LOGIN_PHRASES: [&str; 5] = [
    "login expired",
    "please run /login",
    "oauth token has expired",
    "invalid grant",
    "invalid_grant",
];

fn mentions(text: &str, phrases: &[&str]) -> bool {
    let lower = text.to_lowercase();
    phrases.iter().any(|phrase| lower.contains(phrase))
}

/// Whether a text speaks of a usage or rate limit.
pub(super) fn is_limit_text(text: &str) -> bool {
    mentions(text, &LIMIT_PHRASES)
}

/// What the person sees: working, limit, login, waiting or idle.
pub fn activity(
    status: &str,
    tempo: &str,
    job_detail: &str,
    stop: Option<&Stop>,
    login: Option<&Stop>,
) -> Activity {
    if login.is_some() && status != "busy" && tempo != "active" {
        return Activity::Login;
    }
    if stop.is_some() || (tempo == "blocked" && is_limit_text(job_detail)) {
        return Activity::Limit;
    }
    if status == "busy" || tempo == "active" {
        return Activity::Working;
    }
    if status == "waiting" || tempo == "blocked" {
        return Activity::Waiting;
    }
    Activity::Idle
}

/// The text of Claude Code's synthetic API error entry, or `None` for anything else.
fn error_text(entry: &Value) -> Option<String> {
    if entry["type"] != "assistant" {
        return None;
    }
    let message = &entry["message"];
    let is_error = entry["isApiErrorMessage"] == true
        || !entry["error"].is_null()
        || message["model"] == "<synthetic>";
    if !is_error {
        return None;
    }
    Some(match &message["content"] {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter(|part| part.is_object())
            .map(|part| part["text"].as_str().unwrap_or_default())
            .collect::<Vec<_>>()
            .join(" "),
        _ => String::new(),
    })
}

fn stop_of(entry: &Value, text: &str) -> Stop {
    Stop {
        uuid: entry["uuid"].as_str().unwrap_or_default().to_string(),
        text: text.trim().to_string(),
        at: entry["timestamp"].as_str().unwrap_or_default().to_string(),
    }
}

/// The stop when the entry is Claude Code's synthetic limit error.
pub fn limit_stop(entry: Option<&Value>) -> Option<Stop> {
    let entry = entry?;
    let text = error_text(entry)?;
    (entry["error"] == "rate_limit" || is_limit_text(&text)).then(|| stop_of(entry, &text))
}

/// The stop when the conversation stopped because the sign-in expired.
pub fn login_stop(entry: Option<&Value>) -> Option<Stop> {
    let entry = entry?;
    let text = error_text(entry)?;
    (entry["error"] == "authentication_failed" || mentions(&text, &LOGIN_PHRASES))
        .then(|| stop_of(entry, &text))
}
