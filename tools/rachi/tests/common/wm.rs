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
    fn answer(&self, topic: &str, data: &Value) -> Option<Value> {
        let compositor = &self.0;
        match topic {
            "wm.workspaces" => serde_json::to_value(compositor.workspaces().ok()?).ok(),
            "wm.windows" => serde_json::to_value(compositor.windows().ok()?).ok(),
            "wm.outputs" => serde_json::to_value(compositor.outputs().ok()?).ok(),
            "wm.focus" => {
                let target = serde_json::from_value(data.clone()).ok()?;
                compositor.focus(target).ok()?;
                Some(Value::Null)
            }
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
            topics: [
                "wm.workspaces",
                "wm.windows",
                "wm.outputs",
                "wm.caps",
                "wm.focus",
            ]
            .map(str::to_owned)
            .to_vec(),
        }
    }

    fn request(&self, request: Request, reply: Reply) {
        match self.answer(&request.topic, &request.data) {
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
        Self::with_windows(&[])
    }

    /// The daemon over a compositor that holds one window per app id given.
    pub fn with_windows(app_ids: &[&str]) -> Self {
        let mut world = Self::without_daemon();
        let compositor = MemCompositor::new();
        for app_id in app_ids {
            compositor.spawn_window(app_id, "window");
        }
        let sockets = world.directory.path().join("rachi");
        let server = Server::bind(
            &sockets.join("wm.sock"),
            std::sync::Arc::new(Reads(compositor)),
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
        let mut all = vec!["wm"];
        all.extend(arguments);
        self.run(&all)
    }

    /// Any command of `rachi`, with the session of this world.
    pub fn run(&self, arguments: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_rachi"))
            .args(arguments)
            .arg("--json")
            .env("XDG_RUNTIME_DIR", self.directory.path())
            .env("HOME", self.directory.path())
            .env("XDG_DATA_HOME", self.directory.path().join("data"))
            .env("XDG_DATA_DIRS", self.directory.path().join("system"))
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    /// A desktop entry in the user's `applications` directory.
    pub fn put_entry(&self, desktop_id: &str, text: &str) {
        let directory = self.directory.path().join("data/applications");
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join(format!("{desktop_id}.desktop")), text).unwrap();
    }

    pub fn summon_ok(&self, arguments: &[&str]) -> Value {
        let mut all = vec!["summon"];
        all.extend(arguments);
        assert_json_ok(&self.run(&all), ExitCode::Ok)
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
