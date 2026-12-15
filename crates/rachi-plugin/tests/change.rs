//! `update`, `rollback` and `uninstall` as file transactions (05.3).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rachi_plugin::change;
use rachi_plugin::install::{self, InstallError, Layout, Step};
use rachi_plugin::receipt::{self, ReceiptState};
use rachi_plugin::revision::{self, PlaceState};
use tempfile::TempDir;

struct Machine {
    root: TempDir,
}

impl Machine {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        fs::create_dir_all(root.path().join("plugins")).unwrap();
        fs::create_dir_all(root.path().join("state")).unwrap();
        Self { root }
    }

    fn layout(&self) -> Layout {
        Layout {
            plugins_dir: self.root.path().join("plugins"),
            receipts_dir: self.root.path().join("state"),
            revision_file: self.root.path().join("state/revision.json"),
        }
    }

    fn source(&self, version: &str, body: &str) -> PathBuf {
        let source = self.root.path().join(format!("source-{version}"));
        fs::create_dir_all(&source).unwrap();
        let manifest = format!(
            r#"{{"schemaVersion":1,"id":"a.clock","version":"{version}","api":"1","kinds":["service"]}}"#
        );
        fs::write(source.join("manifest.json"), manifest).unwrap();
        fs::write(source.join("Widget.qml"), body).unwrap();
        source
    }

    fn installed_version(&self) -> Option<String> {
        match receipt::read(&self.layout().receipts_dir, "a.clock") {
            ReceiptState::Valid(found) => Some(found.version),
            _ => None,
        }
    }

    fn body(&self) -> String {
        fs::read_to_string(self.layout().plugins_dir.join("a.clock/Widget.qml")).unwrap()
    }

    fn revision(&self) -> u64 {
        match revision::read(&self.layout().revision_file) {
            PlaceState::Known(found) => found.revision,
            other => panic!("{other:?}"),
        }
    }

    fn files_under(&self, directory: &Path) -> Vec<String> {
        let mut found: Vec<String> = fs::read_dir(directory)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| !name.ends_with(".lock"))
            .collect();
        found.sort();
        found
    }

    fn with_two_versions(&self) {
        install::install(&self.source("1.0.0", "one"), &self.layout()).unwrap();
        change::update(&self.source("2.0.0", "two"), &self.layout()).unwrap();
    }
}

#[test]
fn update_replaces_the_files_keeps_the_old_ones_and_raises_the_revision() {
    let machine = Machine::new();
    install::install(&machine.source("1.0.0", "one"), &machine.layout()).unwrap();
    let before = machine.revision();
    let changed = change::update(&machine.source("2.0.0", "two"), &machine.layout()).unwrap();
    assert_eq!(changed.version.as_deref(), Some("2.0.0"));
    assert_eq!(changed.replaced.as_deref(), Some("1.0.0"));
    assert_eq!(machine.installed_version().as_deref(), Some("2.0.0"));
    assert_eq!(machine.body(), "two");
    assert_eq!(machine.revision(), before + 1);
    let layout = machine.layout();
    assert_eq!(
        fs::read_to_string(layout.previous_dir("a.clock").join("Widget.qml")).unwrap(),
        "one"
    );
    assert!(layout.previous_receipt("a.clock").is_file());
}

#[test]
fn update_to_the_same_version_changes_nothing() {
    let machine = Machine::new();
    install::install(&machine.source("1.0.0", "one"), &machine.layout()).unwrap();
    let before = machine.revision();
    let changed = change::update(&machine.source("1.0.0", "one"), &machine.layout()).unwrap();
    assert!(!changed.changed);
    assert_eq!(machine.revision(), before);
}

#[test]
fn update_of_a_plugin_that_is_not_installed_is_refused() {
    let machine = Machine::new();
    let refused = change::update(&machine.source("1.0.0", "one"), &machine.layout()).unwrap_err();
    assert!(matches!(refused, InstallError::NotInstalled(_)));
    assert_eq!(refused.id(), "plugin.not_installed");
}

