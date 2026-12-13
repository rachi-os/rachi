//! The `wm.*` topics and what they carry. The payloads of the reads are the
//! return types of the trait, so a change of the trait changes the topic and
//! the test that compares the schemas shows it.

use rachi_agent::output_schema;
use rachi_wm::{
    Caps, Compositor, FocusTarget, LayoutMode, LayoutOpts, Output, Result, Window, WindowAction,
    WindowId, WmEvent, Workspace, WorkspaceId,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The name of the service, as in its socket `wm.sock`.
pub const SERVICE: &str = "wm";

pub const WORKSPACES: &str = "wm.workspaces";
pub const WINDOWS: &str = "wm.windows";
pub const OUTPUTS: &str = "wm.outputs";
pub const CAPS: &str = "wm.caps";

/// The event topic: its state is [`WmState`], its events are `WmEvent`.
pub const EVENT: &str = "wm.event";
pub const FOCUS: &str = "wm.focus";
pub const WINDOW_ACTION: &str = "wm.window_action";
pub const APPLY_LAYOUT: &str = "wm.apply_layout";

pub const ALL: [&str; 8] = [
    WORKSPACES,
    WINDOWS,
    OUTPUTS,
    CAPS,
    EVENT,
    FOCUS,
    WINDOW_ACTION,
    APPLY_LAYOUT,
];

/// The state of `wm.event`, which a subscriber gets before any event.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WmState {
    pub workspaces: Workspaces,
    pub windows: Windows,
    pub outputs: Outputs,
}

impl WmState {
    pub fn of(compositor: &dyn Compositor) -> Result<Self> {
        Ok(Self {
            workspaces: compositor.workspaces()?,
            windows: compositor.windows()?,
            outputs: compositor.outputs()?,
        })
    }
}

/// The data of `wm.window_action`: `{"window": 3, "action": "close"}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WindowActionData {
    pub window: WindowId,
    #[serde(flatten)]
    pub action: WindowAction,
}

/// The data of `wm.apply_layout`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ApplyLayoutData {
    pub workspace: WorkspaceId,
    pub mode: LayoutMode,
    #[serde(default)]
    pub opts: LayoutOpts,
}

/// The answer to `wm.workspaces`: what `Compositor::workspaces` returns.
pub type Workspaces = Vec<Workspace>;
/// The answer to `wm.windows`: what `Compositor::windows` returns.
pub type Windows = Vec<Window>;
/// The answer to `wm.outputs`: what `Compositor::outputs` returns.
pub type Outputs = Vec<Output>;

/// The answer to `wm.caps`: the compositor and what it declares.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WmCaps {
    /// The address of the module, `wm.<id>`.
    pub module: String,
    /// The version of the `wm.*` contract it speaks.
    pub contract: u32,
    /// The registry names of its capabilities, in order.
    pub caps: Vec<String>,
}

impl WmCaps {
    pub fn of(compositor: &dyn Compositor) -> Self {
        let caps: Caps = compositor.caps();
        Self {
            module: compositor.module(),
            contract: compositor.contract(),
            caps: caps.iter().map(|cap| cap.name().to_owned()).collect(),
        }
    }
}

/// The JSON Schemas of the wm topics: answers, request data and the event stream.
pub fn schemas() -> Value {
    let mut schemas = Map::new();
    schemas.insert(WORKSPACES.to_owned(), output_schema::<Workspaces>());
    schemas.insert(WINDOWS.to_owned(), output_schema::<Windows>());
    schemas.insert(OUTPUTS.to_owned(), output_schema::<Outputs>());
    schemas.insert(CAPS.to_owned(), output_schema::<WmCaps>());
    schemas.insert(EVENT.to_owned(), output_schema::<WmEvent>());
    schemas.insert(format!("{EVENT}.state"), output_schema::<WmState>());
    schemas.insert(FOCUS.to_owned(), output_schema::<FocusTarget>());
    schemas.insert(
        WINDOW_ACTION.to_owned(),
        output_schema::<WindowActionData>(),
    );
    schemas.insert(APPLY_LAYOUT.to_owned(), output_schema::<ApplyLayoutData>());
    Value::Object(schemas)
}
