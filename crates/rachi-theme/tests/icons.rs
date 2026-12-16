//! The icon set of the repository (`design/icons/lucide`) and the QML generated from it.

use std::fs;
use std::path::{Path, PathBuf};

use rachi_theme::icons::{load, qml, unlisted};

const SET_FILE: &str = "qml/Rachi/Ui/IconSet.qml";
const REGENERATE: &str =
    "run `cargo test -p rachi-theme --test icons -- --ignored write_generated_icon_set`";

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn set_dir() -> PathBuf {
    repository().join("design/icons/lucide")
}

fn copy_of_the_set() -> tempfile::TempDir {
    let copy = tempfile::tempdir().unwrap();
    for entry in fs::read_dir(set_dir()).unwrap() {
        let entry = entry.unwrap();
        fs::copy(entry.path(), copy.path().join(entry.file_name())).unwrap();
    }
    copy
}

#[test]
fn icon_set_is_pinned_and_holds_only_what_is_listed() {
    let set = load(&set_dir()).unwrap();
    assert_eq!(set.set, "lucide");
    assert_eq!(set.version, "1.93.0");
    assert!(set.notice[0].contains("ISC"), "{:?}", set.notice);
    assert!(set.notice[1].contains("Lucide"), "{:?}", set.notice);
    assert!(set.icons.iter().any(|icon| icon.name == set.missing));
    assert_eq!(unlisted(&set_dir(), &set).unwrap(), Vec::<String>::new());
    let chevron = set
        .icons
        .iter()
        .find(|icon| icon.name == "chevron-right")
        .unwrap();
    assert!(chevron.directional);
    assert!(chevron.svg.starts_with("<svg ") && chevron.svg.ends_with("</svg>"));
    assert!(!chevron.svg.contains('\n'));
    let bell = set.icons.iter().find(|icon| icon.name == "bell").unwrap();
    assert!(!bell.directional);
}

#[test]
fn changed_icon_or_licence_is_refused_with_its_name() {
    let copy = copy_of_the_set();
    let wifi = copy.path().join("wifi.svg");
    let text = fs::read_to_string(&wifi).unwrap();
    fs::write(&wifi, text.replace("M12 20h.01", "M12 21h.01")).unwrap();
    assert_eq!(load(copy.path()).unwrap_err().key(), Some("icons.wifi"));

    let copy = copy_of_the_set();
    fs::write(copy.path().join("LICENSE"), "no licence").unwrap();
    assert_eq!(load(copy.path()).unwrap_err().key(), Some("licence"));

    let copy = copy_of_the_set();
    fs::remove_file(copy.path().join("bell.svg")).unwrap();
    assert!(load(copy.path()).is_err());

    let copy = copy_of_the_set();
    fs::write(copy.path().join("extra.svg"), "<svg/>").unwrap();
    let set = load(copy.path()).unwrap();
    assert_eq!(unlisted(copy.path(), &set).unwrap(), ["extra"]);
}

#[test]
fn icon_set_qml_equals_the_set() {
    let set = load(&set_dir()).unwrap();
    let text = qml(&set);
    assert!(text.contains("ISC License. Copyright (c)"));
    assert!(!text.contains("http:\""));
    let file = fs::read_to_string(repository().join(SET_FILE)).unwrap_or_default();
    assert_eq!(file, text, "{SET_FILE} differs from the set; {REGENERATE}");
}

#[test]
#[ignore = "rewrites the generated QML file of the repository"]
fn write_generated_icon_set() {
    let set = load(&set_dir()).unwrap();
    fs::write(repository().join(SET_FILE), qml(&set)).unwrap();
}
