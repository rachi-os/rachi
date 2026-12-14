//! What a plugin asks of the shell host (05.3, "Хост объявляет слоты").

use rachi_caps::{CapSet, shell};
use rachi_plugin::host::{SLOTS, Verdict, compatibility, requirement_of};
use rachi_plugin::manifest::Manifest;

const EXAMPLE: &str = include_str!("fixtures/manifest-05-3.json");
const NORMATIVE: &str = include_str!("fixtures/extension-points-05-3.txt");

fn with_kinds(kinds: &[&str]) -> Manifest {
    let mut manifest = Manifest::parse(EXAMPLE).unwrap();
    manifest.kinds = kinds.iter().map(|kind| (*kind).to_owned()).collect();
    manifest.requires.caps.clear();
    manifest
}

#[test]
fn service_only_plugin_loads_in_none() {
    let manifest = with_kinds(&["service"]);
    assert!(requirement_of(&manifest).is_empty());
    assert_eq!(compatibility(&manifest, &CapSet::new()), Verdict::Loads);
}

#[test]
fn barwidget_needs_slots_bar_qml_host() {
    let manifest = with_kinds(&["bar-widget"]);
    assert_eq!(
        requirement_of(&manifest),
        [SLOTS, shell::BAR, shell::QML_HOST]
    );
    let host = CapSet::of(&[SLOTS, shell::BAR]);
    assert_eq!(
        compatibility(&manifest, &host),
        Verdict::Incompatible {
            missing: vec![shell::QML_HOST]
        }
    );
    let host = host.with(shell::QML_HOST);
    assert_eq!(compatibility(&manifest, &host), Verdict::Loads);
}

#[test]
fn settings_page_needs_no_shell_cap() {
    let manifest = with_kinds(&["settings-page"]);
    assert!(requirement_of(&manifest).is_empty());
    assert_eq!(compatibility(&manifest, &CapSet::new()), Verdict::Loads);
}

#[test]
fn requires_caps_join_the_requirement_of_the_kinds() {
    let mut manifest = with_kinds(&["service"]);
    manifest.requires.caps.push("shell.osd".into());
    assert_eq!(requirement_of(&manifest), [shell::OSD]);
}

#[test]
fn table_matches_normative_list() {
    let mut expected = Vec::new();
    for line in NORMATIVE.lines().filter(|line| !line.starts_with('#')) {
        let (point, caps) = line.split_once(':').unwrap();
        expected.push((
            point.to_owned(),
            caps.split_whitespace()
                .map(str::to_owned)
                .collect::<Vec<_>>(),
        ));
    }
    let table: Vec<_> = rachi_plugin::host::TABLE
        .iter()
        .map(|row| {
            (
                row.point.to_owned(),
                row.caps
                    .iter()
                    .map(|cap| cap.name().to_owned())
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    assert_eq!(table, expected);
}
