//! The timer: its first pass writes `status.json`, and a locked daemon asks the key source
//! again at every poll, so it opens as soon as the key is there.

use std::time::{Duration, Instant};

use super::support::Sandbox;
use crate::daemon::start;

fn wait_for(what: &str, condition: impl Fn() -> bool) {
    let started = Instant::now();
    while !condition() {
        assert!(started.elapsed() < Duration::from_secs(10), "never: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn the_timer_ticks_and_unlocks_when_the_key_appears() {
    let sandbox = Sandbox::new();
    let key = sandbox.initialize_store(false);
    let running = start(&sandbox.context(), Duration::from_millis(30)).expect("starts");
    let status_file = sandbox.runtime().join("status.json");

    wait_for("status.json from the first tick", || status_file.exists());
    let first = std::fs::read_to_string(&status_file).unwrap();
    assert!(first.contains("\"locked\": true"));

    sandbox.store_key(&key);
    wait_for("unlocked by the timer", || {
        std::fs::read_to_string(&status_file).is_ok_and(|text| text.contains("\"locked\": false"))
    });
    running.stop();
}
