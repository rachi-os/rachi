//! The state of the fake niri and what its requests do to it.

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};

use niri_ipc::{
    Action, ConfiguredMode, Event, LogicalOutput, Mode, ModeToSet, Output, OutputAction,
    OutputConfigChanged, PositionChange, PositionToSet, Reply, Request, Response, ScaleToSet,
    Transform, Window, WindowLayout, Workspace, WorkspaceReferenceArg,
};

pub(super) const OUTPUT: &str = "FAKE-1";
const VERSION: &str = "26.04 (fake niri)";
const TILE: (f64, f64) = (800.0, 600.0);

/// niri in memory: one output, two workspaces, the windows that came, the
/// listeners of the event stream.
pub(super) struct Model {
    output: Output,
    workspaces: Vec<Workspace>,
    windows: Vec<Window>,
    next_window: u64,
    listeners: Vec<Sender<Event>>,
}

impl Model {
    pub(super) fn new() -> Self {
        Self {
            output: Self::initial_output(),
            workspaces: vec![workspace(1, 1, true), workspace(2, 2, false)],
            windows: Vec::new(),
            next_window: 1,
            listeners: Vec::new(),
        }
    }

    fn initial_output() -> Output {
        Output {
            name: OUTPUT.to_owned(),
            make: "Fake".to_owned(),
            model: "Fake niri".to_owned(),
            serial: None,
            physical_size: None,
            modes: vec![Mode {
                width: 1280,
                height: 720,
                refresh_rate: 60_000,
                is_preferred: true,
            }],
            current_mode: Some(0),
            is_custom_mode: false,
            vrr_supported: false,
            vrr_enabled: false,
            logical: Some(LogicalOutput {
                x: 0,
                y: 0,
                width: 1280,
                height: 720,
                scale: 1.0,
                transform: Transform::Normal,
            }),
        }
    }

    /// The whole state first, then every change, like niri's event stream.
    pub(super) fn subscribe(&mut self) -> Receiver<Event> {
        let (sender, receiver) = mpsc::channel();
        let _ = sender.send(Event::WorkspacesChanged {
            workspaces: self.workspaces.clone(),
        });
        let _ = sender.send(Event::WindowsChanged {
            windows: self.windows.clone(),
        });
        self.listeners.push(sender);
        receiver
    }

    /// A client opens a window: it lands on the active workspace and takes the focus.
    pub(super) fn spawn_window(&mut self, app_id: &str, title: &str) -> u64 {
        let id = self.next_window;
        self.next_window += 1;
        let workspace = self.active_workspace();
        let mut window = Window {
            id,
            title: Some(title.to_owned()),
            app_id: Some(app_id.to_owned()),
            pid: None,
            workspace_id: Some(workspace),
            is_focused: false,
            is_floating: false,
            is_urgent: false,
            layout: tiled_layout(1),
            focus_timestamp: None,
        };
        window.layout = self.layout_on(&window, workspace);
        self.windows.push(window.clone());
        self.broadcast(Event::WindowOpenedOrChanged { window });
        self.focus_window(Some(id));
        id
    }

    /// A client closes its window, or niri closes it on request.
    pub(super) fn close_window(&mut self, id: u64) {
        let Some(index) = self.windows.iter().position(|window| window.id == id) else {
            return;
        };
        let closed = self.windows.remove(index);
        self.broadcast(Event::WindowClosed { id });
        if closed.is_focused {
            self.focus_window(None);
        }
    }

    pub(super) fn window_ids(&self) -> Vec<u64> {
        self.windows.iter().map(|window| window.id).collect()
    }

    pub(super) fn answer(&mut self, request: Request) -> Reply {
        match request {
            Request::Version => Ok(Response::Version(VERSION.to_owned())),
            Request::Outputs => Ok(Response::Outputs(HashMap::from([(
                OUTPUT.to_owned(),
                self.output.clone(),
            )]))),
            Request::Workspaces => Ok(Response::Workspaces(self.workspaces.clone())),
            Request::Windows => Ok(Response::Windows(self.windows.clone())),
            Request::Action(action) => self.act(action),
            Request::Output { output, action } => self.change_output(&output, action),
            Request::ReturnError => Err("the fake niri was asked to fail".to_owned()),
            other => Err(format!("the fake niri does not answer {other:?}")),
        }
    }

