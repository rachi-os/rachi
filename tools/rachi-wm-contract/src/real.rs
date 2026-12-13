//! The fixture on the real niri: windows are `alacritty` clients of the session.
//! Exercised only in the VM (M8 T16), never on a developer's host.

use std::collections::HashMap;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;

use rachi_wm::bridge::BridgeCompositor;
use rachi_wm::contract::Fixture;
use rachi_wm::{Compositor, WindowId};

use crate::opened::Before;

const TERMINAL: &str = "alacritty";

pub struct RealNiriFixture {
    compositor: BridgeCompositor,
    clients: Mutex<HashMap<u64, Child>>,
}

impl RealNiriFixture {
    /// The bridge of `$RACHI_NIRI_BRIDGE` or beside this program, on `$NIRI_SOCKET`.
    pub fn start() -> rachi_wm::Result<Self> {
        Ok(Self {
            compositor: BridgeCompositor::start()?,
            clients: Mutex::new(HashMap::new()),
        })
    }
}

impl Fixture for RealNiriFixture {
    fn compositor(&self) -> &dyn Compositor {
        &self.compositor
    }

    fn spawn_window(&self, app_id: &str, title: &str) -> WindowId {
        let before = Before::read(&self.compositor);
        let client = Command::new(TERMINAL)
            .args(["--class", app_id, "--title", title])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap_or_else(|cause| panic!("{TERMINAL} cannot be started: {cause}"));
        let id = before.wait_for(&self.compositor, app_id);
        self.clients
            .lock()
            .expect("the clients")
            .insert(id.0, client);
        id
    }

    fn close_window(&self, id: WindowId) {
        if let Some(mut client) = self.clients.lock().expect("the clients").remove(&id.0) {
            let _ = client.kill();
            let _ = client.wait();
        }
    }

    fn reload_state(&self) {}
}

impl Drop for RealNiriFixture {
    fn drop(&mut self) {
        for (_, mut client) in self.clients.lock().expect("the clients").drain() {
            let _ = client.kill();
            let _ = client.wait();
        }
    }
}
