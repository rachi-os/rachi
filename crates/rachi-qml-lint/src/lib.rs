//! `rachi-qml-lint`: the QML rules that are read in Rust, with no Qt and no process.
//!
//! Two callers: `rachi-dev qml-lint` checks the QML of the repository ([`check_source`], rules chosen by the
//! path of the file), `rachi plugin validate` checks the QML and JavaScript of a plugin ([`plugin::check_source`],
//! no path is exempt). A static reading of the text is not a sandbox: see the README.

mod accessibility;
mod boundary;
mod imports;
mod literals;
pub mod plugin;
mod rules;
mod tokens;

use schemars::JsonSchema;
use serde::Serialize;

pub use boundary::{HOST_ADAPTERS, LAYOUT_CONTAINERS, MAX_FUNCTION_LINES};
pub use rules::SINGLETON_FILES;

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

/// Every finding of the rules for one QML file of the repository. `relative_file` is relative to the
/// repository root with forward slashes: it chooses the rules (`Rachi.Ui`, tests, the host adapters).
pub fn check_source(relative_file: &str, source: &str) -> Vec<Finding> {
    let mut findings = rules::check_imports(relative_file, source);
    findings.extend(boundary::check_boundary(relative_file, source));
    findings.extend(literals::check_literals(relative_file, source));
    findings.extend(accessibility::check_accessibility(relative_file, source));
    findings
}

/// Directories of the plugins that ship from this repository, relative to its root. `rachi-dev qml-lint` walks
/// them with the plugin rules and `repo_plugins_pass_validate` (`tools/rachi/tests/plugin_qml.rs`) runs
/// `rachi plugin validate` on each. Empty until the first plugin lands; add its directory here.
pub const REPO_PLUGIN_DIRS: &[&str] = &[];
