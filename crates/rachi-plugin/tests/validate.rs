//! The static rules of `rachi plugin validate` (05.3).

use rachi_plugin::manifest::Manifest;
use rachi_plugin::validate::{FindingId, validate};

const EXAMPLE: &str = include_str!("fixtures/manifest-05-3.json");

fn example() -> Manifest {
    Manifest::parse(EXAMPLE).unwrap()
}

fn ids(manifest: &Manifest) -> Vec<String> {
    validate(manifest)
        .iter()
        .map(|finding| finding.id.name())
        .collect()
}

#[test]
fn the_example_of_05_3_validates_clean() {
    assert!(validate(&example()).is_empty());
}

#[test]
fn validate_rejects_unknown_kind() {
    let mut manifest = example();
    manifest.kinds.push("panel".into());
    let findings = validate(&manifest);
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].id, FindingId::UnknownKind);
    assert_eq!(findings[0].id.name(), "plugin.manifest_unknown_kind");
    assert_eq!(findings[0].evidence, "panel");
}

#[test]
fn validate_rejects_caps_outside_registry() {
    let mut manifest = example();
    manifest.requires.caps.push("shell.teleport".into());
    let findings = validate(&manifest);
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].id, FindingId::UnknownCap);
    assert_eq!(findings[0].evidence, "shell.teleport");
}

#[test]
fn validate_rejects_entrypoint_without_kind() {
    let mut manifest = example();
    manifest.entry_points.desktop_widget = Some("Desk.qml".into());
    let findings = validate(&manifest);
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].id, FindingId::EntryPointWithoutKind);
    assert_eq!(findings[0].evidence, "desktopWidget");
}

#[test]
fn validate_rejects_barwidget_without_priority() {
    let mut manifest = example();
    manifest.bar_widget.as_mut().unwrap().priority = None;
    assert_eq!(
        ids(&manifest),
        ["plugin.manifest_barwidget_without_priority"]
    );
    manifest.bar_widget = None;
    assert_eq!(
        ids(&manifest),
        ["plugin.manifest_barwidget_without_priority"]
    );
}

#[test]
fn validate_rejects_layer_replacement() {
    let mut manifest = example();
    manifest.kinds.push("shell".into());
    let findings = validate(&manifest);
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].id, FindingId::LayerReplacement);
    assert!(findings[0].evidence.contains("module"), "points to modules");
}

#[test]
fn validate_rejects_ungenerable_permission() {
    let mut manifest = example();
    manifest
        .permissions
        .insert("network".into(), vec!["any".into()]);
    manifest
        .permissions
        .get_mut("polkit")
        .unwrap()
        .push("com.other.act".into());
    manifest
        .permissions
        .get_mut("ipc")
        .unwrap()
        .push("Power*".into());
    let findings = validate(&manifest);
    assert!(
        findings
            .iter()
            .all(|finding| finding.id == FindingId::UngenerablePermission)
    );
    let evidence: Vec<_> = findings
        .iter()
        .map(|finding| finding.evidence.as_str())
        .collect();
    assert_eq!(
        evidence,
        ["ipc: Power*", "network", "polkit: com.other.act"]
    );
}
