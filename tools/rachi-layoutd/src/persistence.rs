//! Remembered positions on disk: loaded at start, saved at most once per
//! tick when the model says they changed.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use rachi_host::{Host, RealHost};
use rachi_wm::layout::{State, load_positions, save_positions};

/// The longest a changed position waits to be written.
pub const SAVE_EVERY: Duration = Duration::from_secs(1);

/// The state, with the positions of `path` in it. The warning of a file that
/// could not be used goes to `warn`; the daemon starts without positions.
pub fn load_into(state: State, path: &Path, warn: impl FnOnce(&str)) -> State {
    match load_positions(&mut RealHost, path) {
        Ok(loaded) => {
            if let Some(warning) = &loaded.warning {
                warn(warning);
            }
            state.with_remembered(loaded.positions)
        }
        Err(cause) => {
            warn(&format!("{}: {cause}", path.display()));
            state
        }
    }
}

/// Writes the positions if they changed since the last call. True when it wrote.
pub fn save_if_changed(state: &Mutex<State>, path: &Path, host: &mut dyn Host) -> bool {
    let positions = {
        let mut state = state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !state.take_positions_changed() {
            return false;
        }
        state.remembered().clone()
    };
    save_positions(host, path, &positions).is_ok()
}

/// Calls [`save_if_changed`] every `every`: so a window dragged all over the
/// screen is one write a second, not one per frame.
pub fn save_in_background(state: Arc<Mutex<State>>, path: PathBuf, every: Duration) {
    let _ = thread::Builder::new()
        .name("layout-positions".to_owned())
        .spawn(move || {
            let mut host = RealHost;
            loop {
                thread::sleep(every);
                save_if_changed(&state, &path, &mut host);
            }
        });
}
