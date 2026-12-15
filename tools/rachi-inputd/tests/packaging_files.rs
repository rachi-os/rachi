//! The unit and the files that install the daemon say what the code says.

use std::path::Path;

use rachi_inputd::service::BUS_NAME;
use rachi_paths::SystemPaths;

fn file(name: &str) -> String {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../distributions/arch/packaging/input")
        .join(name);
    std::fs::read_to_string(directory).unwrap()
}

fn holds(text: &str, line: &str) {
    assert!(
        text.lines().any(|found| found.trim() == line),
        "no line `{line}` in:\n{text}"
    );
}

fn unit() -> String {
    file("rachi-inputd.service")
}

#[test]
fn the_unit_owns_the_bus_name_and_runs_the_binary() {
    holds(&unit(), &format!("BusName={BUS_NAME}"));
    holds(&unit(), "Type=dbus");
    holds(&unit(), "ExecStart=/usr/bin/rachi-inputd");
}

#[test]
fn the_unit_may_write_only_what_the_daemon_writes() {
    let system = SystemPaths::new("/");
    let config = system.input_config();
    let consent = system.input_consent();
    let runtime = system.input_socket();
    let text = unit();
    holds(&text, "ProtectSystem=strict");
    let line = text
        .lines()
        .find_map(|found| found.strip_prefix("ReadWritePaths="))
        .unwrap();
    let mut listed: Vec<&str> = line.split_whitespace().collect();
    let mut wanted: Vec<String> = [&config, &consent, &runtime]
        .iter()
        .map(|path| path.parent().unwrap().display().to_string())
        .collect();
    listed.sort_unstable();
    wanted.sort_unstable();
    assert_eq!(listed, wanted);
}

#[test]
fn the_unit_reaches_input_devices_and_nothing_else() {
    let text = unit();
    holds(&text, "DevicePolicy=closed");
    holds(&text, "DeviceAllow=char-input rw");
    holds(&text, "DeviceAllow=/dev/uinput rw");
    holds(&text, "PrivateNetwork=yes");
    holds(&text, "NoNewPrivileges=yes");
    assert_eq!(text.matches("DeviceAllow=").count(), 2);
}

#[test]
fn the_unit_is_not_enabled_by_the_package() {
    let files = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../distributions/arch/packaging/files.toml"),
    )
    .unwrap();
    assert!(files.contains("packaging/input/rachi-inputd.service"));
    assert!(!files.contains("rachi-inputd.service.d"));
    assert!(!file("rachi-inputd.service").contains("Alias="));
}

/// The gate of plugin rights reads the manifest and the receipt of the calling user's plugin
/// (ADR-0066 p. 2): the homes are visible and never writable, and the one capability kept is the
/// one that lets root read what a user closed to others. Nothing that writes or changes owners.
#[test]
fn the_unit_reads_the_homes_and_writes_none() {
    let text = unit();
    holds(&text, "ProtectHome=read-only");
    holds(&text, "CapabilityBoundingSet=CAP_DAC_READ_SEARCH");
    holds(&text, "NoNewPrivileges=yes");
    holds(&text, "ProtectSystem=strict");
    assert_eq!(text.matches("CapabilityBoundingSet=").count(), 1);
    assert_eq!(text.matches("ProtectHome=").count(), 1);
    assert!(!text.contains("AmbientCapabilities="));
    // The journal of denials is under the state directory the unit already writes.
    let denials = SystemPaths::new("/").plugin_denials_dir();
    let line = text
        .lines()
        .find_map(|found| found.strip_prefix("ReadWritePaths="))
        .unwrap();
    assert!(
        line.split_whitespace()
            .any(|allowed| denials.starts_with(allowed)),
        "{} is not writable by the unit",
        denials.display()
    );
}