    fn act(&mut self, action: Action) -> Reply {
        match action {
            Action::FocusWindow { id } => self.focus_known(id),
            Action::FocusWorkspace { reference } => self.focus_workspace(&reference)?,
            Action::FocusMonitor { output } if output == OUTPUT => {}
            Action::FocusMonitor { output } => return Err(format!("no output {output}")),
            Action::CloseWindow { id } => self.close_known(id),
            Action::MoveWindowToWorkspace {
                window_id,
                reference,
                focus,
            } => self.move_window(window_id, &reference, focus)?,
            Action::ToggleWindowFloating { id } => self.toggle_floating(id),
            Action::MoveFloatingWindow { id, x, y } => self.move_floating(id, &x, &y),
            Action::FullscreenWindow { .. } => {}
            Action::LoadConfigFile { .. } => self.broadcast(Event::ConfigLoaded { failed: false }),
            other => return Err(format!("the fake niri does not do {other:?}")),
        }
        Ok(Response::Handled)
    }

    /// niri answers `Handled` for a window id it does not know and does nothing.
    fn focus_known(&mut self, id: u64) {
        if self.windows.iter().any(|window| window.id == id) {
            self.focus_window(Some(id));
        }
    }

    fn close_known(&mut self, id: Option<u64>) {
        if let Some(id) = id.or_else(|| self.focused()) {
            self.close_window(id);
        }
    }

    fn toggle_floating(&mut self, id: Option<u64>) {
        let Some(id) = id.or_else(|| self.focused()) else {
            return;
        };
        let Some(index) = self.windows.iter().position(|window| window.id == id) else {
            return;
        };
        let mut window = self.windows[index].clone();
        window.is_floating = !window.is_floating;
        window.layout = self.layout_on(&window, window.workspace_id.unwrap_or_default());
        self.windows[index] = window.clone();
        self.broadcast(Event::WindowOpenedOrChanged { window });
    }

    /// niri moves floating windows only; a tiled window stays as it is.
    fn move_floating(&mut self, id: Option<u64>, x: &PositionChange, y: &PositionChange) {
        let Some(id) = id.or_else(|| self.focused()) else {
            return;
        };
        let Some(window) = self
            .windows
            .iter_mut()
            .find(|window| window.id == id && window.is_floating)
        else {
            return;
        };
        let (old_x, old_y) = window.layout.tile_pos_in_workspace_view.unwrap_or_default();
        window.layout.tile_pos_in_workspace_view = Some((
            moved(x, old_x, WORKING_AREA.0),
            moved(y, old_y, WORKING_AREA.1),
        ));
        let changed = window.clone();
        self.broadcast(Event::WindowOpenedOrChanged { window: changed });
    }

    fn move_window(
        &mut self,
        id: Option<u64>,
        reference: &WorkspaceReferenceArg,
        focus: bool,
    ) -> Result<(), String> {
        let target = self.resolve(reference)?;
        let Some(id) = id.or_else(|| self.focused()) else {
            return Ok(());
        };
        let Some(index) = self.windows.iter().position(|window| window.id == id) else {
            return Ok(());
        };
        let mut window = self.windows[index].clone();
        window.workspace_id = Some(target);
        window.layout = self.layout_on(&window, target);
        self.windows[index] = window.clone();
        self.broadcast(Event::WindowOpenedOrChanged { window });
        if focus {
            self.activate(target);
        }
        Ok(())
    }

    fn focus_workspace(&mut self, reference: &WorkspaceReferenceArg) -> Result<(), String> {
        let target = self.resolve(reference)?;
        self.activate(target);
        Ok(())
    }

    fn activate(&mut self, id: u64) {
        for each in &mut self.workspaces {
            each.is_active = each.id == id;
            each.is_focused = each.id == id;
        }
        self.broadcast(Event::WorkspaceActivated { id, focused: true });
    }

    fn resolve(&self, reference: &WorkspaceReferenceArg) -> Result<u64, String> {
        self.workspaces
            .iter()
            .find(|each| match reference {
                WorkspaceReferenceArg::Id(id) => each.id == *id,
                WorkspaceReferenceArg::Index(index) => each.idx == *index,
                WorkspaceReferenceArg::Name(name) => each.name.as_ref() == Some(name),
            })
            .map(|each| each.id)
            .ok_or_else(|| format!("no workspace {reference:?}"))
    }

    fn active_workspace(&self) -> u64 {
        self.workspaces
            .iter()
            .find(|each| each.is_active)
            .map_or(1, |each| each.id)
    }

    fn focused(&self) -> Option<u64> {
        self.windows
            .iter()
            .find(|window| window.is_focused)
            .map(|window| window.id)
    }

