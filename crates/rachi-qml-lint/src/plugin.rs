//! The rules for the QML and JavaScript of a plugin (05.3, 05.4): the runtime boundary of ADR-0018 p. 7 and
//! nothing that depends on where the file lies.
//!
//! The repository rules exempt files by path (the host adapters, tests, `tst_*`); a plugin names its own files,
//! so here no name exempts anything. The rules bound to the files of `Rachi.Ui` (imports of the library,
//! literals, accessibility: 05.2, 17.2, 23.2) describe that library and are not applied to a plugin.

use crate::Finding;
use crate::boundary::check_everywhere;

/// File extensions `rachi plugin validate` reads: QML and the JavaScript it may import.
pub const EXTENSIONS: &[&str] = &["qml", "js", "mjs"];

/// A file larger than this is not read; the caller reports it instead.
pub const MAX_FILE_BYTES: u64 = 1024 * 1024;

/// Findings of the runtime boundary for one file of a plugin: `runtime-boundary`, `js-loop`,
/// `js-function-length`. `relative_file` is only copied into the findings.
pub fn check_source(relative_file: &str, source: &str) -> Vec<Finding> {
    check_everywhere(relative_file, source)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{HOST_ADAPTERS, QmlLintRule};

    fn rules(file: &str, source: &str) -> Vec<QmlLintRule> {
        check_source(file, source)
            .into_iter()
            .map(|finding| finding.rule)
            .collect()
    }

    #[test]
    fn a_plugin_file_named_like_an_adapter_or_a_test_is_still_checked() {
        let source = "import Quickshell.Io\nItem { function f() { for (const a of b) {} new XMLHttpRequest() } }";
        let expected = [
            QmlLintRule::RuntimeBoundary,
            QmlLintRule::RuntimeBoundary,
            QmlLintRule::JsLoop,
        ];
        for file in HOST_ADAPTERS.iter().copied().chain([
            "qml/tests/tst_x.qml",
            "tst_x.qml",
            "qml/Rachi/Ui/testing/X.qml",
        ]) {
            assert_eq!(rules(file, source), expected, "{file}");
        }
    }

    #[test]
    fn quickshell_io_is_a_finding_even_under_the_path_of_the_library() {
        assert_eq!(
            rules("qml/Rachi/Ui/Button.qml", "import Quickshell.Io\nItem {}"),
            [QmlLintRule::RuntimeBoundary]
        );
    }

    #[test]
    fn plain_javascript_is_read_with_the_same_rules() {
        assert_eq!(
            rules(
                "helpers.js",
                "function load() { return new XMLHttpRequest() }\n"
            ),
            [QmlLintRule::RuntimeBoundary]
        );
    }

    #[test]
    fn a_plain_widget_passes() {
        assert!(
            rules(
                "Widget.qml",
                "import QtQuick\n\nItem {\n    implicitWidth: 24\n}\n"
            )
            .is_empty()
        );
    }

    #[test]
    fn broken_text_is_read_without_a_panic() {
        for source in [
            "\"never closed",
            "`never closed\n\n",
            "/* never closed",
            "function f() {{{{",
            "}}}} function",
            "function",
            "a = /re",
            "\\",
            "x.\n.map(",
            "\u{feff}Item { }",
        ] {
            let _ = check_source("Widget.qml", source);
        }
    }

    #[test]
    fn many_unclosed_functions_are_read_in_linear_time() {
        let source = "function f() {\n".repeat(60_000);
        assert!(source.len() as u64 <= MAX_FILE_BYTES);
        assert!(rules("Widget.qml", &source).is_empty());
    }
}
