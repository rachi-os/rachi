//! The state of a `MemCompositor` and the changes that need no capability:
//! reads, focus, window actions. Every change returns the events it caused;
//! the compositor sends them after the state is settled.

use std::collections::BTreeMap;

use rachi_agent::AgentError;
use rachi_caps::{Cap, wm};

use crate::columns::Columns;
use crate::compositor::{Caps, Result};
use crate::model::{
    FocusTarget, LayoutMode, LayoutOpts, Mode, Output, Point, Rect, Transform, Window,
    WindowAction, WindowId, WindowState, WmEvent, Workspace, WorkspaceId,
};
use crate::setup::GeneratedConfig;

pub(super) const MODULE: &str = "wm.mem";
pub(super) const OUTPUT_NAME: &str = "MEM-1";

pub(super) struct WorkspaceState {
    pub id: WorkspaceId,
    pub name: Option<String>,
    pub mode: LayoutMode,
    pub opts: LayoutOpts,
}

pub(super) struct State {
    pub caps: Caps,
    pub columns: BTreeMap<WorkspaceId, Columns>,
    pub workspaces: Vec<WorkspaceState>,
    pub windows: Vec<Window>,
    pub outputs: Vec<Output>,
    pub active: WorkspaceId,
    pub focused: Option<WindowId>,
    pub next_window: u64,
    pub keymap: Vec<String>,
    pub config: Option<GeneratedConfig>,
    pub reloads: u32,
    pub sessions: BTreeMap<u64, BTreeMap<String, String>>,
    pub next_session: u64,
}

pub(super) fn unknown(what: &str, id: impl std::fmt::Display) -> AgentError {
    AgentError::invalid_input(format!("{MODULE} has no {what} {id}"))
}

pub(super) fn unsupported(what: &str) -> AgentError {
    AgentError::new(
        rachi_agent::ids::MODULE_UNSUPPORTED,
        format!("{MODULE} cannot do {what}"),
    )
    .detail("module", MODULE)
    .detail("cap", what)
}

impl State {
    pub(super) fn new(caps: Caps) -> Self {
        let mode = Mode {
            width: 1920,
            height: 1080,
            refresh_millihertz: 60_000,
        };
        let workspace = |number: u64, name: &str| WorkspaceState {
            id: WorkspaceId(number),
            name: Some(name.to_owned()),
            mode: LayoutMode::Tiling,
            opts: LayoutOpts::default(),
        };
        Self {
            caps,
            columns: BTreeMap::new(),
            workspaces: vec![workspace(1, "main"), workspace(2, "second")],
            windows: Vec::new(),
            outputs: vec![Output {
                name: OUTPUT_NAME.to_owned(),
                make: "Rachi".to_owned(),
                model: "Mem".to_owned(),
                modes: vec![mode],
                current: mode,
                scale: 1.0,
                transform: Transform::Normal,
                position: Point { x: 0, y: 0 },
                enabled: true,
            }],
            active: WorkspaceId(1),
            focused: None,
            next_window: 1,
            keymap: vec!["us".to_owned()],
            config: None,
            reloads: 0,
            sessions: BTreeMap::new(),
            next_session: 1,
        }
    }

    pub(super) fn require(&self, cap: Cap) -> Result<()> {
        self.caps.require(cap, MODULE)
    }

    pub(super) fn workspace(&self, id: WorkspaceId) -> Result<&WorkspaceState> {
        self.workspaces
            .iter()
            .find(|workspace| workspace.id == id)
            .ok_or_else(|| unknown("workspace", id.0))
    }

    pub(super) fn window_index(&self, id: WindowId) -> Result<usize> {
        self.windows
            .iter()
            .position(|window| window.id == id)
            .ok_or_else(|| unknown("window", id.0))
    }

    pub(super) fn workspace_view(&self, state: &WorkspaceState) -> Workspace {
        let place = self
            .workspaces
            .iter()
            .position(|workspace| workspace.id == state.id)
            .unwrap_or_default();
        Workspace {
            id: state.id,
            name: state.name.clone(),
            output: Some(OUTPUT_NAME.to_owned()),
            index: u32::try_from(place + 1).unwrap_or(u32::MAX),
            active: state.id == self.active,
            windows: self
                .windows
                .iter()
                .filter(|window| window.workspace == Some(state.id))
                .map(|window| window.id)
                .collect(),
        }
    }

    pub(super) fn workspace_views(&self) -> Vec<Workspace> {
        self.workspaces
            .iter()
            .map(|state| self.workspace_view(state))
            .collect()
    }

