//! The pure state of the layout: `on_event` takes a compositor event and
//! returns what must be done to the windows. `floating` places new windows
//! here, `tiling` is in `tiled.rs`, a switch of mode in `switch.rs`;
//! `scrolling` is niri's own and never acts.

use std::collections::BTreeMap;

use super::file::WorkspaceLayout;
use super::journal::{Decision, Journal};
use super::tiling::{DEFAULT_MASTER_RATIO, MasterStack, TilingAction};
use crate::model::{LayoutMode, Output, Point, Window, WindowId, WmEvent, Workspace, WorkspaceId};

/// Where the first cascaded window goes. Owner question 4 is open: the
/// first placement and the step below are placeholders.
pub const CASCADE_ORIGIN: Point = Point { x: 48, y: 48 };

/// The cascade step in logical pixels (placeholder, owner question 4).
pub const CASCADE_STEP: Point = Point { x: 32, y: 32 };

/// The size assumed for a window whose geometry is not known yet.
pub const DEFAULT_WINDOW_SIZE: (i32, i32) = (640, 480);

/// The output size assumed until the compositor announces the outputs.
pub const FALLBACK_AREA: (i32, i32) = (1920, 1080);

/// What the runtime must do; the bridge or the compositor maps it.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    SetFloating { window: WindowId, floating: bool },
    MoveFloating { window: WindowId, x: i32, y: i32 },
    Tile(TilingAction),
}

/// What the model remembers between events.
#[derive(Clone, Debug)]
pub struct State {
    pub(super) default_mode: LayoutMode,
    pub(super) modes: BTreeMap<WorkspaceId, LayoutMode>,
    pub(super) rows: Vec<WorkspaceLayout>,
    pub(super) workspaces: BTreeMap<WorkspaceId, Workspace>,
    pub(super) windows: BTreeMap<WindowId, Window>,
    pub(super) stacks: BTreeMap<WorkspaceId, MasterStack>,
    areas: BTreeMap<String, (i32, i32)>,
    next_cascade: BTreeMap<WorkspaceId, Point>,
    remembered: BTreeMap<String, Point>,
    positions_changed: bool,
    journal: Journal,
}

impl State {
    pub fn new(default_mode: LayoutMode) -> Self {
        Self {
            default_mode,
            modes: BTreeMap::new(),
            rows: Vec::new(),
            workspaces: BTreeMap::new(),
            windows: BTreeMap::new(),
            stacks: BTreeMap::new(),
            areas: BTreeMap::new(),
            next_cascade: BTreeMap::new(),
            remembered: BTreeMap::new(),
            positions_changed: false,
            journal: Journal::default(),
        }
    }

    /// The `[[workspace]]` rows of `layouts.toml`; the first row that fits a
    /// workspace gives its mode and its master ratio, until the mode is set
    /// by hand.
    pub fn with_rows(mut self, rows: Vec<WorkspaceLayout>) -> Self {
        self.rows = rows;
        self
    }

    /// The recent decisions with their reasons, oldest first.
    pub fn journal(&self) -> &Journal {
        &self.journal
    }

    /// Whether a remembered position changed since the last call; the
    /// runtime saves the positions file when this is true.
    pub fn take_positions_changed(&mut self) -> bool {
        std::mem::take(&mut self.positions_changed)
    }

    /// The positions kept by `app_id` (loaded at start by the runtime).
    pub fn remembered(&self) -> &BTreeMap<String, Point> {
        &self.remembered
    }

    pub fn with_remembered(mut self, remembered: BTreeMap<String, Point>) -> Self {
        self.remembered = remembered;
        self
    }

    /// The mode of a workspace: the one it was given, else the default.
    pub fn mode(&self, workspace: WorkspaceId) -> LayoutMode {
        self.mode_of(Some(workspace))
    }

    pub(super) fn mode_of(&self, workspace: Option<WorkspaceId>) -> LayoutMode {
        let Some(id) = workspace else {
            return self.default_mode;
        };
        self.modes
            .get(&id)
            .copied()
            .or_else(|| self.row_of(id).map(|row| row.mode))
            .unwrap_or(self.default_mode)
    }

    /// The first row whose every selector fits the workspace. The index is
    /// the place among the workspaces of the same output, from 1, in the
    /// order of their ids (the model has no index of its own).
    pub(super) fn row_of(&self, id: WorkspaceId) -> Option<&WorkspaceLayout> {
        let workspace = self.workspaces.get(&id)?;
        let index = self
            .workspaces
            .values()
            .filter(|other| other.output == workspace.output && other.id <= id)
            .count() as u32;
        self.rows.iter().find(|row| {
            row.name
                .as_ref()
                .is_none_or(|name| workspace.name.as_ref() == Some(name))
                && row
                    .output
                    .as_ref()
                    .is_none_or(|output| workspace.output.as_ref() == Some(output))
                && row.index.is_none_or(|wanted| wanted == index)
        })
    }

    pub(super) fn master_ratio(&self, id: WorkspaceId) -> f64 {
        self.row_of(id)
            .and_then(|row| row.master_ratio)
            .unwrap_or(DEFAULT_MASTER_RATIO)
    }

    /// Tells the state which workspaces exist (at start, and on every
    /// `WorkspaceChanged`); a workspace must be known for its row to apply.
    pub fn learn_workspaces(&mut self, workspaces: &[Workspace]) {
        for workspace in workspaces {
            self.workspaces.insert(workspace.id, workspace.clone());
        }
    }

