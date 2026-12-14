//! The events of niri, pushed: one stream connection, translated, kept alive
//! across the loss of the socket.

use std::thread;
use std::time::Duration;

use rachi_wm::WmEvent;

use crate::events::Translator;
use crate::socket::NiriSocket;

/// How long to wait before the stream is opened again after it was lost.
pub const RECONNECT_DELAY: Duration = Duration::from_millis(500);

/// Hands every event to `emit` until `emit` says `false`. When the stream is
/// lost (niri restarted, the socket closed) it is opened again after `delay`
/// and niri sends its whole state once more; the translator, which stays,
/// turns that into the difference: windows that vanished are closed, the
/// rest is told only if it changed. `opened` is called each time niri has
/// accepted the stream, so a caller can wait until no event can be missed.
pub fn run(
    socket: &NiriSocket,
    delay: Duration,
    mut opened: impl FnMut(),
    mut emit: impl FnMut(WmEvent) -> bool,
) {
    let mut translator = Translator::new();
    loop {
        if let Ok(mut next) = socket.events() {
            opened();
            while let Ok(event) = next() {
                for told in translator.apply(event) {
                    if !emit(told) {
                        return;
                    }
                }
            }
        }
        thread::sleep(delay);
    }
}
