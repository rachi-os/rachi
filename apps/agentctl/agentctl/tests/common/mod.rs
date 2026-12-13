//! A sandbox for the binary: its own home and agentctl folders, a plain test key, fake
//! Claude Code files with fake tokens, and a fake Anthropic on a local port.

pub mod server;

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use agentctl_core::crypto::Key;
use agentctl_core::keys::{KeySource, PlainFileKey};
use agentctl_core::store::Store;
use serde_json::{Value, json};
use tempfile::TempDir;

use server::FakeAnthropic;

pub struct World {
    _directory: TempDir,
    pub home: PathBuf,
    pub data: PathBuf,
    pub server: FakeAnthropic,
}

impl World {
    pub fn new() -> Self {
        let directory = TempDir::new().expect("a temporary folder");
        let home = directory.path().join("home");
        fs::create_dir_all(&home).unwrap();
        Self {
            data: directory.path().join("agentctl/data"),
            home,
            _directory: directory,
            server: FakeAnthropic::start(),
        }
    }

    fn environment(&self) -> HashMap<String, String> {
        let base = self.data.parent().unwrap();
        HashMap::from([
            ("HOME".to_string(), self.home.display().to_string()),
            ("AGENTCTL_HOME".to_string(), base.display().to_string()),
            ("AGENTCTL_INSECURE_PLAIN_KEY".to_string(), "1".to_string()),
            (
                "AGENTCTL_ANTHROPIC_URL".to_string(),
                self.server.url.clone(),
            ),
            ("PATH".to_string(), "/nonexistent".to_string()),
        ])
    }

    /// The binary with `--json` and `arguments` (the flag first: after `--` it would be the command's), nothing of the real machine in its environment.
    pub fn agentctl(&self, arguments: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_agentctl"))
            .arg("--json")
            .args(arguments)
            .env_clear()
            .envs(self.environment())
            .output()
            .expect("agentctl starts")
    }

    pub fn agentctl_without_home(&self, arguments: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_agentctl"))
            .arg("--json")
            .args(arguments)
            .env_clear()
            .output()
            .expect("agentctl starts")
    }

    /// A store with a plain key, as `migrate` or a first `add` leaves it.
    pub fn initialize_store(&self) {
        let key = Key::generate();
        let source = PlainFileKey::from_env(&self.environment(), &self.data).expect("plain key on");
        fs::create_dir_all(&self.data).unwrap();
        source.store(&key).unwrap();
        Store::new(&self.data).initialize(&key).unwrap();
    }

    /// Puts another random key in the key source: the store's own no longer opens it.
    pub fn replace_key(&self) {
        let source = PlainFileKey::from_env(&self.environment(), &self.data).expect("plain key on");
        source.store(&Key::generate()).unwrap();
    }

    /// The bytes of the plain key file.
    pub fn key_file(&self) -> Vec<u8> {
        fs::read(self.data.join("master.key")).unwrap()
    }

    /// Claude Code's files, signed in as `name` (fake tokens, valid far into the future).
    pub fn sign_in(&self, name: &str) {
        let credentials = self.home.join(".claude/.credentials.json");
        fs::create_dir_all(credentials.parent().unwrap()).unwrap();
        write(
            &credentials,
            &json!({"mcpOAuth": {"server": {"token": "mcp-fake"}}, "claudeAiOauth": {
                "accessToken": format!("sk-ant-oat-{name}"),
                "refreshToken": format!("sk-ant-ort-{name}"),
                "expiresAt": 9_999_999_999_999_i64,
                "scopes": ["user:inference"],
                "subscriptionType": "max",
                "rateLimitTier": "default_claude_max_5x",
            }}),
        );
        write(
            &self.home.join(".claude.json"),
            &json!({"theme": "dark", "oauthAccount": {
                "accountUuid": format!("uuid-{name}"),
                "emailAddress": format!("{name}@example.com"),
                "organizationName": format!("{name} org"),
                "displayName": name,
                "organizationType": "claude_max",
                "billingType": "stripe",
                "subscriptionCreatedAt": "2026-02-03T08:00:00Z",
            }}),
        );
    }

    /// The access token Claude Code would use now.
    pub fn live_token(&self) -> String {
        let credentials = fs::read_to_string(self.home.join(".claude/.credentials.json")).unwrap();
        let credentials: Value = serde_json::from_str(&credentials).unwrap();
        credentials["claudeAiOauth"]["accessToken"]
            .as_str()
            .unwrap()
            .to_string()
    }
}

fn write(path: &Path, value: &Value) {
    fs::write(path, value.to_string()).unwrap();
}
