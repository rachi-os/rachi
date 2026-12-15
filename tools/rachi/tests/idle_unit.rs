//! Lint of the user unit that runs `rachi-idled` (22.1) and of the files that install it. No systemd.

mod common;

use common::idle::{UNIT, repository_file, setting, unit};

#[test]
fn the_unit_runs_rachi_idled() {
    assert_eq!(setting(&unit(), "ExecStart"), ["/usr/bin/rachi-idled"]);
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
fn the_unit_reaches_the_system_bus_and_the_compositor_only() {
    let families = setting(&unit(), "RestrictAddressFamilies");
    assert_eq!(families, ["AF_UNIX"]);
}

#[test]
fn the_package_installs_the_daemon_and_the_unit_and_does_not_enable_it() {
    let files = repository_file("distributions/arch/packaging/files.toml");
    assert!(files.contains(&format!("to = \"/usr/lib/systemd/user/{UNIT}\"")));
    assert!(files.contains("name = \"rachi-idled\""));
    assert!(!files.contains(&format!("{UNIT}.d")));
    assert!(!files.contains(".wants"));
}

/// logind lets the machine sleep once its limit for delay inhibitors is over, locked or not, so
/// the limit the package sets must be longer than `rachi lock` may take.
#[test]
fn logind_waits_for_the_lock_longer_than_rachi_lock_may_take() {
    let files = repository_file("distributions/arch/packaging/files.toml");
    assert!(files.contains("to = \"/usr/lib/systemd/logind.conf.d/50-rachi-lock.conf\""));
    let text = repository_file("distributions/arch/packaging/lock/logind-rachi-lock.conf");
    assert_eq!(text.lines().filter(|line| *line == "[Login]").count(), 1);
    let limit: u64 = setting(&text, "InhibitDelayMaxSec")
        .first()
        .and_then(|value| value.parse().ok())
        .expect("the limit is a number of seconds");
    let help = std::process::Command::new(env!("CARGO_BIN_EXE_rachi"))
        .args(["lock", "--help"])
        .output()
        .expect("rachi runs");
    let help = String::from_utf8_lossy(&help.stdout).into_owned();
    let lock_ms: u64 = help
        .split_once("[default: ")
        .and_then(|(_, rest)| rest.split_once(']'))
        .and_then(|(value, _)| value.parse().ok())
        .unwrap_or_else(|| panic!("`rachi lock --help` names no default wait:\n{help}"));
    assert!(
        limit * 1000 > lock_ms,
        "logind waits {limit} s, `rachi lock` up to {lock_ms} ms"
    );
}
