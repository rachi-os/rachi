//! `rachi lock` through the binary, against a FAKE lock process and a FAKE logind on a bus of the
//! test's own. The unit is started by a fake `systemctl`; nothing here touches the real session,
//! the real bus or the screen.

mod common;

use std::time::Duration;

use common::lock::World;
use rachi_agent::ExitCode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};

use common::catalog;

const LOCK_DELAY: Duration = Duration::from_millis(700);

#[test]
fn returns_only_after_locked() {
    let world = World::new();
    let locking = world.lock_after(LOCK_DELAY);
    let output = world.rachi(&["--json"]);
    let returned = std::time::Instant::now();
    let locked_at = locking.join().unwrap();
    let data = assert_json_ok(&output, ExitCode::Ok);
    assert!(
        returned >= locked_at,
        "returned before the lock said locked"
    );
    assert_eq!(data["locked"], true);
    assert_eq!(data["inhibitor"], true);
    assert_eq!(data["dry_run"], false);
    assert_eq!(world.systemctl_calls(), ["--user start rachi-lock.service"]);
}

#[test]
fn inhibitor_released_after_locked() {
    let world = World::new();
    let locking = world.lock_after(LOCK_DELAY);
    let command = std::thread::scope(|scope| {
        let running = scope.spawn(|| world.rachi(&["--json"]));
        std::thread::sleep(LOCK_DELAY / 2);
        assert!(
            !world.released_now(),
            "the inhibitor was let go before locked"
        );
        running.join().unwrap()
    });
    let locked_at = locking.join().unwrap();
    assert_json_ok(&command, ExitCode::Ok);
    let released = world
        .released_at(Duration::from_secs(5))
        .expect("the inhibitor was never released");
    assert!(released >= locked_at, "released before locked");
    let seen = world.seen.lock().unwrap();
    assert_eq!(seen.inhibits.len(), 1);
    assert_eq!(seen.inhibits[0][0], "sleep");
    assert_eq!(seen.inhibits[0][3], "delay");
}

#[test]
fn a_lock_that_never_reports_is_a_timeout_and_the_inhibitor_goes() {
    let world = World::new();
    let output = world.rachi(&["--json", "--timeout-ms", "400"]);
    assert_json_error(&output, &catalog(), "lock.timeout");
    assert!(world.released_at(Duration::from_secs(5)).is_some());
}

#[test]
fn dry_run_starts_and_holds_nothing() {
    let world = World::new();
    let data = assert_json_ok(&world.rachi(&["--json", "--dry-run"]), ExitCode::Ok);
    assert_eq!(data["dry_run"], true);
    assert!(world.systemctl_calls().is_empty());
    assert!(world.seen.lock().unwrap().inhibits.is_empty());
}

#[test]
fn an_already_locked_session_returns_at_once() {
    let world = World::new();
    world.lock_after(Duration::ZERO).join().unwrap();
    let data = assert_json_ok(&world.rachi(&["--json"]), ExitCode::Ok);
    assert_eq!(data["locked"], true);
}

#[test]
fn schema_lock() {
    let sandbox = common::Sandbox::new();
    let document = assert_json_ok(&sandbox.rachi(&["schema", "lock"]), ExitCode::Ok);
    insta::assert_json_snapshot!("schema_lock", document);
}