    fn focus_window(&mut self, id: Option<u64>) {
        for window in &mut self.windows {
            window.is_focused = Some(window.id) == id;
        }
        self.broadcast(Event::WindowFocusChanged { id });
    }

    /// Where a window sits on `workspace`: the next column when tiled.
    fn layout_on(&self, window: &Window, workspace: u64) -> WindowLayout {
        if window.is_floating {
            return floating_layout();
        }
        let columns = self
            .windows
            .iter()
            .filter(|other| other.id != window.id)
            .filter(|other| other.workspace_id == Some(workspace) && !other.is_floating)
            .count();
        tiled_layout(columns + 1)
    }

    fn change_output(&mut self, name: &str, action: OutputAction) -> Reply {
        if name != OUTPUT {
            return Ok(Response::OutputConfigChanged(
                OutputConfigChanged::OutputWasMissing,
            ));
        }
        match action {
            OutputAction::Off => self.output.logical = None,
            OutputAction::On => self.output.logical = Some(self.logical_or_default()),
            OutputAction::Mode {
                mode: ModeToSet::Specific(mode),
            } => self.set_mode(mode),
            OutputAction::Scale {
                scale: ScaleToSet::Specific(scale),
            } => self.edit_logical(|logical| logical.scale = scale),
            OutputAction::Transform { transform } => {
                self.edit_logical(|logical| logical.transform = transform);
            }
            OutputAction::Position {
                position: PositionToSet::Specific(position),
            } => self.edit_logical(|logical| {
                logical.x = position.x;
                logical.y = position.y;
            }),
            _ => {}
        }
        Ok(Response::OutputConfigChanged(OutputConfigChanged::Applied))
    }

    fn logical_or_default(&self) -> LogicalOutput {
        self.output
            .logical
            .unwrap_or_else(|| Self::initial_output().logical.expect("an enabled output"))
    }

    fn edit_logical(&mut self, change: impl FnOnce(&mut LogicalOutput)) {
        if let Some(logical) = &mut self.output.logical {
            change(logical);
        }
    }

    fn set_mode(&mut self, mode: ConfiguredMode) {
        let refresh = mode.refresh.map_or(60_000, |hertz| (hertz * 1000.0) as u32);
        let index = self
            .output
            .modes
            .iter()
            .position(|known| {
                known.width == mode.width
                    && known.height == mode.height
                    && known.refresh_rate == refresh
            })
            .unwrap_or_else(|| {
                self.output.modes.push(Mode {
                    width: mode.width,
                    height: mode.height,
                    refresh_rate: refresh,
                    is_preferred: false,
                });
                self.output.modes.len() - 1
            });
        self.output.current_mode = Some(index);
        self.edit_logical(|logical| {
            logical.width = u32::from(mode.width);
            logical.height = u32::from(mode.height);
        });
    }

    fn broadcast(&mut self, event: Event) {
        self.listeners
            .retain(|listener| listener.send(event.clone()).is_ok());
    }
}

fn workspace(id: u64, idx: u8, active: bool) -> Workspace {
    Workspace {
        id,
        idx,
        name: None,
        output: Some(OUTPUT.to_owned()),
        is_urgent: false,
        is_active: active,
        is_focused: active,
        active_window_id: None,
    }
}

/// Where the fake output's working area starts: a bar's exclusive zone on top,
/// as in the live image. `SetFixed` counts from it, the reported tile place
/// from the output's corner, as real niri does.
const WORKING_AREA: (f64, f64) = (0.0, 30.0);

/// The fixed and the adjusted position are modelled; the fake niri is asked
/// for nothing else.
fn moved(change: &PositionChange, old: f64, working_area_start: f64) -> f64 {
    match change {
        PositionChange::SetFixed(value) => working_area_start + value,
        PositionChange::AdjustFixed(delta) => old + delta,
        _ => old,
    }
}

fn tiled_layout(column: usize) -> WindowLayout {
    WindowLayout {
        pos_in_scrolling_layout: Some((column, 1)),
        tile_size: TILE,
        window_size: (TILE.0 as i32, TILE.1 as i32),
        tile_pos_in_workspace_view: Some((TILE.0 * (column - 1) as f64, 0.0)),
        window_offset_in_tile: (0.0, 0.0),
    }
}

fn floating_layout() -> WindowLayout {
    WindowLayout {
        pos_in_scrolling_layout: None,
        tile_size: TILE,
        window_size: (TILE.0 as i32, TILE.1 as i32),
        tile_pos_in_workspace_view: Some((100.0, 100.0)),
        window_offset_in_tile: (0.0, 0.0),
    }
}
