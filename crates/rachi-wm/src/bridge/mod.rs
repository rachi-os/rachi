//! niri through the bridge: a separate process that links `niri-ipc`
//! (GPL-3.0-or-later) and speaks [`protocol`] on its stdin and stdout, so
//! that this crate stays `MIT OR Apache-2.0` (ADR-0062). Nothing here
//! depends on the bridge crate; the two meet only in the protocol.

mod config;
mod connection;
pub mod protocol;
mod xkb;

pub use config::{CONFIG_FILE, MODE_CHORDS, NEXT_CHORD, SHELL_NAMESPACE, WmKeys};

use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;

use rachi_agent::{AgentError, ids};
use rachi_caps::{CapSet, wm};
use serde::Serialize;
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
use protocol::{Method, ValidateConfigParams, WindowActionParams};

/// Names the bridge binary; overrides the place beside this program.
pub const BRIDGE_PROGRAM_ENV: &str = "RACHI_NIRI_BRIDGE";
/// The file name of the bridge binary.
pub const BRIDGE_PROGRAM: &str = "rachi-niri-bridge";

/// What niri does through its IPC, and so what `caps()` claims: window
/// actions (close, move, fullscreen and float toggles) and the outputs
/// config. Not claimed: `wm.keymap` (niri sets the keyboard layouts only in
/// its config file), `wm.always_on_top`, `wm.pip`, `wm.scratchpad` (niri has
/// none of them, decision 5), `wm.session_restore` (not built yet). The list
/// is fixed here, not asked of the bridge: the two ship together and a
/// question to the bridge would be one more way to fail.
pub const CAPS: [rachi_caps::Cap; 2] = [wm::WINDOW_ACTIONS, wm::OUTPUTS_CONFIG];

/// A bridge process and the conversation with it.
struct Link {
    connection: Connection,
    child: Option<Child>,
}

impl Link {
    fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// niri behind the bridge: reads, events, focus, window actions and the
/// outputs config. Every other method is refused with code 6, and so is
/// what niri cannot do (see [`CAPS`]).
///
/// A bridge that was started by [`BridgeCompositor::spawn`] and has exited is
/// started again by the next call, which then reads state afresh (every read
/// asks niri; nothing is cached). An event stream of the dead bridge ends; the
/// caller asks `events()` again.
pub struct BridgeCompositor {
    program: Option<PathBuf>,
    environment: Vec<(String, String)>,
    link: Mutex<Link>,
}

impl BridgeCompositor {
    /// Starts the bridge `program` and talks to it over its pipes.
    pub fn spawn(program: &Path) -> Result<Self> {
        Self::spawn_with(program, Vec::new())
    }

    /// Starts the bridge `program` with `environment` added to its own (a
    /// tool that points `NIRI_SOCKET` at a niri that is not its own session's).
    pub fn spawn_with(program: &Path, environment: Vec<(String, String)>) -> Result<Self> {
        let link = launch(program, &environment)?;
        Ok(Self {
            program: Some(program.to_owned()),
            environment,
            link: Mutex::new(link),
        })
    }

    /// The bridge by [`bridge_program`].
    pub fn start() -> Result<Self> {
        Self::spawn(&bridge_program()?)
    }

    /// A bridge that is already there: the two ends of its pipes. It is not
    /// started again when it ends.
    pub fn over(
        reader: Box<dyn std::io::BufRead + Send>,
        writer: Box<dyn std::io::Write + Send>,
    ) -> Self {
        Self {
            program: None,
            environment: Vec::new(),
            link: Mutex::new(Link {
                connection: Connection::new(reader, writer),
                child: None,
            }),
        }
    }

    /// The version string of the running niri.
    pub fn version(&self) -> Result<String> {
        self.ask(Method::Version)
    }

    fn ask<T: DeserializeOwned>(&self, method: Method) -> Result<T> {
        self.converse(|connection| connection.ask(method))
    }

    /// One exchange with the bridge. A bridge found dead is started again
    /// first; one that dies during the exchange is started again and the
    /// exchange is made once more (the exchanges are reads).
    /// An exchange that changes state. A dead bridge is started again first,
    /// but an exchange that dies halfway is not repeated: a toggle made twice
    /// is a toggle undone.
    fn act(&self, method: Method, params: &impl Serialize) -> Result<()> {
        let mut link = self.link.lock().expect("the bridge link");
        if !link.connection.is_alive() {
            self.restart(&mut link)?;
        }
        link.connection
            .ask_with::<serde_json::Value>(method, params)
            .map(drop)
    }

