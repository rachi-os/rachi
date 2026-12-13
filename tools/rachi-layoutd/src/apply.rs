//! How an action of the layout model reaches the compositor.
//!
//! `SetFloating` is `window_action(Float)`, which toggles, so it is sent only
//! when the window is not already in the wanted state. `MoveFloating` has no
//! request in the `Compositor` trait (niri has `MoveFloatingWindow`, the
//! contract does not): it is refused with code 6 until the contract grows one.

use rachi_agent::{AgentError, ids};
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
        Action::MoveFloating { .. } => Err(AgentError::new(
            ids::MODULE_UNSUPPORTED,
            format!(
                "{} has no request that moves a floating window",
                compositor.module()
            ),
        )
        .detail("module", compositor.module())),
    }
}
