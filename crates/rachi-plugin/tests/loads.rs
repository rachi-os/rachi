//! What the shell derives from revisions and manifests (05.3).

use rachi_plugin::loads::{qml_entries, revision_key};
use rachi_plugin::manifest::Manifest;
use rachi_plugin::revision::{PlaceState, Revision, Unknown};

fn known(counter: u64) -> PlaceState {
    PlaceState::Known(Revision {
        schema_version: 1,
        revision: counter,
        written_at: 0,
    })
}

#[test]
fn key_follows_each_counter_and_the_trust_in_each_place() {
    let base = revision_key(&[known(1), PlaceState::Absent]);
    assert_eq!(base, revision_key(&[known(1), PlaceState::Absent]));
    assert_ne!(base, revision_key(&[known(2), PlaceState::Absent]));
    assert_ne!(base, revision_key(&[known(1), known(1)]));
    assert_ne!(
        revision_key(&[known(1), known(1)]),
        revision_key(&[known(1), PlaceState::Unknown(Unknown::Newer(9))])
    );
    assert_ne!(
        revision_key(&[known(1), PlaceState::Absent]),
        revision_key(&[PlaceState::Absent, known(1)])
    );
}

#[test]
fn entries_are_the_qml_files_of_the_extension_points() {
    let manifest = Manifest::parse(
        r#"{"schemaVersion":1,"id":"a.b","version":"1.0.0","api":"1","kinds":["bar-widget"],
            "entryPoints":{"settingsPage":"Page.qml","barWidget":"Widget.qml"}}"#,
    )
    .unwrap();
    assert_eq!(
        qml_entries(&manifest),
        [("bar-widget", "Widget.qml"), ("settings-page", "Page.qml")]
    );
}
