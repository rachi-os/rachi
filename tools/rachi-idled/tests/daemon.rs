//! The program, started with nothing to connect to: it exits non-zero, so the service manager starts it again.

use std::process::{Command, Stdio};

#[path = "../../../tests/support/isolation.rs"]
mod isolation;

#[test]
fn without_a_system_bus_the_daemon_exits_with_a_failure() {
    let directory = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rachi-idled"))
        .env_clear()
        .env("XDG_RUNTIME_DIR", directory.path())
        .env("HOME", directory.path())
        .env(
            "DBUS_SYSTEM_BUS_ADDRESS",
            format!("unix:path={}/none", directory.path().display()),
        )
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).starts_with("rachi-idled:"));
}

#[test]
fn without_a_compositor_the_daemon_exits_with_a_failure() {
    let directory = tempfile::tempdir().unwrap();
    let bus = isolation::Bus::start();
    let output = Command::new(env!("CARGO_BIN_EXE_rachi-idled"))
        .env_clear()
        .env("XDG_RUNTIME_DIR", directory.path())
        .env("HOME", directory.path())
        .env("DBUS_SYSTEM_BUS_ADDRESS", &bus.address)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    drop(bus);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("compositor"));
}
