//! The local layout under `local/` (git-ignored) and its read side.
//!
//! ```text
//! objects/<aa>/<sha256>.<ext>          the original, kept once
//! objects/<aa>/<sha256>.thumb.webp     480 px preview
//! objects/<aa>/<sha256>.screen.webp    1920 px preview
//! objects/<aa>/<sha256>.json           what is known of the bytes
//! inbox/<source>/<name>/meta.json      one entry per source id
//! index.json                           source id -> sha256 and entry, checked before any download
//! sets/<name>.json                     lists of ids and sha256
//! state.json                           progress of `pull`
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use rachi_agent::AgentError;
use serde_json::{Map, Value, json};

use crate::files::{read_json_lenient, write_json_atomic};

pub const LOCAL: &str = "local";
const SHA_LEN: usize = 64;
const DEFAULT_EXT: &str = "jpg";

pub fn local_dir(root: &Path) -> PathBuf {
    root.join(LOCAL)
}

pub fn objects_dir(root: &Path) -> PathBuf {
    local_dir(root).join("objects")
}

pub fn inbox_dir(root: &Path) -> PathBuf {
    local_dir(root).join("inbox")
}

pub fn sets_dir(root: &Path) -> PathBuf {
    local_dir(root).join("sets")
}

pub fn index_path(root: &Path) -> PathBuf {
    local_dir(root).join("index.json")
}

pub fn state_path(root: &Path) -> PathBuf {
    local_dir(root).join("state.json")
}

/// The four files of one object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectPaths {
    pub original: PathBuf,
    pub thumb: PathBuf,
    pub screen: PathBuf,
    pub info: PathBuf,
}

/// Paths of the object `sha` whose original has the extension `ext`; the folder is the first two hex digits.
pub fn object_paths(root: &Path, sha: &str, ext: &str) -> ObjectPaths {
    let folder = objects_dir(root).join(sha.get(..2).unwrap_or(sha));
    ObjectPaths {
        original: folder.join(format!("{sha}.{ext}")),
        thumb: folder.join(format!("{sha}.thumb.webp")),
        screen: folder.join(format!("{sha}.screen.webp")),
        info: folder.join(format!("{sha}.json")),
    }
}

/// What is known of the bytes (`<sha>.json`), when that file reads.
pub fn object_info(root: &Path, sha: &str) -> Option<Value> {
    read_json_lenient(&object_paths(root, sha, DEFAULT_EXT).info)
}

/// The object is kept when its info file names an extension and the original is there.
pub fn has_object(root: &Path, sha: &str) -> bool {
    let Some(info) = object_info(root, sha) else {
        return false;
    };
    let Some(ext) = info.get("ext").and_then(Value::as_str) else {
        return false;
    };
    object_paths(root, sha, ext).original.is_file()
}

/// Every file of the object store by the sha256 its name starts with (`<64 hex>` then `.` or the end).
pub fn list_object_hashes(root: &Path) -> BTreeMap<String, Vec<PathBuf>> {
    let mut found: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    for folder in sorted_children(&objects_dir(root)) {
        for path in sorted_children(&folder)
            .into_iter()
            .filter(|path| path.is_file())
        {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if let Some(sha) = leading_sha(&name) {
                found.entry(sha.to_owned()).or_default().push(path.clone());
            }
        }
    }
    found
}

fn leading_sha(name: &str) -> Option<&str> {
    let head = name.get(..SHA_LEN)?;
    let hex = head
        .bytes()
        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    let ends = name.len() == SHA_LEN || name.as_bytes()[SHA_LEN] == b'.';
    (hex && ends).then_some(head)
}

fn sorted_children(folder: &Path) -> Vec<PathBuf> {
    let Ok(reader) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut children: Vec<PathBuf> = reader
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .collect();
    children.sort();
    children
}

fn sha_of(value: &Value) -> Option<String> {
    value
        .get("sha256")
        .and_then(Value::as_str)
        .filter(|sha| !sha.is_empty())
        .map(str::to_owned)
}

