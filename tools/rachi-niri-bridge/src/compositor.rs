//! niri behind its socket: the reads of state, mapped to the model of rachi-wm.

use niri_ipc::{Request, Response};
use rachi_agent::AgentError;
use rachi_wm::{Output, Window, Workspace};

use crate::map;
use crate::socket::NiriSocket;

type Result<T> = std::result::Result<T, AgentError>;

/// niri behind its IPC socket. For now only the reads.
#[derive(Clone, Debug)]
pub struct NiriCompositor {
    socket: NiriSocket,
}

impl NiriCompositor {
    pub fn new(socket: NiriSocket) -> Self {
        Self { socket }
    }

    pub fn socket(&self) -> &NiriSocket {
        &self.socket
    }

    /// The version string of the running niri.
    pub fn version(&self) -> Result<String> {
        match self.socket.request(Request::Version)? {
            Response::Version(version) => Ok(version),
            other => Err(unexpected("Version", &other)),
        }
    }

    pub fn workspaces(&self) -> Result<Vec<Workspace>> {
        let workspaces = self.niri_workspaces()?;
        let windows = self.niri_windows()?;
        Ok(map::workspaces(&workspaces, &windows))
    }

    pub fn windows(&self) -> Result<Vec<Window>> {
        let windows = self.niri_windows()?;
        let workspaces = self.niri_workspaces()?;
        Ok(map::windows(&windows, &workspaces))
    }

    pub fn outputs(&self) -> Result<Vec<Output>> {
        match self.socket.request(Request::Outputs)? {
            Response::Outputs(outputs) => Ok(map::outputs(&outputs)),
            other => Err(unexpected("Outputs", &other)),
        }
    }

    fn niri_workspaces(&self) -> Result<Vec<niri_ipc::Workspace>> {
        match self.socket.request(Request::Workspaces)? {
            Response::Workspaces(workspaces) => Ok(workspaces),
            other => Err(unexpected("Workspaces", &other)),
        }
    }

    fn niri_windows(&self) -> Result<Vec<niri_ipc::Window>> {
        match self.socket.request(Request::Windows)? {
            Response::Windows(windows) => Ok(windows),
            other => Err(unexpected("Windows", &other)),
        }
    }
}

fn unexpected(asked: &str, got: &Response) -> AgentError {
    AgentError::internal(format!("niri answered {asked} with {got:?}"))
}