#[test]
fn a_fault_at_every_step_of_an_update_leaves_the_old_version_whole() {
    let machine = Machine::new();
    install::install(&machine.source("1.0.0", "one"), &machine.layout()).unwrap();
    let before = machine.revision();
    let layout = machine.layout();
    let tree = |machine: &Machine| {
        (
            machine.files_under(&layout.plugins_dir),
            machine.files_under(&layout.receipts_dir),
        )
    };
    let intact = tree(&machine);
    let steps = [
        Step::Stage(0),
        Step::Stage(1),
        Step::Promote,
        Step::Receipt,
        Step::Revision,
        Step::Commit,
    ];
    for fault in steps {
        let result = change::update_with(&machine.source("2.0.0", "two"), &layout, &mut |step| {
            if step == fault {
                Err(io::Error::other("injected"))
            } else {
                Ok(())
            }
        });
        let Err(InstallError::Failed { step, .. }) = result else {
            panic!("{fault:?}: {result:?}");
        };
        assert_eq!(step, fault);
        assert_eq!(
            machine.installed_version().as_deref(),
            Some("1.0.0"),
            "{fault:?}"
        );
        assert_eq!(machine.body(), "one", "{fault:?}");
        assert_eq!(tree(&machine), intact, "{fault:?}");
        let expected = if fault == Step::Commit {
            before + 1
        } else {
            before
        };
        assert_eq!(machine.revision(), expected, "{fault:?}");
    }
}

#[test]
fn rollback_swaps_with_the_kept_version_and_a_second_one_goes_forward() {
    let machine = Machine::new();
    machine.with_two_versions();
    let before = machine.revision();
    let changed = change::rollback("a.clock", &machine.layout()).unwrap();
    assert_eq!(changed.version.as_deref(), Some("1.0.0"));
    assert_eq!(machine.body(), "one");
    assert_eq!(machine.installed_version().as_deref(), Some("1.0.0"));
    assert_eq!(machine.revision(), before + 1);
    change::rollback("a.clock", &machine.layout()).unwrap();
    assert_eq!(machine.installed_version().as_deref(), Some("2.0.0"));
    assert_eq!(machine.body(), "two");
}

#[test]
fn rollback_without_a_kept_version_is_refused() {
    let machine = Machine::new();
    install::install(&machine.source("1.0.0", "one"), &machine.layout()).unwrap();
    let refused = change::rollback("a.clock", &machine.layout()).unwrap_err();
    assert_eq!(refused.id(), "plugin.no_previous");
    let missing = change::rollback("ghost", &machine.layout()).unwrap_err();
    assert_eq!(missing.id(), "plugin.not_installed");
}

#[test]
fn a_fault_during_rollback_leaves_both_versions_where_they_were() {
    let machine = Machine::new();
    machine.with_two_versions();
    let layout = machine.layout();
    let result = change::rollback_with("a.clock", &layout, &mut |step| {
        if step == Step::Revision {
            Err(io::Error::other("injected"))
        } else {
            Ok(())
        }
    });
    assert!(matches!(result, Err(InstallError::Failed { .. })));
    assert_eq!(machine.body(), "two");
    assert_eq!(
        fs::read_to_string(layout.previous_dir("a.clock").join("Widget.qml")).unwrap(),
        "one"
    );
}

#[test]
fn uninstall_removes_the_plugin_the_receipt_and_the_kept_version() {
    let machine = Machine::new();
    machine.with_two_versions();
    let before = machine.revision();
    let changed = change::uninstall("a.clock", &machine.layout()).unwrap();
    assert_eq!(changed.version, None);
    assert_eq!(changed.replaced.as_deref(), Some("2.0.0"));
    let layout = machine.layout();
    assert_eq!(
        machine.files_under(&layout.plugins_dir),
        Vec::<String>::new()
    );
    assert_eq!(machine.files_under(&layout.receipts_dir), ["revision.json"]);
    assert_eq!(machine.revision(), before + 1);
}

