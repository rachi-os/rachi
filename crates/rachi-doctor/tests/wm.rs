//! The check of the window-manager module against the contract of this system.

use std::path::PathBuf;

use rachi_doctor::checks::{WM_CONTRACT_MISMATCH, WindowManager};
use rachi_doctor::{Check, Context, Finding, Severity};
use rachi_host::FakeHost;
use rachi_paths::SystemPaths;
use rachi_snap::MemSnapshotFs;

fn system() -> SystemPaths {
    SystemPaths::new(PathBuf::from("/fake-root"))
}

fn host(enabled: &[&str], contract: u32) -> FakeHost {
    let list = enabled
        .iter()
        .map(|address| format!("\"{address}\""))
        .collect::<Vec<_>>()
        .join(", ");
    FakeHost::new()
        .with_file(
            system().modules_config(),
            format!("schema = 1\nenabled = [{list}]\n"),
        )
        .with_file(
            system().modules_dir().join("wm/niri.toml"),
            format!("id = \"niri\"\nkind = \"wm\"\ncontract = {contract}\ncaps = []\n"),
        )
}

fn look(host: &FakeHost) -> Vec<Finding> {
    let system = system();
    let fs = MemSnapshotFs::new();
    let mut host = host.clone();
    let mut context = Context::new(&mut host, &system, &fs);
    WindowManager.run(&mut context).expect("the check ran")
}

#[test]
fn an_enabled_wm_module_of_another_contract_is_a_finding() {
    let findings = look(&host(&["wm.niri"], rachi_wm::CONTRACT_VERSION + 1));
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].id, WM_CONTRACT_MISMATCH);
    assert_eq!(findings[0].id, "wm.contract_mismatch");
    assert_eq!(findings[0].severity, Severity::Warning);
    assert!(findings[0].evidence.contains("wm.niri"));
}

#[test]
fn a_module_of_this_contract_or_a_disabled_one_is_silent() {
    assert!(look(&host(&["wm.niri"], rachi_wm::CONTRACT_VERSION)).is_empty());
    assert!(look(&host(&[], rachi_wm::CONTRACT_VERSION + 1)).is_empty());
}
