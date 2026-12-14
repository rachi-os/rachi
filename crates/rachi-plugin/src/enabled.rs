//! Which installed plugins the user enabled (05.3, «Установка не активирует»).
//!
//! One file, `UserPaths::plugin_enabled_file`: `{"schemaVersion": 1, "enabled": ["<id>", ...]}`
//! with the ids sorted. It lists plugins of both scopes, so enabling a system plugin needs no
//! root. 05.3 leaves the place open; this is the choice of the agent that wrote T12.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};

/// The `schemaVersion` this code writes and the newest one it reads.
pub const SCHEMA_VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Document {
    schema_version: u32,
    enabled: Vec<String>,
}

/// The enabled ids. No file is the empty set; a file that cannot be trusted (not JSON, a field
/// missing, a newer schema) is an `Err` with the reason: nothing is guessed from it.
pub fn read(file: &Path) -> Result<BTreeSet<String>, String> {
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(cause) if cause.kind() == io::ErrorKind::NotFound => return Ok(BTreeSet::new()),
        Err(cause) => return Err(format!("unreadable: {cause}")),
    };
    let document: Document = serde_json::from_str(&text).map_err(|cause| cause.to_string())?;
    if document.schema_version > SCHEMA_VERSION {
        return Err(format!(
            "schemaVersion {} is newer than {SCHEMA_VERSION}",
            document.schema_version
        ));
    }
    Ok(document.enabled.into_iter().collect())
}

/// Writes the set whole or not at all: a temp file next to the target, then `rename`.
pub fn write(file: &Path, enabled: &BTreeSet<String>) -> io::Result<()> {
    if let Some(directory) = file.parent() {
        fs::create_dir_all(directory)?;
    }
    let document = Document {
        schema_version: SCHEMA_VERSION,
        enabled: enabled.iter().cloned().collect(),
    };
    let mut text = serde_json::to_string_pretty(&document).map_err(io::Error::other)?;
    text.push('\n');
    let mut staging = file.as_os_str().to_owned();
    staging.push(".tmp");
    let mut temp = File::create(&staging)?;
    temp.write_all(text.as_bytes())?;
    temp.sync_all()?;
    fs::rename(&staging, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn no_file_is_the_empty_set() {
        let directory = tempfile::tempdir().unwrap();
        assert_eq!(
            read(&directory.path().join("none.json")),
            Ok(BTreeSet::new())
        );
    }

    #[test]
    fn written_ids_come_back_sorted() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("state/enabled.json");
        write(&file, &ids(&["b", "a"])).unwrap();
        assert_eq!(read(&file), Ok(ids(&["a", "b"])));
        let text = fs::read_to_string(&file).unwrap();
        assert!(text.find("\"a\"").unwrap() < text.find("\"b\"").unwrap());
    }

    #[test]
    fn a_broken_or_newer_file_is_not_trusted() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("enabled.json");
        fs::write(&file, "{").unwrap();
        assert!(read(&file).is_err());
        fs::write(&file, r#"{"schemaVersion": 2, "enabled": []}"#).unwrap();
        assert!(read(&file).unwrap_err().contains("newer"));
        fs::write(&file, r#"{"schemaVersion": 1}"#).unwrap();
        assert!(read(&file).is_err());
    }
}
