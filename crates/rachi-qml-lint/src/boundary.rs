//! The runtime boundary of QML (ADR-0018 p. 7): QML draws and binds, Rust does the work. No process, no
//! network, no file read in QML, and no logic over data in JS functions.

use crate::rules::{TESTING_DIR, is_ui_file};
use crate::tokens::{Kind, Token, tokenize};
use crate::{Finding, QmlLintRule};

/// The host adapters, the only files that may cross the boundary. Paths, not globs.
///
/// - `FixtureHost.qml` reads the fixture `Theme.json` with `XMLHttpRequest` over `file:`.
/// - `ShellHost.qml` talks to `rachi-core-serve` through `Quickshell.Io`.
/// - `LockHost.qml` of the lock starts `rachi-lock-bridge` with `Process` (`apps/rachi-lock/README.md`).
/// - `IpcClient.qml` of the shell talks to a `rachi-ipc` daemon through `Quickshell.Io` (`apps/rachi-shell/README.md`).
///
/// - `PluginHost.qml` of the shell runs `rachi plugin loads` with `Process`, watches `revision.json` with `FileView` and loads
///   the plugin QML it is told of (`apps/rachi-shell/README.md`).
/// - `ThemeHost.qml` of the shell runs `rachi theme show` with `Process` and watches the files it names with `FileView`;
///   `ThemeFill.qml` beside it is generated from the schema (`crates/rachi-theme`): one function with an assignment
///   per property of `Theme`, longer than the function limit by design (05.2 question 4).
/// - `I18nHost.qml` of the shell runs `rachi i18n show` with `Process` and watches the files it names with `FileView`.
/// - `BarSettings.qml` of the shell runs `rachi bar get` with `Process` once, for the look of the bar (05.10).
/// - `SystemSource.qml` of the shell runs `rachi sys watch` with `Process` while the section "system" of an island is
///   open, and not otherwise (05.12): no daemon counts the readings of the machine (ADR-0065).
///
/// The first two also hold the key-walk loop of `fill` (05.2 open question 4, waiting for the owner): an exception
/// from every rule of this module, as variant (a) of that question.
pub const HOST_ADAPTERS: &[&str] = &[
    "qml/experiments/FixtureHost.qml",
    "qml/experiments/shell/ShellHost.qml",
    "apps/rachi-lock/LockHost.qml",
    "apps/rachi-shell/Rachi/Shell/Ipc/IpcClient.qml",
    "apps/rachi-shell/Rachi/Shell/Plugins/PluginHost.qml",
    "apps/rachi-shell/Rachi/Shell/Theme/ThemeHost.qml",
    "apps/rachi-shell/Rachi/Shell/Theme/ThemeFill.qml",
    "apps/rachi-shell/Rachi/Shell/I18n/I18nHost.qml",
    "apps/rachi-shell/Rachi/Shell/Sources/BarSettings.qml",
    "apps/rachi-shell/Rachi/Shell/Sources/SystemSource.qml",
];

/// A JS function longer than this many lines (from `function` to its closing brace) is a finding.
pub const MAX_FUNCTION_LINES: usize = 15;

const FORBIDDEN_TYPES: &[&str] = &["Process", "XMLHttpRequest"];
const FORBIDDEN_SCHEMES: &[&str] = &["file:", "http:", "https:"];
const LOOP_KEYWORDS: &[&str] = &["for", "while"];
const LOOP_METHODS: &[&str] = &[
    "forEach",
    "map",
    "filter",
    "reduce",
    "reduceRight",
    "some",
    "every",
    "flatMap",
    "find",
    "findIndex",
];

/// Layout containers of `Rachi.Ui`: components whose job is to place children they do not know, so they
/// sum and compare the sizes of those children. That arithmetic is drawing, not work over model data, and
/// it cannot live in Rust (`Rachi.Ui` imports only QtQuick). A file listed here may loop; every other rule
/// still holds for it. Each entry carries its reason; a new one is a decision, not a convenience.
pub const LAYOUT_CONTAINERS: &[(&str, &str)] = &[(
    "qml/Rachi/Ui/BarPanel.qml",
    "24.22: lays out lanes of islands and hides modules by priority, which needs the widths of all of them",
)];

fn is_layout_container(relative_file: &str) -> bool {
    LAYOUT_CONTAINERS
        .iter()
        .any(|(container, _)| *container == relative_file)
}

/// Test files are not shipped; they may hold loops and long helpers. The probes of an app live in its
/// `tests/` (`apps/<app>/tests/`), beside the app's own module.
fn is_test_file(relative_file: &str) -> bool {
    let name = relative_file.rsplit('/').next().unwrap_or(relative_file);
    let app_test = relative_file
        .strip_prefix("apps/")
        .and_then(|rest| rest.split_once('/'))
        .is_some_and(|(_, inside)| inside.starts_with("tests/"));
    relative_file.starts_with("qml/tests/")
        || app_test
        || relative_file.starts_with(TESTING_DIR)
        || name.starts_with("tst_")
}

