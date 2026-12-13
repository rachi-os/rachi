//! The layout service on a socket, over the compositor in memory (workspace 1
//! `main` is active, 2 `second`).

use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use rachi_agent::ExitCode;
use rachi_agent::testing::assert_json_ok;
use rachi_ipc::server::{Options, Server, Stopper};
use rachi_wm::layout::{DEFAULT_MODE, State};
use rachi_wm::{Caps, Compositor, MemCompositor};
use rachi_wm_runtime::layout::service::Layoutd;
use serde_json::Value;

pub struct World {
    directory: tempfile::TempDir,
    stopper: Stopper,
    serving: Option<JoinHandle<()>>,
}

impl World {
    pub fn new() -> Self {
        Self::over(MemCompositor::new())
    }

    /// A compositor that claims nothing: the daemon cannot tile it.
    pub fn bare() -> Self {
        Self::over(MemCompositor::with_caps(Caps::of(&[])))
    }

    fn over(mem: MemCompositor) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let sockets = directory.path().join("rachi");
        std::fs::create_dir(&sockets).unwrap();
        std::fs::set_permissions(&sockets, std::fs::Permissions::from_mode(0o700)).unwrap();
        let compositor: Arc<dyn Compositor> = Arc::new(mem);
        let state = Arc::new(Mutex::new(State::new(DEFAULT_MODE)));
        let daemon = Layoutd::new(compositor, state);
        let server = Server::bind(
            &sockets.join("layout.sock"),
            Arc::new(daemon),
            Options::default(),
        )
        .unwrap();
        let stopper = server.stopper();
        Self {
            directory,
            stopper,
            serving: Some(thread::spawn(move || server.run())),
        }
    }

    pub fn rachi(&self, arguments: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_rachi"))
            .arg("layout")
            .args(arguments)
            .arg("--json")
            .env("XDG_RUNTIME_DIR", self.directory.path())
            .env("HOME", self.directory.path())
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    pub fn plain(&self, arguments: &[&str]) -> String {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rachi"));
        let output = command
            .arg("layout")
            .args(arguments)
            .env("XDG_RUNTIME_DIR", self.directory.path())
            .env("HOME", self.directory.path())
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    pub fn ok(&self, arguments: &[&str]) -> Value {
        assert_json_ok(&self.rachi(arguments), ExitCode::Ok)
    }

    pub fn modes(&self) -> Value {
        self.ok(&["list"])["workspaces"].clone()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        self.stopper.stop();
        if let Some(serving) = self.serving.take() {
            let _ = serving.join();
        }
    }
}
