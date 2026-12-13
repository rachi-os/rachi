//! The acceptance check of undo: is the machine what the record says it was?

use std::collections::BTreeMap;
use std::path::Path;

use rachi_host::Host;
use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::files::ReplacedFile;
use crate::packages::PackagesBefore;
use crate::record::Record;
use crate::stat::ownership_of;

/// One thing that is not as it was.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Difference {
    /// `package`, `explicit package`, `file content`, `file mode`, `file owner`, `file`.
    pub what: String,
    /// The package name or the path.
    pub subject: String,
    pub expected: String,
    pub found: String,
}

/// What [`verify`] found; empty when the machine is as it was.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifyReport {
    pub differences: Vec<Difference>,
}

impl VerifyReport {
    pub fn is_clean(&self) -> bool {
        self.differences.is_empty()
    }
}

/// Compares the machine with the record: the explicit and all installed
/// packages (names and versions) with `packages-before.txt`, and every file
/// the record knows with its copy (bytes, mode, owner) or, for a file that
/// did not exist, with its absence. A part the run never reached (no list of
/// packages, no index of files) has nothing to compare and is skipped.
pub fn verify(host: &mut dyn Host, record: &Record) -> Result<VerifyReport> {
    let mut differences = Vec::new();
    if host.exists(&record.packages_path())? {
        let before = record.packages_before(host)?;
        let now = PackagesBefore::read(host)?;
        differences.extend(package_differences(
            "package",
            &before.installed,
            &now.installed,
        ));
        differences.extend(package_differences(
            "explicit package",
            &before.explicit,
            &now.explicit,
        ));
    }
    if host.exists(&record.files_index_path())? {
        for file in record.replaced_files(host)? {
            differences.extend(file_differences(host, record, &file)?);
        }
    }
    Ok(VerifyReport { differences })
}

fn versions(lines: &[String]) -> BTreeMap<&str, &str> {
    lines
        .iter()
        .map(|line| line.split_once(char::is_whitespace).unwrap_or((line, "")))
        .map(|(name, version)| (name, version.trim()))
        .collect()
}

fn package_differences(what: &str, before: &[String], now: &[String]) -> Vec<Difference> {
    let (was, is) = (versions(before), versions(now));
    let mut names: Vec<&str> = was.keys().chain(is.keys()).copied().collect();
    names.sort_unstable();
    names.dedup();
    names
        .into_iter()
        .filter(|name| was.get(name) != is.get(name))
        .map(|name| Difference {
            what: what.to_owned(),
            subject: name.to_owned(),
            expected: was.get(name).map_or("absent", |version| version).to_owned(),
            found: is.get(name).map_or("absent", |version| version).to_owned(),
        })
        .collect()
}

/// How `file` differs from what the record says: nothing when it is as it
/// was. Shared with the restore of undo, which puts back what this names.
pub(crate) fn file_differences(
    host: &mut dyn Host,
    record: &Record,
    file: &ReplacedFile,
) -> Result<Vec<Difference>> {
    let difference = |what: &str, expected: String, found: String| Difference {
        what: what.to_owned(),
        subject: file.path.clone(),
        expected,
        found,
    };
    let present = host.exists(Path::new(&file.path))?;
    let Some(recorded) = file.ownership.filter(|_| file.existed) else {
        return Ok(if present {
            vec![difference(
                "file",
                "absent".to_owned(),
                "present".to_owned(),
            )]
        } else {
            Vec::new()
        });
    };
    if !present {
        return Ok(vec![difference(
            "file",
            "present".to_owned(),
            "absent".to_owned(),
        )]);
    }
    let mut found = Vec::new();
    let content = host.read(Path::new(&file.path))?.unwrap_or_default();
    let copy = record.read(host, &record.copy_of(&file.path))?;
    if content != copy {
        found.push(difference(
            "file content",
            format!("{} bytes", copy.len()),
            format!("{} bytes", content.len()),
        ));
    }
    let now = ownership_of(host, &file.path)?;
    if now.mode != recorded.mode {
        found.push(difference(
            "file mode",
            format!("{:o}", recorded.mode),
            format!("{:o}", now.mode),
        ));
    }
    if (now.uid, now.gid) != (recorded.uid, recorded.gid) {
        found.push(difference(
            "file owner",
            format!("{}:{}", recorded.uid, recorded.gid),
            format!("{}:{}", now.uid, now.gid),
        ));
    }
    Ok(found)
}