/// The sha256 of every inbox entry and of every image of every set.
pub fn referenced_hashes(root: &Path) -> BTreeSet<String> {
    let mut hashes = BTreeSet::new();
    for source in sorted_children(&inbox_dir(root)) {
        for entry in sorted_children(&source) {
            let meta = read_json_lenient(&entry.join("meta.json"));
            hashes.extend(meta.as_ref().and_then(sha_of));
        }
    }
    for path in sorted_children(&sets_dir(root)) {
        if path.extension().is_none_or(|ext| ext != "json") {
            continue;
        }
        let set = read_json_lenient(&path);
        let images = set
            .as_ref()
            .and_then(|set| set.get("images"))
            .and_then(Value::as_array);
        hashes.extend(images.into_iter().flatten().filter_map(sha_of));
    }
    hashes
}

/// The objects nothing refers to: what `gc` deletes.
pub fn unreferenced_objects(root: &Path) -> BTreeMap<String, Vec<PathBuf>> {
    let keep = referenced_hashes(root);
    list_object_hashes(root)
        .into_iter()
        .filter(|(sha, _)| !keep.contains(sha))
        .collect()
}

/// `local/index.json`: `{"ids": {key: {"sha256", "entry"} | {"skipped": reason}}}`.
#[derive(Debug, Clone, PartialEq)]
pub struct Index {
    path: PathBuf,
    pub ids: Map<String, Value>,
}

impl Index {
    pub fn load(root: &Path) -> Self {
        let path = index_path(root);
        let ids = read_json_lenient(&path)
            .and_then(|data| data.get("ids").and_then(Value::as_object).cloned())
            .unwrap_or_default();
        Self { path, ids }
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.ids.get(key)
    }

    /// Stores the value and saves, unless it is already there.
    pub fn set(&mut self, key: &str, value: Value) -> Result<(), AgentError> {
        if self.ids.get(key) == Some(&value) {
            return Ok(());
        }
        self.ids.insert(key.to_owned(), value);
        self.save()
    }

    pub fn save(&self) -> Result<(), AgentError> {
        write_json_atomic(&self.path, &json!({ "ids": self.ids }))
    }

    /// Drops every key whose entry has a sha256 in `gone`, then saves.
    pub fn forget_hashes(&mut self, gone: &BTreeSet<String>) -> Result<(), AgentError> {
        self.ids.retain(|_, value| {
            !value
                .get("sha256")
                .and_then(Value::as_str)
                .is_some_and(|sha| gone.contains(sha))
        });
        self.save()
    }
}

/// The progress of `pull` (`local/state.json`); an object, empty when the file is missing or broken.
pub fn read_state(root: &Path) -> Map<String, Value> {
    match read_json_lenient(&state_path(root)) {
        Some(Value::Object(state)) => state,
        _ => Map::new(),
    }
}

