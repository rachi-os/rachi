//! The manifest of 05.3 parses, goes back to the same text and refuses what it does not know.

use rachi_plugin::manifest::{Activity, Manifest, schema};

const EXAMPLE: &str = include_str!("fixtures/manifest-05-3.json");

#[test]
fn manifest_example_of_05_3_parses() {
    let manifest = Manifest::parse(EXAMPLE).unwrap();
    assert_eq!(manifest.id, "rachi.power");
    assert_eq!(manifest.kinds, ["bar-widget", "settings-page", "service"]);
    assert_eq!(
        manifest.entry_points.settings_page.as_deref(),
        Some("SettingsPage.qml")
    );
    let widget = manifest.bar_widget.unwrap();
    assert_eq!(
        (widget.priority, widget.activity),
        (Some(50), Some(Activity::Always))
    );
    assert_eq!(manifest.permissions["ipc"], ["power.*"]);
    assert_eq!(manifest.requires.caps, ["shell.osd"]);
}

#[test]
fn manifest_round_trips() {
    let manifest = Manifest::parse(EXAMPLE).unwrap();
    let again = Manifest::parse(&serde_json::to_string(&manifest).unwrap()).unwrap();
    assert_eq!(manifest, again);
}

#[test]
fn a_service_only_manifest_needs_no_other_part() {
    let text = r#"{"schemaVersion":1,"id":"a.b","version":"1","api":"1","kinds":["service"],
        "services":[{"exec":"x","unit":"user"}]}"#;
    let manifest = Manifest::parse(text).unwrap();
    assert!(manifest.bar_widget.is_none() && manifest.requires.caps.is_empty());
}

#[test]
fn an_unknown_field_is_refused() {
    let text = EXAMPLE.replace("\"api\": \"1\",", "\"api\": \"1\", \"requirs\": {},");
    let error = Manifest::parse(&text).unwrap_err();
    assert_eq!(error.id(), "input.invalid");
    assert!(error.to_string().contains("requirs"), "{error}");
}

#[test]
fn broken_json_and_a_missing_field_are_input_invalid() {
    for text in ["{", r#"{"schemaVersion":1}"#, "[]"] {
        assert_eq!(Manifest::parse(text).unwrap_err().id(), "input.invalid");
    }
}

#[test]
fn an_unknown_activity_is_refused() {
    let text = EXAMPLE.replace("\"always\"", "\"sometimes\"");
    assert_eq!(Manifest::parse(&text).unwrap_err().id(), "input.invalid");
}

#[test]
fn the_schema_of_a_manifest_is_stable() {
    insta::assert_json_snapshot!(schema());
}
