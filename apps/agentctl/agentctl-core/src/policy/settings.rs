//! The settings of the autoswitch loop, read from `policy.toml`.
//!
//! Every key is checked in one place, `Policy::set`; loading a file goes
//! through it too, so a file and `agentctl config set` accept the same values.

use std::fs;
use std::io;
use std::path::Path;

use rachi_agent::AgentError;
use toml::{Table, Value};

use crate::store::AccountId;

const MIN_SWITCH_AT: f64 = 0.5;
const MIN_INTERVAL_SEC: u64 = 10;
const TRUE_WORDS: [&str; 5] = ["1", "true", "yes", "on", "да"];

/// What to do with a running interactive session when its account is switched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InteractiveMode {
    Ask,
    Restart,
    Off,
}

/// What to do when no account has room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnAllExhausted {
    Wait,
    Notify,
}

/// The policy. Keys of `policy.toml` are the snake_case field names.
#[derive(Clone, Debug, PartialEq)]
pub struct Policy {
    pub auto_switch: bool,
    /// Decide and log, but switch nothing.
    pub dry_run: bool,
    /// The used share of the fullest window at which an account is left, `0.5..=1.0`.
    pub switch_at: f64,
    /// Typed into a session after it is moved to another account.
    pub continue_message: String,
    pub interactive_mode: InteractiveMode,
    pub on_all_exhausted: OnAllExhausted,
    pub collect_interval_sec: u64,
    pub watch_interval_sec: u64,
    pub keep_logins_fresh: bool,
    pub renew_interval_sec: u64,
    /// Accounts of other providers autoswitch may move to. Empty by default:
    /// without a rule, autoswitch never leaves the provider.
    pub fallback: Vec<AccountId>,
}

impl Default for Policy {
    fn default() -> Policy {
        Policy {
            auto_switch: false,
            dry_run: false,
            switch_at: 0.95,
            continue_message: "продолжай".to_owned(),
            interactive_mode: InteractiveMode::Ask,
            on_all_exhausted: OnAllExhausted::Wait,
            collect_interval_sec: 300,
            watch_interval_sec: 30,
            keep_logins_fresh: false,
            renew_interval_sec: 6 * 3600,
            fallback: Vec::new(),
        }
    }
}

fn invalid(key: &str, message: &str) -> AgentError {
    AgentError::invalid_input(format!("{key}: {message}")).detail("argument", key)
}

fn choice<T: Copy>(key: &str, text: &str, options: &[(&str, T)]) -> Result<T, AgentError> {
    options
        .iter()
        .find(|(name, _)| *name == text)
        .map(|(_, value)| *value)
        .ok_or_else(|| {
            let names: Vec<&str> = options.iter().map(|(name, _)| *name).collect();
            invalid(key, &format!("one of {}", names.join(", ")))
        })
}

fn interval(key: &str, text: &str) -> Result<u64, AgentError> {
    let seconds: u64 = text
        .trim()
        .parse()
        .map_err(|_| invalid(key, "a whole number of seconds"))?;
    if seconds < MIN_INTERVAL_SEC {
        return Err(invalid(key, "at least 10 seconds"));
    }
    Ok(seconds)
}

/// `provider/name` entries separated by commas.
fn account_list(key: &str, text: &str) -> Result<Vec<AccountId>, AgentError> {
    let mut accounts = Vec::new();
    for entry in text
        .split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
    {
        let (provider, name) = entry
            .split_once('/')
            .ok_or_else(|| invalid(key, "entries look like provider/name"))?;
        accounts.push(AccountId::new(provider, name)?);
    }
    Ok(accounts)
}

