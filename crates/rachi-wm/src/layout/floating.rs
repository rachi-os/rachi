//! The pure state of the layout: `on_event` takes a compositor event and
//! returns what must be done to the windows. Only `floating` acts here; the
//! tiling model (T25) is another file, `scrolling` is niri's own and never
//! acts.

use std::collections::{BTreeMap, BTreeSet};

use super::journal::{Decision, Journal};
use crate::model::{LayoutMode, Output, Point, Window, WindowId, WmEvent, WorkspaceId};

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
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    SetFloating { window: WindowId, floating: bool },
    MoveFloating { window: WindowId, x: i32, y: i32 },
}

/// What the model remembers between events.
#[derive(Clone, Debug)]
pub struct State {
    default_mode: LayoutMode,
    modes: BTreeMap<WorkspaceId, LayoutMode>,
    known: BTreeSet<WindowId>,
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
            known: BTreeSet::new(),
            areas: BTreeMap::new(),
            next_cascade: BTreeMap::new(),
            remembered: BTreeMap::new(),
            positions_changed: false,
            journal: Journal::default(),
        }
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

    fn mode_of(&self, workspace: Option<WorkspaceId>) -> LayoutMode {
        workspace
            .and_then(|id| self.modes.get(&id).copied())
            .unwrap_or(self.default_mode)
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
        if !self.known.insert(window.id) || self.mode_of(window.workspace) != LayoutMode::Floating {
            return Vec::new();
        }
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
            "window {} opened on workspace {workspace} in floating",
            window.id.0
        );
        let mut decisions = Vec::new();
        if !window.state.floating {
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
            Vec::new()
        }
        WmEvent::WindowClosed { id } => {
            state.known.remove(&id);
            Vec::new()
        }
        WmEvent::LayoutChanged { workspace, mode } => {
            state.modes.insert(workspace, mode);
            Vec::new()
        }
        WmEvent::OutputsChanged { outputs } => {
            state.set_outputs(&outputs);
            Vec::new()
        }
        WmEvent::WorkspaceChanged { .. }
        | WmEvent::WindowFocused { .. }
        | WmEvent::ConfigReloaded => Vec::new(),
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
