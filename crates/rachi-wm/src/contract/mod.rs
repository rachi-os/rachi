//! The cases every implementation of [`Compositor`] must pass.
//!
//! A case assumes nothing about the windows that are already there, looks
//! only at the windows it made itself and closes them, so the same cases run
//! on the compositor in memory, on a fake niri socket and on a real niri.
//! The cases never call a compositor by name: they ask the [`Fixture`] to
//! open and close windows and to tell what the compositor claims.
//!
//! Group 1 (`reads`) is reads and events; group 2 (`caps`) is both branches
//! of a capability and the contract version.

mod caps;
mod reads;
mod watch;

use rachi_caps::Cap;

use crate::compositor::Compositor;
use crate::model::WindowId;

/// What a case needs besides the compositor: a way to open and close windows
/// as a client would, and what this compositor is expected to claim.
pub trait Fixture {
    fn compositor(&self) -> &dyn Compositor;

    /// Opens a window as a client program does and returns its id once the
    /// compositor lists it. A new window may take the focus.
    fn spawn_window(&self, app_id: &str, title: &str) -> WindowId;

    /// Closes a window made by `spawn_window`.
    fn close_window(&self, id: WindowId);

    /// Makes the reads show what happened outside the compositor object (a
    /// client program, a second connection); nothing to do where the
    /// compositor and the client share their memory.
    fn reload_state(&self);

    /// Whether the compositor is expected to claim `cap`. Cases take the
    /// branch of a capability from here, not from the compositor, so a
    /// compositor that claims more or less than it does is caught.
    fn has(&self, cap: Cap) -> bool {
        self.compositor().caps().has(cap)
    }
}

pub type Case = fn(&dyn Fixture);

/// Every case by its name, in the order `run_all` runs them.
pub const CASES: &[(&str, Case)] = &[
    (
        "workspaces_and_windows_are_listed",
        reads::workspaces_and_windows_are_listed,
    ),
    (
        "a_spawned_window_is_listed_and_opens_an_event",
        reads::a_spawned_window_is_listed_and_opens_an_event,
    ),
    (
        "closing_a_window_sends_closed",
        reads::closing_a_window_sends_closed,
    ),
    (
        "subscribe_gives_state_then_events",
        reads::subscribe_gives_state_then_events,
    ),
    (
        "focus_moves_focus_and_sends_event",
        reads::focus_moves_focus_and_sends_event,
    ),
    (
        "window_action_close_and_move_to_workspace",
        reads::window_action_close_and_move_to_workspace,
    ),
    (
        "apply_layout_without_cap_is_code_6_with_cap_applies",
        caps::apply_layout_without_cap_is_code_6_with_cap_applies,
    ),
    (
        "unsupported_layout_opts_are_code_6",
        caps::unsupported_layout_opts_are_code_6,
    ),
    (
        "window_action_without_cap_is_code_6_or_applies",
        caps::window_action_without_cap_is_code_6_or_applies,
    ),
    (
        "move_floating_moves_a_floating_window",
        caps::move_floating_moves_a_floating_window,
    ),
    (
        "column_actions_arrange_tiled_windows",
        caps::column_actions_arrange_tiled_windows,
    ),
    (
        "session_save_restore_without_titles",
        caps::session_save_restore_without_titles,
    ),
    (
        "contract_version_is_stable",
        caps::contract_version_is_stable,
    ),
];

/// Runs every case against the fixture.
///
/// # Panics
/// When a case does not hold; the message starts with the name of the case.
pub fn run_all(fixture: &dyn Fixture) {
    for (_, case) in CASES {
        case(fixture);
    }
}
