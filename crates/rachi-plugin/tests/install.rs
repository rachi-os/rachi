//! The install of a plugin as a file transaction (05.3).

use std::fs;
use std::io;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use rachi_agent::ExitCode;
use rachi_plugin::install::{self, InstallError, Journal, Layout, Reason, Step};
use rachi_plugin::receipt::{self, ReceiptState};
use rachi_plugin::revision::{self, PlaceState};
use tempfile::TempDir;

const MANIFEST: &str = include_str!("fixtures/manifest-05-3.json");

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

    fn source(&self) -> PathBuf {
        let source = self.root.path().join("source");
        fs::create_dir_all(source.join("service")).unwrap();
        fs::write(source.join("manifest.json"), MANIFEST).unwrap();
        fs::write(source.join("BarWidget.qml"), "import QtQuick\nItem {}\n").unwrap();
        fs::write(source.join("SettingsPage.qml"), "import QtQuick\nItem {}\n").unwrap();
        fs::write(source.join("settings.schema.json"), "{}").unwrap();
        fs::write(source.join("service/rachi-powerd-user"), "#!/bin/sh\n").unwrap();
        fs::set_permissions(
            source.join("service/rachi-powerd-user"),
            fs::Permissions::from_mode(0o755),
        )
        .unwrap();
        source
    }

    fn tree(&self) -> Vec<String> {
        let mut found = Vec::new();
        walk(self.root.path(), self.root.path(), &mut found);
        found.sort();
        found
    }

    fn tree_without_source(&self) -> Vec<String> {
        self.tree()
            .into_iter()
            .filter(|entry| !entry.starts_with("source"))
            .collect()
    }
}

fn walk(root: &Path, directory: &Path, found: &mut Vec<String>) {
    for entry in fs::read_dir(directory).unwrap().flatten() {
        let path = entry.path();
        found.push(path.strip_prefix(root).unwrap().display().to_string());
        if entry.file_type().unwrap().is_dir() {
            walk(root, &path, found);
        }
    }
}