#[test]
fn uninstall_refuses_files_the_receipt_does_not_list() {
    let machine = Machine::new();
    install::install(&machine.source("1.0.0", "one"), &machine.layout()).unwrap();
    fs::write(
        machine.layout().plugins_dir.join("a.clock/mine.txt"),
        "notes",
    )
    .unwrap();
    let refused = change::uninstall("a.clock", &machine.layout()).unwrap_err();
    assert_eq!(refused.id(), "plugin.has_unlisted_files");
    assert_eq!(machine.installed_version().as_deref(), Some("1.0.0"));
    let missing = change::uninstall("ghost", &machine.layout()).unwrap_err();
    assert_eq!(missing.id(), "plugin.not_installed");
}

#[test]
fn a_fault_during_uninstall_leaves_the_plugin_installed() {
    let machine = Machine::new();
    machine.with_two_versions();
    let layout = machine.layout();
    let result = change::uninstall_with("a.clock", &layout, &mut |step| {
        if step == Step::Revision {
            Err(io::Error::other("injected"))
        } else {
            Ok(())
        }
    });
    assert!(matches!(result, Err(InstallError::Failed { .. })));
    assert_eq!(machine.installed_version().as_deref(), Some("2.0.0"));
    assert_eq!(machine.body(), "two");
    assert!(layout.previous_dir("a.clock").is_dir());
}

#[test]
fn a_manifest_with_findings_is_refused_before_any_write() {
    let machine = Machine::new();
    let source = machine.source("1.0.0", "one");
    fs::write(
        source.join("manifest.json"),
        r#"{"schemaVersion":1,"id":"a.clock","version":"1.0.0","api":"1","kinds":["service","shell"],"requires":{"caps":["no.such.cap"]}}"#,
    )
    .unwrap();
    let layout = machine.layout();
    for refused in [
        install::install(&source, &layout).unwrap_err(),
        change::check_install(&source, &layout).unwrap_err(),
        change::update(&source, &layout).unwrap_err(),
    ] {
        assert_eq!(refused.id(), "plugin.manifest_invalid");
        assert_eq!(refused.code(), rachi_agent::ExitCode::ProblemsFound);
        let InstallError::ManifestInvalid(findings) = refused else {
            panic!("{refused:?}");
        };
        assert_eq!(findings.len(), 2);
    }
    assert_eq!(
        machine.files_under(&layout.plugins_dir),
        Vec::<String>::new()
    );
    assert_eq!(
        machine.files_under(&layout.receipts_dir),
        Vec::<String>::new()
    );
}

fn crash_at(target: Step) -> impl FnMut(Step) -> io::Result<()> {
    move |step| {
        if step == target {
            Err(change::Crash::error())
        } else {
            Ok(())
        }
    }
}

fn tree(machine: &Machine) -> (Vec<String>, Vec<String>) {
    let layout = machine.layout();
    (
        machine.files_under(&layout.plugins_dir),
        machine.files_under(&layout.receipts_dir),
    )
}

#[test]
fn update_crash_recovers() {
    let steps = [
        Step::Journal,
        Step::Stage(0),
        Step::Stage(1),
        Step::Promote,
        Step::Receipt,
        Step::Revision,
        Step::Commit,
    ];
    for crash in steps {
        let machine = Machine::new();
        machine.with_two_versions();
        let layout = machine.layout();
        let intact = tree(&machine);
        let before = machine.revision();
        let source = machine.source("3.0.0", "three");
        let result = change::update_with(&source, &layout, &mut crash_at(crash));
        assert!(
            matches!(result, Err(InstallError::Failed { .. })),
            "{crash:?}"
        );
        if crash != Step::Journal {
            assert!(layout.change_journal_path("a.clock").is_file(), "{crash:?}");
            let refused = change::rollback("a.clock", &layout).unwrap_err();
            assert_eq!(refused.id(), "plugin.recovery_pending", "{crash:?}");
        }
        change::recover(&layout, "a.clock").unwrap();
        assert!(!layout.change_journal_path("a.clock").exists(), "{crash:?}");
        if crash == Step::Commit {
            assert_eq!(machine.installed_version().as_deref(), Some("3.0.0"));
            assert_eq!(machine.body(), "three");
            assert_eq!(
                fs::read_to_string(layout.previous_dir("a.clock").join("Widget.qml")).unwrap(),
                "two"
            );
            assert_eq!(machine.files_under(&layout.plugins_dir).len(), 2);
            assert_eq!(machine.revision(), before + 1);
        } else {
            assert_eq!(machine.installed_version().as_deref(), Some("2.0.0"));
            assert_eq!(machine.body(), "two", "{crash:?}");
            assert_eq!(tree(&machine), intact, "{crash:?}");
        }
        assert!(change::recover(&layout, "a.clock").is_ok());
    }
}

