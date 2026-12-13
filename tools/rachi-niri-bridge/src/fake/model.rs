//! The state of the fake niri and what its requests do to it.

use std::collections::{BTreeMap, HashMap};
use std::sync::mpsc::{self, Receiver, Sender};

use niri_ipc::{
    Action, ConfiguredMode, Event, LogicalOutput, Mode, ModeToSet, Output, OutputAction,
    OutputConfigChanged, PositionChange, PositionToSet, Reply, Request, Response, ScaleToSet,
    SizeChange, Transform, Window, WindowLayout, Workspace, WorkspaceReferenceArg,
};
use rachi_wm::WindowId;
use rachi_wm::columns::Columns;

pub(super) const OUTPUT: &str = "FAKE-1";
const VERSION: &str = "26.04 (fake niri)";
const FLOATING_SIZE: (f64, f64) = (800.0, 600.0);

/// niri in memory: one output, two workspaces, the windows that came, the
/// listeners of the event stream.
pub(super) struct Model {
    output: Output,
    workspaces: Vec<Workspace>,
    windows: Vec<Window>,
    columns: BTreeMap<u64, Columns>,
    next_window: u64,
    listeners: Vec<Sender<Event>>,
}

impl Model {
    pub(super) fn new() -> Self {
        Self {
            output: Self::initial_output(),
            workspaces: vec![workspace(1, 1, true), workspace(2, 2, false)],
            windows: Vec::new(),
            columns: BTreeMap::new(),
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
        let window = Window {
            id,
            title: Some(title.to_owned()),
            app_id: Some(app_id.to_owned()),
            pid: None,
            workspace_id: Some(workspace),
            is_focused: false,
            is_floating: false,
            is_urgent: false,
            layout: floating_layout(),
            focus_timestamp: None,
        };
        self.windows.push(window.clone());
        self.arrange();
        let opened = self.windows.last().cloned().unwrap_or(window);
        self.broadcast(Event::WindowOpenedOrChanged { window: opened });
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
        self.arrange_and_announce();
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
            Action::ConsumeOrExpelWindowLeft { id } => self.edit_columns(id, |columns, window| {
                columns.consume_or_expel_left(window);
            }),
            Action::SetColumnWidth { change } => {
                let focused = self.focused();
                self.edit_columns(focused, |columns, window| {
                    if let SizeChange::SetProportion(percent) = change {
                        columns.set_column_width(window, percent / 100.0);
                    }
                });
            }
            Action::SetWindowHeight { id, change } => self.edit_columns(id, |columns, window| {
                if let SizeChange::SetProportion(percent) = change {
                    columns.set_window_height(window, percent / 100.0);
                }
            }),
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
        window.layout = floating_layout();
        self.windows[index] = window;
        self.announce_first(index);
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
        window.layout = floating_layout();
        self.windows[index] = window;
        self.announce_first(index);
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

    /// The area the columns fill: the output's logical size.
    fn area(&self) -> (u32, u32) {
        self.output
            .logical
            .map_or((1280, 720), |logical| (logical.width, logical.height))
    }

    /// Fits the columns to the tiled windows and gives each its tile; every
    /// window whose layout changed is announced.
    fn arrange(&mut self) -> Vec<Window> {
        let mut tiled: BTreeMap<u64, Vec<WindowId>> = BTreeMap::new();
        for window in &self.windows {
            if let (Some(workspace), false) = (window.workspace_id, window.is_floating) {
                tiled
                    .entry(workspace)
                    .or_default()
                    .push(WindowId(window.id));
            }
        }
        self.columns
            .retain(|workspace, _| tiled.contains_key(workspace));
        for (workspace, windows) in &tiled {
            self.columns.entry(*workspace).or_default().sync(windows);
        }
        let area = self.area();
        let mut changed = Vec::new();
        for window in &mut self.windows {
            let Some(columns) = window.workspace_id.and_then(|id| self.columns.get(&id)) else {
                continue;
            };
            let found = columns.place(WindowId(window.id), area);
            let position = columns.position(WindowId(window.id));
            if let (Some(place), Some((column, tile)), false) =
                (found, position, window.is_floating)
            {
                let layout = tiled_layout(place, column, tile);
                if window.layout != layout {
                    window.layout = layout;
                    changed.push(window.clone());
                }
            }
        }
        changed
    }

    /// Announces the window at `index` (it changed by hand), then the
    /// others whose tile moved because of it.
    fn announce_first(&mut self, index: usize) {
        let changed = self.arrange();
        let first = self.windows[index].clone();
        let id = first.id;
        self.broadcast(Event::WindowOpenedOrChanged { window: first });
        for window in changed.into_iter().filter(|window| window.id != id) {
            self.broadcast(Event::WindowOpenedOrChanged { window });
        }
    }

    fn arrange_and_announce(&mut self) {
        for window in self.arrange() {
            self.broadcast(Event::WindowOpenedOrChanged { window });
        }
    }

    /// A column action on a tiled window (`None` is the focused one); niri
    /// does nothing for a floating or an unknown window.
    fn edit_columns(&mut self, id: Option<u64>, change: impl FnOnce(&mut Columns, WindowId)) {
        let Some(id) = id.or_else(|| self.focused()) else {
            return;
        };
        let Some(workspace) = self
            .windows
            .iter()
            .find(|window| window.id == id && !window.is_floating)
            .and_then(|window| window.workspace_id)
        else {
            return;
        };
        if let Some(columns) = self.columns.get_mut(&workspace) {
            change(columns, WindowId(id));
        }
        self.arrange_and_announce();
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

/// A tile in the strip: 1-based column and tile as niri reports them, and,
/// as niri does, no position in the view for a tiled window.
fn tiled_layout(place: rachi_wm::Rect, column: usize, tile: usize) -> WindowLayout {
    let size = (f64::from(place.width), f64::from(place.height));
    WindowLayout {
        pos_in_scrolling_layout: Some((column + 1, tile + 1)),
        tile_size: size,
        window_size: (place.width as i32, place.height as i32),
        tile_pos_in_workspace_view: None,
        window_offset_in_tile: (0.0, 0.0),
    }
}

fn floating_layout() -> WindowLayout {
    WindowLayout {
        pos_in_scrolling_layout: None,
        tile_size: FLOATING_SIZE,
        window_size: (FLOATING_SIZE.0 as i32, FLOATING_SIZE.1 as i32),
        tile_pos_in_workspace_view: Some((100.0, 100.0)),
        window_offset_in_tile: (0.0, 0.0),
    }
}
