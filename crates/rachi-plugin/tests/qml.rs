//! `rachi_plugin::qml::validate_qml`: what the walk of a plugin directory reads, and what it refuses to read.

use std::fs;
use std::path::Path;

use rachi_plugin::qml::{MAX_DEPTH, MAX_ENTRIES, validate_qml};
use rachi_plugin::validate::FindingId;
use rachi_qml_lint::plugin::MAX_FILE_BYTES;
use tempfile::TempDir;

const CLEAN: &str = "import QtQuick\n\nItem {\n}\n";
const EVIL: &str = "import QtQuick\n\nItem {\n    Process {\n    }\n}\n";

fn found(directory: &Path) -> Vec<(FindingId, String)> {
    validate_qml(directory)
        .into_iter()
        .map(|finding| (finding.id, finding.evidence))
        .collect()
}

fn plugin() -> TempDir {
    let directory = TempDir::new().unwrap();
    fs::write(directory.path().join("Widget.qml"), CLEAN).unwrap();
    directory
}

#[test]
fn a_clean_directory_has_no_findings() {
    assert_eq!(found(plugin().path()), []);
}

#[test]
fn every_fixture_plugin_is_read_from_its_own_directory() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/qml");
    let mut evil = 0;
    for entry in fs::read_dir(&fixtures).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let findings = validate_qml(&path);
        if name == "clean" {
            assert_eq!(findings, [], "{name}");
        } else {
            assert!(name.starts_with("evil_"), "{name}");
            assert_eq!(findings.len(), 1, "{name}: {findings:?}");
            evil += 1;
        }
    }
    assert_eq!(evil, 11);
}

#[test]
fn files_in_nested_directories_are_read_and_named_by_their_relative_path() {
    let directory = plugin();
    fs::create_dir_all(directory.path().join("parts/deep")).unwrap();
    fs::write(directory.path().join("parts/deep/Part.qml"), EVIL).unwrap();
    let findings = found(directory.path());
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].0, FindingId::QmlRuntimeBoundary);
    assert!(findings[0].1.starts_with("parts/deep/Part.qml:4: Process:"));
}

#[test]
fn the_extension_is_matched_without_case_and_other_files_are_not_read() {
    let directory = plugin();
    fs::write(directory.path().join("Loud.QML"), EVIL).unwrap();
    fs::write(directory.path().join("notes.txt"), EVIL).unwrap();
    fs::write(directory.path().join("icon.png"), [0xff, 0xfe, 0x00]).unwrap();
    let findings = found(directory.path());
    assert_eq!(findings.len(), 1);
    assert!(findings[0].1.starts_with("Loud.QML:4:"));
}

#[cfg(unix)]
#[test]
fn a_symlink_is_a_finding_and_is_never_followed() {
    use std::os::unix::fs::symlink;
    let outside = TempDir::new().unwrap();
    fs::write(outside.path().join("Evil.qml"), EVIL).unwrap();
    let directory = plugin();
    symlink(
        outside.path().join("Evil.qml"),
        directory.path().join("Link.qml"),
    )
    .unwrap();
    symlink(outside.path(), directory.path().join("linked")).unwrap();
    symlink("/nowhere/at/all", directory.path().join("dangling.js")).unwrap();
    symlink(".", directory.path().join("self")).unwrap();
    assert_eq!(
        found(directory.path()),
        [
            (
                FindingId::FileNotChecked,
                "Link.qml: a symlink, not followed".to_owned()
            ),
            (
                FindingId::FileNotChecked,
                "dangling.js: a symlink, not followed".to_owned()
            ),
            (
                FindingId::FileNotChecked,
                "linked: a symlink, not followed".to_owned()
            ),
            (
                FindingId::FileNotChecked,
                "self: a symlink, not followed".to_owned()
            ),
        ]
    );
}

#[test]
fn a_file_over_the_limit_is_a_finding_and_is_not_read() {
    let directory = plugin();
    let file = fs::File::create(directory.path().join("Huge.qml")).unwrap();
    file.set_len(MAX_FILE_BYTES + 1).unwrap();
    assert_eq!(
        found(directory.path()),
        [(
            FindingId::FileNotChecked,
            format!("Huge.qml: larger than {MAX_FILE_BYTES} bytes")
        )]
    );
    file.set_len(MAX_FILE_BYTES).unwrap();
    assert_eq!(found(directory.path()), []);
}

#[test]
fn a_file_that_is_not_utf8_is_a_finding() {
    let directory = plugin();
    fs::write(directory.path().join("Bytes.qml"), [0x49, 0xff, 0xfe, 0x7b]).unwrap();
    assert_eq!(
        found(directory.path()),
        [(
            FindingId::FileNotChecked,
            "Bytes.qml: not UTF-8 text".to_owned()
        )]
    );
}

#[cfg(unix)]
#[test]
fn an_unreadable_file_and_directory_are_findings() {
    use std::os::unix::fs::PermissionsExt;
    let directory = plugin();
    let file = directory.path().join("Closed.qml");
    let closed = directory.path().join("closed");
    fs::write(&file, CLEAN).unwrap();
    fs::create_dir(&closed).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();
    let findings = found(directory.path());
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o755)).unwrap();
    if fs::read(&file).is_ok() {
        // Root reads everything: nothing to see here.
        return;
    }
    assert_eq!(findings.len(), 2, "{findings:?}");
    assert!(
        findings
            .iter()
            .all(|(id, _)| *id == FindingId::FileNotChecked)
    );
    assert!(findings[0].1.starts_with("Closed.qml: unreadable: "));
    assert!(findings[1].1.starts_with("closed: unreadable: "));
}

#[cfg(unix)]
#[test]
fn a_pipe_named_like_qml_is_a_finding_and_is_not_opened() {
    let directory = plugin();
    let pipe = directory.path().join("Pipe.qml");
    let made = std::process::Command::new("mkfifo").arg(&pipe).status();
    if !made.is_ok_and(|status| status.success()) {
        eprintln!("SKIPPED: mkfifo is not available");
        return;
    }
    assert_eq!(
        found(directory.path()),
        [(
            FindingId::FileNotChecked,
            "Pipe.qml: not a regular file".to_owned()
        )]
    );
}

#[test]
fn a_tree_deeper_than_the_limit_is_a_finding() {
    let directory = plugin();
    let mut path = directory.path().to_path_buf();
    for _ in 0..=MAX_DEPTH {
        path.push("d");
    }
    fs::create_dir_all(&path).unwrap();
    fs::write(path.join("Deep.qml"), EVIL).unwrap();
    let findings = found(directory.path());
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].0, FindingId::FileNotChecked);
    assert!(
        findings[0]
            .1
            .ends_with(&format!("/d: deeper than {MAX_DEPTH} directories"))
    );
}

#[test]
fn more_entries_than_the_limit_is_one_finding() {
    let directory = plugin();
    for index in 0..MAX_ENTRIES {
        fs::write(directory.path().join(format!("f{index:05}.txt")), "").unwrap();
    }
    assert_eq!(
        found(directory.path()),
        [(
            FindingId::FileNotChecked,
            format!(".: more than {MAX_ENTRIES} entries, the rest is not read")
        )]
    );
}

#[test]
fn a_missing_directory_is_a_finding_not_a_panic() {
    let findings = found(Path::new("/nowhere/at/all"));
    assert_eq!(findings.len(), 1);
    assert!(findings[0].1.starts_with(".: unreadable: "));
}
