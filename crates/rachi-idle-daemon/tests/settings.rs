//! `power.toml` as the idle settings: the defaults keep today's values, a change is applied without a restart.

use std::fs;
use std::sync::mpsc;
use std::time::Duration;

use rachi_config::Config;
use rachi_idle_core::{Event, Timeouts};
use rachi_idle_daemon::message::Message;
use rachi_idle_daemon::settings;

fn config(directory: &tempfile::TempDir) -> Config {
    Config::at(directory.path(), directory.path())
}

#[test]
fn without_a_file_the_timeouts_are_todays_values() {
    let directory = tempfile::tempdir().unwrap();
    let now = settings::read(&config(&directory));
    let shipped = Timeouts {
        lock_s: 300,
        screen_off_s: 330,
        sleep_s: 0,
    };
    assert_eq!(now.ac, shipped);
    assert_eq!(now.battery, shipped);
}

#[test]
fn the_file_gives_each_source_its_own_values() {
    let directory = tempfile::tempdir().unwrap();
    fs::write(
        directory.path().join("power.toml"),
        "[battery]\nlock_s = 60\nsleep_s = 900\n",
    )
    .unwrap();
    let now = settings::read(&config(&directory));
    assert_eq!(now.battery.lock_s, 60);
    assert_eq!(now.battery.sleep_s, 900);
    assert_eq!(now.battery.screen_off_s, 330);
    assert_eq!(now.ac.lock_s, 300);
}

#[test]
fn a_broken_file_gives_the_defaults() {
    let directory = tempfile::tempdir().unwrap();
    fs::write(
        directory.path().join("power.toml"),
        "[ac]\nlock_s = \"soon\"\n",
    )
    .unwrap();
    assert_eq!(settings::read(&config(&directory)).ac.lock_s, 300);
}

#[test]
fn a_changed_file_is_posted_without_a_restart() {
    let directory = tempfile::tempdir().unwrap();
    let known = settings::read(&config(&directory));
    let (mailbox, inbox) = mpsc::channel();
    settings::watch(config(&directory), mailbox, known);
    fs::write(directory.path().join("power.toml"), "[ac]\nlock_s = 10\n").unwrap();
    match inbox.recv_timeout(Duration::from_secs(10)).unwrap() {
        Message::Event(Event::SettingsChanged(changed)) => assert_eq!(changed.ac.lock_s, 10),
        other => panic!("{other:?}"),
    }
}
