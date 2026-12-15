//! `qml-lint`: the import, runtime-boundary and literal rules (05.2, ADR-0018, 17.2, 23.2) and `qmllint`
//! with warnings as errors.
//!
//! The rules read in Rust are the library `rachi-qml-lint` (shared with `rachi plugin validate`) and need no Qt. `qmllint` is found through `qmake6 -query`;
//! when it is missing that half is skipped with a report, unless `REQUIRE_QT=1` (CI) turns the skip
//! into a finding.

mod qmllint;

use std::fs;
use std::path::Path;

use rachi_agent::{AgentError, Report};
use rachi_qml_lint::{Finding, QmlLintRule, REPO_PLUGIN_DIRS, check_source, plugin};
use schemars::JsonSchema;
use serde::Serialize;

use crate::errors;
use crate::lint::{collect_files, relative_path};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum QmllintStatus {
    Ran,
    Skipped,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct QmlLintOutput {
    pub findings: Vec<Finding>,
    /// Number of QML files read.
    pub files: usize,
    pub qmllint: QmllintStatus,
    /// Why `qmllint` was skipped.
    pub skipped_reason: Option<String>,
}

/// Directories whose files need modules built outside the tree (a plugin, Quickshell); `qmllint`
/// cannot resolve them, the import rules do not apply to them.
const UNLINTED_DIRS: &[&str] = &[
    "qml/experiments/shell/",
    "apps/rachi-lock/",
    "apps/rachi-shell/",
];

/// Where QML lives: the shared tree, the lock screen and the shell, Quickshell apps of their own.
const QML_DIRS: &[&str] = &["qml", "apps/rachi-lock", "apps/rachi-shell"];

/// A file of a plugin of the repository: read with the plugin rules (no path exempts it) and kept from
/// `qmllint`, which cannot resolve the modules a plugin gets from the shell.
fn in_plugin_dir(relative: &str, plugin_dirs: &[&str]) -> bool {
    plugin_dirs.iter().any(|directory| {
        relative
            .strip_prefix(directory)
            .is_some_and(|rest| rest.starts_with('/'))
    })
}

/// The findings of the rules read in Rust for one file, and whether `qmllint` gets the file too.
fn check_file(relative: &str, source: &str, plugin_dirs: &[&str]) -> (Vec<Finding>, bool) {
    if in_plugin_dir(relative, plugin_dirs) {
        return (plugin::check_source(relative, source), false);
    }
    let for_qmllint =
        relative.ends_with(".qml") && !UNLINTED_DIRS.iter().any(|dir| relative.starts_with(dir));
    (check_source(relative, source), for_qmllint)
}

pub fn run(root: Option<&Path>) -> Result<Report<QmlLintOutput>, AgentError> {
    let root = root.unwrap_or(Path::new("."));
    if !root.is_dir() {
        return Err(AgentError::invalid_input(format!(
            "root is not a directory: {}",
            root.display()
        ))
        .detail("argument", "--root")
        .detail("value", root.display().to_string()));
    }
    let mut paths = Vec::new();
    for directory in QML_DIRS {
        collect_files(&root.join(directory), "qml", &mut paths)?;
    }
    for directory in REPO_PLUGIN_DIRS {
        for extension in plugin::EXTENSIONS {
            collect_files(&root.join(directory), extension, &mut paths)?;
        }
    }
    paths.sort();
    let mut findings = Vec::new();
    let mut files = Vec::new();
    for path in paths {
        let relative = relative_path(root, &path);
        let source = fs::read_to_string(&path).map_err(|cause| errors::io_failed(&path, cause))?;
        let (found, for_qmllint) = check_file(&relative, &source, REPO_PLUGIN_DIRS);
        findings.extend(found);
        if for_qmllint {
            files.push(relative);
        }
    }
    let count = files.len();
    let (status, skipped_reason) = match qmllint::locate() {
        Ok(tool) => {
            findings.extend(qmllint::lint(&tool, root, &files)?);
            (QmllintStatus::Ran, None)
        }
        Err(reason) => {
            if std::env::var("REQUIRE_QT").is_ok_and(|value| value == "1") {
                findings.push(Finding {
                    file: "qmllint".to_owned(),
                    line: 0,
                    rule: QmlLintRule::QtMissing,
                    message: format!("{reason}; REQUIRE_QT=1 makes that a failure"),
                });
            }
            (QmllintStatus::Skipped, Some(reason))
        }
    };
    Ok(report(findings, count, status, skipped_reason))
}

fn report(
    findings: Vec<Finding>,
    files: usize,
    qmllint: QmllintStatus,
    skipped_reason: Option<String>,
) -> Report<QmlLintOutput> {
    let skipped_line = skipped_reason
        .as_ref()
        .map(|reason| format!("qmllint SKIPPED: {reason}"));
    let mut lines: Vec<String> = findings
        .iter()
        .map(|finding| format!("{}:{}: {}", finding.file, finding.line, finding.message))
        .collect();
    lines.extend(skipped_line);
    if findings.is_empty() {
        lines.insert(0, format!("0 findings in {files} files"));
    }
    let text = lines.join("\n");
    let clean = findings.is_empty();
    let data = QmlLintOutput {
        findings,
        files,
        qmllint,
        skipped_reason,
    };
    if clean {
        Report::ok(data, text)
    } else {
        Report::problems(data, text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADAPTER_LIKE: &str =
        "import Quickshell.Io\nItem { function f() { for (const a of b) {} } }";

    fn rules(relative: &str, plugin_dirs: &[&str]) -> Vec<QmlLintRule> {
        check_file(relative, ADAPTER_LIKE, plugin_dirs)
            .0
            .into_iter()
            .map(|finding| finding.rule)
            .collect()
    }

    #[test]
    fn a_file_of_a_repository_plugin_gets_the_plugin_rules_and_no_qmllint() {
        let dirs = ["plugins/clock"];
        for file in [
            "plugins/clock/Widget.qml",
            "plugins/clock/tst_widget.qml",
            "plugins/clock/lib/net.js",
        ] {
            assert_eq!(
                rules(file, &dirs),
                [QmlLintRule::RuntimeBoundary, QmlLintRule::JsLoop],
                "{file}"
            );
            assert!(!check_file(file, ADAPTER_LIKE, &dirs).1, "{file}");
        }
    }

    #[test]
    fn a_directory_that_only_starts_like_a_plugin_is_not_one() {
        assert!(!in_plugin_dir(
            "plugins/clock-old/Widget.qml",
            &["plugins/clock"]
        ));
        assert!(!in_plugin_dir("plugins/clock", &["plugins/clock"]));
    }

    #[test]
    fn other_files_keep_the_repository_rules() {
        let dirs = ["plugins/clock"];
        assert!(rules("qml/experiments/FixtureHost.qml", &dirs).is_empty());
        assert!(check_file("qml/App.qml", "Item {}", &dirs).1);
        assert!(!check_file("apps/rachi-shell/Bar.qml", "Item {}", &dirs).1);
    }

    #[test]
    fn the_list_of_repository_plugins_is_empty_until_the_first_one_lands() {
        assert_eq!(REPO_PLUGIN_DIRS, &[] as &[&str]);
    }
}
