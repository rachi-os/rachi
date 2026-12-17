//! No test or script of this repository may start or reach a service of the machine it runs on. A private
//! `dbus-daemon` with the system's session configuration starts the machine's desktop services when a client
//! asks for one by name, and a Qt program asks (the portal, the accessibility bus); a Qt program with the
//! user's own environment writes into the user's home and talks to the user's session.
//!
//! So: a D-Bus daemon is started only by `tests/support/isolation.rs` (`Bus`), and Quickshell,
//! `qmltestrunner` and a compositor are started only through `isolation::isolate` (Rust) or `isolated_env` of
//! `scripts/lib/isolate.sh` (scripts). This test reads the tests and the scripts and fails on any other
//! start. It reads text and starts nothing.

use std::fs;
use std::path::{Path, PathBuf};

/// The one file that may start a D-Bus daemon.
const BUS_HELPER: &str = "tests/support/isolation.rs";
/// The helper of the scripts.
const SCRIPT_HELPER: &str = "scripts/lib/isolate.sh";
/// This file names the programs it looks for.
const THIS_FILE: &str = "tools/rachi-dev/tests/host_isolation.rs";

/// Scripts that name such a program and start none, each with the reason.
const NAMES_ONLY: &[(&str, &str)] = &[
    (
        "scripts/tests/packaging-test.sh",
        "reads the unit file of the shell and the package lists; the program is text there",
    ),
    (
        "scripts/iso-build.sh",
        "asks pacman for the versions of the packages in the image",
    ),
];

const BUS_PROGRAMS: &[&str] = &[
    "dbus-daemon",
    "dbus-run-session",
    "dbus-launch",
    "dbus-broker-launch",
];

fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn skipped(name: &str) -> bool {
    name.starts_with('.') || name.starts_with("___") || name == "target" || name == "node_modules"
}

fn collect(directory: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if skipped(&name) {
            continue;
        }
        if path.is_dir() {
            collect(&path, found);
        } else {
            found.push(path);
        }
    }
}

/// The code of a line: what is before a comment.
fn code_of(line: &str, comment: &str) -> String {
    let trimmed = line.trim_start();
    if trimmed.starts_with(comment) {
        return String::new();
    }
    line.to_owned()
}

/// How many times a Rust test file starts a Qt program or a compositor.
fn qt_starts_in_rust(text: &str) -> usize {
    text.lines()
        .map(|line| code_of(line, "//"))
        .filter(|line| {
            ["quickshell", "qmltestrunner", "sway"]
                .iter()
                .any(|program| {
                    line.contains(&format!("Command::new(\"{program}\")"))
                        || line.contains(&format!("exec {program} "))
                })
                || line.contains("Command::new(runner)")
        })
        .count()
}

fn bus_starts_in_rust(text: &str) -> usize {
    text.lines()
        .map(|line| code_of(line, "//"))
        .filter(|line| {
            BUS_PROGRAMS
                .iter()
                .any(|program| line.contains(&format!("Command::new(\"{program}\")")))
        })
        .count()
}

/// The findings of one Rust test file.
fn check_rust(relative: &str, text: &str) -> Vec<String> {
    let mut findings = Vec::new();
    if relative != BUS_HELPER && bus_starts_in_rust(text) > 0 {
        findings.push(format!(
            "{relative}: starts a D-Bus daemon itself; use `Bus` of {BUS_HELPER}"
        ));
    }
    let starts = qt_starts_in_rust(text);
    let isolated = text.matches("isolation::isolate(").count();
    if relative != BUS_HELPER && starts > isolated {
        findings.push(format!(
            "{relative}: starts a Qt program or a compositor {starts} time(s) and isolates {isolated}; \
             every start goes through `isolation::isolate` of {BUS_HELPER}"
        ));
    }
    findings
}

/// Whether a line of a script runs one of the programs: its name as a command word followed by an option or
/// a file, not inside the pattern of a `grep` or the list of a `for`.
fn script_line_starts(line: &str) -> bool {
    let line = code_of(line, "#");
    if line.contains("command -v") || line.trim_start().starts_with("for ") {
        return false;
    }
    let runs = |program: &str| {
        [" -", " \"$"]
            .iter()
            .any(|after| line.contains(&format!("{program}{after}")))
    };
    runs("quickshell")
        || runs("qmltestrunner\"")
        || runs("\"$runner\"")
        || runs(" sway")
        || runs(" grim")
}

