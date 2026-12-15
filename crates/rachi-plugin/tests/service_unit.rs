//! The unit of plugin services (05.3): the template text, the program lookup that keeps a plugin
//! inside its own `service/` directory, and what systemd does with a crashed service.

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;

use rachi_plugin::installed::InstalledPlugin;
use rachi_plugin::manifest::Manifest;
use rachi_plugin::receipt::Receipt;
use rachi_plugin::service::{Refusal, resolve, unit_of};

const TEMPLATE: &str =
    include_str!("../../../distributions/arch/packaging/plugin/rachi-plugin@.service");
const PACKAGING: &str = include_str!("../../../distributions/arch/packaging/files.toml");

fn setting(section: &str, key: &str) -> Vec<String> {
    let mut inside = false;
    let mut found = Vec::new();
    for line in TEMPLATE.lines().map(str::trim) {
        if let Some(header) = line
            .strip_prefix('[')
            .and_then(|text| text.strip_suffix(']'))
        {
            inside = header == section;
        } else if inside
            && !line.starts_with('#')
            && let Some(value) = line
                .strip_prefix(key)
                .and_then(|rest| rest.strip_prefix('='))
        {
            found.push(value.to_owned());
        }
    }
    found
}

#[test]
fn unit_name_is_the_identity_of_the_plugin() {
    assert_eq!(unit_of("rachi.power"), "rachi-plugin@rachi.power.service");
    assert_eq!(
        rachi_plugin::identity::plugin_id_of_unit(&unit_of("rachi.power")).as_deref(),
        Some("rachi.power")
    );
}

#[test]
fn template_runs_the_lookup_not_a_path_and_starts_nothing_by_itself() {
    assert_eq!(
        setting("Service", "ExecStart"),
        ["/usr/bin/rachi plugin run-service %i"]
    );
    assert_eq!(setting("Install", "WantedBy"), ["graphical-session.target"]);
    assert_eq!(setting("Service", "Type"), ["simple"]);
    for key in ["PartOf", "After"] {
        assert_eq!(setting("Unit", key), ["graphical-session.target"]);
    }
}

#[test]
fn template_is_hardened_like_the_other_user_units_and_more() {
    for key in [
        "NoNewPrivileges",
        "PrivateTmp",
        "ProtectKernelTunables",
        "ProtectKernelModules",
        "ProtectControlGroups",
        "RestrictNamespaces",
        "LockPersonality",
        "RestrictRealtime",
    ] {
        assert_eq!(setting("Service", key), ["yes"], "{key}");
    }
    assert_eq!(setting("Service", "ProtectSystem"), ["strict"]);
    assert_eq!(setting("Service", "ProtectHome"), ["read-only"]);
    assert_eq!(setting("Service", "RestrictAddressFamilies"), ["AF_UNIX"]);
    assert_eq!(setting("Service", "SystemCallArchitectures"), ["native"]);
}

/// The runtime directory of the user holds the sockets of the user's service manager, of the
/// session bus and of the compositor: through any of them a plugin service acts as a program that
/// is no plugin (ADR-0041 p. 1). The service sees an empty directory with our own sockets in it.
#[test]
fn template_shows_only_our_sockets_of_the_runtime_directory() {
    assert_eq!(setting("Service", "TemporaryFileSystem"), ["%t:ro"]);
    assert_eq!(setting("Service", "BindReadOnlyPaths"), ["-%t/rachi"]);
}

#[test]
fn package_installs_the_template_and_enables_no_instance() {
    assert!(PACKAGING.contains("to = \"/usr/lib/systemd/user/rachi-plugin@.service\""));
    assert!(!PACKAGING.contains("rachi-plugin@.service.d"));
    assert!(!PACKAGING.contains("rachi-plugin@") || !PACKAGING.contains(".wants"));
}

struct Policy {
    restart: String,
    delay: u64,
    burst: usize,
    interval: u64,
}

