//! What 05.1 requires of an implementation of the kind `shell`.

use rachi_agent::AgentError;
use rachi_caps::CapSet;

use crate::model::{DesktopUpdate, LauncherResult, Notification, OsdEvent};

pub type Result<T> = std::result::Result<T, AgentError>;

/// The surface of a shell, for the shell of our own and for tests.
///
/// A shell only shows: the notifications, the launcher's results and the
/// indicators come from daemons and are handed in through [`crate::route_topic`];
/// the desktop comes from `wm.*` topics only; commands go through the action
/// registry and `summon`, never through lists of the shell's own.
pub trait ShellHost {
    /// The `shell.<id>` address of the implementation.
    fn id(&self) -> &str;

    /// The `shell.*` capabilities the implementation declares.
    fn caps(&self) -> &CapSet;

    /// Replaces everything shown with the daemon's current notifications.
    fn show_notifications(&self, notifications: &[Notification]) -> Result<()>;

    /// Shows one more notification.
    fn show_notification(&self, notification: &Notification) -> Result<()>;

    /// Asks the notification daemon to dismiss; the shell never deletes history.
    fn dismiss_notification(&self, id: u32) -> Result<()>;

    fn show_launcher_results(&self, query: &str, results: &[LauncherResult]) -> Result<()>;

    fn show_osd(&self, event: &OsdEvent) -> Result<()>;

    fn update_desktop(&self, update: DesktopUpdate) -> Result<()>;

    /// Runs an entry of the action registry; an unknown id is `input.invalid`.
    fn run_action(&self, action_id: &str) -> Result<()>;

    /// `rachi summon <id>`: focus the window of the application, else start it.
    fn summon(&self, app_id: &str) -> Result<()>;
}
