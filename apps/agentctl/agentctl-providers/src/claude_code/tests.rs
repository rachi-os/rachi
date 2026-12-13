//! Ported from ccswitch's `test_claude_files.py`; fake tokens, temp dirs only.

use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use agentctl_core::provider::{Activation, Login, Provider};
use serde_json::{Value, json};
use tempfile::TempDir;

use super::{ClaudeCode, ClaudePaths};

fn login(name: &str) -> Login {
    Login::new(json!({
        "claudeAiOauth": {
            "accessToken": format!("sk-ant-oat-{name}-1"),
            "refreshToken": format!("sk-ant-ort-{name}-1"),
            "expiresAt": 9_999_999_999_999_u64,
            "scopes": ["user:inference"],
            "subscriptionType": "pro",
            "rateLimitTier": "default_claude_ai",
        },
        "oauthAccount": {
            "accountUuid": format!("uuid-{name}"),
            "emailAddress": format!("{name}@example.com"),
            "organizationName": format!("{name} org"),
            "displayName": name,
            "organizationType": "claude_pro",
        },
    }))
}

struct Fixture {
    _home: TempDir,
    provider: ClaudeCode,
    paths: ClaudePaths,
}

/// Claude Code's files as the real tool leaves them: other keys present.
fn fixture() -> Fixture {
    let home = TempDir::new().unwrap();
    let paths = ClaudePaths::from_env(&HashMap::new(), home.path());
    fs::create_dir_all(paths.credentials.parent().unwrap()).unwrap();
    write(
        &paths.credentials,
        &json!({"mcpOAuth": {"srv": {"token": "mcp-secret"}}}),
    );
    write(
        &paths.claude_json,
        &json!({"projects": {"/x": {"a": 1}}, "theme": "dark"}),
    );
    Fixture {
        provider: ClaudeCode::new(paths.clone()),
        paths,
        _home: home,
    }
}

fn write(path: &Path, value: &Value) {
    fs::write(path, value.to_string()).unwrap();
}

