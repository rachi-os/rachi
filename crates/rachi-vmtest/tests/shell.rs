//! What the live image carries for the shell and the lock screen, asked of
//! the live system itself: the packages, the files of our own packages, the
//! fonts the design tokens name, and that no shell is enabled or running.
//!
//! `boots_to_session` is the first scenario of the contract of the kind
//! `shell` (ADR-0042 p. 6): it has the `shell` axis, so it runs with
//! `shell.rachi` enabled and in the state without a shell. Either way the
//! system reaches a niri session and the tooling answers; the difference is
//! whether Quickshell runs the shell.
//!
//! Needs a test image, QEMU and OVMF, so the scenarios are ignored by default;
//! `scripts/vmtest-live.sh` runs them. Nothing of the working copy goes into
//! the guest: the scenarios are about what the image was built with.

mod common;

use std::time::Duration;

use std::thread::sleep;

use rachi_vmtest::{Agent, ShellKind, vmtest};
use serde_json::Value;

use common::session::{SESSION_USER, Session, in_session, wait_for_session};
use common::{live_machine_of, power_off, shell};

const LIMIT: Duration = Duration::from_secs(60);

/// Quickshell and the Qt 6 modules the QML of `apps/` imports, PAM for the lock.
const SHELL_PACKAGES: [&str; 5] = [
    "quickshell",
    "qt6-declarative",
    "qt6-wayland",
    "qt6-svg",
    "pam",
];
const FONT_PACKAGES: [&str; 5] = [
    "inter-font",
    "ttf-jetbrains-mono",
    "ttf-nerd-fonts-symbols",
    "ttf-nerd-fonts-symbols-mono",
    "noto-fonts",
];
/// The packages of `scripts/build-package.sh`.
const OWN_PACKAGES: [&str; 3] = ["rachi", "rachi-mod-wm-niri", "rachi-mod-shell-rachi"];
/// The stand-ins that stay until what replaces each one is accepted.
const TEMPORARY_PACKAGES: [&str; 6] =
    ["waybar", "fuzzel", "mako", "swaybg", "swaylock", "swayidle"];

/// The families of `design/tokens/typography.json`, fallbacks included.
const FONT_FAMILIES: [&str; 6] = [
    "Inter",
    "JetBrains Mono",
    "Symbols Nerd Font",
    "Symbols Nerd Font Mono",
    "Noto Sans",
    "Noto Sans Mono",
];

/// What the lists of our packages must name, by the end of the path: the
/// places themselves are the distribution's (`files.toml`, the PKGBUILDs).
const PACKAGED: [(&str, &str); 14] = [
    ("rachi", "/bin/rachi"),
    ("rachi", "/bin/rachi-idled"),
    ("rachi", "/bin/rachi-lock-auth"),
    ("rachi", "/bin/rachi-lock-bridge"),
    ("rachi", "/pam.d/rachi-lock"),
    ("rachi", "/systemd/user/rachi-lock.service"),
    ("rachi", "/systemd/user/rachi-idle.service"),
    ("rachi", "/systemd/user/rachi-plugin@.service"),
    ("rachi", "/rachi/lock/shell.qml"),
    ("rachi-mod-wm-niri", "/bin/rachi-niri-bridge"),
    ("rachi-mod-shell-rachi", "/rachi/shell/shell.qml"),
    ("rachi-mod-shell-rachi", "/systemd/user/rachi-shell.service"),
    (
        "rachi-mod-shell-rachi",
        "/rachi/shell/Rachi/Shell/Ipc/qmldir",
    ),
    (
        "rachi-mod-shell-rachi",
        "/rachi/shell/Rachi/Shell/Plugins/qmldir",
    ),
];

/// The QML modules the two configurations import, and the package Qt finds each in.
const QML_MODULES: [(&str, &str); 5] = [
    ("qt6-declarative", "QtQuick"),
    ("qt6-declarative", "QtQuick/Controls"),
    ("quickshell", "Quickshell"),
    ("quickshell", "Quickshell/Io"),
    ("quickshell", "Quickshell/Wayland"),
];

/// What is wrong, or nothing: each line of `script`'s output is one thing wrong.
fn wrong(agent: &mut Agent, script: &str) -> String {
    shell(agent, script, LIMIT).1
}

