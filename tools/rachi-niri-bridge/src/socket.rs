//! The connection to niri: where its socket is, and one request over it.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use niri_ipc::socket::{SOCKET_PATH_ENV, Socket};
use niri_ipc::{Event, Request, Response};
use rachi_agent::AgentError;

type Result<T> = std::result::Result<T, AgentError>;

const RUNTIME_DIR_ENV: &str = "XDG_RUNTIME_DIR";
const SOCKET_PREFIX: &str = "niri.";
const SOCKET_SUFFIX: &str = ".sock";

/// The socket of a running niri. Every request opens its own connection, so
/// a niri that restarted is found again by the next request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NiriSocket {
    path: PathBuf,
}

impl NiriSocket {
    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// `$NIRI_SOCKET`, else the first `niri.*.sock` (by name) in `$XDG_RUNTIME_DIR`.
    pub fn from_env() -> Result<Self> {
        Self::discover(|name| std::env::var_os(name))
    }

    /// [`NiriSocket::from_env`] with an explicit variable source.
    pub fn discover(lookup: impl Fn(&str) -> Option<OsString>) -> Result<Self> {
        if let Some(explicit) = lookup(SOCKET_PATH_ENV).filter(|value| !value.is_empty()) {
            return Ok(Self::at(explicit));
        }
        let runtime = lookup(RUNTIME_DIR_ENV)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .ok_or_else(|| {
                AgentError::internal(format!(
                    "neither {SOCKET_PATH_ENV} nor {RUNTIME_DIR_ENV} is set: no niri session here"
                ))
            })?;
        find_in(&runtime)
            .map(Self::at)
            .ok_or_else(|| AgentError::internal(format!("no niri socket in {}", runtime.display())))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// One request, one reply. An error reply of niri is an error here.
    pub fn request(&self, request: Request) -> Result<Response> {
        let mut socket = Socket::connect_to(&self.path).map_err(|cause| {
            AgentError::internal(format!("niri socket {}: {cause}", self.path.display()))
        })?;
        socket
            .send(request)
            .map_err(|cause| AgentError::internal(format!("niri request: {cause}")))?
            .map_err(refused)
    }
}

/// niri said no: `internal.error` carrying niri's own words.
fn refused(message: String) -> AgentError {
    AgentError::internal(format!("niri refused: {message}"))
}

impl NiriSocket {
    /// Opens the event stream of niri: its own connection, which niri then
    /// only writes to. The reader gives the next event, or the error that
    /// ends the stream (niri gone, or an event this niri-ipc does not know).
    pub fn events(&self) -> Result<impl FnMut() -> std::io::Result<Event> + use<>> {
        let mut socket = Socket::connect_to(&self.path).map_err(|cause| {
            AgentError::internal(format!("niri socket {}: {cause}", self.path.display()))
        })?;
        match socket
            .send(Request::EventStream)
            .map_err(|cause| AgentError::internal(format!("niri request: {cause}")))?
        {
            Ok(Response::Handled) => Ok(socket.read_events()),
            Ok(other) => Err(AgentError::internal(format!(
                "niri answered EventStream with {other:?}"
            ))),
            Err(message) => Err(refused(message)),
        }
    }
}

fn find_in(directory: &Path) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(directory)
        .ok()?
        .filter_map(|entry| entry.ok())
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            name.starts_with(SOCKET_PREFIX) && name.ends_with(SOCKET_SUFFIX)
        })
        .map(|entry| entry.path())
        .collect();
    found.sort();
    found.into_iter().next()
}
