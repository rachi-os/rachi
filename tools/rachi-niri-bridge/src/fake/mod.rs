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
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use tempfile::TempDir;

use crate::NiriSocket;
use model::Model;

type Shared = Arc<Mutex<Model>>;

/// The fake niri: a socket that lives as long as this value.
pub struct FakeNiri {
    socket: PathBuf,
    directory: Option<TempDir>,
    model: Shared,
}

impl FakeNiri {
    pub fn start() -> io::Result<Self> {
        let directory = tempfile::tempdir()?;
        let socket = directory.path().join("niri.fake.sock");
        Self::listen(socket, Some(directory))
    }

    /// The socket at a path the caller chose (a process that tells its path to another).
    pub fn start_at(socket: &Path) -> io::Result<Self> {
        Self::listen(socket.to_owned(), None)
    }

    fn listen(socket: PathBuf, directory: Option<TempDir>) -> io::Result<Self> {
        let model: Shared = Arc::new(Mutex::new(Model::new()));
        server::listen(&socket, model.clone())?;
        Ok(Self {
            socket,
            directory,
            model,
        })
    }

    pub fn socket_path(&self) -> PathBuf {
        self.socket.clone()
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
        self.directory
            .as_ref()
            .map_or_else(|| self.socket.as_path(), TempDir::path)
    }
}