pub fn write_state(root: &Path, state: &Map<String, Value>) -> Result<(), AgentError> {
    write_json_atomic(&state_path(root), state)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA_A: &str = "aa11111111111111111111111111111111111111111111111111111111111111";
    const SHA_B: &str = "bb22222222222222222222222222222222222222222222222222222222222222";

    fn put_object(root: &Path, sha: &str, ext: &str) {
        let paths = object_paths(root, sha, ext);
        fs::create_dir_all(paths.original.parent().unwrap()).unwrap();
        fs::write(&paths.original, b"x").unwrap();
        fs::write(&paths.thumb, b"x").unwrap();
        fs::write(&paths.info, format!("{{\"ext\": \"{ext}\"}}")).unwrap();
    }

    fn put_entry(root: &Path, slug: &str, sha: &str) {
        let folder = inbox_dir(root).join("wallhaven").join(slug);
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("meta.json"),
            format!("{{\"sha256\": \"{sha}\"}}"),
        )
        .unwrap();
    }

    #[test]
    fn object_paths_two_hex_dir() {
        let paths = object_paths(Path::new("r"), SHA_A, "png");
        let folder = Path::new("r/local/objects/aa");
        assert_eq!(paths.original, folder.join(format!("{SHA_A}.png")));
        assert_eq!(paths.thumb, folder.join(format!("{SHA_A}.thumb.webp")));
        assert_eq!(paths.screen, folder.join(format!("{SHA_A}.screen.webp")));
        assert_eq!(paths.info, folder.join(format!("{SHA_A}.json")));
    }

    #[test]
    fn has_object_needs_info_and_original() {
        let root = tempfile::tempdir().unwrap();
        assert!(!has_object(root.path(), SHA_A));
        put_object(root.path(), SHA_A, "png");
        assert!(has_object(root.path(), SHA_A));
        fs::remove_file(object_paths(root.path(), SHA_A, "png").original).unwrap();
        assert!(!has_object(root.path(), SHA_A));
    }

    #[test]
    fn list_object_hashes_groups_files_and_skips_strangers() {
        let root = tempfile::tempdir().unwrap();
        put_object(root.path(), SHA_A, "png");
        let folder = objects_dir(root.path()).join("aa");
        fs::write(folder.join("notes.txt"), b"x").unwrap();
        fs::write(folder.join(format!("{SHA_A}x.png")), b"x").unwrap();
        let found = list_object_hashes(root.path());
        assert_eq!(found.keys().collect::<Vec<_>>(), [SHA_A]);
        assert_eq!(found[SHA_A].len(), 3);
    }

    #[test]
    fn unreferenced_lists_only_orphans() {
        let root = tempfile::tempdir().unwrap();
        put_object(root.path(), SHA_A, "png");
        put_object(root.path(), SHA_B, "png");
        put_entry(root.path(), "wallhaven-abc123", SHA_A);
        let orphans = unreferenced_objects(root.path());
        assert_eq!(orphans.keys().collect::<Vec<_>>(), [SHA_B]);
        assert!(
            orphans[SHA_B]
                .iter()
                .all(|path| path.starts_with(objects_dir(root.path())))
        );
    }

    #[test]
    fn objects_a_set_refers_to_are_kept() {
        let root = tempfile::tempdir().unwrap();
        put_object(root.path(), SHA_A, "png");
        fs::create_dir_all(sets_dir(root.path())).unwrap();
        let set = sets_dir(root.path()).join("keep.json");
        fs::write(
            &set,
            format!("{{\"images\": [{{\"id\": \"x\", \"sha256\": \"{SHA_A}\"}}]}}"),
        )
        .unwrap();
        assert!(unreferenced_objects(root.path()).is_empty());
        fs::remove_file(set).unwrap();
        assert_eq!(unreferenced_objects(root.path()).len(), 1);
    }

    #[test]
    fn index_round_trip_and_forget() {
        let root = tempfile::tempdir().unwrap();
        let mut index = Index::load(root.path());
        assert!(index.ids.is_empty());
        index
            .set(
                "wallhaven:abc",
                json!({"sha256": SHA_A, "entry": "wallhaven/x"}),
            )
            .unwrap();
        index
            .set("pexels:1", json!({"skipped": "too small"}))
            .unwrap();
        let mut again = Index::load(root.path());
        assert_eq!(
            again.get("pexels:1"),
            Some(&json!({"skipped": "too small"}))
        );
        again
            .forget_hashes(&BTreeSet::from([SHA_A.to_owned()]))
            .unwrap();
        assert_eq!(
            Index::load(root.path()).ids.keys().collect::<Vec<_>>(),
            ["pexels:1"]
        );
    }

    #[test]
    fn broken_state_and_index_read_as_empty() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(local_dir(root.path())).unwrap();
        fs::write(state_path(root.path()), "[1]").unwrap();
        fs::write(index_path(root.path()), "{oops").unwrap();
        assert!(read_state(root.path()).is_empty());
        assert!(Index::load(root.path()).ids.is_empty());
        let mut state = Map::new();
        state.insert("queries".into(), json!({}));
        write_state(root.path(), &state).unwrap();
        assert_eq!(read_state(root.path()), state);
    }
}
