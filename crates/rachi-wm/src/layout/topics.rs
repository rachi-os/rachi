//! The `layout.*` topics and what they carry.

use serde::{Deserialize, Serialize};

use super::{Action, JournalEntry, TilingAction};
use crate::{LayoutMode, WindowId, WorkspaceId};

/// The name of the service, as in its socket `layout.sock`.
pub const SERVICE: &str = "layout";

/// The event topic: its state is `Vec<WorkspaceMode>`, its events are `WorkspaceMode`.
pub const MODE: &str = "layout.mode";
pub const SET: &str = "layout.set";
pub const GET: &str = "layout.get";
pub const LIST: &str = "layout.list";
pub const JOURNAL: &str = "layout.journal";

pub const ALL: [&str; 5] = [MODE, SET, GET, LIST, JOURNAL];

/// How many journal lines `layout.journal` answers when it is not told.
pub const DEFAULT_JOURNAL_LINES: usize = 50;

/// The mode of one workspace: the state and the event of `layout.mode`, the
/// answer of `layout.set` and `layout.get`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceMode {
    pub workspace: WorkspaceId,
    pub mode: LayoutMode,
}

/// The data of `layout.set`: `{"workspace": 1, "mode": "floating"}`. Without
/// `workspace` the active one is meant; with `dry_run` the request is checked
/// and answered but nothing changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetData {
    #[serde(default)]
    pub workspace: Option<WorkspaceId>,
    pub mode: LayoutMode,
    #[serde(default)]
    pub dry_run: bool,
}

/// The data of `layout.get`: `{"workspace": 1}`; without it the active one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GetData {
    #[serde(default)]
    pub workspace: Option<WorkspaceId>,
}

/// The data of `layout.journal`: `{"last": 20}`, all optional.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalData {
    pub last: Option<usize>,
}

/// An action of the model, as the journal shows it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ActionData {
    SetFloating { window: WindowId, floating: bool },
    MoveFloating { window: WindowId, x: i32, y: i32 },
    ConsumeOrExpelLeft { window: WindowId },
    SetColumnWidth { window: WindowId, proportion: f64 },
    SetWindowHeight { window: WindowId, proportion: f64 },
}

impl From<&Action> for ActionData {
    fn from(action: &Action) -> Self {
        match *action {
            Action::SetFloating { window, floating } => Self::SetFloating { window, floating },
            Action::MoveFloating { window, x, y } => Self::MoveFloating { window, x, y },
            Action::Tile(TilingAction::ConsumeOrExpelLeft { window }) => {
                Self::ConsumeOrExpelLeft { window }
            }
            Action::Tile(TilingAction::SetColumnWidth { window, proportion }) => {
                Self::SetColumnWidth { window, proportion }
            }
            Action::Tile(TilingAction::SetWindowHeight { window, proportion }) => {
                Self::SetWindowHeight { window, proportion }
            }
        }
    }
}

/// One line of `layout.journal`: what was decided, after which event, and why.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JournalLine {
    pub sequence: u64,
    pub event: String,
    pub action: ActionData,
    pub reason: String,
}

impl From<&JournalEntry> for JournalLine {
    fn from(entry: &JournalEntry) -> Self {
        Self {
            sequence: entry.sequence,
            event: entry.event.to_owned(),
            action: ActionData::from(&entry.decision.action),
            reason: entry.decision.reason.clone(),
        }
    }
}
