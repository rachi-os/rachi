//! The wm service on a socket, over the compositor in memory: the four reads
//! `rachi wm` asks of `rachi-wmd` (the daemon itself is a tool, which a tool
//! does not depend on).

use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Output, Stdio};
use std::thread::{self, JoinHandle};

use rachi_agent::ExitCode;
use rachi_agent::testing::assert_json_ok;
use rachi_ipc::server::{Options, Reply, Request, Server, Service, Stopper};
use rachi_ipc::types::{Hello, PROTOCOL_VERSION};
use rachi_wm::{Compositor, MemCompositor};
use serde_json::{Value, json};

struct Reads(MemCompositor);

impl Reads {
    fn answer(&self, topic: &str) -> Option<Value> {
        let compositor = &self.0;
        match topic {
            "wm.workspaces" => serde_json::to_value(compositor.workspaces().ok()?).ok(),
            "wm.windows" => serde_json::to_value(compositor.windows().ok()?).ok(),
            "wm.outputs" => serde_json::to_value(compositor.outputs().ok()?).ok(),
            "wm.caps" => Some(json!({
                "module": compositor.module(),
                "contract": compositor.contract(),
                "caps": compositor.caps().iter().map(|cap| cap.name()).collect::<Vec<_>>(),
            })),
            _ => None,
        }
    }
}

impl Service for Reads {
    fn hello(&self) -> Hello {
        Hello {
            proto: PROTOCOL_VERSION,
            service: "wm".to_owned(),
            version: "0".to_owned(),
            topics: ["wm.workspaces", "wm.windows", "wm.outputs", "wm.caps"]
                .map(str::to_owned)
                .to_vec(),
        }
    }

    fn request(&self, request: Request, reply: Reply) {
        match self.answer(&request.topic) {
            Some(answer) => reply.send(Ok(answer)),
            None => reply.send(Err(rachi_agent::AgentError::invalid_input("not a request"))),
        }
    }

    fn state(&self, _topic: &str) -> Option<Value> {
        None
    }
}

/// A session directory with `wm.sock` served, or without any daemon.
pub struct World {
    directory: tempfile::TempDir,
    stopper: Option<Stopper>,
    serving: Option<JoinHandle<()>>,
}

impl World {
    pub fn new() -> Self {
        let mut world = Self::without_daemon();
        let sockets = world.directory.path().join("rachi");
        let server = Server::bind(
            &sockets.join("wm.sock"),
            std::sync::Arc::new(Reads(MemCompositor::new())),
            Options::default(),
        )
        .unwrap();
        world.stopper = Some(server.stopper());
        world.serving = Some(thread::spawn(move || server.run()));
        world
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
            .arg("wm")
            .args(arguments)
            .arg("--json")
            .env("XDG_RUNTIME_DIR", self.directory.path())
            .env("HOME", self.directory.path())
            .stdin(Stdio::null())
            .output()
            .unwrap()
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
