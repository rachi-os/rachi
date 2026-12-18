//! What a compositor is asked and what it answers: the model of 04.1.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The id of a window, given by the compositor and valid while it runs.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct WindowId(pub u64);

/// The id of a workspace, given by the compositor.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct WorkspaceId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

/// A rectangle in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Workspace {
    pub id: WorkspaceId,
    /// Absent for a workspace nobody named.
    pub name: Option<String>,
    pub output: Option<String>,
    /// The place of the workspace among the workspaces of its output, counted from 1, as the
    /// compositor numbers them. The id says nothing of it: a workspace moved up keeps its id.
    pub index: u32,
    pub active: bool,
    pub windows: Vec<WindowId>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WindowState {
    pub focused: bool,
    pub fullscreen: bool,
    pub floating: bool,
    pub urgent: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Window {
    pub id: WindowId,
    pub app_id: Option<String>,
    pub title: Option<String>,
    pub workspace: Option<WorkspaceId>,
    pub output: Option<String>,
    pub geometry: Option<Rect>,
    pub state: WindowState,
    pub pid: Option<u32>,
}

/// A video mode of an output; the refresh rate in millihertz.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    pub refresh_millihertz: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Transform {
    #[default]
    Normal,
    Rotate90,
    Rotate180,
    Rotate270,
    Flipped,
    FlippedRotate90,
    FlippedRotate180,
    FlippedRotate270,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Output {
    pub name: String,
    pub make: String,
    pub model: String,
    pub modes: Vec<Mode>,
    pub current: Mode,
    pub scale: f64,
    pub transform: Transform,
    pub position: Point,
    pub enabled: bool,
}

/// What a compositor announces. The first thing on a subscription is the
/// state (ADR-0033); these are the changes after it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum WmEvent {
    WorkspaceChanged {
        workspace: Workspace,
    },
    WindowOpened {
        window: Window,
    },
    WindowClosed {
        id: WindowId,
    },
    WindowFocused {
        id: Option<WindowId>,
    },
    WindowMoved {
        window: Window,
    },
    OutputsChanged {
        outputs: Vec<Output>,
    },
    LayoutChanged {
        workspace: WorkspaceId,
        mode: LayoutMode,
    },
    ConfigReloaded,
}

/// Where the focus goes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "target", content = "id", rename_all = "snake_case")]
pub enum FocusTarget {
    Window(WindowId),
    Workspace(WorkspaceId),
    Output(String),
}

/// What is done to a window. `Fullscreen` and `Float` toggle; the actions that
/// need a capability (`AlwaysOnTop`, `Pip`, `Scratchpad`) toggle too.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum WindowAction {
    Close,
    MoveToWorkspace {
        workspace: WorkspaceId,
    },
    Fullscreen,
    Float,
    /// Moves a floating window to `x`, `y` (absolute, logical pixels on its
    /// output); a tiled window is `input.invalid`.
    MoveFloating {
        x: i32,
        y: i32,
    },
    /// Tiled windows only (a floating one is `input.invalid`): into the
    /// column on the left, or, from a column with more windows, out of it
    /// into a new column on the left. A lone window in the leftmost column
    /// stays.
    ConsumeOrExpelLeft,
    /// The width of the column of a tiled window, a share of the output in
    /// `(0, 1]`; anything else is `input.invalid`.
    SetColumnWidth {
        proportion: f64,
    },
    /// The height of a tiled window in its column, a share of the output in
    /// `(0, 1]`; the others of the column share the rest.
    SetWindowHeight {
        proportion: f64,
    },
    AlwaysOnTop,
    Pip,
    Scratchpad,
}

/// How the windows of a workspace are arranged (04.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LayoutMode {
    Scrolling,
    Tiling,
    Floating,
}

/// The variant of the tiling mode (spec 04.2): master-stack everywhere,
/// dwindle only with the cap `layout.dwindle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum TilingVariant {
    MasterStack,
    Dwindle,
}

/// Options of a layout. A field the compositor does not support is refused
/// with `module.unsupported` (exit code 6), not ignored.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LayoutOpts {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gaps: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub borders: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub columns: Option<u32>,
    /// The share of the master, strictly between 0 and 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ratio: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub master_count: Option<u32>,
    /// Only for the tiling mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<TilingVariant>,
}