#[test]
#[ignore = "needs a test image, QEMU and OVMF: scripts/vmtest-live.sh runs it"]
fn shell_packages_present() {
    let (mut scenario, mut agent) = live_machine_of("shell_packages_present", |spec| {
        // Nothing is installed and nothing is drawn: the disk only has to exist.
        spec.disk_gb = 1;
    });

    let packages = [
        &SHELL_PACKAGES[..],
        &FONT_PACKAGES[..],
        &OWN_PACKAGES[..],
        &TEMPORARY_PACKAGES[..],
    ]
    .concat();
    let (_, installed) = shell(
        &mut agent,
        &format!("pacman -Q {} 2>&1", packages.join(" ")),
        LIMIT,
    );
    println!("== packages\n{installed}");
    let missing = wrong(
        &mut agent,
        &format!(
            "for name in {}; do pacman -Qq \"$name\" >/dev/null 2>&1 || echo \"$name\"; done",
            packages.join(" ")
        ),
    );
    assert!(
        missing.is_empty(),
        "the image lacks the packages:\n{missing}"
    );

    // Every file our packages list is on the disk as packaged.
    let (code, damaged) = shell(
        &mut agent,
        &format!("pacman -Qkq {} 2>&1", OWN_PACKAGES.join(" ")),
        LIMIT,
    );
    assert_eq!(
        code,
        Some(0),
        "files of our packages are missing:\n{damaged}"
    );

    // `pacman -Qk` above found every listed file; here the lists name what is expected.
    let mut absent = Vec::new();
    let expected = PACKAGED
        .iter()
        .map(|(package, end)| (*package, (*end).to_owned()))
        .chain(
            QML_MODULES
                .iter()
                .map(|(package, module)| (*package, format!("/qml/{module}/qmldir"))),
        );
    for (package, end) in expected {
        let (_, found) = shell(
            &mut agent,
            &format!(
                "pacman -Qlq {package} 2>/dev/null | grep -F -- '{end}' | grep -c -- '{end}$'"
            ),
            LIMIT,
        );
        if found != "1" {
            absent.push(format!("{package}: …{end} ({found} files)"));
        }
    }
    assert!(
        absent.is_empty(),
        "the packages do not carry:\n{}",
        absent.join("\n")
    );

    let (code, version) = shell(
        &mut agent,
        "QT_QPA_PLATFORM=offscreen quickshell --version 2>&1",
        LIMIT,
    );
    println!("== quickshell\n{version}");
    assert_eq!(code, Some(0), "quickshell does not start:\n{version}");

    for family in FONT_FAMILIES {
        let (_, found) = shell(
            &mut agent,
            &format!("fc-list ':family={family}' family | sort -u | head -n 3"),
            LIMIT,
        );
        if found.is_empty() {
            let (_, every) = shell(&mut agent, "fc-list : family | sort -u", LIMIT);
            panic!("no font of the family {family}; the image has:\n{every}");
        }
    }

    // `none` is a state: the shell is installed, and nothing enables or starts it.
    let listed = agent
        .exec(&["rachi", "module", "list", "--json"])
        .expect("the agent runs rachi");
    let text = listed.stdout_text();
    println!(
        "== rachi module list --json\n{text}{}",
        listed.stderr_text()
    );
    let list: Value = serde_json::from_str(text.trim())
        .unwrap_or_else(|error| panic!("`rachi module list --json` is no JSON ({error}):\n{text}"));
    let modules = list["modules"].as_array().expect("the list has modules");
    let of = |address: &str| {
        modules
            .iter()
            .find(|module| module["address"] == address)
            .unwrap_or_else(|| panic!("the list has no {address}:\n{text}"))
    };
    of("wm.niri");
    assert_eq!(
        of("shell.rachi")["enabled"],
        false,
        "shell.rachi is enabled"
    );
    let enabled_shells: Vec<&Value> = modules
        .iter()
        .filter(|module| {
            module["enabled"] == true
                && module["address"]
                    .as_str()
                    .is_some_and(|address| address.starts_with("shell."))
        })
        .collect();
    assert!(
        enabled_shells.is_empty(),
        "a shell is enabled: {enabled_shells:?}"
    );
    let (_, running) = shell(&mut agent, "pgrep -a -x quickshell", LIMIT);
    assert!(
        running.is_empty(),
        "Quickshell runs with no shell enabled:\n{running}"
    );

    power_off(&mut scenario, agent);
}

/// The unit of `rachi-mod-shell-rachi` that runs the shell.
const SHELL_UNIT: &str = "rachi-shell.service";
/// The end of what the unit runs Quickshell with: the place is the package's.
const SHELL_CONFIGURATION: &str = "/rachi/shell";
/// How long the shell, or its absence, is watched: a process that starts and
/// dies at once is not a running shell.
const WATCHED: Duration = Duration::from_secs(15);
/// The commands of the tooling that must answer whatever the shell is, each
/// with the exit codes that are an answer on a live system (it has no
/// snapshots: `rachi doctor` finds that, code 4).
const TOOLING: [(&str, &[i32]); 3] = [
    ("rachi doctor --json", &[0, 4]),
    ("rachi tx list --json", &[0]),
    ("rachi snap list --json", &[0]),
];

/// The shells `rachi module list` says are enabled.
fn enabled_shells(agent: &mut Agent) -> Vec<String> {
    let (code, text) = shell(agent, "rachi module list --kind shell --json", LIMIT);
    assert_eq!(code, Some(0), "`rachi module list` failed:\n{text}");
    let list: Value = serde_json::from_str(&text)
        .unwrap_or_else(|error| panic!("`rachi module list --json` is no JSON ({error}):\n{text}"));
    list["modules"]
        .as_array()
        .expect("the list has modules")
        .iter()
        .filter(|module| module["enabled"] == true)
        .filter_map(|module| module["address"].as_str().map(str::to_owned))
        .collect()
}