    /// Opens a window on `workspace` and focuses it.
    pub(super) fn open(
        &mut self,
        workspace: WorkspaceId,
        app_id: Option<String>,
        title: Option<String>,
    ) -> Result<(WindowId, Vec<WmEvent>)> {
        self.workspace(workspace)?;
        let id = WindowId(self.next_window);
        self.next_window += 1;
        self.windows.push(Window {
            id,
            app_id,
            title,
            workspace: Some(workspace),
            output: Some(OUTPUT_NAME.to_owned()),
            geometry: None,
            state: WindowState::default(),
            pid: None,
        });
        let window = self.windows[self.windows.len() - 1].clone();
        let mut events = vec![WmEvent::WindowOpened { window }];
        events.extend(self.set_focus(Some(id)));
        Ok((id, events))
    }

    pub(super) fn close(&mut self, id: WindowId) -> Result<Vec<WmEvent>> {
        let index = self.window_index(id)?;
        let closed = self.windows.remove(index);
        let mut events = vec![WmEvent::WindowClosed { id }];
        if self.focused == Some(id) {
            let heir = self
                .windows
                .iter()
                .rev()
                .find(|window| window.workspace == closed.workspace)
                .map(|window| window.id);
            events.extend(self.set_focus(heir));
        }
        Ok(events)
    }

    fn set_focus(&mut self, target: Option<WindowId>) -> Vec<WmEvent> {
        self.focused = target;
        for window in &mut self.windows {
            window.state.focused = Some(window.id) == target;
        }
        vec![WmEvent::WindowFocused { id: target }]
    }

    pub(super) fn focus(&mut self, target: FocusTarget) -> Result<Vec<WmEvent>> {
        match target {
            FocusTarget::Window(id) => {
                let index = self.window_index(id)?;
                let mut events = Vec::new();
                if let Some(workspace) = self.windows[index].workspace {
                    events.extend(self.activate(workspace)?);
                }
                events.extend(self.set_focus(Some(id)));
                Ok(events)
            }
            FocusTarget::Workspace(id) => {
                let mut events = self.activate(id)?;
                let heir = self
                    .windows
                    .iter()
                    .rev()
                    .find(|window| window.workspace == Some(id))
                    .map(|window| window.id);
                events.extend(self.set_focus(heir));
                Ok(events)
            }
            FocusTarget::Output(name) => {
                if self.outputs.iter().any(|output| output.name == name) {
                    Ok(Vec::new())
                } else {
                    Err(unknown("output", name))
                }
            }
        }
    }

    fn activate(&mut self, id: WorkspaceId) -> Result<Vec<WmEvent>> {
        self.workspace(id)?;
        if self.active == id {
            return Ok(Vec::new());
        }
        self.active = id;
        Ok(vec![WmEvent::WorkspaceChanged {
            workspace: self.workspace_view(self.workspace(id)?),
        }])
    }

    pub(super) fn window_action(
        &mut self,
        id: WindowId,
        action: WindowAction,
    ) -> Result<Vec<WmEvent>> {
        self.require(wm::WINDOW_ACTIONS)?;
        let index = self.window_index(id)?;
        match action {
            WindowAction::Close => return self.close(id),
            WindowAction::MoveToWorkspace { workspace } => {
                self.workspace(workspace)?;
                self.windows[index].workspace = Some(workspace);
            }
            WindowAction::Fullscreen => {
                let state = &mut self.windows[index].state;
                state.fullscreen = !state.fullscreen;
            }
            WindowAction::Float => {
                let state = &mut self.windows[index].state;
                state.floating = !state.floating;
            }
            WindowAction::MoveFloating { x, y } => {
                let window = &mut self.windows[index];
                if !window.state.floating {
                    return Err(AgentError::invalid_input(format!(
                        "window {} is tiled: only a floating window moves",
                        id.0
                    )));
                }
                let (width, height) = window
                    .geometry
                    .map_or((0, 0), |rect| (rect.width, rect.height));
                window.geometry = Some(Rect {
                    x,
                    y,
                    width,
                    height,
                });
            }
            WindowAction::ConsumeOrExpelLeft
            | WindowAction::SetColumnWidth { .. }
            | WindowAction::SetWindowHeight { .. } => return self.column_action(id, &action),
            WindowAction::AlwaysOnTop => return self.optional_action(wm::ALWAYS_ON_TOP),
            WindowAction::Pip => return self.optional_action(wm::PIP),
            WindowAction::Scratchpad => return self.optional_action(wm::SCRATCHPAD),
        }
        Ok(vec![WmEvent::WindowMoved {
            window: self.windows[index].clone(),
        }])
    }

    /// An action that needs a capability this compositor was given: the
    /// action itself is not modelled, so a compositor with the capability
    /// declared is a test setup mistake and answers like one without it.
    fn optional_action(&self, cap: Cap) -> Result<Vec<WmEvent>> {
        self.require(cap)?;
        Err(unsupported(cap.name()))
    }
}
