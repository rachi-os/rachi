//! The `wm.*` topics and what they carry. The payloads of the reads are the
//! return types of the trait, so a change of the trait changes the topic and
//! the test that compares the schemas shows it.

use rachi_agent::output_schema;
use rachi_wm::{Caps, Compositor, Output, Window, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The name of the service, as in its socket `wm.sock`.
pub const SERVICE: &str = "wm";

pub const WORKSPACES: &str = "wm.workspaces";
pub const WINDOWS: &str = "wm.windows";
pub const OUTPUTS: &str = "wm.outputs";
pub const CAPS: &str = "wm.caps";

pub const ALL: [&str; 4] = [WORKSPACES, WINDOWS, OUTPUTS, CAPS];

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

/// The JSON Schemas of the answers, by topic.
pub fn schemas() -> Value {
    let mut schemas = Map::new();
    schemas.insert(WORKSPACES.to_owned(), output_schema::<Workspaces>());
    schemas.insert(WINDOWS.to_owned(), output_schema::<Windows>());
    schemas.insert(OUTPUTS.to_owned(), output_schema::<Outputs>());
    schemas.insert(CAPS.to_owned(), output_schema::<WmCaps>());
    Value::Object(schemas)
}
