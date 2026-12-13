//! Refreshing a stored, inactive login by Claude Code itself, in a throwaway config dir.
//!
//! `claude auth status` refreshes an access token that expires within a few minutes and
//! writes the new pair back to `$CLAUDE_CONFIG_DIR/.credentials.json`; when the refresh
//! token is rejected it empties both tokens. The copy is marked expired so the refresh
//! always happens. The live `~/.claude` is never read or written here. Running the
//! command is a seam (`Renewer`): the binary starts `claude`, tests play it.

use std::fs;
use std::os::unix::fs::DirBuilderExt;
use std::path::Path;

use agentctl_core::fsutil::write_atomic_with_mode;
use agentctl_core::provider::Login;
use serde_json::{Map, Value, json};

use super::{ACCOUNT_KEY, OAUTH_KEY};

const FOLDER: &str = "renew";
const PRIVATE_MODE: u32 = 0o600;

/// Runs `claude auth status` with `CLAUDE_CONFIG_DIR` set to the folder; returns the error
/// text, empty when the command ran.
pub trait Renewer: Send {
    fn run(&self, config_dir: &Path) -> String;
}

impl<F> Renewer for F
where
    F: Fn(&Path) -> String + Send,
{
    fn run(&self, config_dir: &Path) -> String {
        self(config_dir)
    }
}

/// How a renewal ended.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// New tokens; the login to store.
    Renewed(Login),
    /// The refresh token is gone or was rejected: the person has to sign in again.
    Expired(String),
    /// Nothing is known about the login: try again later.
    Failed(String),
}

/// Renews `login` in `<runtime_dir>/renew`; the folder is removed afterwards.
pub fn renew(runtime_dir: &Path, login: &Login, renewer: &dyn Renewer) -> Outcome {
    let oauth = login
        .value()
        .get(OAUTH_KEY)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let account = login.value().get(ACCOUNT_KEY).cloned().unwrap_or(json!({}));
    if oauth
        .get("refreshToken")
        .and_then(Value::as_str)
        .is_none_or(str::is_empty)
    {
        return Outcome::Expired("no refresh token".to_string());
    }
    let folder = runtime_dir.join(FOLDER);
    let _ = fs::remove_dir_all(&folder);
    if let Err(error) = fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&folder)
    {
        return Outcome::Failed(error.to_string());
    }
    let ran = run_in_folder(&folder, &oauth, &account, renewer);
    let _ = fs::remove_dir_all(&folder);
    match ran {
        Ok((error, fresh)) => judge(&error, &fresh, login, &oauth),
        Err(error) => Outcome::Failed(error),
    }
}

fn run_in_folder(
    folder: &Path,
    oauth: &Map<String, Value>,
    account: &Value,
    renewer: &dyn Renewer,
) -> Result<(String, Map<String, Value>), String> {
    let credentials = folder.join(".credentials.json");
    let mut expired = oauth.clone();
    expired.insert("expiresAt".to_string(), json!(1));
    write_json(&credentials, &json!({ OAUTH_KEY: expired }))?;
    write_json(
        &folder.join(".claude.json"),
        &json!({ ACCOUNT_KEY: account }),
    )?;
    let error = renewer.run(folder);
    let fresh = fs::read_to_string(&credentials)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|value| value.get(OAUTH_KEY).and_then(Value::as_object).cloned())
        .unwrap_or_default();
    Ok((error, fresh))
}

fn judge(
    error: &str,
    fresh: &Map<String, Value>,
    login: &Login,
    oauth: &Map<String, Value>,
) -> Outcome {
    if !error.is_empty() {
        return Outcome::Failed(error.to_string());
    }
    let filled = |key: &str| {
        fresh
            .get(key)
            .and_then(Value::as_str)
            .is_some_and(|token| !token.is_empty())
    };
    if !filled("refreshToken") || !filled("accessToken") {
        return Outcome::Expired("the refresh token was rejected".to_string());
    }
    let expires = fresh.get("expiresAt").and_then(Value::as_i64).unwrap_or(0);
    if expires <= 1 || fresh.get("accessToken") == oauth.get("accessToken") {
        return Outcome::Failed("Claude Code did not refresh the token".to_string());
    }
    let mut merged = oauth.clone();
    merged.extend(
        fresh
            .iter()
            .map(|(key, value)| (key.clone(), value.clone())),
    );
    let mut renewed = login.value().clone();
    renewed[OAUTH_KEY] = Value::Object(merged);
    Outcome::Renewed(Login::new(renewed))
}

fn write_json(path: &Path, value: &Value) -> Result<(), String> {
    let mut text = serde_json::to_string_pretty(value).map_err(|error| error.to_string())?;
    text.push('\n');
    write_atomic_with_mode(path, text.as_bytes(), PRIVATE_MODE).map_err(|error| error.to_string())
}
