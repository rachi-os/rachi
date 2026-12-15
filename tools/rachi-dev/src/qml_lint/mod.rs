//! `qml-lint`: the import, runtime-boundary and literal rules (05.2, ADR-0018, 17.2, 23.2) and `qmllint`
//! with warnings as errors.
//!
//! The import rules are read in Rust and need no Qt. `qmllint` is found through `qmake6 -query`;
//! when it is missing that half is skipped with a report, unless `REQUIRE_QT=1` (CI) turns the skip
//! into a finding.

mod accessibility;
mod boundary;
mod imports;
mod literals;
mod qmllint;
mod rules;
mod tokens;

use std::fs;
use std::path::Path;

use rachi_agent::{AgentError, Report};
use schemars::JsonSchema;
use serde::Serialize;

use crate::errors;
use crate::lint::{collect_files, relative_path};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum QmlLintRule {
    /// `Rachi.*` or `Quickshell*` imported inside `Rachi.Ui`.
    HostImport,
    /// A module outside the allowed four.
    ImportNotAllowed,
    /// A singleton importing more than `QtQuick`.
    SingletonImport,
    /// Any warning or error of `qmllint`, except the whitelisted false positive.
    QmllintWarning,
    /// `qmllint` is missing and `REQUIRE_QT=1`.
    QtMissing,
    /// `Process`, `XMLHttpRequest`, a `file:`/`http:`/`https:` load or `Quickshell.Io` outside the host adapters.
    RuntimeBoundary,
    /// A JS function of more than 15 lines.
    JsFunctionLength,
    /// A loop in QML: `for`, `while`, `forEach`, `map`, ...
    JsLoop,
    /// A number in `Rachi.Ui` that is not a token or an allowed minimum.
    NumericLiteral,
    /// Horizontal position through `x` in `Rachi.Ui`.
    HorizontalX,
    /// A comparison with `Qt.LeftToRight`/`Qt.RightToLeft` in `Rachi.Ui`.
    DirectionCompare,
    /// A string literal in a user-facing property outside `I18n.t`.
    UserStringLiteral,
    /// `qsTr` and its relatives.
    QtTranslation,
    /// An interactive element in `Rachi.Ui` without `Accessible.role` or `Accessible.name`.
    InteractiveWithoutAccessible,
    /// `Accessible.name` not bound to the one property `accessibleName`, or the property is not declared.
    AccessibleNameSource,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Finding {
    /// Relative to the root, forward slashes.
    pub file: String,
    /// 0 when the message names no line.
    pub line: usize,
    pub rule: QmlLintRule,
    pub message: String,
}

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
    paths.sort();
    let mut findings = Vec::new();
    let mut files = Vec::new();
    for path in paths {
        let relative = relative_path(root, &path);
        let source = fs::read_to_string(&path).map_err(|cause| errors::io_failed(&path, cause))?;
        findings.extend(rules::check_imports(&relative, &source));
        findings.extend(boundary::check_boundary(&relative, &source));
        findings.extend(literals::check_literals(&relative, &source));
        findings.extend(accessibility::check_accessibility(&relative, &source));
        if !UNLINTED_DIRS.iter().any(|dir| relative.starts_with(dir)) {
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