pub fn check_boundary(relative_file: &str, source: &str) -> Vec<Finding> {
    if HOST_ADAPTERS.contains(&relative_file) {
        return Vec::new();
    }
    let tokens = tokenize(source);
    let mut findings = runtime_findings(relative_file, &tokens, !is_ui_file(relative_file));
    if !is_test_file(relative_file) {
        if !is_layout_container(relative_file) {
            findings.extend(loop_findings(relative_file, &tokens));
        }
        findings.extend(length_findings(relative_file, &tokens));
    }
    findings
}

/// Every rule of this module with no exemption by path: for files whose names their author chooses (a plugin).
pub fn check_everywhere(file: &str, source: &str) -> Vec<Finding> {
    let tokens = tokenize(source);
    let mut findings = runtime_findings(file, &tokens, true);
    findings.extend(loop_findings(file, &tokens));
    findings.extend(length_findings(file, &tokens));
    findings
}

fn finding(file: &str, line: usize, rule: QmlLintRule, message: String) -> Finding {
    Finding {
        file: file.to_owned(),
        line,
        rule,
        message,
    }
}

/// `quickshell_io` is false where the import rules report `Quickshell.Io` already (inside `Rachi.Ui`).
fn runtime_findings(file: &str, tokens: &[Token], quickshell_io: bool) -> Vec<Finding> {
    let mut findings = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        let what = match token.kind {
            Kind::Ident if FORBIDDEN_TYPES.contains(&token.text.as_str()) => {
                Some(token.text.clone())
            }
            Kind::Ident if quickshell_io && is_quickshell_io(tokens, index) => {
                Some("Quickshell.Io".to_owned())
            }
            Kind::Text => string_scheme(&token.text),
            _ => None,
        };
        if let Some(what) = what {
            findings.push(finding(
                file,
                token.line,
                QmlLintRule::RuntimeBoundary,
                format!(
                    "{what}: QML does no process, network or file work; only the host adapters may (ADR-0018 p. 7)"
                ),
            ));
        }
    }
    findings
}

/// `Quickshell.Io` as an import; inside `Rachi.Ui` the import rules report it already.
fn is_quickshell_io(tokens: &[Token], index: usize) -> bool {
    tokens[index].text == "Quickshell"
        && tokens.get(index + 1).is_some_and(|token| token.is("."))
        && tokens.get(index + 2).is_some_and(|token| token.is("Io"))
}

fn string_scheme(literal: &str) -> Option<String> {
    let body = literal.trim_matches(['"', '\'', '`']);
    FORBIDDEN_SCHEMES
        .iter()
        .find(|scheme| body.starts_with(**scheme))
        .map(|scheme| format!("a `{scheme}` load"))
}

fn loop_findings(file: &str, tokens: &[Token]) -> Vec<Finding> {
    let mut findings = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        if token.kind != Kind::Ident {
            continue;
        }
        let after_dot = index > 0 && tokens[index - 1].is(".");
        let called = tokens.get(index + 1).is_some_and(|next| next.is("("));
        let keyword = LOOP_KEYWORDS.contains(&token.text.as_str()) && !after_dot && called;
        let method = LOOP_METHODS.contains(&token.text.as_str()) && after_dot && called;
        if keyword || method {
            findings.push(finding(
                file,
                token.line,
                QmlLintRule::JsLoop,
                format!(
                    "`{}`: no loop over data in QML; a model or Repeater does it, or Rust fills it",
                    token.text
                ),
            ));
        }
    }
    findings
}

fn length_findings(file: &str, tokens: &[Token]) -> Vec<Finding> {
    let closing_lines = closing_lines(tokens);
    let mut findings = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        if !(token.kind == Kind::Ident && token.text == "function") {
            continue;
        }
        let Some(last_line) = closing_lines[index] else {
            continue;
        };
        let lines = last_line - token.line + 1;
        if lines > MAX_FUNCTION_LINES {
            findings.push(finding(
                file,
                token.line,
                QmlLintRule::JsFunctionLength,
                format!("a JS function of {lines} lines; the limit is {MAX_FUNCTION_LINES}"),
            ));
        }
    }
    findings
}

