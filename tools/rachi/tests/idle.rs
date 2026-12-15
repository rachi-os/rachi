//! The command the idle unit runs before sleep, executed against a FAKE lock process and a FAKE
//! logind (the world of `rachi lock`). `swayidle -w` waits for the command to exit
//! (swayidle(1): "-w  Wait for command to finish executing before continuing, has to be passed
//! before the events"), so a command that returns only after `locked` keeps the system awake until
//! the screen is locked.

mod common;

use std::time::{Duration, Instant};

use common::idle::commands_of;
use common::lock::World;

const LOCK_DELAY: Duration = Duration::from_millis(700);

#[test]
fn before_sleep_command_waits_for_locked() {
    let commands = commands_of("before-sleep");
    assert_eq!(commands.len(), 1);
    let world = World::new();
    let locking = world.lock_after(LOCK_DELAY);
    let output = world.shell(&commands[0]);
    let returned = Instant::now();
    let locked_at = locking.join().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        returned >= locked_at,
        "returned before the lock said locked"
    );
    assert_eq!(world.systemctl_calls(), ["--user start rachi-lock.service"]);
    let released = world
        .released_at(Duration::from_secs(5))
        .expect("the inhibitor was never released");
    assert!(released >= locked_at, "the inhibitor went before locked");
}

#[test]
fn the_logind_lock_command_waits_for_locked_too() {
    let commands = commands_of("lock");
    let world = World::new();
    let locking = world.lock_after(LOCK_DELAY);
    let output = world.shell(&commands[0]);
    let returned = Instant::now();
    assert!(returned >= locking.join().unwrap());
    assert!(output.status.success());
}