fn check_script(relative: &str, text: &str) -> Vec<String> {
    let mut findings = Vec::new();
    if NAMES_ONLY.iter().any(|(file, _)| *file == relative) || relative == SCRIPT_HELPER {
        return findings;
    }
    let code: Vec<String> = text.lines().map(|line| code_of(line, "#")).collect();
    if code
        .iter()
        .any(|line| BUS_PROGRAMS.iter().any(|program| line.contains(program)))
    {
        findings.push(format!(
            "{relative}: names a D-Bus daemon; a script starts none (a test that needs a bus is a Rust test with `Bus`)"
        ));
    }
    let starts = text.lines().filter(|line| script_line_starts(line)).count();
    if starts > 0 && !text.contains("isolated_env ") {
        findings.push(format!(
            "{relative}: starts a Qt program or a compositor without `isolated_env` of {SCRIPT_HELPER}"
        ));
    }
    findings
}

fn is_test_code(relative: &str) -> bool {
    relative.contains("/tests/") || relative.starts_with("tests/")
}

fn findings_of(root: &Path) -> Vec<String> {
    let mut files = Vec::new();
    collect(root, &mut files);
    files.sort();
    let mut findings = Vec::new();
    for file in files {
        let relative = file
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .into_owned();
        if relative == THIS_FILE {
            continue;
        }
        let Ok(text) = fs::read_to_string(&file) else {
            continue;
        };
        if relative.ends_with(".rs") && is_test_code(&relative) {
            findings.extend(check_rust(&relative, &text));
        } else if relative.ends_with(".sh")
            && (relative.starts_with("scripts/") || is_test_code(&relative))
        {
            findings.extend(check_script(&relative, &text));
        }
    }
    findings
}

#[test]
fn no_test_or_script_starts_a_bus_or_a_qt_program_outside_the_helpers() {
    let findings = findings_of(&repository_root());
    assert!(findings.is_empty(), "{}", findings.join("\n"));
}

#[test]
fn the_shared_bus_has_no_service_directory_and_the_helpers_point_every_bus_nowhere() {
    let root = repository_root();
    let rust = fs::read_to_string(root.join(BUS_HELPER)).unwrap();
    let script = fs::read_to_string(root.join(SCRIPT_HELPER)).unwrap();
    assert!(
        !rust.contains("--session"),
        "the system's session configuration is never used"
    );
    assert!(!rust.contains("standard_session_servicedirs"));
    assert!(rust.contains("<auth>EXTERNAL</auth>"));
    assert!(rust.contains(".env_clear()"));
    for text in [&rust, &script] {
        for name in [
            "HOME",
            "XDG_RUNTIME_DIR",
            "XDG_CONFIG_HOME",
            "XDG_CACHE_HOME",
            "XDG_DATA_HOME",
            "XDG_STATE_HOME",
            "DBUS_SESSION_BUS_ADDRESS",
            "DBUS_SYSTEM_BUS_ADDRESS",
            "AT_SPI_BUS_ADDRESS",
            "NO_AT_BRIDGE",
            "QT_NO_XDG_DESKTOP_PORTAL",
        ] {
            assert!(text.contains(name), "{name} is set by both helpers");
        }
    }
    assert!(script.contains("env -i "));
}

#[test]
fn the_guard_sees_the_starts_it_is_there_for() {
    let old_bus = "let mut daemon = Command::new(\"dbus-daemon\")\n    .args([\"--session\"]);";
    assert_eq!(check_rust("tools/x/tests/bus.rs", old_bus).len(), 1);
    assert!(check_rust(BUS_HELPER, old_bus).is_empty());
    let bare = "Command::new(\"sh\").args([\"-c\", \"exec quickshell --no-color -p x\"]).spawn();";
    assert_eq!(check_rust("tools/x/tests/shell.rs", bare).len(), 1);
    let isolated = format!("isolation::isolate(&mut command, home);\n{bare}");
    assert!(check_rust("tools/x/tests/shell.rs", &isolated).is_empty());
    let version = format!("{isolated}\nCommand::new(\"quickshell\").arg(\"--version\");");
    assert_eq!(
        check_rust("tools/x/tests/shell.rs", &version).len(),
        1,
        "each start is counted"
    );
    assert!(check_rust("tools/x/tests/shell.rs", "// exec quickshell --no-color").is_empty());

    let script = "timeout 30 quickshell -p \"$config\" &\n";
    assert_eq!(check_script("scripts/tests/x.sh", script).len(), 1);
    let helped = format!("isolated_env \"$work/home\"\n\"${{isolated[@]}}\" {script}");
    assert!(check_script("scripts/tests/x.sh", &helped).is_empty());
    assert_eq!(
        check_script("scripts/x.sh", "\"$runner\" -import qml\n").len(),
        1
    );
    assert_eq!(
        check_script("scripts/x.sh", "env sway -c \"$work/config\" &\n").len(),
        1
    );
    assert_eq!(
        check_script("scripts/x.sh", "dbus-run-session -- true\n").len(),
        1
    );
    assert!(
        check_script(
            "scripts/x.sh",
            "for tool in sway quickshell; do command -v \"$tool\"; done\n"
        )
        .is_empty()
    );
}