impl Policy {
    fn of_template() -> Self {
        let number = |section, key| setting(section, key)[0].parse().unwrap();
        Self {
            restart: setting("Service", "Restart")[0].clone(),
            delay: number("Service", "RestartSec"),
            burst: number("Unit", "StartLimitBurst") as usize,
            interval: number("Unit", "StartLimitIntervalSec"),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum State {
    Running,
    Inactive,
    Failed,
}

/// The restart rules of systemd for one unit, driven by the settings of the real template.
struct FakeUnitRunner {
    policy: Policy,
    starts: Vec<u64>,
    state: State,
}

impl FakeUnitRunner {
    fn start(policy: Policy, now: u64) -> Self {
        Self {
            policy,
            starts: vec![now],
            state: State::Running,
        }
    }

    fn exit(&mut self, now: u64, success: bool) {
        if success || self.policy.restart != "on-failure" {
            self.state = if success {
                State::Inactive
            } else {
                State::Failed
            };
            return;
        }
        let at = now + self.policy.delay;
        let recent = self
            .starts
            .iter()
            .filter(|start| **start + self.policy.interval > at)
            .count();
        if recent >= self.policy.burst {
            self.state = State::Failed;
        } else {
            self.starts.push(at);
            self.state = State::Running;
        }
    }
}

#[test]
fn crashed_service_is_restarted() {
    let mut unit = FakeUnitRunner::start(Policy::of_template(), 0);
    unit.exit(10, false);
    assert_eq!(unit.state, State::Running);
    assert_eq!(unit.starts, [0, 12]);
    unit.exit(20, false);
    assert_eq!(unit.state, State::Running);
}

#[test]
fn clean_exit_is_not_restarted() {
    let mut unit = FakeUnitRunner::start(Policy::of_template(), 0);
    unit.exit(5, true);
    assert_eq!(unit.state, State::Inactive);
    assert_eq!(unit.starts, [0]);
}

#[test]
fn crash_loop_stops_at_the_start_limit() {
    let mut unit = FakeUnitRunner::start(Policy::of_template(), 0);
    for _ in 0..5 {
        let last = *unit.starts.last().unwrap();
        unit.exit(last + 1, false);
    }
    assert_eq!(unit.state, State::Failed);
    assert_eq!(unit.starts.len(), 5);
}

fn plugin(directory: &Path, services: &str) -> InstalledPlugin {
    let text = format!(
        r#"{{"schemaVersion":1,"id":"svc","version":"1.0.0","api":"1","kinds":["service"],"services":{services}}}"#
    );
    fs::write(directory.join("manifest.json"), &text).unwrap();
    let receipt = Receipt::of_directory("svc", "1.0.0", directory, vec!["service".into()]).unwrap();
    InstalledPlugin {
        id: "svc".into(),
        version: "1.0.0".into(),
        directory: directory.to_owned(),
        manifest: Manifest::parse(&text).unwrap(),
        receipt,
    }
}

fn program(directory: &Path, name: &str, mode: u32) {
    let file = directory.join("service").join(name);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "#!/bin/sh\n").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(mode)).unwrap();
}

fn exec(entries: &[&str]) -> String {
    let rows: Vec<String> = entries
        .iter()
        .map(|entry| format!(r#"{{"exec":"{entry}","unit":"user"}}"#))
        .collect();
    format!("[{}]", rows.join(","))
}

#[test]
fn bare_name_and_service_path_both_mean_a_file_under_service() {
    let directory = tempfile::tempdir().unwrap();
    program(directory.path(), "run.sh", 0o755);
    let expected = fs::canonicalize(directory.path().join("service/run.sh")).unwrap();
    for spelled in ["run.sh", "service/run.sh"] {
        let found = resolve(&plugin(directory.path(), &exec(&[spelled]))).unwrap();
        assert_eq!(found, Some(expected.clone()), "{spelled}");
    }
}

#[test]
fn plugin_without_a_service_has_no_program() {
    let directory = tempfile::tempdir().unwrap();
    assert_eq!(resolve(&plugin(directory.path(), "[]")), Ok(None));
}

#[test]
fn a_path_outside_service_is_refused() {
    let directory = tempfile::tempdir().unwrap();
    program(directory.path(), "run.sh", 0o755);
    fs::write(directory.path().join("outside.sh"), "x").unwrap();
    for spelled in ["/usr/bin/true", "../outside.sh", "service/../outside.sh"] {
        let result = resolve(&plugin(directory.path(), &exec(&[spelled])));
        assert!(
            matches!(result, Err(Refusal::Path(_))),
            "{spelled}: {result:?}"
        );
    }
}

#[test]
fn a_file_the_receipt_does_not_list_is_refused() {
    let directory = tempfile::tempdir().unwrap();
    program(directory.path(), "run.sh", 0o755);
    let installed = plugin(directory.path(), &exec(&["late.sh"]));
    program(directory.path(), "late.sh", 0o755);
    assert_eq!(
        resolve(&installed),
        Err(Refusal::NotInReceipt("service/late.sh".into()))
    );
}

#[test]
fn a_symlink_out_of_service_is_refused() {
    let directory = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    program(directory.path(), "link", 0o755);
    let installed = plugin(directory.path(), &exec(&["link"]));
    let target = outside.path().join("evil");
    fs::write(&target, "x").unwrap();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o755)).unwrap();
    fs::remove_file(directory.path().join("service/link")).unwrap();
    symlink(&target, directory.path().join("service/link")).unwrap();
    assert_eq!(
        resolve(&installed),
        Err(Refusal::Escapes("service/link".into()))
    );
}

#[test]
fn a_file_without_the_execute_bit_is_refused() {
    let directory = tempfile::tempdir().unwrap();
    program(directory.path(), "run.sh", 0o644);
    assert_eq!(
        resolve(&plugin(directory.path(), &exec(&["run.sh"]))),
        Err(Refusal::NotExecutable("service/run.sh".into()))
    );
}

#[test]
fn one_user_service_per_plugin() {
    let directory = tempfile::tempdir().unwrap();
    program(directory.path(), "a", 0o755);
    program(directory.path(), "b", 0o755);
    assert_eq!(
        resolve(&plugin(directory.path(), &exec(&["a", "b"]))),
        Err(Refusal::MoreThanOne)
    );
    let system = r#"[{"exec":"a","unit":"system"}]"#;
    assert_eq!(
        resolve(&plugin(directory.path(), system)),
        Err(Refusal::NotAUserUnit("system".into()))
    );
}
