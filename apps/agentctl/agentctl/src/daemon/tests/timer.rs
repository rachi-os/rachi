//! The timer: its first pass writes `status.json`, and a locked daemon asks the key source
//! again at the pace of its retry, so it opens as soon as the key is there and not before.

use std::time::{Duration, Instant};

use super::support::Sandbox;
use crate::daemon::{Pace, start};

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
    let running =
        start(&sandbox.context(), Pace::every(Duration::from_millis(30))).expect("starts");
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

#[test]
fn a_locked_daemon_asks_the_key_source_no_oftener_than_its_retry() {
    let sandbox = Sandbox::new();
    let key = sandbox.initialize_store(false);
    let pace = Pace {
        poll: Duration::from_millis(20),
        locked_retry: Duration::from_secs(3600),
    };
    let running = start(&sandbox.context(), pace).expect("starts");
    let status_file = sandbox.runtime().join("status.json");
    wait_for("status.json from the first tick", || status_file.exists());

    sandbox.store_key(&key);
    std::thread::sleep(Duration::from_millis(400));
    let text = std::fs::read_to_string(&status_file).unwrap();
    assert!(
        text.contains("\"locked\": true"),
        "asked again before the retry: {text}"
    );
    running.stop();
}

#[test]
fn the_retry_of_a_locked_key_is_slower_than_the_poll() {
    assert!(crate::daemon::timers::LOCKED_RETRY >= Duration::from_secs(30));
    assert!(crate::daemon::timers::LOCKED_RETRY > crate::daemon::timers::POLL);
}
