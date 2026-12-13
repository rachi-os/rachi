//! The manifest the distribution ships for `wm.niri` says what the client claims.
//! Read as plain TOML: `rachi-module` is not a dependency of this crate.

use std::fs;
use std::path::Path;

use rachi_wm::CONTRACT_VERSION;
use rachi_wm::bridge::CAPS;

fn manifest() -> toml::Table {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../distributions/arch/packaging/modules/wm/niri.toml");
    fs::read_to_string(path).unwrap().parse().unwrap()
}

#[test]
fn niri_manifest_equals_caps() {
    let manifest = manifest();
    let mut declared: Vec<&str> = manifest["caps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|cap| cap.as_str().unwrap())
        .collect();
    declared.sort_unstable();
    let mut claimed: Vec<&str> = CAPS.iter().map(|cap| cap.name()).collect();
    claimed.sort_unstable();
    assert_eq!(declared, claimed);
}

#[test]
fn niri_manifest_names_the_module_and_the_contract() {
    let manifest = manifest();
    assert_eq!(manifest["id"].as_str(), Some("niri"));
    assert_eq!(manifest["kind"].as_str(), Some("wm"));
    assert_eq!(
        manifest["contract"].as_integer(),
        Some(i64::from(CONTRACT_VERSION))
    );
}
