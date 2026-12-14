//! The xkb data of the fixture directory (three layouts), never the host's.

use std::path::PathBuf;

use rachi_xkb::{LayoutRef, XkbData, XkbError};

fn fixture() -> XkbData {
    XkbData::new(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixture/root/usr/share/X11/xkb"))
}

fn layout(name: &str) -> LayoutRef<'_> {
    LayoutRef {
        layout: name,
        variant: None,
    }
}

fn keys_of(name: &str, variant: Option<&str>) -> Vec<(String, Vec<String>)> {
    let reference = LayoutRef {
        layout: name,
        variant,
    };
    fixture()
        .preview(&reference)
        .unwrap()
        .keys
        .into_iter()
        .map(|key| (key.key, key.levels))
        .collect()
}

#[test]
fn list_has_layouts_with_their_variants() {
    let layouts = fixture().list().unwrap();
    let names: Vec<_> = layouts.iter().map(|info| info.name.as_str()).collect();
    assert_eq!(names, ["us", "de", "ru"]);
    let russian = &layouts[2];
    assert_eq!(russian.variants.len(), 1);
    assert_eq!(russian.variants[0].name, "phonetic");
}

#[test]
fn preview_of_us_is_stable() {
    insta::assert_json_snapshot!(fixture().preview(&layout("us")).unwrap());
}

#[test]
fn preview_of_ru_follows_includes_and_the_default_section() {
    insta::assert_json_snapshot!(fixture().preview(&layout("ru")).unwrap());
}

#[test]
fn a_variant_overrides_what_it_includes() {
    let intl = keys_of("us", Some("intl"));
    let grave = intl.iter().find(|(key, _)| key == "TLDE").unwrap();
    assert_eq!(grave.1, ["dead_grave", "dead_tilde"]);
    let letter = intl.iter().find(|(key, _)| key == "AD01").unwrap();
    assert_eq!(letter.1, ["q", "Q"]);
}

#[test]
fn a_fourth_level_is_kept() {
    let phonetic = keys_of("ru", Some("phonetic"));
    let key = phonetic.iter().find(|(key, _)| key == "AD03").unwrap();
    assert_eq!(key.1, ["е", "Е", "ё", "Ё"]);
}

#[test]
fn an_unknown_layout_is_named() {
    let error = fixture().check(&[layout("us"), layout("xx")]).unwrap_err();
    assert_eq!(
        error,
        XkbError::UnknownLayout {
            layout: "xx".into()
        }
    );
    assert!(error.to_string().contains("\"xx\""));
}

#[test]
fn an_unknown_variant_is_named() {
    let error = fixture()
        .check(&[LayoutRef {
            layout: "us",
            variant: Some("dvorak"),
        }])
        .unwrap_err();
    assert!(error.to_string().contains("dvorak"));
}

#[test]
fn a_missing_directory_is_unreadable_not_unknown() {
    let error = XkbData::new("/nonexistent-rachi-xkb").list().unwrap_err();
    assert!(matches!(error, XkbError::Unreadable { .. }));
}
