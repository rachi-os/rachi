//! Waiting for the compositor to list a window that was just made.
//!
//! The fixtures read `windows()` and do not subscribe: a second subscription
//! replaces the first (the stream of the case that is watching for the very
//! event), so a fixture that listened for `WindowOpened` would starve its case.

use std::collections::HashSet;
use std::thread;
use std::time::{Duration, Instant};

use rachi_wm::{Compositor, WindowId};

/// How long a window may take to show up.
pub const OPEN_TIMEOUT: Duration = Duration::from_secs(15);
const POLL: Duration = Duration::from_millis(50);

/// The windows that are there before a client is started.
pub struct Before(HashSet<WindowId>);

impl Before {
    pub fn read(compositor: &dyn Compositor) -> Self {
        Self(listed(compositor).into_iter().map(|(id, _)| id).collect())
    }

    /// The id of the window that appeared with `app_id` since.
    ///
    /// # Panics
    /// When none is listed within [`OPEN_TIMEOUT`].
    pub fn wait_for(&self, compositor: &dyn Compositor, app_id: &str) -> WindowId {
        let deadline = Instant::now() + OPEN_TIMEOUT;
        loop {
            let found = listed(compositor).into_iter().find(|(id, window_app)| {
                !self.0.contains(id) && window_app.as_deref() == Some(app_id)
            });
            if let Some((id, _)) = found {
                return id;
            }
            assert!(
                Instant::now() < deadline,
                "no window with app_id {app_id} listed within {OPEN_TIMEOUT:?}"
            );
            thread::sleep(POLL);
        }
    }
}

fn listed(compositor: &dyn Compositor) -> Vec<(WindowId, Option<String>)> {
    compositor
        .windows()
        .expect("the windows of the compositor")
        .into_iter()
        .map(|window| (window.id, window.app_id))
        .collect()
}