/// The Quickshell processes of the session user, one per line with the command line.
fn quickshell_processes(agent: &mut Agent) -> String {
    shell(
        agent,
        &format!("pgrep -a -u {SESSION_USER} -x quickshell"),
        LIMIT,
    )
    .1
}

/// A command for the user's own service manager.
fn user_manager(agent: &mut Agent, session: &Session, command: &str) -> (Option<i32>, String) {
    let script = format!(
        "{} systemctl --user {command} 2>&1",
        session.as_user_of_the_manager()
    );
    shell(agent, &script, LIMIT)
}

/// Turns `module` on the way a user does: the module through `rachi module
/// enable`, as root, then its unit in the user's session.
fn enable_shell(agent: &mut Agent, session: &Session, module: &str) {
    let (code, said) = shell(
        agent,
        &format!("rachi module enable {module} --json"),
        LIMIT,
    );
    println!("== rachi module enable {module}\n{said}");
    assert_eq!(code, Some(0), "{module} was not enabled:\n{said}");
    let (code, said) = user_manager(agent, session, &format!("enable --now {SHELL_UNIT}"));
    assert_eq!(code, Some(0), "{SHELL_UNIT} was not started:\n{said}");
}

/// The environment of the user manager has the session's display and the
/// compositor's socket: the units of the session (the shell, the lock, the
/// idle daemon) get them from there.
fn assert_manager_knows_the_session(agent: &mut Agent, session: &Session) {
    let (_, environment) = user_manager(agent, session, "show-environment");
    for expected in [
        format!("WAYLAND_DISPLAY={}", session.wayland_display),
        format!("NIRI_SOCKET={}", session.niri_socket),
    ] {
        assert!(
            environment.lines().any(|line| line == expected),
            "the user manager has no {expected}:\n{environment}"
        );
    }
}

#[vmtest(shell = [rachi, none])]
fn boots_to_session(kind: ShellKind) {
    let name = format!("shell_{kind}_boots_to_session");
    let (mut scenario, mut agent) = live_machine_of(&name, |spec| {
        // The compositor needs a 3D card to draw on; the disk is not used.
        spec.accelerated_3d = true;
        spec.disk_gb = 1;
    });
    let session = wait_for_session(&mut agent);
    println!("niri of {SESSION_USER}: {}", session.niri_socket);
    let niri = shell(
        &mut agent,
        &format!("pgrep -u {SESSION_USER} -x niri | head -n 1"),
        LIMIT,
    )
    .1;
    assert_manager_knows_the_session(&mut agent, &session);

    if let Some(module) = kind.module() {
        enable_shell(&mut agent, &session, module);
    }
    let expected: Vec<String> = kind.module().into_iter().map(str::to_owned).collect();
    assert_eq!(
        enabled_shells(&mut agent),
        expected,
        "the enabled shells are not those of shell = {kind}"
    );

    for (command, answers) in TOOLING {
        let (code, said) = shell(&mut agent, &format!("{command} 2>/dev/null"), LIMIT);
        println!("== {command} (code {code:?})\n{said}");
        assert!(
            code.is_some_and(|code| answers.contains(&code)),
            "`{command}` ended with {code:?}, not one of {answers:?}:\n{said}"
        );
        assert!(
            serde_json::from_str::<Value>(&said).is_ok(),
            "`{command}` did not answer with JSON:\n{said}"
        );
    }

    let before = quickshell_processes(&mut agent);
    sleep(WATCHED);
    let after = quickshell_processes(&mut agent);
    let (_, unit) = user_manager(&mut agent, &session, &format!("is-active {SHELL_UNIT}"));
    println!("== {SHELL_UNIT}: {unit}\n== quickshell\n{after}");
    match kind {
        ShellKind::None => {
            assert!(
                before.is_empty() && after.is_empty(),
                "Quickshell runs with no shell enabled:\n{before}\n{after}"
            );
            assert_eq!(unit, "inactive", "{SHELL_UNIT} is not at rest");
        }
        ShellKind::Rachi => {
            let (_, log) = user_manager(&mut agent, &session, &format!("status {SHELL_UNIT}"));
            assert_eq!(unit, "active", "{SHELL_UNIT} does not run:\n{log}");
            assert!(
                !after.is_empty() && before == after,
                "the shell did not stay up for {WATCHED:?}:\n{before}\n--\n{after}\n{log}"
            );
            assert!(
                after
                    .lines()
                    .all(|line| line.ends_with(SHELL_CONFIGURATION)),
                "Quickshell runs something else:\n{after}"
            );
            // The placeholder draws nothing, and it is there: a layer of its own on the output.
            let (_, layers) = in_session(&mut agent, &session, "niri msg --json layers", LIMIT);
            assert!(
                layers.contains("\"rachi-shell\""),
                "the shell has no surface:\n{layers}\n{log}"
            );
        }
    }

    let still = shell(
        &mut agent,
        &format!("pgrep -u {SESSION_USER} -x niri | head -n 1"),
        LIMIT,
    )
    .1;
    assert!(!niri.is_empty() && still == niri, "niri did not stay up");
    power_off(&mut scenario, agent);
}
