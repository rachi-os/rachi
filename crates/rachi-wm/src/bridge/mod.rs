//! niri through the bridge: a separate process that links `niri-ipc`
//! (GPL-3.0-or-later) and speaks [`protocol`] on its stdin and stdout, so
//! that this crate stays `MIT OR Apache-2.0` (ADR-0062). Nothing here
//! depends on the bridge crate; the two meet only in the protocol.

mod connection;
pub mod protocol;

use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;

use rachi_agent::{AgentError, ids};
use rachi_caps::CapSet;
use serde::de::DeserializeOwned;

use crate::compositor::{CONTRACT_VERSION, Caps, Compositor, EventStream, Result};
use crate::model::{
    FocusTarget, LayoutMode, LayoutOpts, Output, Window, WindowAction, WindowId, Workspace,
    WorkspaceId,
};
use crate::session::{RestoreReport, WindowSession};
use crate::setup::{
    GeneratedConfig, Issue, KeymapConfig, OutputsConfig, SessionHandle, SessionOpts, WmToml,
};
use connection::Connection;
use protocol::Method;

/// Names the bridge binary; overrides the place beside this program.
pub const BRIDGE_PROGRAM_ENV: &str = "RACHI_NIRI_BRIDGE";
/// The file name of the bridge binary.
pub const BRIDGE_PROGRAM: &str = "rachi-niri-bridge";

/// niri behind the bridge. For now only the reads; every other method is
/// refused with code 6.
pub struct BridgeCompositor {
    connection: Mutex<Connection>,
    child: Mutex<Option<Child>>,
}

impl BridgeCompositor {
    /// Starts the bridge `program` and talks to it over its pipes.
    pub fn spawn(program: &Path) -> Result<Self> {
        let mut child = Command::new(program)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|cause| {
                AgentError::internal(format!("{} cannot be started: {cause}", program.display()))
            })?;
        let stdin = child.stdin.take().ok_or_else(|| missing_pipe("stdin"))?;
        let stdout = child.stdout.take().ok_or_else(|| missing_pipe("stdout"))?;
        let mut compositor = Self::over(Box::new(BufReader::new(stdout)), Box::new(stdin));
        compositor.child = Mutex::new(Some(child));
        Ok(compositor)
    }

    /// The bridge by [`bridge_program`].
    pub fn start() -> Result<Self> {
        Self::spawn(&bridge_program()?)
    }

    /// A bridge that is already there: the two ends of its pipes.
    pub fn over(
        reader: Box<dyn std::io::BufRead + Send>,
        writer: Box<dyn std::io::Write + Send>,
    ) -> Self {
        Self {
            connection: Mutex::new(Connection::new(reader, writer)),
            child: Mutex::new(None),
        }
    }

    /// The version string of the running niri.
    pub fn version(&self) -> Result<String> {
        self.ask(Method::Version)
    }

    fn ask<T: DeserializeOwned>(&self, method: Method) -> Result<T> {
        self.connection
            .lock()
            .expect("the bridge connection")
            .ask(method)
    }

    fn unsupported<T>(&self, what: &str) -> Result<T> {
        Err(AgentError::new(
            ids::MODULE_UNSUPPORTED,
            format!("{} does not do {what} yet", self.module()),
        )
        .detail("module", self.module()))
    }
}

impl Drop for BridgeCompositor {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.lock().expect("the bridge child").take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// Where the bridge binary is: `$RACHI_NIRI_BRIDGE`, else beside the running
/// program (the way the tools of the repository find each other).
pub fn bridge_program() -> Result<PathBuf> {
    bridge_program_in(std::env::var_os(BRIDGE_PROGRAM_ENV))
}

fn bridge_program_in(explicit: Option<std::ffi::OsString>) -> Result<PathBuf> {
    if let Some(explicit) = explicit.filter(|value| !value.is_empty()) {
        return Ok(PathBuf::from(explicit));
    }
    let program = std::env::current_exe()
        .map_err(|cause| AgentError::internal(format!("this program is not found: {cause}")))?;
    Ok(program.with_file_name(BRIDGE_PROGRAM))
}

fn missing_pipe(name: &str) -> AgentError {
    AgentError::internal(format!("the bridge has no {name}"))
}

impl Compositor for BridgeCompositor {
    fn id(&self) -> &'static str {
        "niri"
    }

    fn caps(&self) -> Caps {
        CapSet::new()
    }

    fn contract(&self) -> u32 {
        CONTRACT_VERSION
    }

    fn workspaces(&self) -> Result<Vec<Workspace>> {
        self.ask(Method::Workspaces)
    }

    fn windows(&self) -> Result<Vec<Window>> {
        self.ask(Method::Windows)
    }

    fn outputs(&self) -> Result<Vec<Output>> {
        self.ask(Method::Outputs)
    }

    fn events(&self) -> Result<EventStream> {
        self.unsupported("events")
    }

    fn focus(&self, _target: FocusTarget) -> Result<()> {
        self.unsupported("focus")
    }

    fn window_action(&self, _window: WindowId, _action: WindowAction) -> Result<()> {
        self.unsupported("window actions")
    }

    fn apply_layout(
        &self,
        _workspace: WorkspaceId,
        _mode: LayoutMode,
        _opts: &LayoutOpts,
    ) -> Result<()> {
        self.unsupported("layouts")
    }

    fn set_outputs(&self, _config: &OutputsConfig) -> Result<()> {
        self.unsupported("outputs config")
    }

    fn set_keymap(&self, _config: &KeymapConfig) -> Result<()> {
        self.unsupported("keymap config")
    }

    fn generate_config(&self, _source: &WmToml) -> Result<GeneratedConfig> {
        self.unsupported("config generation")
    }

    fn validate_config(&self, _config: &GeneratedConfig) -> Result<Vec<Issue>> {
        self.unsupported("config validation")
    }

    fn reload(&self) -> Result<()> {
        self.unsupported("reload")
    }

    fn save_session(&self) -> Result<WindowSession> {
        self.unsupported("saving a window session")
    }

    fn restore_session(&self, _session: &WindowSession) -> Result<RestoreReport> {
        self.unsupported("restoring a window session")
    }

    fn start_session(&self, _opts: &SessionOpts) -> Result<SessionHandle> {
        self.unsupported("login sessions")
    }

    fn stop_session(&self, _handle: SessionHandle) -> Result<()> {
        self.unsupported("login sessions")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_variable_names_the_bridge_else_it_is_beside_this_program() {
        let named = bridge_program_in(Some("custom-bridge".into())).unwrap();
        assert_eq!(named, PathBuf::from("custom-bridge"));
        let beside = bridge_program_in(Some("".into())).unwrap();
        assert_eq!(beside.file_name().unwrap(), BRIDGE_PROGRAM);
        assert_eq!(beside.parent(), std::env::current_exe().unwrap().parent());
    }
}
