//! Lint of the user units that run `rachi-notifyd` and `rachi-launcherd` (05.1) and of the files that
//! install them, and what enables the notification daemon. No systemd.

use std::fs;
use std::path::PathBuf;

/// The unit, the folder of the layer it lies in, and the program it runs.
const UNITS: [(&str, &str, &str); 2] = [
    ("rachi-notifyd.service", "notify", "rachi-notifyd"),
    ("rachi-launcherd.service", "launcher", "rachi-launcherd"),
];

fn repository_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn repository_file(relative: &str) -> String {
    let path = repository_root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|cause| panic!("{}: {cause}", path.display()))
}

fn unit(folder: &str, name: &str) -> String {
    repository_file(&format!("distributions/arch/packaging/{folder}/{name}"))
}

/// Every value of `key=` outside comments.
fn setting(text: &str, key: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| line.strip_prefix(&format!("{key}=")))
        .map(str::to_owned)
        .collect()
}

#[test]
fn each_unit_runs_its_daemon_and_follows_the_session() {
    for (name, folder, program) in UNITS {
        let text = unit(folder, name);
        assert_eq!(setting(&text, "ExecStart"), [format!("/usr/bin/{program}")]);
        assert_eq!(setting(&text, "Type"), ["simple"], "{name}");
        assert_eq!(setting(&text, "Restart"), ["on-failure"], "{name}");
        assert_eq!(setting(&text, "PartOf"), ["graphical-session.target"]);
        assert_eq!(setting(&text, "WantedBy"), ["rachi-session.target"]);
    }
}

/// Both speak over sockets of the machine only: the session bus and `rachi-ipc`.
#[test]
fn each_unit_has_the_hardening_of_the_other_user_units() {
    for (name, folder, _) in UNITS {
        let text = unit(folder, name);
        for (key, value) in [
            ("NoNewPrivileges", "yes"),
            ("RestrictAddressFamilies", "AF_UNIX"),
            ("LockPersonality", "yes"),
            ("RestrictRealtime", "yes"),
            ("SystemCallArchitectures", "native"),
        ] {
            assert_eq!(setting(&text, key), [value], "{name}: {key}");
        }
    }
}

#[test]
fn the_package_installs_the_daemons_and_the_units_and_enables_neither() {
    let files = repository_file("distributions/arch/packaging/files.toml");
    for (name, folder, program) in UNITS {
        assert!(
            files.contains(&format!("name = \"{program}\"")),
            "{program}"
        );
        assert!(files.contains(&format!("from = \"packaging/{folder}/{name}\"")));
        assert!(files.contains(&format!("to = \"/usr/lib/systemd/user/{name}\"")));
    }
    assert!(!files.contains(".wants"));
    // No activation by the bus: the name `org.freedesktop.Notifications` is taken by the unit that runs.
    assert!(!files.contains("dbus-1/services"));
}

/// The shell draws notifications (T63), so sessions run the daemon: the installer enables it for every user
/// and the live image has it wanted by our session; the launcher daemon waits for its UI (T62).
#[test]
fn sessions_run_the_notification_daemon_and_not_the_launcher_daemon() {
    let plan = repository_file("crates/install-plan/src/plan.rs");
    assert!(
        plan.contains("enable_for_users: owned(SESSION_USER_UNITS)"),
        "the installer enables the shared list of session units"
    );
    let session = repository_file("crates/install-model/src/session.rs");
    let users = session
        .split_once("SESSION_USER_UNITS: &[&str] = &[")
        .and_then(|(_, rest)| rest.split_once("];"))
        .map(|(list, _)| list)
        .unwrap_or_default();
    assert!(users.contains("\"rachi-notifyd.service\""), "{users}");
    assert!(!users.contains("rachi-launcherd"), "{users}");
    let wanted = repository_root().join(
        "distributions/arch/iso/rachios/airootfs/etc/systemd/user/rachi-session.target.wants",
    );
    let link = fs::read_link(wanted.join("rachi-notifyd.service")).unwrap();
    assert_eq!(link.file_name().unwrap(), "rachi-notifyd.service");
    assert!(link.is_absolute(), "{link:?}");
    assert!(link.parent().unwrap().ends_with("systemd/user"), "{link:?}");
    assert!(!wanted.join("rachi-launcherd.service").exists());
}

/// The scripts that build the programs of the package build these two as well.
#[test]
fn the_build_scripts_build_the_daemons() {
    for script in [
        "scripts/vmtest-prebuild.sh",
        "scripts/ci-build-image.sh",
        ".github/workflows/iso.yml",
        "distributions/arch/packaging/rachi/README.md",
    ] {
        let text = repository_file(script);
        for (_, _, program) in UNITS {
            assert!(
                text.contains(&format!("-p {program}")),
                "{script}: {program}"
            );
        }
    }
}
