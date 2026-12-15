//! The QML half of `rachi plugin validate <dir>` (05.3, 05.4): every `.qml`, `.js` and `.mjs` file of the
//! plugin is read with the runtime-boundary rules of `rachi-qml-lint`, the checker of `rachi-dev qml-lint`.
//!
//! The walk stays inside the directory: a symlink is a finding and is never followed, a file that is not
//! regular is never opened, a file is read up to a limit, and the depth and the number of entries are bounded.
//! What could not be read is a finding too (`plugin.file_not_checked`): a plugin passes only when all of its
//! QML was read. This is a static reading of our own plugins, not a sandbox (ADR-0041 p. 8): see the README.

use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use rachi_qml_lint::plugin::{EXTENSIONS, MAX_FILE_BYTES, check_source};
use rachi_qml_lint::{Finding as QmlFinding, QmlLintRule};

use crate::validate::{Finding, FindingId, finding};

/// Directories below the plugin directory that are still entered.
pub const MAX_DEPTH: usize = 16;

/// Directory entries looked at in one plugin; the rest is reported, not read.
pub const MAX_ENTRIES: usize = 4096;

/// Findings of the QML and JavaScript files under `directory`, in the order of their paths.
pub fn validate_qml(directory: &Path) -> Vec<Finding> {
    let mut walk = Walk {
        findings: Vec::new(),
        entries: 0,
        stopped: false,
    };
    walk.directory(directory, "", 0);
    walk.findings
}

struct Walk {
    findings: Vec<Finding>,
    entries: usize,
    stopped: bool,
}

impl Walk {
    fn not_checked(&mut self, relative: &str, why: impl std::fmt::Display) {
        let shown = if relative.is_empty() { "." } else { relative };
        self.findings.push(finding(
            FindingId::FileNotChecked,
            format!("{shown}: {why}"),
        ));
    }

    fn directory(&mut self, path: &Path, relative: &str, depth: usize) {
        let mut names = match read_names(path) {
            Ok(names) => names,
            Err(cause) => return self.not_checked(relative, format!("unreadable: {cause}")),
        };
        names.sort();
        for name in names {
            if self.stopped {
                return;
            }
            self.entries += 1;
            if self.entries > MAX_ENTRIES {
                self.stopped = true;
                return self.not_checked(
                    "",
                    format!("more than {MAX_ENTRIES} entries, the rest is not read"),
                );
            }
            let child = if relative.is_empty() {
                name.clone()
            } else {
                format!("{relative}/{name}")
            };
            self.entry(&path.join(&name), &child, depth);
        }
    }

    fn entry(&mut self, path: &Path, relative: &str, depth: usize) {
        let kind = match fs::symlink_metadata(path) {
            Ok(metadata) => metadata.file_type(),
            Err(cause) => return self.not_checked(relative, format!("unreadable: {cause}")),
        };
        if kind.is_symlink() {
            self.not_checked(relative, "a symlink, not followed");
        } else if kind.is_dir() {
            if depth >= MAX_DEPTH {
                self.not_checked(relative, format!("deeper than {MAX_DEPTH} directories"));
            } else {
                self.directory(path, relative, depth + 1);
            }
        } else if is_checked(relative) {
            if !kind.is_file() {
                return self.not_checked(relative, "not a regular file");
            }
            match read_text(path, MAX_FILE_BYTES) {
                Ok(source) => self.findings.extend(
                    check_source(relative, &source)
                        .into_iter()
                        .filter_map(plugin_finding),
                ),
                Err(why) => self.not_checked(relative, why),
            }
        }
    }
}

fn read_names(directory: &Path) -> std::io::Result<Vec<String>> {
    fs::read_dir(directory)?
        .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
        .collect()
}

fn is_checked(relative: &str) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    name.rsplit_once('.').is_some_and(|(_, extension)| {
        EXTENSIONS
            .iter()
            .any(|checked| extension.eq_ignore_ascii_case(checked))
    })
}

/// Why a file was not read.
#[derive(Debug, PartialEq, Eq)]
pub enum Unread {
    Symlink,
    NotRegular,
    TooLarge(u64),
    NotUtf8,
    Io(String),
}

impl std::fmt::Display for Unread {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Symlink => formatter.write_str("a symlink, not followed"),
            Self::NotRegular => formatter.write_str("not a regular file"),
            Self::TooLarge(limit) => write!(formatter, "larger than {limit} bytes"),
            Self::NotUtf8 => formatter.write_str("not UTF-8 text"),
            Self::Io(cause) => write!(formatter, "unreadable: {cause}"),
        }
    }
}

/// The text of a regular file of at most `limit` bytes. A symlink is not followed and a special file is not
/// opened; no more than `limit + 1` bytes are ever read, whatever the file became after it was looked at.
pub fn read_text(path: &Path, limit: u64) -> Result<String, Unread> {
    let io = |cause: std::io::Error| Unread::Io(cause.to_string());
    let metadata = fs::symlink_metadata(path).map_err(io)?;
    if metadata.file_type().is_symlink() {
        return Err(Unread::Symlink);
    }
    if !metadata.is_file() {
        return Err(Unread::NotRegular);
    }
    if metadata.len() > limit {
        return Err(Unread::TooLarge(limit));
    }
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(io)?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(io)?;
    if bytes.len() as u64 > limit {
        return Err(Unread::TooLarge(limit));
    }
    String::from_utf8(bytes).map_err(|_| Unread::NotUtf8)
}

/// A finding of the checker as a finding of `rachi plugin validate`; `file:line: message` is the evidence.
fn plugin_finding(found: QmlFinding) -> Option<Finding> {
    let id = match found.rule {
        QmlLintRule::RuntimeBoundary => FindingId::QmlRuntimeBoundary,
        QmlLintRule::JsLoop => FindingId::QmlJsLoop,
        QmlLintRule::JsFunctionLength => FindingId::QmlJsFunctionLength,
        // Rules of the files of `Rachi.Ui` and of the `qmllint` wrapper: the plugin checker gives none.
        QmlLintRule::HostImport
        | QmlLintRule::ImportNotAllowed
        | QmlLintRule::SingletonImport
        | QmlLintRule::QmllintWarning
        | QmlLintRule::QtMissing
        | QmlLintRule::NumericLiteral
        | QmlLintRule::HorizontalX
        | QmlLintRule::DirectionCompare
        | QmlLintRule::UserStringLiteral
        | QmlLintRule::QtTranslation
        | QmlLintRule::InteractiveWithoutAccessible
        | QmlLintRule::AccessibleNameSource => return None,
    };
    Some(finding(
        id,
        format!("{}:{}: {}", found.file, found.line, found.message),
    ))
}
