//! Claude Code's own login files. Only `claudeAiOauth` and `oauthAccount` are
//! ever touched; every other key (mcpOAuth, projects, theme) is kept.

use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use agentctl_core::fsutil::write_atomic_with_mode;
use agentctl_core::provider::{Login, unreadable_file};
use rachi_agent::AgentError;
use serde_json::{Map, Value};

use super::paths::ClaudePaths;

pub const OAUTH_KEY: &str = "claudeAiOauth";
pub const ACCOUNT_KEY: &str = "oauthAccount";

const PRIVATE_MODE: u32 = 0o600;

/// The login Claude Code uses now, or `None` when nobody is signed in (no
/// refresh token). A file that is not a JSON object is an error.
pub fn read_live(paths: &ClaudePaths) -> Result<Option<Login>, AgentError> {
    let credentials = load_object(&paths.credentials)?;
    let Some(oauth) = credentials
        .get(OAUTH_KEY)
        .filter(|oauth| has_refresh_token(oauth))
    else {
        return Ok(None);
    };
    let config = load_object(&paths.claude_json)?;
    let account = config
        .get(ACCOUNT_KEY)
        .filter(|account| account.is_object())
        .cloned()
        .unwrap_or_else(|| Value::Object(Map::new()));
    let mut login = Map::new();
    login.insert(OAUTH_KEY.to_string(), oauth.clone());
    login.insert(ACCOUNT_KEY.to_string(), account);
    Ok(Some(Login::new(Value::Object(login))))
}

/// Swaps the signed-in account. Both files are parsed before either is
/// written, so a damaged `.claude.json` leaves the credentials alone too.
pub fn write_live(paths: &ClaudePaths, login: &Login) -> Result<(), AgentError> {
    let oauth = login
        .value()
        .get(OAUTH_KEY)
        .filter(|oauth| oauth.is_object())
        .ok_or_else(|| AgentError::invalid_input("the login has no claudeAiOauth object"))?;
    let account = login
        .value()
        .get(ACCOUNT_KEY)
        .filter(|account| account.as_object().is_some_and(|fields| !fields.is_empty()));

    let mut credentials = load_object(&paths.credentials)?;
    let mut config = load_object(&paths.claude_json)?;
    credentials.insert(OAUTH_KEY.to_string(), oauth.clone());
    match account {
        Some(account) => {
            config.insert(ACCOUNT_KEY.to_string(), account.clone());
        }
        None => {
            config.remove(ACCOUNT_KEY);
        }
    }
    let config_mode = fs::metadata(&paths.claude_json)
        .map(|metadata| metadata.permissions().mode() & 0o777)
        .unwrap_or(PRIVATE_MODE);

    store(&paths.credentials, &credentials, PRIVATE_MODE)?;
    store(&paths.claude_json, &config, config_mode)
}

fn has_refresh_token(oauth: &Value) -> bool {
    oauth
        .get("refreshToken")
        .and_then(Value::as_str)
        .is_some_and(|token| !token.is_empty())
}

/// A missing file is an empty object. A file that is not valid JSON, or not
/// an object, is never rewritten: that would drop the user's data.
fn load_object(path: &Path) -> Result<Map<String, Value>, AgentError> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(error) => return Err(AgentError::internal(format!("{}: {error}", path.display()))),
    };
    match serde_json::from_slice::<Value>(&bytes) {
        Ok(Value::Object(fields)) => Ok(fields),
        Ok(_) => Err(unreadable_file(path, "is not a JSON object")),
        Err(_) => Err(unreadable_file(path, "is not valid JSON")),
    }
}

fn store(path: &Path, fields: &Map<String, Value>, mode: u32) -> Result<(), AgentError> {
    let mut text = serde_json::to_string_pretty(fields).map_err(AgentError::internal)?;
    text.push('\n');
    write_atomic_with_mode(path, text.as_bytes(), mode)
        .map_err(|error| AgentError::internal(format!("{}: {error}", path.display())))
}
