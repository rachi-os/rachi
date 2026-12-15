//! The header of a QML file: its `pragma` and `import` lines, read without Qt.

/// One `import` line; `module` is the dotted name, or the quoted path with its quotes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Import {
    pub line: usize,
    pub module: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Header {
    pub imports: Vec<Import>,
    pub singleton: bool,
}

/// Reads the lines before the first line of code; comments and blank lines are skipped.
pub fn parse_header(source: &str) -> Header {
    let mut header = Header::default();
    let mut in_block_comment = false;
    for (index, raw) in source.lines().enumerate() {
        let mut text = raw.trim();
        if in_block_comment {
            match text.split_once("*/") {
                Some((_, rest)) => {
                    in_block_comment = false;
                    text = rest.trim();
                }
                None => continue,
            }
        }
        if let Some(after) = text.strip_prefix("/*") {
            match after.split_once("*/") {
                Some((_, rest)) => text = rest.trim(),
                None => {
                    in_block_comment = true;
                    continue;
                }
            }
        }
        if text.is_empty() || text.starts_with("//") {
            continue;
        }
        if let Some(pragma) = text.strip_prefix("pragma ") {
            header.singleton |= pragma.trim() == "Singleton";
        } else if let Some(import) = text.strip_prefix("import ") {
            if let Some(module) = module_name(import) {
                header.imports.push(Import {
                    line: index + 1,
                    module,
                });
            }
        } else {
            break;
        }
    }
    header
}

fn module_name(after_keyword: &str) -> Option<String> {
    if let Some(quoted) = after_keyword.trim_start().strip_prefix('"') {
        let (path, _) = quoted.split_once('"')?;
        return Some(format!("\"{path}\""));
    }
    let first = after_keyword.split_whitespace().next()?;
    Some(first.trim_end_matches(';').to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn modules(source: &str) -> Vec<String> {
        parse_header(source)
            .imports
            .into_iter()
            .map(|import| import.module)
            .collect()
    }

    #[test]
    fn reads_plain_versioned_and_aliased_imports() {
        let source =
            "import QtQuick\nimport QtQuick.Layouts 1.15\nimport QtQuick.Controls.Basic as Basic\n";
        assert_eq!(
            modules(source),
            ["QtQuick", "QtQuick.Layouts", "QtQuick.Controls.Basic"]
        );
    }

    #[test]
    fn reads_quoted_paths_with_their_quotes() {
        assert_eq!(
            modules("import \"snapshot.js\" as Snapshot\n"),
            ["\"snapshot.js\""]
        );
    }

    #[test]
    fn records_the_line_number() {
        let header = parse_header("// head\n\nimport QtQuick\n");
        assert_eq!(header.imports[0].line, 3);
    }

    #[test]
    fn imports_in_comments_do_not_count() {
        let source =
            "// import Quickshell\n/* import Rachi.Core\nimport Quickshell.Io */\nimport QtQuick\n";
        assert_eq!(modules(source), ["QtQuick"]);
    }

    #[test]
    fn code_ends_the_header() {
        let source =
            "import QtQuick\nItem {\n    property string import: \"x\"\n}\nimport Quickshell\n";
        assert_eq!(modules(source), ["QtQuick"]);
    }

    #[test]
    fn pragma_singleton_is_noticed() {
        assert!(parse_header("pragma Singleton\nimport QtQuick\n").singleton);
        assert!(!parse_header("import QtQuick\n").singleton);
    }
}
