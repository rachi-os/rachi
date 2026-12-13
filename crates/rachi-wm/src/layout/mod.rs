//! The layout model that does not know a compositor (04.2, 04.3): the
//! `layouts.toml` file and the pure state that turns window events into
//! layout actions. The runtime (`rachi-layoutd`) feeds it events and maps the
//! actions to its compositor; only `positions` touches a file, through a
//! `Host`.

mod file;
mod floating;
mod journal;
mod positions;
mod switch;
mod tiled;
mod tiling;

pub mod topics;

pub use file::{DEFAULT_MODE, LayoutsToml, WorkspaceLayout};
pub use floating::{
    Action, CASCADE_ORIGIN, CASCADE_STEP, DEFAULT_WINDOW_SIZE, FALLBACK_AREA, State, on_event,
};
pub use journal::{Decision, JOURNAL_CAPACITY, Journal, JournalEntry};
pub use positions::{LoadedPositions, POSITIONS_SCHEMA_VERSION, load_positions, save_positions};
pub use tiling::{DEFAULT_MASTER_RATIO, MasterStack, TilingAction};
