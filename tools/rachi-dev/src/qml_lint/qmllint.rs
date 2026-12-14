//! The `qmllint` half: find the tool through `qmake6`, run it, treat every warning as an error.

use std::path::{Path, PathBuf};
use std::process::Command;

use rachi_agent::AgentError;

use super::rules::SINGLETON_FILES;
use super::{Finding, QmlLintRule};
use crate::errors;

/// Warning text of the Qt 6.12 qmllint about a module directory with `pragma Singleton`:
/// the qmldir declares the singletons, qmllint does not see it for files of the module itself.
const SINGLETON_FALSE_POSITIVE: &str =
    "not declared as singleton in qmldir but using pragma Singleton [import]";

/// A message of qmllint: its first line and the location parsed from it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub file: String,
    pub line: usize,
    pub first_line: String,
}

/// Where qmllint is, or why it could not be found.
pub fn locate() -> Result<PathBuf, String> {
    let output = Command::new("qmake6")
        .args(["-query", "QT_INSTALL_BINS"])
        .output()
        .map_err(|cause| format!("qmake6 cannot be run: {cause}"))?;
    if !output.status.success() {
        return Err("qmake6 -query QT_INSTALL_BINS failed".to_owned());
    }
    let bins = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    let tool = Path::new(&bins).join("qmllint");
    if tool.is_file() {
        Ok(tool)
    } else {
        Err(format!("qmllint is not in {bins}"))
    }
}

/// Runs qmllint over `files` (relative to `root`) and returns the findings that remain after the whitelist.
pub fn lint(tool: &Path, root: &Path, files: &[String]) -> Result<Vec<Finding>, AgentError> {
    let output = Command::new(tool)
        .current_dir(root)
        .args(["-I", "qml"])
        .args(files)
        .output()
        .map_err(|cause| errors::io_failed(tool, cause))?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let diagnostics = parse_diagnostics(&text);
    if diagnostics.is_empty() && !output.status.success() {
        let first = text
            .lines()
            .next()
            .unwrap_or("qmllint failed without output");
        return Ok(vec![finding_of("qmllint", 0, first)]);
    }
    Ok(diagnostics
        .into_iter()
        .filter(|diagnostic| !is_whitelisted(diagnostic))
        .map(|diagnostic| finding_of(&diagnostic.file, diagnostic.line, &diagnostic.first_line))
        .collect())
}

fn finding_of(file: &str, line: usize, message: &str) -> Finding {
    Finding {
        file: file.to_owned(),
        line,
        rule: QmlLintRule::QmllintWarning,
        message: message.to_owned(),
    }
}

/// Every `Warning:` or `Error:` block of the output; `Info:` lines are not warnings.
pub fn parse_diagnostics(output: &str) -> Vec<Diagnostic> {
    output
        .lines()
        .filter_map(|line| {
            let body = line
                .strip_prefix("Warning: ")
                .or_else(|| line.strip_prefix("Error: "))?;
            let mut parts = body.splitn(3, ':');
            let file = parts.next()?.to_owned();
            let line_number = parts
                .next()
                .and_then(|text| text.parse::<usize>().ok())
                .unwrap_or(0);
            Some(Diagnostic {
                file,
                line: line_number,
                first_line: line.to_owned(),
            })
        })
        .collect()
}

/// The one known false positive, and only for the three singleton files.
pub fn is_whitelisted(diagnostic: &Diagnostic) -> bool {
    diagnostic.first_line.starts_with("Warning: ")
        && diagnostic.first_line.ends_with(SINGLETON_FALSE_POSITIVE)
        && SINGLETON_FILES.contains(&diagnostic.file.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn singleton_warning(file: &str, name: &str) -> String {
        format!(
            "Warning: {file}:: Type {name} not declared as singleton in qmldir but using pragma Singleton [import]"
        )
    }

    #[test]
    fn parses_location_with_and_without_a_line() {
        let text = "Warning: qml/a.qml:3:1: Failed to import X [import]\nWarning: qml/b.qml:: Type B x [import]\nInfo: qml/c.qml:1:1: unused\n";
        let found = parse_diagnostics(text);
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].file.as_str(), found[0].line), ("qml/a.qml", 3));
        assert_eq!((found[1].file.as_str(), found[1].line), ("qml/b.qml", 0));
    }

    #[test]
    fn the_singleton_message_is_whitelisted_for_the_three_files_only() {
        for file in SINGLETON_FILES {
            let diagnostics = parse_diagnostics(&singleton_warning(file, "Theme"));
            assert!(is_whitelisted(&diagnostics[0]), "{file}");
        }
        let other = parse_diagnostics(&singleton_warning("qml/Rachi/Ui/Button.qml", "Button"));
        assert!(!is_whitelisted(&other[0]));
    }

    #[test]
    fn other_messages_of_a_singleton_file_are_not_whitelisted() {
        let diagnostics = parse_diagnostics(
            "Warning: qml/Rachi/Ui/Theme.qml:4:5: Member \"x\" not found on type Theme [missing-property]",
        );
        assert!(!is_whitelisted(&diagnostics[0]));
    }
}