/// For every token: the line of the `}` that closes the first `{` at or after it, `None` when there is no
/// such brace or it is never closed. One pass, so a file of unclosed braces costs no more than a clean one.
fn closing_lines(tokens: &[Token]) -> Vec<Option<usize>> {
    let mut closing_of_open: Vec<Option<usize>> = vec![None; tokens.len()];
    let mut open_braces = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        if token.is("{") {
            open_braces.push(index);
        } else if token.is("}")
            && let Some(open) = open_braces.pop()
        {
            closing_of_open[open] = Some(token.line);
        }
    }
    let mut lines = vec![None; tokens.len()];
    let mut next = None;
    for index in (0..tokens.len()).rev() {
        if tokens[index].is("{") {
            next = closing_of_open[index];
        }
        lines[index] = next;
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDGET: &str = "qml/Rachi/Ui/Button.qml";

    fn rules(file: &str, source: &str) -> Vec<QmlLintRule> {
        check_boundary(file, source)
            .into_iter()
            .map(|finding| finding.rule)
            .collect()
    }

    #[test]
    fn process_and_xhr_are_findings() {
        assert_eq!(
            rules(WIDGET, "Item { Process {} }"),
            [QmlLintRule::RuntimeBoundary]
        );
        assert_eq!(
            rules(WIDGET, "Item { function f() { new XMLHttpRequest() } }"),
            [QmlLintRule::RuntimeBoundary]
        );
    }

    #[test]
    fn schemes_in_strings_are_findings_but_not_in_comments() {
        for scheme in ["file:///x", "http://x", "https://x"] {
            let source = format!("Image {{ source: \"{scheme}\" }}");
            assert_eq!(
                rules("qml/App.qml", &source),
                [QmlLintRule::RuntimeBoundary]
            );
        }
        assert!(rules(WIDGET, "// file:///x\nItem { source: \"qrc:/x\" }").is_empty());
    }

    #[test]
    fn quickshell_io_is_a_finding_outside_the_adapters() {
        assert_eq!(
            rules("qml/App.qml", "import Quickshell.Io\nItem {}"),
            [QmlLintRule::RuntimeBoundary]
        );
    }

    #[test]
    fn only_the_listed_adapters_are_exempt() {
        let source = "import Quickshell.Io\nItem { function f() { for (const a of b) {} new XMLHttpRequest() } }";
        for adapter in HOST_ADAPTERS {
            assert!(rules(adapter, source).is_empty(), "{adapter}");
        }
        assert!(!rules("qml/experiments/Probe.qml", source).is_empty());
        assert_eq!(HOST_ADAPTERS.len(), 10);
    }

    #[test]
    fn loops_are_findings_in_functions_and_bindings() {
        for body in [
            "for (const a of b) {}",
            "while (a) {}",
            "items.forEach(a => a)",
            "items.map(a => a)",
        ] {
            let source = format!("Item {{ function f() {{ {body} }} }}");
            assert_eq!(rules(WIDGET, &source), [QmlLintRule::JsLoop], "{body}");
        }
        assert_eq!(
            rules(WIDGET, "Item { x: items.filter(a => a) }"),
            [QmlLintRule::JsLoop]
        );
    }

    #[test]
    fn a_property_called_map_is_not_a_loop() {
        assert!(
            rules(
                WIDGET,
                "Item { property var map: 1; function f() { return map } }"
            )
            .is_empty()
        );
    }

    #[test]
    fn a_function_of_sixteen_lines_is_a_finding_and_fifteen_is_not() {
        let body = |lines: usize| {
            let inner = "        a = b\n".repeat(lines - 2);
            format!("Item {{\n    function f() {{\n{inner}    }}\n}}\n")
        };
        assert!(rules(WIDGET, &body(15)).is_empty());
        assert_eq!(rules(WIDGET, &body(16)), [QmlLintRule::JsFunctionLength]);
    }

    #[test]
    fn only_the_listed_layout_containers_may_loop() {
        let source = "Item { function f() { for (const a of b) {} } }";
        assert_eq!(LAYOUT_CONTAINERS.len(), 1);
        for (container, reason) in LAYOUT_CONTAINERS {
            assert!(rules(container, source).is_empty(), "{container}");
            assert!(!reason.is_empty());
        }
        assert!(rules("qml/Rachi/Ui/BarPanel.qml", source).is_empty());
        for other in [
            "qml/Rachi/Ui/Icon.qml",
            "qml/Rachi/Ui/Badge.qml",
            "qml/Rachi/Ui/Rtl.qml",
            "qml/Rachi/Ui/Bar/BarPanel.qml",
            "qml/gallery/pages/BarPanelPage.qml",
            "apps/rachi-shell/Rachi/Shell/BarPanel.qml",
        ] {
            assert_eq!(rules(other, source), [QmlLintRule::JsLoop], "{other}");
        }
    }

    #[test]
    fn a_layout_container_keeps_the_other_rules() {
        let body = (0..16).map(|_| "        a()\n").collect::<String>();
        let long = format!("Item {{\n    function f() {{\n{body}    }}\n}}\n");
        assert_eq!(
            rules("qml/Rachi/Ui/BarPanel.qml", &long),
            [QmlLintRule::JsFunctionLength]
        );
        assert_eq!(
            rules(
                "qml/Rachi/Ui/BarPanel.qml",
                "Item { property var a: XMLHttpRequest }"
            ),
            [QmlLintRule::RuntimeBoundary]
        );
    }

    #[test]
    fn test_files_may_loop() {
        let source = "Item { function f() { for (const a of b) {} } }";
        assert!(rules("qml/tests/tst_geometry.qml", source).is_empty());
        assert!(rules("qml/experiments/tst_x.qml", source).is_empty());
        assert!(rules("apps/rachi-shell/tests/bar-shell-probe.qml", source).is_empty());
        assert!(!rules("apps/rachi-shell/Rachi/Shell/tests.qml", source).is_empty());
    }
}
