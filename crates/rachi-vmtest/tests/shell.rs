//! What the live image carries for the shell and the lock screen, asked of
//! the live system itself: the packages, the files of our own packages, the
//! fonts the design tokens name, and that no shell is enabled or running.
//!
//! Needs a test image, QEMU and OVMF, so the scenario is ignored by default;
//! `scripts/vmtest-live.sh` runs it. Nothing of the working copy goes into
//! the guest: the scenario is about what the image was built with.

mod common;

use std::time::Duration;

use rachi_vmtest::Agent;
use serde_json::Value;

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
const PACKAGED: [(&str, &str); 13] = [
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
