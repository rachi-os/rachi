//! The service of a plugin through the binary (05.3): `enable` starts its user unit, `disable` stops
//! it, `run-service` runs the one program the receipt vouches for. The sandbox has no systemd: the
//! `systemctl --user` calls it is asked are written to `sandbox/systemctl.log`, and nothing runs.

mod common;

use std::fs;
use std::process::Output;

use common::{Sandbox, USER_UID, catalog};
use rachi_agent::ExitCode;
use rachi_agent::testing::{assert_json_error, assert_json_ok};

const ENABLE: &str = "systemctl --user enable --now rachi-plugin@svc.service";
const DISABLE: &str = "systemctl --user disable --now rachi-plugin@svc.service";

impl Sandbox {
    fn systemctl_calls(&self) -> Vec<String> {
        fs::read_to_string(self.root().join("sandbox/systemctl.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }

    fn run_service(&self, id: &str) -> Output {
        self.command(USER_UID, &["plugin", "run-service", id])
            .arg("--json")
            .output()
            .unwrap()
    }
}

#[test]
fn service_only_plugin_works_in_none() {
    let sandbox = Sandbox::new();
    sandbox.install_service_plugin("svc", "run.sh", 0o755);
    assert_eq!(
        sandbox.systemctl_calls(),
        Vec::<String>::new(),
        "install starts nothing"
    );
    let report = assert_json_ok(&sandbox.rachi(&["plugin", "enable", "svc"]), ExitCode::Ok);
    assert_eq!(report["enabled"], true);
    assert_eq!(sandbox.systemctl_calls(), [ENABLE]);
    assert_json_ok(&sandbox.rachi(&["plugin", "disable", "svc"]), ExitCode::Ok);
    assert_eq!(sandbox.systemctl_calls(), [ENABLE, DISABLE]);
}

#[test]
fn none_service_only_plugin_still_runs() {
    let sandbox = Sandbox::new();
    sandbox.install_service_plugin("svc", "service/run.sh", 0o755);
    assert_json_ok(&sandbox.rachi(&["plugin", "enable", "svc"]), ExitCode::Ok);
    let output = sandbox.run_service("svc");
    assert!(output.status.success(), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "ran");
}

#[test]
fn enabling_twice_starts_once_and_a_dry_run_starts_nothing() {
    let sandbox = Sandbox::new();
    sandbox.install_service_plugin("svc", "run.sh", 0o755);
    assert_json_ok(
        &sandbox.rachi(&["plugin", "enable", "svc", "--dry-run"]),
        ExitCode::Ok,
    );
    assert_eq!(sandbox.systemctl_calls(), Vec::<String>::new());
    assert_json_ok(&sandbox.rachi(&["plugin", "enable", "svc"]), ExitCode::Ok);
    assert_json_ok(&sandbox.rachi(&["plugin", "enable", "svc"]), ExitCode::Ok);
    assert_eq!(sandbox.systemctl_calls(), [ENABLE]);
}

#[test]
fn a_plugin_without_a_service_gets_no_unit() {
    let sandbox = Sandbox::new();
    sandbox.install_plugin("plain", "settings-page", "1.0.0");
    assert_json_ok(&sandbox.rachi(&["plugin", "enable", "plain"]), ExitCode::Ok);
    assert_json_ok(
        &sandbox.rachi(&["plugin", "disable", "plain"]),
        ExitCode::Ok,
    );
    assert_eq!(sandbox.systemctl_calls(), Vec::<String>::new());
}

#[test]
fn enable_refuses_a_service_that_cannot_run_and_records_nothing() {
    let sandbox = Sandbox::new();
    sandbox.install_service_plugin("svc", "run.sh", 0o644);
    let output = sandbox.rachi(&["plugin", "enable", "svc"]);
    let envelope = assert_json_error(&output, &catalog(), "plugin.service_refused");
    assert_eq!(envelope.error.details["plugin"], "svc");
    assert!(!sandbox.plugin_enabled_file().exists());
    assert_eq!(sandbox.systemctl_calls(), Vec::<String>::new());
}

#[test]
fn run_service_refuses_a_plugin_that_is_not_enabled() {
    let sandbox = Sandbox::new();
    sandbox.install_service_plugin("svc", "run.sh", 0o755);
    let output = sandbox.run_service("svc");
    assert_json_error(&output, &catalog(), "plugin.service_refused");
}

#[test]
fn run_service_refuses_a_path_outside_service() {
    let sandbox = Sandbox::new();
    sandbox.install_service_plugin("svc", "../manifest.json", 0o755);
    let output = sandbox.run_service("svc");
    assert_json_error(&output, &catalog(), "plugin.service_refused");
}

#[test]
fn a_unit_that_does_not_start_is_not_recorded() {
    let sandbox = Sandbox::new();
    sandbox.install_service_plugin("svc", "run.sh", 0o755);
    sandbox.put("sandbox/systemctl-fails", "");
    let output = sandbox.rachi(&["plugin", "enable", "svc"]);
    assert_json_error(&output, &catalog(), "plugin.service_failed");
    assert!(!sandbox.plugin_enabled_file().exists());
}
