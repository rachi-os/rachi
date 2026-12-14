//! Lint of the user unit of the lock and of the files that install it (no systemd involved).

use std::fs;
use std::path::PathBuf;

use rachi_lock_core::topics::UNIT;

fn repository_file(relative: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative);
    fs::read_to_string(&path).unwrap_or_else(|cause| panic!("{}: {cause}", path.display()))
}

fn unit() -> String {
    repository_file(&format!("distributions/arch/packaging/lock/{UNIT}"))
}

fn setting(text: &str, key: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| line.strip_prefix(&format!("{key}=")))
        .map(str::to_owned)
        .collect()
}

#[test]
fn the_unit_restarts_always() {
    assert_eq!(setting(&unit(), "Restart"), ["always"]);
}

#[test]
fn the_unit_runs_quickshell_on_the_installed_directory() {
    let exec = setting(&unit(), "ExecStart");
    assert_eq!(exec.len(), 1);
    let words: Vec<&str> = exec[0].split_whitespace().collect();
    assert_eq!(words[0], "/usr/bin/quickshell");
    let directory = words.last().unwrap();
    let files = repository_file("distributions/arch/packaging/files.toml");
    assert!(
        files.contains(&format!("to = \"{directory}/shell.qml\"")),
        "files.toml does not install shell.qml into {directory}"
    );
}

#[test]
fn the_unit_has_no_network() {
    let text = unit();
    assert_eq!(setting(&text, "RestrictAddressFamilies"), ["AF_UNIX"]);
    let directives: Vec<&str> = text.lines().filter(|line| !line.starts_with('#')).collect();
    assert!(
        directives.iter().all(|line| !line.contains("network")),
        "a unit of the lock waits for no network"
    );
}

#[test]
fn the_package_does_not_enable_the_unit() {
    let text = unit();
    assert!(!text.contains("[Install]"));
    assert!(!text.contains("WantedBy="));
    let files = repository_file("distributions/arch/packaging/files.toml");
    assert!(files.contains(&format!("to = \"/usr/lib/systemd/user/{UNIT}\"")));
    assert!(!files.contains(&format!("{UNIT}.d")));
    assert!(!files.contains(".wants"));
}

#[test]
fn the_qml_the_unit_starts_is_in_the_package_and_names_its_bridge() {
    let files = repository_file("distributions/arch/packaging/files.toml");
    for name in ["shell.qml", "LockHost.qml"] {
        assert!(files.contains(&format!("from = \"../../apps/rachi-lock/{name}\"")));
        repository_file(&format!("apps/rachi-lock/{name}"));
    }
    let host = repository_file("apps/rachi-lock/LockHost.qml");
    assert!(host.contains("\"rachi-lock-bridge\""));
}
