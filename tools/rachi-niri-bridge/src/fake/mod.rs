//! A niri that is not niri: its IPC socket in a temporary directory, its
//! state in memory. The bridge connects to it as it would to the real one,
//! so tests have the bridge in the loop and never touch the host's niri.
//!
//! It speaks niri-ipc 26.4.0 JSON lines: one request line, one reply line,
//! and after `EventStream` the events, one per line. It answers like niri
//! where niri's behaviour is known: a window id it does not know is
//! `Handled` and nothing happens, fullscreen changes nothing that can be
//! read back, an output request is answered `OutputConfigChanged`.

mod model;
mod server;

use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex};

use tempfile::TempDir;

use crate::NiriSocket;
use model::Model;

type Shared = Arc<Mutex<Model>>;

/// The fake niri: a socket that lives as long as this value.
pub struct FakeNiri {
    directory: TempDir,
    model: Shared,
}

impl FakeNiri {
    pub fn start() -> io::Result<Self> {
        let directory = tempfile::tempdir()?;
        let model: Shared = Arc::new(Mutex::new(Model::new()));
        server::listen(&directory.path().join("niri.fake.sock"), model.clone())?;
        Ok(Self { directory, model })
    }

    pub fn socket_path(&self) -> std::path::PathBuf {
        self.directory.path().join("niri.fake.sock")
    }

    pub fn socket(&self) -> NiriSocket {
        NiriSocket::at(self.socket_path())
    }

    /// A client opens a window: it lands on the active workspace and takes the focus.
    pub fn spawn_window(&self, app_id: &str, title: &str) -> u64 {
        self.model().spawn_window(app_id, title)
    }

    /// A client closes its window.
    pub fn close_window(&self, id: u64) {
        self.model().close_window(id);
    }

    pub fn window_ids(&self) -> Vec<u64> {
        self.model().window_ids()
    }

    fn model(&self) -> std::sync::MutexGuard<'_, Model> {
        self.model.lock().expect("the fake niri state")
    }
}

impl AsRef<Path> for FakeNiri {
    fn as_ref(&self) -> &Path {
        self.directory.path()
    }
}
