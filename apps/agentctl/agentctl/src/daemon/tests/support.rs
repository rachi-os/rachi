//! A sandbox for the daemon: its own home and agentctl folders, a plain test key, fake Claude
//! Code files with fake tokens, a `PATH` of its own, and no network.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use agentctl_core::crypto::Key;
use agentctl_core::keys::{KeySource, PlainFileKey};
use agentctl_core::store::Store;
use rachi_ipc::client::{Client, ClientError};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::context::Context;
use crate::daemon::{Pace, Running, start};

/// The timer never fires during a test unless it asks for a short poll.
pub const NEVER: Duration = Duration::from_secs(3600);

pub struct Sandbox {
    _directory: TempDir,
    pub environment: HashMap<String, String>,
}

impl Sandbox {
    pub fn new() -> Self {
        let directory = TempDir::new().expect("a temporary folder");
        let root = directory.path().to_path_buf();
        let home = root.join("home");
        let bin = root.join("bin");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&bin).unwrap();
        let environment = HashMap::from([
            ("HOME".to_string(), home.display().to_string()),
            (
                "AGENTCTL_HOME".to_string(),
                root.join("agentctl").display().to_string(),
            ),
            ("AGENTCTL_INSECURE_PLAIN_KEY".to_string(), "1".to_string()),
            (
                "AGENTCTL_ANTHROPIC_URL".to_string(),
                "http://127.0.0.1:9".to_string(),
            ),
            ("PATH".to_string(), bin.display().to_string()),
        ]);
        Self {
            _directory: directory,
            environment,
        }
    }

    pub fn context(&self) -> Context {
        Context::new(self.environment.clone()).expect("a context")
    }

    pub fn data(&self) -> PathBuf {
        self.context().paths.data_dir
    }

    pub fn socket(&self) -> PathBuf {
        crate::daemon::socket::socket_path(&self.environment, &self.context().paths)
    }

    pub fn runtime(&self) -> PathBuf {
        self.context().paths.runtime_dir
    }

    /// An initialized store; the key goes to the key source only when `store_key` is true.
    pub fn initialize_store(&self, store_key: bool) -> Key {
        let key = Key::generate();
        let data = self.data();
        fs::create_dir_all(&data).unwrap();
        Store::new(&data).initialize(&key).unwrap();
        if store_key {
            self.store_key(&key);
        }
        key
    }

    pub fn store_key(&self, key: &Key) {
        let source = PlainFileKey::from_env(&self.environment, &self.data()).expect("plain key on");
        source.store(key).unwrap();
    }

    /// Claude Code's files, signed in as `name` (fake tokens, valid far into the future).
    pub fn sign_in(&self, name: &str) {
        let home = PathBuf::from(&self.environment["HOME"]);
        let credentials = home.join(".claude/.credentials.json");
        fs::create_dir_all(credentials.parent().unwrap()).unwrap();
        write(
            &credentials,
            &json!({"claudeAiOauth": {
                "accessToken": format!("sk-ant-oat-{name}"),
                "refreshToken": format!("sk-ant-ort-{name}"),
                "expiresAt": 9_999_999_999_999_i64,
                "scopes": ["user:inference"],
                "subscriptionType": "max",
                "rateLimitTier": "default_claude_max_5x",
            }}),
        );
        write(
            &home.join(".claude.json"),
            &json!({"oauthAccount": {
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

    pub fn start(&self) -> Running {
        start(&self.context(), Pace::every(NEVER)).expect("the daemon starts")
    }
}

/// Writes an executable script. A child process writes it, not this one: a
/// child that another test forks at that moment would inherit our open file
/// and make running the script fail with "Text file busy" until it execs.
pub fn script_in(folder: &Path, name: &str, body: &str) -> PathBuf {
    let path = folder.join(name);
    let status = std::process::Command::new("sh")
        .arg("-c")
        .arg(r#"printf '%s\n' "$1" > "$2" && chmod 755 "$2""#)
        .arg("sh")
        .arg(format!("#!/bin/sh\n{body}"))
        .arg(&path)
        .status()
        .unwrap();
    assert!(status.success(), "the script {name} is written");
    path
}

fn write(path: &Path, value: &Value) {
    fs::write(path, value.to_string()).unwrap();
}

/// One connection to the daemon; a refusal is the `AgentError` the command line would print.
pub struct Caller {
    client: Client,
}

impl Caller {
    pub fn connect(socket: &Path) -> Self {
        Self {
            client: Client::connect(socket).expect("the daemon answers"),
        }
    }

    pub fn call(&mut self, method: &str, data: Value) -> Result<Value, (String, u8)> {
        self.client
            .request(&format!("agentctl.{method}"), data)
            .map_err(|cause| match cause {
                ClientError::Refused(body) => (body.id, body.code as u8),
                other => panic!("the call broke: {other}"),
            })
    }

    pub fn ok(&mut self, method: &str, data: Value) -> Value {
        self.call(method, data)
            .unwrap_or_else(|(id, _)| panic!("{method} was refused with {id}"))
    }

    pub fn client(&mut self) -> &mut Client {
        &mut self.client
    }
}
