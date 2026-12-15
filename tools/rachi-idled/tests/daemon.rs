//! The program, started with nothing to connect to: it exits non-zero, so the service manager starts it again.

use std::process::{Command, Stdio};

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
    let bus = std::process::Command::new("dbus-daemon")
        .args(["--session", "--nofork", "--nopidfile", "--print-address"])
        .stdout(Stdio::piped())
        .spawn();
    let mut bus = bus.expect("dbus-daemon is installed");
    let mut address = String::new();
    std::io::BufRead::read_line(
        &mut std::io::BufReader::new(bus.stdout.take().unwrap()),
        &mut address,
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rachi-idled"))
        .env_clear()
        .env("XDG_RUNTIME_DIR", directory.path())
        .env("HOME", directory.path())
        .env("DBUS_SYSTEM_BUS_ADDRESS", address.trim())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let _ = bus.kill();
    let _ = bus.wait();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("compositor"));
}