    fn area_of(&self, window: &Window) -> (i32, i32) {
        window
            .output
            .as_ref()
            .and_then(|name| self.areas.get(name).copied())
            .unwrap_or(FALLBACK_AREA)
    }

    fn set_outputs(&mut self, outputs: &[Output]) {
        self.areas = outputs
            .iter()
            .map(|output| (output.name.clone(), logical_size(output)))
            .collect();
    }

    fn open(&mut self, window: &Window) -> Vec<Decision> {
        let before = self.windows.insert(window.id, window.clone());
        if before.is_some() {
            return Vec::new();
        }
        match self.mode_of(window.workspace) {
            LayoutMode::Floating => self.float_new(window, "opened"),
            LayoutMode::Tiling => self.tile_new(window),
            LayoutMode::Scrolling => Vec::new(),
        }
    }

    /// Floats a window that is not floating yet and puts it where it was
    /// last seen by its `app_id`, else on the cascade; a floating one is
    /// only put.
    pub(super) fn float_new(&mut self, window: &Window, event: &str) -> Vec<Decision> {
        let remembered = window
            .app_id
            .as_ref()
            .and_then(|app_id| self.remembered.get(app_id).map(|point| (app_id, *point)));
        let (place, rule) = match remembered {
            Some((app_id, point)) => (point, format!("remembered position for app_id {app_id}")),
            None => {
                let (point, step) = self.cascade(window);
                (point, format!("cascade step {step}"))
            }
        };
        let workspace = window
            .workspace
            .map_or_else(|| "none".to_owned(), |id| id.0.to_string());
        let because = format!(
            "window {} {event} on workspace {workspace} in floating",
            window.id.0
        );
        let mut decisions = Vec::new();
        if !window.state.floating {
            self.set_tracked_floating(window.id, true);
            decisions.push(Decision {
                action: Action::SetFloating {
                    window: window.id,
                    floating: true,
                },
                reason: format!("{because}: the mode floats new windows"),
            });
        }
        decisions.push(Decision {
            action: Action::MoveFloating {
                window: window.id,
                x: place.x,
                y: place.y,
            },
            reason: format!("{because}: {rule}"),
        });
        decisions
    }

    /// The next cascade place and its step number (0 at the origin).
    fn cascade(&mut self, window: &Window) -> (Point, i32) {
        let workspace = window.workspace.unwrap_or(WorkspaceId(0));
        let (area_width, area_height) = self.area_of(window);
        let place = self
            .next_cascade
            .get(&workspace)
            .copied()
            .unwrap_or(CASCADE_ORIGIN);
        let following = Point {
            x: place.x + CASCADE_STEP.x,
            y: place.y + CASCADE_STEP.y,
        };
        let fits = following.x + DEFAULT_WINDOW_SIZE.0 <= area_width
            && following.y + DEFAULT_WINDOW_SIZE.1 <= area_height;
        self.next_cascade
            .insert(workspace, if fits { following } else { CASCADE_ORIGIN });
        (place, (place.x - CASCADE_ORIGIN.x) / CASCADE_STEP.x)
    }

    pub(super) fn set_tracked_floating(&mut self, window: WindowId, floating: bool) {
        if let Some(tracked) = self.windows.get_mut(&window) {
            tracked.state.floating = floating;
        }
    }

    fn remember(&mut self, window: &Window) {
        if let (Some(app_id), Some(geometry), true) =
            (&window.app_id, window.geometry, window.state.floating)
        {
            let point = Point {
                x: geometry.x,
                y: geometry.y,
            };
            if self.remembered.insert(app_id.clone(), point) != Some(point) {
                self.positions_changed = true;
            }
        }
    }
}

fn logical_size(output: &Output) -> (i32, i32) {
    let scale = if output.scale > 0.0 {
        output.scale
    } else {
        1.0
    };
    let scaled = |pixels: u32| (f64::from(pixels) / scale).round() as i32;
    (scaled(output.current.width), scaled(output.current.height))
}

/// Feeds one event to the model and returns what must be done, each action
/// with its reason; the decisions are also kept in the state's journal.
pub fn on_event(state: &mut State, event: WmEvent) -> Vec<Decision> {
    let name = event_name(&event);
    let decisions = match event {
        WmEvent::WindowOpened { window } => state.open(&window),
        WmEvent::WindowMoved { window } => {
            state.remember(&window);
            state.moved(window)
        }
        WmEvent::WindowClosed { id } => state.closed(id),
        WmEvent::LayoutChanged { workspace, mode } => state.switch(workspace, mode),
        WmEvent::OutputsChanged { outputs } => {
            state.set_outputs(&outputs);
            Vec::new()
        }
        WmEvent::WorkspaceChanged { workspace } => {
            state.learn_workspaces(&[workspace]);
            Vec::new()
        }
        WmEvent::WindowFocused { .. } | WmEvent::ConfigReloaded => Vec::new(),
    };
    for decision in &decisions {
        state.journal.record(name, decision.clone());
    }
    decisions
}

fn event_name(event: &WmEvent) -> &'static str {
    match event {
        WmEvent::WindowOpened { .. } => "window-opened",
        WmEvent::WindowMoved { .. } => "window-moved",
        WmEvent::WindowClosed { .. } => "window-closed",
        WmEvent::LayoutChanged { .. } => "layout-changed",
        WmEvent::OutputsChanged { .. } => "outputs-changed",
        WmEvent::WorkspaceChanged { .. } => "workspace-changed",
        WmEvent::WindowFocused { .. } => "window-focused",
        WmEvent::ConfigReloaded => "config-reloaded",
    }
}
