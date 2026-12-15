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

/// The settings that make the service manager of a user set `NoNewPrivileges` by itself
/// (systemd.exec(5), `NoNewPrivileges=`): it cannot install a system call filter otherwise.
const IMPLY_NO_NEW_PRIVILEGES: [&str; 17] = [
    "NoNewPrivileges",
    "SystemCallFilter",
    "SystemCallArchitectures",
    "SystemCallLog",
    "RestrictAddressFamilies",
    "RestrictNamespaces",
    "RestrictRealtime",
    "RestrictSUIDSGID",
    "PrivateDevices",
    "ProtectKernelTunables",
    "ProtectKernelModules",
    "ProtectKernelLogs",
    "ProtectClock",
    "ProtectHostname",
    "MemoryDenyWriteExecute",
    "LockPersonality",
    "DynamicUser",
];

/// `pam_unix` checks the password of a user who is not root through the setuid helper
/// `unix_chkpwd`. Under `NoNewPrivileges` the helper has no rights, every password is wrong and
/// the session cannot be unlocked (seen in the VM, scenario `lock_client_crash`).
#[test]
fn the_unit_leaves_the_password_helper_its_setuid() {
    let text = unit();
    let set: Vec<&str> = IMPLY_NO_NEW_PRIVILEGES
        .into_iter()
        .filter(|key| !setting(&text, key).is_empty())
        .collect();
    assert!(
        set.is_empty(),
        "these settings turn NoNewPrivileges on in a unit of the user: {set:?}"
    );
}

#[test]
fn the_unit_waits_for_no_network() {
    let text = unit();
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
