//! How an action of the layout model reaches the compositor.
//!
//! `SetFloating` is `window_action(Float)`, which toggles, so it is sent only
//! when the window is not already in the wanted state. `MoveFloating` is
//! `window_action(MoveFloating)`: an absolute position, so it can be repeated.

use rachi_wm::layout::Action;
use rachi_wm::{Compositor, Result, WindowAction};

pub fn apply(compositor: &dyn Compositor, action: &Action) -> Result<()> {
    match *action {
        Action::SetFloating { window, floating } => {
            let current = compositor
                .windows()?
                .into_iter()
                .find(|candidate| candidate.id == window);
            match current {
                Some(found) if found.state.floating != floating => {
                    compositor.window_action(window, WindowAction::Float)
                }
                _ => Ok(()),
            }
        }
        Action::MoveFloating { window, x, y } => {
            compositor.window_action(window, WindowAction::MoveFloating { x, y })
        }
    }
}