impl Policy {
    /// Sets one key from text. Unknown keys and bad values are `input.invalid`
    /// and change nothing. Booleans are lenient, as in ccswitch: `1 true yes
    /// on да` are true, anything else is false. `switch_at` takes a share or
    /// percents (above 1 is divided by 100).
    pub fn set(&mut self, key: &str, text: &str) -> Result<(), AgentError> {
        match key {
            "auto_switch" => self.auto_switch = flag(text),
            "dry_run" => self.dry_run = flag(text),
            "keep_logins_fresh" => self.keep_logins_fresh = flag(text),
            "switch_at" => self.switch_at = switch_at(text)?,
            "collect_interval_sec" => self.collect_interval_sec = interval(key, text)?,
            "watch_interval_sec" => self.watch_interval_sec = interval(key, text)?,
            "renew_interval_sec" => self.renew_interval_sec = interval(key, text)?,
            "interactive_mode" => {
                self.interactive_mode = choice(
                    key,
                    text.trim(),
                    &[
                        ("ask", InteractiveMode::Ask),
                        ("restart", InteractiveMode::Restart),
                        ("off", InteractiveMode::Off),
                    ],
                )?;
            }
            "on_all_exhausted" => {
                self.on_all_exhausted = choice(
                    key,
                    text.trim(),
                    &[
                        ("wait", OnAllExhausted::Wait),
                        ("notify", OnAllExhausted::Notify),
                    ],
                )?;
            }
            "continue_message" => {
                let message = text.trim();
                if message.is_empty() {
                    return Err(invalid(key, "must not be empty"));
                }
                self.continue_message = message.to_owned();
            }
            "fallback" => self.fallback = account_list(key, text)?,
            _ => {
                return Err(
                    AgentError::invalid_input(format!("unknown setting {key:?}"))
                        .detail("argument", key),
                );
            }
        }
        Ok(())
    }

    /// Reads `policy.toml`. A missing file is the defaults; a file that is not
    /// TOML, has a key nobody knows or a bad value is `input.invalid`, so a
    /// typo is never silently ignored.
    pub fn load(path: &Path) -> Result<Policy, AgentError> {
        match fs::read_to_string(path) {
            Ok(text) => Policy::from_toml(&text),
            Err(cause) if cause.kind() == io::ErrorKind::NotFound => Ok(Policy::default()),
            Err(cause) => Err(AgentError::internal(format!(
                "read {}: {cause}",
                path.display()
            ))),
        }
    }

    /// The same from text.
    pub fn from_toml(text: &str) -> Result<Policy, AgentError> {
        let table: Table = text
            .parse()
            .map_err(|cause| AgentError::invalid_input(format!("policy.toml: {cause}")))?;
        let mut policy = Policy::default();
        for (key, value) in &table {
            policy.set(key, &setting_text(key, value)?)?;
        }
        Ok(policy)
    }
}

fn flag(text: &str) -> bool {
    TRUE_WORDS.contains(&text.trim().to_lowercase().as_str())
}

fn switch_at(text: &str) -> Result<f64, AgentError> {
    let key = "switch_at";
    let mut share: f64 = text
        .trim()
        .parse()
        .map_err(|_| invalid(key, "a number, 50..100 %"))?;
    if share > 1.0 {
        share /= 100.0;
    }
    if !(MIN_SWITCH_AT..=1.0).contains(&share) {
        return Err(invalid(key, "50..100 %"));
    }
    Ok(share)
}

/// A TOML value as the text `Policy::set` takes.
fn setting_text(key: &str, value: &Value) -> Result<String, AgentError> {
    match value {
        Value::String(text) => Ok(text.clone()),
        Value::Boolean(flag) => Ok(flag.to_string()),
        Value::Integer(number) => Ok(number.to_string()),
        Value::Float(number) => Ok(number.to_string()),
        Value::Array(items) => items
            .iter()
            .map(|item| item.as_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>()
            .map(|entries| entries.join(","))
            .ok_or_else(|| invalid(key, "a list of strings")),
        Value::Datetime(_) | Value::Table(_) => {
            Err(invalid(key, "a string, number, boolean or list"))
        }
    }
}
