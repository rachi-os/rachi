//! The sleep sequence of `rachi-idled`, run in this process against the world of `rachi lock`: the real
//! `rachi lock`, a FAKE lock process and a FAKE logind. Only the compositor is a fake.

mod common;

use std::time::{Duration, Instant};

use common::idle::{Daemon, SETTINGS, wait_until};
use common::lock::World;
use rachi_idle_core::{Event, Schedule, Stage};

const LOCK_DELAY: Duration = Duration::from_millis(700);
const PATIENCE: Duration = Duration::from_secs(5);
const DAEMON: &str = "rachi-idled";

fn inhibits_of_the_daemon(world: &World) -> usize {
    world
        .seen
        .lock()
        .unwrap()
        .inhibits
        .iter()
        .filter(|call| call[1] == DAEMON)
        .count()
}

fn release_of_the_daemon(world: &World) -> Option<Instant> {
    let found = wait_until(PATIENCE, || {
        world
            .seen
            .lock()
            .unwrap()
            .releases
            .iter()
            .any(|(who, _)| who == DAEMON)
    });
    found
        .then(|| {
            let seen = world.seen.lock().unwrap();
            seen.releases
                .iter()
                .find(|(who, _)| who == DAEMON)
                .map(|(_, moment)| *moment)
        })
        .flatten()
}

fn started(world: &World, lock_timeout_ms: u64) -> Daemon {
    let daemon = Daemon::start(world, lock_timeout_ms);
    assert!(
        wait_until(PATIENCE, || inhibits_of_the_daemon(world) == 1),
        "the daemon did not take its sleep inhibitor"
    );
    daemon
}

#[test]
fn before_sleep_command_waits_for_locked() {
    let world = World::new();
    let daemon = started(&world, 10_000);
    let locking = world.lock_after(LOCK_DELAY);
    world.prepare_for_sleep(true);
    let locked_at = locking.join().unwrap();
    let released = release_of_the_daemon(&world).expect("the inhibitor was never released");
    assert!(released >= locked_at, "the inhibitor went before locked");
    assert_eq!(daemon.lock_exits(), ["0"]);
    assert_eq!(world.systemctl_calls(), ["--user start rachi-lock.service"]);
}

#[test]
fn a_new_inhibitor_is_taken_after_resume_and_the_screens_come_on() {
    let world = World::new();
    let daemon = started(&world, 10_000);
    daemon.send(Event::IdleReached(Stage::ScreensOff));
    assert!(wait_until(PATIENCE, || daemon.screens() == ["off"]));
    let locking = world.lock_after(Duration::from_millis(100));
    world.prepare_for_sleep(true);
    locking.join().unwrap();
    release_of_the_daemon(&world).expect("released");
    world.prepare_for_sleep(false);
    assert!(wait_until(PATIENCE, || inhibits_of_the_daemon(&world) == 2));
    assert!(wait_until(PATIENCE, || daemon.screens() == ["off", "on"]));
}

#[test]
fn a_lock_that_fails_still_releases_the_inhibitor() {
    let world = World::new();
    let daemon = started(&world, 300);
    let asked = Instant::now();
    world.prepare_for_sleep(true);
    let released = release_of_the_daemon(&world).expect("the machine was held awake");
    assert!(released - asked >= Duration::from_millis(300));
    assert!(wait_until(PATIENCE, || daemon.lock_exits() == ["1"]));
}

#[test]
fn the_logind_lock_signal_runs_rachi_lock_and_waits_for_locked() {
    let world = World::new();
    let daemon = started(&world, 10_000);
    let locking = world.lock_after(LOCK_DELAY);
    world.logind_lock();
    let locked_at = locking.join().unwrap();
    assert!(wait_until(PATIENCE, || daemon.lock_exits() == ["0"]));
    assert!(Instant::now() >= locked_at);
    assert_eq!(world.systemctl_calls(), ["--user start rachi-lock.service"]);
}

#[test]
fn the_daemon_arms_the_timeouts_of_the_power_source() {
    let world = World::new();
    let daemon = started(&world, 10_000);
    assert_eq!(
        daemon.armed(),
        [Schedule(vec![
            (Stage::Lock, SETTINGS.ac.lock_s),
            (Stage::ScreensOff, SETTINGS.ac.screen_off_s),
            (Stage::Sleep, SETTINGS.ac.sleep_s),
        ])]
    );
}