    fn converse<T>(&self, exchange: impl Fn(&mut Connection) -> Result<T>) -> Result<T> {
        let mut link = self.link.lock().expect("the bridge link");
        if !link.connection.is_alive() {
            self.restart(&mut link)?;
        }
        match exchange(&mut link.connection) {
            Err(_) if !link.connection.is_alive() && self.program.is_some() => {
                self.restart(&mut link)?;
                exchange(&mut link.connection)
            }
            outcome => outcome,
        }
    }

    fn restart(&self, link: &mut Link) -> Result<()> {
        let Some(program) = &self.program else {
            return Ok(());
        };
        link.stop();
        *link = launch(program, &self.environment)?;
        Ok(())
    }

    fn unsupported<T>(&self, what: &str) -> Result<T> {
        Err(AgentError::new(
            ids::MODULE_UNSUPPORTED,
            format!("{} does not do {what} yet", self.module()),
        )
        .detail("module", self.module()))
    }
}

fn launch(program: &Path, environment: &[(String, String)]) -> Result<Link> {
    let mut child = Command::new(program)
        .envs(environment.iter().map(|(name, value)| (name, value)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|cause| {
            AgentError::internal(format!("{} cannot be started: {cause}", program.display()))
        })?;
    let stdin = child.stdin.take().ok_or_else(|| missing_pipe("stdin"))?;
    let stdout = child.stdout.take().ok_or_else(|| missing_pipe("stdout"))?;
    Ok(Link {
        connection: Connection::new(Box::new(BufReader::new(stdout)), Box::new(stdin)),
        child: Some(child),
    })
}

impl Drop for BridgeCompositor {
    fn drop(&mut self) {
        self.link.lock().expect("the bridge link").stop();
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
        CapSet::of(&CAPS)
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
        self.converse(Connection::subscribe)
    }

    fn focus(&self, target: FocusTarget) -> Result<()> {
        self.act(Method::Focus, &target)
    }

    fn window_action(&self, window: WindowId, action: WindowAction) -> Result<()> {
        match action {
            WindowAction::AlwaysOnTop => self.require(wm::ALWAYS_ON_TOP)?,
            WindowAction::Pip => self.require(wm::PIP)?,
            WindowAction::Scratchpad => self.require(wm::SCRATCHPAD)?,
            WindowAction::Close
            | WindowAction::MoveToWorkspace { .. }
            | WindowAction::Fullscreen
            | WindowAction::Float
            | WindowAction::MoveFloating { .. }
            | WindowAction::ConsumeOrExpelLeft
            | WindowAction::SetColumnWidth { .. }
            | WindowAction::SetWindowHeight { .. } => self.require(wm::WINDOW_ACTIONS)?,
        }
        self.act(Method::WindowAction, &WindowActionParams { window, action })
    }

    fn apply_layout(
        &self,
        _workspace: WorkspaceId,
        _mode: LayoutMode,
        _opts: &LayoutOpts,
    ) -> Result<()> {
        self.unsupported("layouts")
    }

    fn set_outputs(&self, config: &OutputsConfig) -> Result<()> {
        self.require(wm::OUTPUTS_CONFIG)?;
        self.act(Method::SetOutputs, config)
    }

    fn set_keymap(&self, _config: &KeymapConfig) -> Result<()> {
        self.unsupported("keymap config")
    }

    fn generate_config(&self, source: &WmToml) -> Result<GeneratedConfig> {
        config::generate(source, &self.caps(), &self.module())
    }

    fn validate_config(&self, config: &GeneratedConfig) -> Result<Vec<Issue>> {
        let params = ValidateConfigParams {
            entry: CONFIG_FILE.to_owned(),
            files: config.files.clone(),
        };
        self.converse(|connection| connection.ask_with(Method::ValidateConfig, &params))
    }

    fn reload(&self) -> Result<()> {
        self.act(Method::Reload, &serde_json::json!({}))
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
