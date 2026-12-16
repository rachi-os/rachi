//! Import rules of `Rachi.Ui` (05.2): the library knows Qt Quick and nothing of its hosts.

use crate::imports::parse_header;
use crate::{Finding, QmlLintRule};

/// Where the `Rachi.Ui` module lives, relative to the repository root.
pub const UI_DIR: &str = "qml/Rachi/Ui/";

/// Test helpers under the module directory: not part of the module, not packaged, test code (loops, numbers,
/// strings), so the `Rachi.Ui` rules do not apply to them; `qmllint` still does.
pub const TESTING_DIR: &str = "qml/Rachi/Ui/testing/";

/// What any `Rachi.Ui` file may import.
const UI_ALLOWED: &[&str] = &[
    "QtQuick",
    "QtQuick.Controls.Basic",
    "QtQuick.Layouts",
    "QtQuick.Effects",
];

/// What a singleton may import: it is plain data and logic, no items.
const SINGLETON_ALLOWED: &[&str] = &["QtQuick"];

/// The singletons of `Rachi.Ui`: the three interfaces a host fills and the generated icon set; the only
/// files the qmllint whitelist covers.
pub const SINGLETON_FILES: &[&str] = &[
    "qml/Rachi/Ui/Theme.qml",
    "qml/Rachi/Ui/I18n.qml",
    "qml/Rachi/Ui/Surfaces.qml",
    "qml/Rachi/Ui/IconSet.qml",
];

pub fn is_ui_file(relative_file: &str) -> bool {
    relative_file.starts_with(UI_DIR)
        && !relative_file.starts_with(TESTING_DIR)
        && relative_file.ends_with(".qml")
}

fn is_host_module(module: &str) -> bool {
    module == "Rachi" || module.starts_with("Rachi.") || module.starts_with("Quickshell")
}

/// A quoted import stays inside the directory: no scheme, no absolute path, no `..`.
fn is_local_path(quoted: &str) -> bool {
    let path = quoted.trim_matches('"');
    !(path.starts_with('/')
        || path.contains(':')
        || path
            .split('/')
            .any(|part| part == ".." || part == "testing"))
}

/// Findings of the import rules for one file; files outside `Rachi.Ui` have none.
pub fn check_imports(relative_file: &str, source: &str) -> Vec<Finding> {
    if !is_ui_file(relative_file) {
        return Vec::new();
    }
    let header = parse_header(source);
    let singleton = header.singleton || SINGLETON_FILES.contains(&relative_file);
    let mut findings = Vec::new();
    for import in header.imports {
        let module = import.module.as_str();
        let (rule, why) = if is_host_module(module) {
            (
                QmlLintRule::HostImport,
                "Rachi.Ui must not know its host: no Rachi.* or Quickshell* imports",
            )
        } else if singleton {
            if SINGLETON_ALLOWED.contains(&module) {
                continue;
            }
            (
                QmlLintRule::SingletonImport,
                "a singleton of Rachi.Ui imports only QtQuick",
            )
        } else if UI_ALLOWED.contains(&module) || (module.starts_with('"') && is_local_path(module))
        {
            continue;
        } else {
            (
                QmlLintRule::ImportNotAllowed,
                "Rachi.Ui imports only QtQuick, QtQuick.Controls.Basic, QtQuick.Layouts, QtQuick.Effects",
            )
        };
        findings.push(Finding {
            file: relative_file.to_owned(),
            line: import.line,
            rule,
            message: format!("import {module}: {why}"),
        });
    }
    findings
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDGET: &str = "qml/Rachi/Ui/Button.qml";

    fn rules(file: &str, source: &str) -> Vec<QmlLintRule> {
        check_imports(file, source)
            .into_iter()
            .map(|finding| finding.rule)
            .collect()
    }

    #[test]
    fn the_four_allowed_modules_pass() {
        let source = "import QtQuick\nimport QtQuick.Controls.Basic as Basic\nimport QtQuick.Layouts\nimport QtQuick.Effects\n";
        assert!(rules(WIDGET, source).is_empty());
    }

    #[test]
    fn host_modules_are_refused_with_their_own_rule() {
        for module in [
            "Rachi.Core",
            "Rachi.Shell.Ipc",
            "Quickshell",
            "Quickshell.Io",
        ] {
            assert_eq!(
                rules(WIDGET, &format!("import {module}\n")),
                [QmlLintRule::HostImport],
                "{module}"
            );
        }
    }

    #[test]
    fn other_modules_are_refused() {
        for module in [
            "QtQuick.Controls",
            "QtQuick.Window",
            "QtQuick.Dialogs",
            "QtQml",
            "Qt5Compat.GraphicalEffects",
        ] {
            assert_eq!(
                rules(WIDGET, &format!("import {module}\n")),
                [QmlLintRule::ImportNotAllowed],
                "{module}"
            );
        }
    }

    #[test]
    fn a_singleton_imports_only_qtquick() {
        for file in SINGLETON_FILES {
            assert!(rules(file, "import QtQuick\n").is_empty());
            assert_eq!(
                rules(file, "import QtQuick.Layouts\n"),
                [QmlLintRule::SingletonImport]
            );
        }
        assert_eq!(
            rules(WIDGET, "pragma Singleton\nimport QtQuick.Effects\n"),
            [QmlLintRule::SingletonImport]
        );
    }

    #[test]
    fn local_quoted_imports_pass_and_escaping_ones_do_not() {
        assert!(rules(WIDGET, "import \"helpers.js\" as Helpers\n").is_empty());
        assert_eq!(
            rules(WIDGET, "import \"../experiments/probe.js\" as Probe\n"),
            [QmlLintRule::ImportNotAllowed]
        );
        assert_eq!(
            rules(WIDGET, "import \"file:other.js\" as Other\n"),
            [QmlLintRule::ImportNotAllowed]
        );
    }

    #[test]
    fn the_testing_helpers_cannot_be_imported_and_are_not_checked() {
        assert_eq!(
            rules(WIDGET, "import \"testing/geometry.js\" as Geometry\n"),
            [QmlLintRule::ImportNotAllowed]
        );
        assert!(rules("qml/Rachi/Ui/testing/GeometryCase.qml", "import QtTest\n").is_empty());
    }

    #[test]
    fn files_outside_the_module_are_not_checked() {
        assert!(rules("qml/experiments/Probe.qml", "import Rachi.Core\n").is_empty());
        assert!(rules("qml/Rachi/Ui/helpers.js", "import Quickshell\n").is_empty());
    }
}