#[test]
fn uninstall_crash_recovers() {
    for crash in [Step::Promote, Step::Revision, Step::Commit] {
        let machine = Machine::new();
        machine.with_two_versions();
        let layout = machine.layout();
        let intact = tree(&machine);
        let result = change::uninstall_with("a.clock", &layout, &mut crash_at(crash));
        assert!(
            matches!(result, Err(InstallError::Failed { .. })),
            "{crash:?}"
        );
        change::recover(&layout, "a.clock").unwrap();
        if crash == Step::Commit {
            assert_eq!(machine.installed_version(), None);
            assert_eq!(
                machine.files_under(&layout.plugins_dir),
                Vec::<String>::new()
            );
            assert_eq!(machine.files_under(&layout.receipts_dir), ["revision.json"]);
        } else {
            assert_eq!(machine.installed_version().as_deref(), Some("2.0.0"));
            assert_eq!(tree(&machine), intact, "{crash:?}");
        }
    }
}

#[test]
fn rollback_crash_recovers() {
    for crash in [Step::Promote, Step::Revision] {
        let machine = Machine::new();
        machine.with_two_versions();
        let layout = machine.layout();
        let intact = tree(&machine);
        let result = change::rollback_with("a.clock", &layout, &mut crash_at(crash));
        assert!(matches!(result, Err(InstallError::Failed { .. })));
        change::recover(&layout, "a.clock").unwrap();
        assert_eq!(machine.installed_version().as_deref(), Some("2.0.0"));
        assert_eq!(tree(&machine), intact, "{crash:?}");
    }
}

#[test]
fn update_refuses_an_older_version_unless_downgrade_is_allowed() {
    let machine = Machine::new();
    install::install(&machine.source("2.0.0", "two"), &machine.layout()).unwrap();
    let older = machine.source("1.9.0", "old");
    let layout = machine.layout();
    let refused = change::update(&older, &layout).unwrap_err();
    assert_eq!(refused.id(), "plugin.downgrade_refused");
    assert_eq!(
        change::check_update(&older, &layout).unwrap_err().id(),
        "plugin.downgrade_refused"
    );
    assert_eq!(machine.installed_version().as_deref(), Some("2.0.0"));
    let allowed =
        change::update_with_policy(&older, &layout, change::Downgrade::Allow, &mut |_| Ok(()))
            .unwrap();
    assert_eq!(allowed.version.as_deref(), Some("1.9.0"));
    assert_eq!(machine.body(), "old");
}

#[test]
fn versions_are_ordered_by_their_numbers() {
    use std::cmp::Ordering::{Equal, Greater, Less};
    assert_eq!(change::version_order("1.10.0", "1.9.0"), Some(Greater));
    assert_eq!(change::version_order("1.0", "1.0.0"), Some(Equal));
    assert_eq!(change::version_order("0.3.1", "0.4.0"), Some(Less));
    assert_eq!(change::version_order("1.0.0-rc1", "1.0.0"), Some(Equal));
    assert_eq!(change::version_order("nightly", "1.0.0"), None);
}

const EVIL_QML: &str =
    "import QtQuick\n\nItem {\n    Process {\n        command: [\"id\"]\n    }\n}\n";
const CLEAN_QML: &str = "import QtQuick\n\nItem {}\n";

