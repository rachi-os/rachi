use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What the `arg` of an action must be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Takes {
    /// No `arg`.
    Nothing,
    /// A whole number from 1: a workspace.
    Index,
    /// A size change: `+10%`, `-2%`, `50%`.
    Change,
}

/// The `arg` of an action.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Arg {
    Number(u32),
    Text(String),
}

impl Arg {
    /// Whether this is a size change such as `+10%`, `-2%` or `50`.
    pub(crate) fn is_change(&self) -> bool {
        let Self::Text(text) = self else {
            return false;
        };
        let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
        let digits = digits.strip_suffix('%').unwrap_or(digits);
        !digits.is_empty() && digits.chars().all(|ch| ch.is_ascii_digit())
    }
}

/// The closed list of actions a bind can run (spec 08.2). The names move to
/// the action registry unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum Action {
    #[serde(rename = "keys.show")]
    KeysShow,
    #[serde(rename = "session.quit")]
    SessionQuit,
    #[serde(rename = "screenshot.area")]
    ScreenshotArea,
    #[serde(rename = "window.close")]
    WindowClose,
    #[serde(rename = "window.fullscreen")]
    WindowFullscreen,
    #[serde(rename = "window.maximize")]
    WindowMaximize,
    #[serde(rename = "window.float")]
    WindowFloat,
    #[serde(rename = "window.tabbed")]
    WindowTabbed,
    #[serde(rename = "focus.left")]
    FocusLeft,
    #[serde(rename = "focus.right")]
    FocusRight,
    #[serde(rename = "focus.up")]
    FocusUp,
    #[serde(rename = "focus.down")]
    FocusDown,
    #[serde(rename = "window.move-left")]
    WindowMoveLeft,
    #[serde(rename = "window.move-right")]
    WindowMoveRight,
    #[serde(rename = "window.move-up")]
    WindowMoveUp,
    #[serde(rename = "window.move-down")]
    WindowMoveDown,
    #[serde(rename = "window.consume-or-expel-left")]
    WindowConsumeOrExpelLeft,
    #[serde(rename = "window.consume-or-expel-right")]
    WindowConsumeOrExpelRight,
    #[serde(rename = "window.width")]
    WindowWidth,
    #[serde(rename = "window.height")]
    WindowHeight,
    #[serde(rename = "monitor.focus-next")]
    MonitorFocusNext,
    #[serde(rename = "monitor.focus-previous")]
    MonitorFocusPrevious,
    #[serde(rename = "window.to-monitor-left")]
    WindowToMonitorLeft,
    #[serde(rename = "window.to-monitor-right")]
    WindowToMonitorRight,
    #[serde(rename = "window.to-monitor-up")]
    WindowToMonitorUp,
    #[serde(rename = "window.to-monitor-down")]
    WindowToMonitorDown,
    #[serde(rename = "workspace.to-monitor-left")]
    WorkspaceToMonitorLeft,
    #[serde(rename = "workspace.to-monitor-right")]
    WorkspaceToMonitorRight,
    #[serde(rename = "workspace.to-monitor-up")]
    WorkspaceToMonitorUp,
    #[serde(rename = "workspace.to-monitor-down")]
    WorkspaceToMonitorDown,
    #[serde(rename = "workspace.focus")]
    WorkspaceFocus,
    #[serde(rename = "window.to-workspace")]
    WindowToWorkspace,
    #[serde(rename = "window.send-to-workspace")]
    WindowSendToWorkspace,
    #[serde(rename = "workspace.next")]
    WorkspaceNext,
    #[serde(rename = "workspace.previous")]
    WorkspacePrevious,
    #[serde(rename = "workspace.last")]
    WorkspaceLast,
}

impl Action {
    /// What the `arg` of this action must be.
    pub fn takes(self) -> Takes {
        match self {
            Self::WorkspaceFocus | Self::WindowToWorkspace | Self::WindowSendToWorkspace => {
                Takes::Index
            }
            Self::WindowWidth | Self::WindowHeight => Takes::Change,
            _ => Takes::Nothing,
        }
    }

    /// The name in the file: `window.close`.
    pub fn name(self) -> String {
        serde_json::to_value(self)
            .ok()
            .and_then(|value| value.as_str().map(str::to_owned))
            .unwrap_or_default()
    }
}
