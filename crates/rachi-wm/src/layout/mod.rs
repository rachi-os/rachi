//! The layout model that does not know a compositor (04.2, 04.3): the
//! `layouts.toml` file and the pure state that turns window events into
//! layout actions. The runtime (`rachi-layoutd`) feeds it events and maps the
//! actions to its compositor; nothing here touches a socket or a file.

mod file;
mod floating;

pub use file::{DEFAULT_MODE, LayoutsToml, WorkspaceLayout};
pub use floating::{
    Action, CASCADE_ORIGIN, CASCADE_STEP, DEFAULT_WINDOW_SIZE, FALLBACK_AREA, State, on_event,
};
