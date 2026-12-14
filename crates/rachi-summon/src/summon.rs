//! The choice between focusing a window and starting the app, and doing it.

use rachi_agent::AgentError;
use rachi_wm::{Compositor, FocusTarget, Window, WindowId};

use crate::entry::DesktopEntry;
use crate::launch::{Launch, Launcher};

/// What summoning does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Focus(WindowId),
    Start(Launch),
}

/// What happened when an action was carried out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Started {
    Focused(WindowId),
    Process(u32),
}

/// The windows of the session and the way to focus one.
pub trait Desk {
    fn windows(&self) -> Result<Vec<Window>, AgentError>;
    fn focus(&self, window: WindowId) -> Result<(), AgentError>;
}

impl<C: Compositor + ?Sized> Desk for C {
    fn windows(&self) -> Result<Vec<Window>, AgentError> {
        Compositor::windows(self)
    }

    fn focus(&self, window: WindowId) -> Result<(), AgentError> {
        Compositor::focus(self, FocusTarget::Window(window))
    }
}

/// A window belongs to the entry when its app id equals the desktop id (without `.desktop`) or the
/// entry's `StartupWMClass`, ignoring case. Of several, the one with the lowest id.
pub fn window_of(entry: &DesktopEntry, windows: &[Window]) -> Option<WindowId> {
    windows
        .iter()
        .filter(|window| {
            window
                .app_id
                .as_deref()
                .is_some_and(|app_id| entry.owns_app_id(app_id))
        })
        .map(|window| window.id)
        .min()
}

/// A multi-window app is always started again (05.1: «второе окно»); any other app is started
/// again only when `new_window` asks for it.
pub fn plan(
    entry: &DesktopEntry,
    windows: &[Window],
    new_window: bool,
) -> Result<Action, AgentError> {
    if !(new_window || entry.multi_window)
        && let Some(window) = window_of(entry, windows)
    {
        return Ok(Action::Focus(window));
    }
    Ok(Action::Start(entry.launch()?))
}

pub fn perform(
    action: &Action,
    desk: &dyn Desk,
    launcher: &dyn Launcher,
) -> Result<Started, AgentError> {
    match action {
        Action::Focus(window) => desk.focus(*window).map(|()| Started::Focused(*window)),
        Action::Start(launch) => launcher.start(launch).map(Started::Process),
    }
}
