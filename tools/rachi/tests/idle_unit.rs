//! Lint of the user unit that runs `rachi-idled` (22.1) and of the files that install it. No systemd.

mod common;

use common::idle::{UNIT, repository_file, setting, unit};

#[test]
fn the_unit_runs_rachi_idled_and_nothing_else_names_an_idle_utility() {
    let text = unit();
    assert_eq!(setting(&text, "ExecStart"), ["/usr/bin/rachi-idled"]);
    assert!(!text.contains("swayidle"));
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