fn read(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn sign_in(fixture: &Fixture, name: &str) {
    let account = login(name);
    let mut credentials = read(&fixture.paths.credentials);
    credentials["claudeAiOauth"] = account.value()["claudeAiOauth"].clone();
    write(&fixture.paths.credentials, &credentials);
    let mut config = read(&fixture.paths.claude_json);
    config["oauthAccount"] = account.value()["oauthAccount"].clone();
    write(&fixture.paths.claude_json, &config);
}

#[test]
fn write_live_keeps_other_keys() {
    let fixture = fixture();
    sign_in(&fixture, "a");
    fixture
        .provider
        .activate(&login("b"), Activation::File)
        .unwrap();
    let credentials = read(&fixture.paths.credentials);
    let config = read(&fixture.paths.claude_json);
    assert_eq!(
        credentials["claudeAiOauth"]["accessToken"],
        "sk-ant-oat-b-1"
    );
    assert_eq!(
        credentials["mcpOAuth"],
        json!({"srv": {"token": "mcp-secret"}})
    );
    assert_eq!(config["oauthAccount"]["accountUuid"], "uuid-b");
    assert_eq!(config["projects"], json!({"/x": {"a": 1}}));
    assert_eq!(config["theme"], "dark");
    let mode = fs::metadata(&fixture.paths.credentials)
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn claude_json_keeps_its_mode() {
    let fixture = fixture();
    fs::set_permissions(
        &fixture.paths.claude_json,
        fs::Permissions::from_mode(0o640),
    )
    .unwrap();
    fixture
        .provider
        .activate(&login("b"), Activation::File)
        .unwrap();
    let mode = fs::metadata(&fixture.paths.claude_json)
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o640);
}

#[test]
fn corrupt_claude_json_is_not_rewritten() {
    let fixture = fixture();
    fs::write(&fixture.paths.claude_json, "{broken").unwrap();
    let before = fs::read(&fixture.paths.credentials).unwrap();
    let error = fixture
        .provider
        .activate(&login("b"), Activation::File)
        .unwrap_err();
    assert_eq!(error.id(), "provider.unreadable_file");
    assert_eq!(
        fs::read_to_string(&fixture.paths.claude_json).unwrap(),
        "{broken"
    );
    assert_eq!(fs::read(&fixture.paths.credentials).unwrap(), before);
}

#[test]
fn a_file_that_is_not_an_object_is_refused() {
    let fixture = fixture();
    fs::write(&fixture.paths.claude_json, "[1, 2]").unwrap();
    let error = fixture
        .provider
        .activate(&login("b"), Activation::File)
        .unwrap_err();
    assert_eq!(error.id(), "provider.unreadable_file");
    assert_eq!(
        fs::read_to_string(&fixture.paths.claude_json).unwrap(),
        "[1, 2]"
    );
}

#[test]
fn read_live_is_none_when_signed_out() {
    let fixture = fixture();
    assert!(fixture.provider.read_live().unwrap().is_none());
}

#[test]
fn read_live_is_none_without_a_refresh_token() {
    let fixture = fixture();
    write(
        &fixture.paths.credentials,
        &json!({"claudeAiOauth": {"accessToken": "x"}}),
    );
    assert!(fixture.provider.read_live().unwrap().is_none());
}

#[test]
fn read_live_returns_what_was_signed_in() {
    let fixture = fixture();
    sign_in(&fixture, "a");
    let live = fixture.provider.read_live().unwrap().unwrap();
    assert_eq!(live, login("a"));
}

#[test]
fn identity_and_plan() {
    let fixture = fixture();
    let mut account = login("a").into_value();
    account["claudeAiOauth"]["rateLimitTier"] = json!("default_claude_max_20x");
    let identity = fixture.provider.identity(&Login::new(account));
    assert_eq!(identity.uuid, "uuid-a");
    assert_eq!(identity.email, "a@example.com");
    assert_eq!(identity.display_name, "a");
    assert_eq!(identity.org, "a org");
    assert_eq!(identity.plan, "Max 20x");
    assert_eq!(identity.expires_at, 9_999_999_999_999);
    assert_eq!(identity.refresh_expires_at, 0);
}

#[test]
fn plan_falls_back_to_org_type_then_subscription() {
    use super::plan_label;
    assert_eq!(plan_label("", "claude_team", "pro"), "Team");
    assert_eq!(plan_label("", "", "pro"), "Pro");
    assert_eq!(plan_label("", "", ""), "");
    assert_eq!(plan_label("claude-MAX-5x", "", ""), "Max 5x");
    assert_eq!(plan_label("", "claude_max", ""), "Max");
}

#[test]
fn same_tokens_ignores_other_fields() {
    let first = login("a");
    let mut changed = login("a").into_value();
    changed["claudeAiOauth"]["scopes"] = json!([]);
    assert!(ClaudeCode::same_tokens(&first, &Login::new(changed)));
    assert!(!ClaudeCode::same_tokens(&first, &login("b")));
}

#[test]
fn env_activation_is_unsupported_and_writes_nothing() {
    let fixture = fixture();
    let before = fs::read(&fixture.paths.claude_json).unwrap();
    let error = fixture
        .provider
        .activate(&login("b"), Activation::Env)
        .unwrap_err();
    assert_eq!(error.id(), "module.unsupported");
    assert_eq!(fs::read(&fixture.paths.claude_json).unwrap(), before);
    assert!(!fixture.provider.caps().activate_env);
    assert!(fixture.provider.caps().activate_file);
}

#[test]
fn config_dir_override_puts_claude_json_inside_it() {
    let env = HashMap::from([("CLAUDE_CONFIG_DIR".to_string(), "/tmp/cfg".to_string())]);
    let paths = ClaudePaths::from_env(&env, Path::new("/home/u"));
    assert_eq!(paths.credentials, Path::new("/tmp/cfg/.credentials.json"));
    assert_eq!(paths.claude_json, Path::new("/tmp/cfg/.claude.json"));
    let plain = ClaudePaths::from_env(&HashMap::new(), Path::new("/home/u"));
    assert_eq!(
        plain.credentials,
        Path::new("/home/u/.claude/.credentials.json")
    );
    assert_eq!(plain.claude_json, Path::new("/home/u/.claude.json"));
}

#[test]
fn debug_of_a_login_prints_no_token() {
    let printed = format!("{:?}", login("a"));
    assert!(!printed.contains("sk-ant"));
    assert!(!printed.contains("example.com"));
}
