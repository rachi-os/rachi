//! Lint of the user unit that runs `swayidle` (22.1) and of the files that install it. No systemd,
//! no `swayidle`.

mod common;

use common::idle::{UNIT, commands_of, exec_words, repository_file, setting, unit};

const LOCK_COMMAND: &str = "/usr/bin/rachi lock";

#[test]
fn the_unit_runs_swayidle_that_waits_for_its_commands() {
    let words = exec_words();
    assert_eq!(words[0], "/usr/bin/swayidle");
    assert_eq!(
        words[1], "-w",
        "-w goes before the events: swayidle waits for a command to exit"
    );
}

#[test]
fn idle_locks_then_the_screens_go_off_and_come_back() {
    let words = exec_words();
    let timeouts: Vec<(u32, &String)> = words
        .iter()
        .enumerate()
        .filter(|(_, word)| word.as_str() == "timeout")
        .map(|(index, _)| (words[index + 1].parse().unwrap(), &words[index + 2]))
        .collect();
    assert_eq!(timeouts.len(), 2, "lock after idle, screens off after that");
    assert_eq!(timeouts[0].1, LOCK_COMMAND);
    assert!(timeouts[1].1.ends_with("power-off-monitors"));
    assert!(
        timeouts[0].0 < timeouts[1].0,
        "screens go off after the lock"
    );
    assert_eq!(commands_of("resume").len(), 1);
    assert!(commands_of("resume")[0].ends_with("power-on-monitors"));
}

#[test]
fn before_sleep_and_logind_lock_run_rachi_lock() {
    assert_eq!(commands_of("before-sleep"), [LOCK_COMMAND]);
    assert_eq!(commands_of("lock"), [LOCK_COMMAND]);
}

#[test]
fn the_unit_restarts_on_failure_and_follows_the_session() {
    let text = unit();
    assert_eq!(setting(&text, "Restart"), ["on-failure"]);
    assert_eq!(setting(&text, "PartOf"), ["graphical-session.target"]);
    assert_eq!(setting(&text, "After"), ["graphical-session.target"]);
    assert_eq!(setting(&text, "WantedBy"), ["graphical-session.target"]);
    assert_eq!(setting(&text, "Type"), ["simple"]);
}

#[test]
fn the_package_installs_the_unit_and_does_not_enable_it() {
    let files = repository_file("distributions/arch/packaging/files.toml");
    assert!(files.contains(&format!("to = \"/usr/lib/systemd/user/{UNIT}\"")));
    assert!(!files.contains(&format!("{UNIT}.d")));
    assert!(!files.contains(".wants"));
}
