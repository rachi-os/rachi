//! The notify service on a socket, over a state in memory: the five requests `rachi notify` makes
//! of `rachi-notifyd` (the daemon is a tool, which a tool does not depend on).

use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use rachi_agent::AgentError;
use rachi_agent::ExitCode;
use rachi_agent::testing::assert_json_ok;
use rachi_ipc::server::{Options, Reply, Request, Server, Service, Stopper};
use rachi_ipc::types::{Hello, PROTOCOL_VERSION};
use serde_json::{Value, json};

struct Memory {
    dnd: bool,
    closed: usize,
    active: Vec<(u32, u64)>,
}

struct Notifications(Mutex<Memory>);

impl Notifications {
    fn state(&self) -> Value {
        let memory = self.0.lock().unwrap();
        let recent: Vec<Value> = (0..memory.closed)
            .map(|index| {
                json!({
                    "notification": {
                        "id": 10 + index, "app": "mail", "summary": "old", "body": "",
                        "urgency": "normal", "actions": [], "hints": {}, "shown_at": 1, "held": false,
                    },
                    "reason": "dismissed", "code": 2, "at": 5,
                })
            })
            .collect();
        let active: Vec<Value> = memory
            .active
            .iter()
            .map(|(id, shown_at)| {
                json!({
                    "id": id, "app": "chat", "summary": "hello", "body": "text", "urgency": "critical",
                    "actions": [], "hints": {}, "shown_at": shown_at, "held": false,
                })
            })
            .collect();
        json!({
            "dnd": memory.dnd,
            "active": active,
            "history_count": memory.active.len() + memory.closed,
            "recent": recent,
        })
    }

    fn answer(&self, request: &Request) -> Result<Value, AgentError> {
        match request.topic.as_str() {
            "notify.state" => Ok(self.state()),
            "notify.set_dnd" => {
                let on = request.data["on"].as_bool().unwrap_or(false);
                let mut memory = self.0.lock().unwrap();
                let changed = memory.dnd != on;
                memory.dnd = on;
                Ok(json!({"dnd": on, "changed": changed}))
            }
            "notify.dismiss" => {
                let mut memory = self.0.lock().unwrap();
                let id = request.data["id"].as_u64().unwrap_or(0);
                let before = memory.active.len();
                memory.active.retain(|(active, _)| u64::from(*active) != id);
                let dismissed = memory.active.len() < before;
                Ok(json!({"dismissed": dismissed}))
            }
            "notify.clear" => {
                let mut memory = self.0.lock().unwrap();
                let removed = std::mem::take(&mut memory.closed);
                Ok(json!({"removed": removed}))
            }
            _ => Err(AgentError::invalid_input("not a request")),
        }
    }
}

impl Service for Notifications {
    fn hello(&self) -> Hello {
        Hello {
            proto: PROTOCOL_VERSION,
            service: "notify".to_owned(),
            version: "0".to_owned(),
            topics: [
                "notify.state",
                "notify.event",
                "notify.set_dnd",
                "notify.dismiss",
                "notify.clear",
            ]
            .map(str::to_owned)
            .to_vec(),
        }
    }

    fn request(&self, request: Request, reply: Reply) {
        reply.send(self.answer(&request));
    }

    fn state(&self, _topic: &str) -> Option<Value> {
        None
    }
}

/// A session directory with `notify.sock` served, or without any daemon.
pub struct World {
    directory: tempfile::TempDir,
    stopper: Option<Stopper>,
    serving: Option<JoinHandle<()>>,
}

impl World {
    /// A daemon that holds one active notification and `closed` closed ones.
    pub fn with_closed(closed: usize) -> Self {
        Self::with_active(&[(1, 3)], closed)
    }

    /// A daemon that holds the active notifications `(id, shown_at)` and `closed` closed ones.
    pub fn with_active(active: &[(u32, u64)], closed: usize) -> Self {
        let mut world = Self::without_daemon();
        let sockets = world.directory.path().join("rachi");
        let service = Notifications(Mutex::new(Memory {
            dnd: false,
            closed,
            active: active.to_vec(),
        }));
        let server = Server::bind(
            &sockets.join("notify.sock"),
            Arc::new(service),
            Options::default(),
        )
        .unwrap();
        world.stopper = Some(server.stopper());
        world.serving = Some(thread::spawn(move || server.run()));
        world
    }

    pub fn new() -> Self {
        Self::with_closed(2)
    }

    pub fn without_daemon() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let sockets = directory.path().join("rachi");
        std::fs::create_dir(&sockets).unwrap();
        std::fs::set_permissions(&sockets, std::fs::Permissions::from_mode(0o700)).unwrap();
        Self {
            directory,
            stopper: None,
            serving: None,
        }
    }

    pub fn rachi(&self, arguments: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_rachi"))
            .arg("notify")
            .args(arguments)
            .arg("--json")
            .env("XDG_RUNTIME_DIR", self.directory.path())
            .env("HOME", self.directory.path())
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    pub fn plain(&self, arguments: &[&str]) -> String {
        let output = Command::new(env!("CARGO_BIN_EXE_rachi"))
            .arg("notify")
            .args(arguments)
            .env("XDG_RUNTIME_DIR", self.directory.path())
            .env("HOME", self.directory.path())
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    pub fn ok(&self, arguments: &[&str]) -> Value {
        assert_json_ok(&self.rachi(arguments), ExitCode::Ok)
    }
}

impl Drop for World {
    fn drop(&mut self) {
        if let Some(stopper) = &self.stopper {
            stopper.stop();
        }
        if let Some(serving) = self.serving.take() {
            let _ = serving.join();
        }
    }
}