fn qml_findings(refused: InstallError) -> Vec<String> {
    assert_eq!(refused.id(), "plugin.qml_invalid");
    assert_eq!(refused.code(), rachi_agent::ExitCode::ProblemsFound);
    let details = refused.into_agent_error().details().clone();
    details["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|finding| finding["id"].as_str().unwrap().to_owned())
        .collect()
}

/// ADR-0066 p. 5: a plugin whose QML starts a process is not installed, by install or by update.
#[test]
fn qml_with_findings_is_refused_and_nothing_changes() {
    let machine = Machine::new();
    let layout = machine.layout();
    let evil = machine.source("1.0.0", EVIL_QML);
    for refused in [
        install::install(&evil, &layout).unwrap_err(),
        change::check_install(&evil, &layout).unwrap_err(),
    ] {
        assert_eq!(qml_findings(refused), ["plugin.qml_runtime_boundary"]);
    }
    assert_eq!(
        machine.files_under(&layout.plugins_dir),
        Vec::<String>::new()
    );
    assert_eq!(
        machine.files_under(&layout.receipts_dir),
        Vec::<String>::new()
    );

    // The subject is alive: the same plugin without the process installs; its update is refused.
    install::install(&machine.source("1.0.0", CLEAN_QML), &layout).unwrap();
    let plugins = machine.files_under(&layout.plugins_dir);
    let receipts = machine.files_under(&layout.receipts_dir);
    let evil = machine.source("2.0.0", EVIL_QML);
    for refused in [
        change::update(&evil, &layout).unwrap_err(),
        change::check_update(&evil, &layout).unwrap_err(),
    ] {
        assert_eq!(qml_findings(refused), ["plugin.qml_runtime_boundary"]);
    }
    assert_eq!(machine.installed_version().as_deref(), Some("1.0.0"));
    assert_eq!(machine.body(), CLEAN_QML);
    assert_eq!(machine.files_under(&layout.plugins_dir), plugins);
    assert_eq!(machine.files_under(&layout.receipts_dir), receipts);
    assert_eq!(machine.revision(), 1);
}

/// The source changes after it was looked at and before it is copied: what is checked is the
/// staged copy, the bytes that would be installed.
#[test]
fn the_bytes_checked_are_the_bytes_staged() {
    let machine = Machine::new();
    // Places that do not exist yet: a refusal leaves no directory behind either.
    let layout = Layout {
        plugins_dir: machine.root.path().join("fresh/share/plugins"),
        receipts_dir: machine.root.path().join("fresh/state/plugins"),
        revision_file: machine
            .root
            .path()
            .join("fresh/state/plugins/revision.json"),
    };
    let source = machine.source("1.0.0", CLEAN_QML);
    let mut swap = |step: Step| {
        if matches!(step, Step::Stage(_)) {
            fs::write(source.join("Widget.qml"), EVIL_QML)?;
        }
        Ok(())
    };
    let refused = install::install_with(&source, &layout, &mut swap).unwrap_err();
    assert_eq!(qml_findings(refused), ["plugin.qml_runtime_boundary"]);
    assert!(
        !machine.root.path().join("fresh").exists(),
        "a refused install left something"
    );

    let layout = machine.layout();
    install::install(&machine.source("1.0.0", CLEAN_QML), &layout).unwrap();
    let (plugins, receipts) = (
        machine.files_under(&layout.plugins_dir),
        machine.files_under(&layout.receipts_dir),
    );
    let source = machine.source("2.0.0", CLEAN_QML);
    let mut swap = |step: Step| {
        if matches!(step, Step::Stage(_)) {
            fs::write(source.join("Widget.qml"), EVIL_QML)?;
        }
        Ok(())
    };
    let refused = change::update_with(&source, &layout, &mut swap).unwrap_err();
    assert_eq!(qml_findings(refused), ["plugin.qml_runtime_boundary"]);
    assert_eq!(machine.installed_version().as_deref(), Some("1.0.0"));
    assert_eq!(machine.body(), CLEAN_QML);
    assert_eq!(machine.files_under(&layout.plugins_dir), plugins);
    assert_eq!(machine.files_under(&layout.receipts_dir), receipts);
    assert_eq!(machine.revision(), 1);
}
