//! niri behind its socket: the reads of state, mapped to the model of rachi-wm.

use std::path::PathBuf;

use niri_ipc::{OutputConfigChanged, Request, Response};
use rachi_agent::AgentError;
use rachi_wm::bridge::protocol::ValidateConfigParams;
use rachi_wm::{
    FocusTarget, Issue, Output, OutputsConfig, Window, WindowAction, WindowId, Workspace,
};

use crate::socket::NiriSocket;
use crate::validate;
use crate::{actions, map};

type Result<T> = std::result::Result<T, AgentError>;

/// niri behind its IPC socket: the reads, and the requests that change things.
#[derive(Clone, Debug)]
pub struct NiriCompositor {
    socket: NiriSocket,
    niri: PathBuf,
}

impl NiriCompositor {
    pub fn new(socket: NiriSocket) -> Self {
        Self {
            socket,
            niri: validate::niri_program(),
        }
    }

    /// The `niri` program that `validate_config` runs, instead of the one
    /// found by name.
    pub fn with_niri_program(mut self, program: impl Into<PathBuf>) -> Self {
        self.niri = program.into();
        self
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

    /// A window id niri does not list is refused here: niri itself answers
    /// `Handled` and does nothing.
    pub fn focus(&self, target: &FocusTarget) -> Result<()> {
        if let FocusTarget::Window(window) = target {
            self.require_window(*window)?;
        }
        self.perform(actions::focus(target))
    }

    pub fn window_action(&self, window: WindowId, action: &WindowAction) -> Result<()> {
        let mut request = actions::window_action(window, action)?;
        let known = self.require_window(window)?;
        match action {
            WindowAction::MoveFloating { x, y } => {
                let from = self.require_floating(window)?;
                request = actions::move_floating(window, from, (*x, *y));
            }
            WindowAction::ConsumeOrExpelLeft
            | WindowAction::SetColumnWidth { .. }
            | WindowAction::SetWindowHeight { .. } => require_tiled(&known)?,
            _ => {}
        }
        if actions::acts_on_focus(action) && !known.is_focused {
            self.perform(actions::focus(&FocusTarget::Window(window)))?;
        }
        self.perform(request)
    }

    pub fn set_outputs(&self, config: &OutputsConfig) -> Result<()> {
        actions::outputs(config)?
            .into_iter()
            .try_for_each(|request| self.perform_output(request))
    }

    /// niri's own reload of its config file.
    pub fn reload(&self) -> Result<()> {
        self.perform(actions::reload())
    }

    /// `niri validate` on the generated files; what it says is the issues.
    pub fn validate_config(&self, params: &ValidateConfigParams) -> Result<Vec<Issue>> {
        validate::run(&self.niri, params)
    }

    /// A request niri answers with `Handled`.
    fn perform(&self, request: Request) -> Result<()> {
        match self.socket.request(request)? {
            Response::Handled => Ok(()),
            other => Err(unexpected("an action", &other)),
        }
    }

    /// An output request: niri answers whether it was applied or the output
    /// was missing.
    fn perform_output(&self, request: Request) -> Result<()> {
        let name = match &request {
            Request::Output { output, .. } => output.clone(),
            _ => String::new(),
        };
        match self.socket.request(request)? {
            Response::OutputConfigChanged(OutputConfigChanged::Applied) | Response::Handled => {
                Ok(())
            }
            Response::OutputConfigChanged(OutputConfigChanged::OutputWasMissing) => Err(
                AgentError::invalid_input(format!("niri has no output {name}")),
            ),
            other => Err(unexpected("an output request", &other)),
        }
    }

    /// niri's `MoveFloatingWindow` does nothing to a tiled window and says `Handled`.
    /// The floating window's place as niri reports it, if it reports one.
    fn require_floating(&self, window: WindowId) -> Result<Option<(f64, f64)>> {
        let floating = self
            .niri_windows()?
            .into_iter()
            .find(|known| known.id == window.0 && known.is_floating);
        if let Some(known) = floating {
            Ok(known.layout.tile_pos_in_workspace_view)
        } else {
            Err(AgentError::invalid_input(format!(
                "window {} is tiled: only a floating window moves",
                window.0
            )))
        }
    }

    fn require_window(&self, window: WindowId) -> Result<niri_ipc::Window> {
        self.niri_windows()?
            .into_iter()
            .find(|known| known.id == window.0)
            .ok_or_else(|| AgentError::invalid_input(format!("niri has no window {}", window.0)))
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

/// The column actions are for tiled windows; on a floating one niri would
/// size the window itself, which is another action.
fn require_tiled(window: &niri_ipc::Window) -> Result<()> {
    if window.is_floating {
        Err(AgentError::invalid_input(format!(
            "window {} is floating: only a tiled window has a column",
            window.id
        )))
    } else {
        Ok(())
    }
}

fn unexpected(asked: &str, got: &Response) -> AgentError {
    AgentError::internal(format!("niri answered {asked} with {got:?}"))
}