#[test]
fn install_puts_files_by_content_kind_and_writes_the_receipt_last() {
    let machine = Machine::new();
    let layout = machine.layout();
    let installed = install::install(&machine.source(), &layout).unwrap();
    assert_eq!(installed.id, "rachi.power");
    let directory = layout.plugins_dir.join("rachi.power");
    assert!(directory.join("BarWidget.qml").is_file());
    assert!(directory.join("service/rachi-powerd-user").is_file());
    let mode = fs::metadata(directory.join("service/rachi-powerd-user"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o755);
    let ReceiptState::Valid(receipt) = receipt::read(&layout.receipts_dir, "rachi.power") else {
        panic!("no valid receipt");
    };
    assert_eq!(receipt.files.len(), 5);
    assert_eq!(
        rachi_plugin::installed::check_installed(&directory, &receipt),
        []
    );
}

fn forget_revision(layout: &Layout) {
    for name in ["revision.json", "revision.json.lock"] {
        let _ = fs::remove_file(layout.receipts_dir.join(name));
    }
}

#[test]
fn install_fault_injection_leaves_nothing() {
    let machine = Machine::new();
    let layout = machine.layout();
    let source = machine.source();
    let before = machine.tree();

    let mut steps = Vec::new();
    install::install_with(&source, &layout, &mut |step| {
        steps.push(step);
        Ok(())
    })
    .unwrap();
    assert!(steps.contains(&Step::Journal));
    assert!(steps.contains(&Step::Promote));
    assert!(steps.contains(&Step::Receipt));
    assert!(steps.contains(&Step::Revision));
    assert!(steps.contains(&Step::Commit));
    assert_eq!(
        steps
            .iter()
            .filter(|step| matches!(step, Step::Stage(_)))
            .count(),
        5
    );
    fs::remove_dir_all(layout.plugins_dir.join("rachi.power")).unwrap();
    fs::remove_file(receipt::path_of(&layout.receipts_dir, "rachi.power")).unwrap();
    assert!(matches!(
        revision::read(&layout.revision_file),
        PlaceState::Known(found) if found.revision == 1
    ));
    forget_revision(&layout);
    assert_eq!(machine.tree(), before);

    for fault in &steps {
        let result = install::install_with(&source, &layout, &mut |step| {
            if step == *fault {
                Err(io::Error::other("injected"))
            } else {
                Ok(())
            }
        });
        let error = result.expect_err("the injected fault must fail the install");
        assert!(
            matches!(error, InstallError::Failed { step, .. } if step == *fault),
            "{fault:?}: {error:?}"
        );
        let raised = revision::read(&layout.revision_file);
        assert!(
            matches!(fault, Step::Commit) == matches!(raised, PlaceState::Known(_)),
            "only a fault after the bump leaves a raised counter (an extra invalidation, harmless): {fault:?}"
        );
        forget_revision(&layout);
        assert_eq!(machine.tree(), before, "after a fault at {fault:?}");
    }

    install::install(&source, &layout).unwrap();
}

#[test]
fn recover_rolls_back_a_crashed_install() {
    let machine = Machine::new();
    let layout = machine.layout();
    let before = machine.tree();
    let staging = layout.plugins_dir.join(".rachi.power.staging");
    fs::create_dir_all(staging.join("service")).unwrap();
    fs::write(staging.join("manifest.json"), MANIFEST).unwrap();
    let journal = Journal {
        id: "rachi.power".to_owned(),
        staging,
        plugin_dir: layout.plugins_dir.join("rachi.power"),
    };
    journal.write(&layout).unwrap();
    assert_ne!(machine.tree(), before);
    install::recover(&layout, "rachi.power").unwrap();
    assert_eq!(machine.tree(), before);
}

#[test]
fn recover_keeps_an_install_whose_receipt_was_written() {
    let machine = Machine::new();
    let layout = machine.layout();
    install::install(&machine.source(), &layout).unwrap();
    let after = machine.tree();
    let journal = Journal {
        id: "rachi.power".to_owned(),
        staging: layout.plugins_dir.join(".rachi.power.staging"),
        plugin_dir: layout.plugins_dir.join("rachi.power"),
    };
    journal.write(&layout).unwrap();
    install::recover(&layout, "rachi.power").unwrap();
    assert_eq!(machine.tree(), after);
}

#[test]
fn path_outside_whitelist_is_refused() {
    let outside = TempDir::new().unwrap();
    let absolute = outside.path().join("passwd").display().to_string();
    let cases: [(&str, Reason); 5] = [
        (absolute.as_str(), Reason::Absolute),
        ("../escape.qml", Reason::ParentComponent),
        ("a/../../escape.qml", Reason::ParentComponent),
        ("payload.exe", Reason::UnknownKind),
        ("service/../x.qml", Reason::ParentComponent),
    ];
    for (path, reason) in cases {
        let refusal = install::classify(path).expect_err(path);
        assert_eq!(refusal, reason, "{path}");
    }
    assert!(install::classify("ui/Page.qml").is_ok());
    assert!(install::classify("service/bin/run").is_ok());

    let machine = Machine::new();
    let layout = machine.layout();
    let before = machine.tree();

    let link_source = machine.source();
    symlink(&absolute, link_source.join("link.qml")).unwrap();
    let error = install::install(&link_source, &layout).unwrap_err();
    assert!(matches!(
        error,
        InstallError::OutsideWhitelist {
            reason: Reason::Symlink,
            ..
        }
    ));
    assert_eq!(error.code(), ExitCode::InvalidInput);
    assert_eq!(error.id(), "plugin.path_outside_whitelist");
    fs::remove_file(link_source.join("link.qml")).unwrap();

    fs::write(link_source.join("tool.exe"), "x").unwrap();
    let error = install::install(&link_source, &layout).unwrap_err();
    assert!(matches!(
        error,
        InstallError::OutsideWhitelist {
            reason: Reason::UnknownKind,
            ..
        }
    ));
    fs::remove_file(link_source.join("tool.exe")).unwrap();

    let manifest = MANIFEST.replace("BarWidget.qml", "../../BarWidget.qml");
    fs::write(link_source.join("manifest.json"), manifest).unwrap();
    let error = install::install(&link_source, &layout).unwrap_err();
    assert!(matches!(
        error,
        InstallError::OutsideWhitelist {
            reason: Reason::ParentComponent,
            ..
        }
    ));
    let manifest = MANIFEST.replace("BarWidget.qml", &absolute);
    fs::write(link_source.join("manifest.json"), manifest).unwrap();
    let error = install::install(&link_source, &layout).unwrap_err();
    assert!(matches!(
        error,
        InstallError::OutsideWhitelist {
            reason: Reason::Absolute,
            ..
        }
    ));

    assert_eq!(
        machine
            .tree()
            .into_iter()
            .filter(|entry| !entry.starts_with("source"))
            .collect::<Vec<_>>(),
        before
            .into_iter()
            .filter(|entry| !entry.starts_with("source"))
            .collect::<Vec<_>>()
    );
}

#[test]
fn unsafe_id_and_second_install_are_refused() {
    let machine = Machine::new();
    let layout = machine.layout();
    let source = machine.source();
    fs::write(
        source.join("manifest.json"),
        MANIFEST.replace("rachi.power", "../evil"),
    )
    .unwrap();
    let error = install::install(&source, &layout).unwrap_err();
    assert_eq!(error.id(), "plugin.source_invalid");
    fs::write(source.join("manifest.json"), MANIFEST).unwrap();
    install::install(&source, &layout).unwrap();
    let error = install::install(&source, &layout).unwrap_err();
    assert_eq!(error.id(), "plugin.already_installed");
}

#[test]
fn install_does_not_add_widget_or_start_service() {
    let machine = Machine::new();
    let layout = machine.layout();
    let source = machine.source();
    let marker = machine.root.path().join("service-ran");
    fs::write(
        source.join("service/rachi-powerd-user"),
        format!("#!/bin/sh\ntouch {}\n", marker.display()),
    )
    .unwrap();
    install::install(&source, &layout).unwrap();
    assert!(!marker.exists());
    let tree = machine.tree_without_source();
    let outside_plugin: Vec<&String> = tree
        .iter()
        .filter(|entry| !entry.starts_with("plugins/rachi.power") && !entry.starts_with("state/"))
        .collect();
    assert_eq!(outside_plugin, ["plugins", "state"]);
    assert_eq!(
        tree.iter()
            .filter(|entry| entry.starts_with("state/"))
            .collect::<Vec<_>>(),
        [
            "state/rachi.power.json",
            "state/revision.json",
            "state/revision.json.lock"
        ]
    );
}
