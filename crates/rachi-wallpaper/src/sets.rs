//! `set build`, `gc` and `rename` (`sets.py`): what the maintainer does with the local store.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rachi_agent::AgentError;
use serde::Serialize;
use serde_json::{Value, json};

use crate::entries::{Entry, entry_dir, find_entry, list_entries, text_of, write_entry};
use crate::files::write_json_atomic;
use crate::library::rebuild;
use crate::names::validate_name;
use crate::object_store::{Index, has_object, objects_dir, sets_dir, unreferenced_objects};
use crate::sources::SourcesFile;

const DEFAULT_SOURCES: &str = "sources.toml";
const SECONDS_PER_DAY: u64 = 86_400;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SetReport {
    pub path: String,
    pub images: usize,
    pub present: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GcReport {
    pub objects: Vec<String>,
    pub bytes: u64,
    pub deleted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RenameReport {
    pub old: String,
    pub new: String,
}

fn is_set_name(name: &str) -> bool {
    let mut characters = name.chars();
    let first_ok = characters
        .next()
        .is_some_and(|first| first.is_ascii_lowercase() || first.is_ascii_digit());
    first_ok
        && characters.all(|character| {
            character.is_ascii_lowercase()
                || character.is_ascii_digit()
                || matches!(character, '.' | '_' | '-')
        })
}

/// `YYYY-MM-DDTHH:MM:SSZ` of a Unix time (civil-from-days, proleptic Gregorian).
fn utc_text(unix_seconds: u64) -> String {
    let days = i64::try_from(unix_seconds / SECONDS_PER_DAY).unwrap_or(0) + 719_468;
    let seconds = unix_seconds % SECONDS_PER_DAY;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        seconds / 3600,
        seconds % 3600 / 60,
        seconds % 60
    )
}

fn now_text() -> String {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs());
    utc_text(elapsed)
}

/// Writes `local/sets/<name>.json`, the ids and sha256 of the sources file and whether each object is here.
/// It copies nothing; the set only keeps its objects from `gc`.
pub fn build_set(root: &Path, name: &str, sources: Option<&str>) -> Result<SetReport, AgentError> {
    if !is_set_name(name) {
        return Err(AgentError::invalid_input(
            "set name: lowercase letters, digits, . _ -",
        ));
    }
    let file = SourcesFile::read(&root.join(sources.unwrap_or(DEFAULT_SOURCES)))?;
    let listed: Vec<Value> = file
        .images()
        .iter()
        .filter(|image| image.withdrawn.is_none())
        .filter_map(|image| {
            image
                .sha256
                .as_deref()
                .filter(|sha| !sha.is_empty())
                .map(|sha| (image, sha))
        })
        .map(
            |(image, sha)| json!({"id": image.id, "sha256": sha, "present": has_object(root, sha)}),
        )
        .collect();
    let present = listed
        .iter()
        .filter(|item| item["present"] == json!(true))
        .count();
    let path = sets_dir(root).join(format!("{name}.json"));
    write_json_atomic(
        &path,
        &json!({"name": name, "built_at": now_text(), "images": listed}),
    )?;
    Ok(SetReport {
        path: path.display().to_string(),
        images: listed.len(),
        present,
    })
}

/// Deletes the objects nothing refers to (the library is rebuilt before and after); with `dry_run` it only
/// reports them. `bytes` is the size of every file that goes.
pub fn gc(root: &Path, dry_run: bool) -> Result<GcReport, AgentError> {
    if !dry_run {
        rebuild(root)?;
    }
    let doomed = unreferenced_objects(root);
    let bytes = doomed
        .values()
        .flatten()
        .map(|path| fs::metadata(path).map_or(0, |meta| meta.len()))
        .sum();
    let objects: Vec<String> = doomed.keys().cloned().collect();
    if !dry_run {
        for path in doomed.values().flatten() {
            let _ = fs::remove_file(path);
        }
        Index::load(root).forget_hashes(&objects.iter().cloned().collect::<BTreeSet<_>>())?;
        remove_empty_folders(&objects_dir(root));
        rebuild(root)?;
    }
    Ok(GcReport {
        objects,
        bytes,
        deleted: !dry_run,
    })
}

fn remove_empty_folders(base: &Path) {
    let Ok(reader) = fs::read_dir(base) else {
        return;
    };
    for folder in reader
        .filter_map(|child| child.ok())
        .map(|child| child.path())
    {
        if folder.is_dir() {
            let _ = fs::remove_dir(&folder);
        }
    }
}

/// Writes the entry under its new name, removes the old folder and repoints the index and the `also_from` lists.
fn move_entry(
    root: &Path,
    entry: &mut Entry,
    new_name: &str,
    index: &mut Index,
) -> Result<(), AgentError> {
    let source = text_of(entry, "source").unwrap_or_default().to_owned();
    let old_name = text_of(entry, "name").unwrap_or_default().to_owned();
    entry.insert("name".into(), json!(new_name));
    write_entry(root, entry)?;
    let old_folder = entry_dir(root, &source, &old_name);
    let _ = fs::remove_file(old_folder.join("meta.json"));
    let _ = fs::remove_dir(&old_folder);
    let (old_ref, new_ref) = (
        format!("{source}/{old_name}"),
        format!("{source}/{new_name}"),
    );
    for value in index.ids.values_mut() {
        if value.get("entry").and_then(Value::as_str) == Some(old_ref.as_str()) {
            value["entry"] = json!(new_ref);
        }
    }
    index.save()?;
    for mut other in list_entries(root) {
        let Some(Value::Array(also)) = other.get("also_from") else {
            continue;
        };
        if !also
            .iter()
            .any(|item| item.as_str() == Some(old_ref.as_str()))
        {
            continue;
        }
        let mut renamed: Vec<String> = also
            .iter()
            .filter_map(Value::as_str)
            .map(|item| {
                if item == old_ref {
                    new_ref.clone()
                } else {
                    item.to_owned()
                }
            })
            .collect();
        renamed.sort();
        other.insert("also_from".into(), json!(renamed));
        write_entry(root, &other)?;
    }
    Ok(())
}

/// Gives an inbox entry another readable name (marks it `renamed`), moves its folder and rebuilds the library.
pub fn rename(root: &Path, name: &str, new_name: &str) -> Result<RenameReport, AgentError> {
    validate_name(new_name)?;
    let Some(mut entry) = find_entry(root, name) else {
        return Err(AgentError::invalid_input(format!(
            "no inbox entry named {name} (see `list`)"
        )));
    };
    let source = text_of(&entry, "source").unwrap_or_default().to_owned();
    let taken = list_entries(root).iter().any(|other| {
        text_of(other, "name") == Some(new_name)
            && text_of(other, "source") == Some(source.as_str())
    });
    if taken {
        return Err(AgentError::invalid_input(format!(
            "the name {new_name} is already used"
        )));
    }
    let old = text_of(&entry, "name").unwrap_or_default().to_owned();
    entry.remove("_unnamed");
    entry.insert("renamed".into(), json!(true));
    let mut index = Index::load(root);
    move_entry(root, &mut entry, new_name, &mut index)?;
    rebuild(root)?;
    Ok(RenameReport {
        old: format!("{source}/{old}"),
        new: format!("{source}/{new_name}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{library_dir, listing};
    use crate::object_store::{inbox_dir, object_paths};

    const SHA: &str = "ab11111111111111111111111111111111111111111111111111111111111111";
    const STRAY: &str = "ff22222222222222222222222222222222222222222222222222222222222222";

    fn put_object(root: &Path, sha: &str) {
        let paths = object_paths(root, sha, "png");
        fs::create_dir_all(paths.original.parent().unwrap()).unwrap();
        fs::write(&paths.original, b"image").unwrap();
        fs::write(&paths.thumb, b"th").unwrap();
        fs::write(&paths.info, r#"{"ext": "png"}"#).unwrap();
    }

    fn populate(root: &Path) {
        put_object(root, SHA);
        let folder = inbox_dir(root).join("wallhaven/landscape-fog-001");
        fs::create_dir_all(&folder).unwrap();
        let meta = format!(
            r#"{{"name": "landscape-fog-001", "slug": "wallhaven-abc", "genre": "landscape", "sha256": "{SHA}", "ext": "png"}}"#
        );
        fs::write(folder.join("meta.json"), meta).unwrap();
        fs::create_dir_all(root.join("local")).unwrap();
        let index = json!({"ids": {"wallhaven:abc": {"sha256": SHA, "entry": "wallhaven/landscape-fog-001"}}});
        write_json_atomic(&root.join("local/index.json"), &index).unwrap();
    }

    #[test]
    fn utc_text_is_the_calendar_date() {
        assert_eq!(utc_text(0), "1970-01-01T00:00:00Z");
        assert_eq!(utc_text(1_781_000_000), "2026-06-09T10:13:20Z");
        assert_eq!(utc_text(951_782_400 + 86_399), "2000-02-29T23:59:59Z");
    }

    #[test]
    fn set_build_copies_nothing() {
        let root = tempfile::tempdir().unwrap();
        populate(root.path());
        let sources = format!(
            "[[image]]\nid = \"landscape-001\"\nsha256 = \"{SHA}\"\n\n[[image]]\nid = \"landscape-002\"\nsha256 = \"{}\"\n",
            "0".repeat(64)
        );
        fs::write(root.path().join("sources.toml"), sources).unwrap();
        let before = fs::read_dir(objects_dir(root.path()).join("ab"))
            .unwrap()
            .count();
        let report = build_set(root.path(), "set-2026.12", None).unwrap();
        assert_eq!((report.images, report.present), (2, 1));
        let data: Value = serde_json::from_str(&fs::read_to_string(&report.path).unwrap()).unwrap();
        assert_eq!(
            data["images"][0],
            json!({"id": "landscape-001", "sha256": SHA, "present": true})
        );
        assert_eq!(data["images"][1]["present"], json!(false));
        assert_eq!(
            fs::read_dir(objects_dir(root.path()).join("ab"))
                .unwrap()
                .count(),
            before
        );
        assert!(build_set(root.path(), "Bad Name", None).is_err());
    }

    #[test]
    fn gc_dry_run_deletes_nothing_and_gc_keeps_referenced() {
        let root = tempfile::tempdir().unwrap();
        populate(root.path());
        put_object(root.path(), STRAY);
        let dry = gc(root.path(), true).unwrap();
        assert_eq!(
            (dry.objects.as_slice(), dry.bytes, dry.deleted),
            ([STRAY.to_owned()].as_slice(), 5 + 2 + 14, false)
        );
        assert!(object_paths(root.path(), STRAY, "png").original.is_file());
        let real = gc(root.path(), false).unwrap();
        assert!(real.deleted);
        assert!(!object_paths(root.path(), STRAY, "png").original.exists());
        assert!(!objects_dir(root.path()).join("ff").exists());
        assert!(object_paths(root.path(), SHA, "png").original.is_file());
        assert_eq!(listing(root.path()), ["landscape/landscape-fog-001.png"]);
    }

    #[test]
    fn gc_keeps_objects_a_set_refers_to() {
        let root = tempfile::tempdir().unwrap();
        populate(root.path());
        fs::write(
            root.path().join("sources.toml"),
            format!("[[image]]\nid = \"a\"\nsha256 = \"{SHA}\"\n"),
        )
        .unwrap();
        build_set(root.path(), "keep", None).unwrap();
        fs::remove_dir_all(inbox_dir(root.path())).unwrap();
        assert!(gc(root.path(), true).unwrap().objects.is_empty());
        fs::remove_file(sets_dir(root.path()).join("keep.json")).unwrap();
        assert_eq!(gc(root.path(), true).unwrap().objects, [SHA]);
    }

    #[test]
    fn rename_moves_all_four_files() {
        let root = tempfile::tempdir().unwrap();
        populate(root.path());
        rebuild(root.path()).unwrap();
        let report = rename(root.path(), "landscape-fog-001", "my-favourite-fog").unwrap();
        assert_eq!(report.new, "wallhaven/my-favourite-fog");
        let entry = find_entry(root.path(), "my-favourite-fog").unwrap();
        assert_eq!(entry["renamed"], json!(true));
        assert_eq!(text_of(&entry, "slug"), Some("wallhaven-abc"));
        assert!(
            !inbox_dir(root.path())
                .join("wallhaven/landscape-fog-001")
                .exists()
        );
        assert_eq!(listing(root.path()), ["landscape/my-favourite-fog.png"]);
        let index = Index::load(root.path());
        assert_eq!(
            index.get("wallhaven:abc").unwrap()["entry"],
            json!("wallhaven/my-favourite-fog")
        );
        assert!(rename(root.path(), "my-favourite-fog", "my-favourite-fog").is_err());
        assert!(rename(root.path(), "my-favourite-fog", "Bad Name").is_err());
        assert!(rename(root.path(), "nothing", "fine-name").is_err());
        assert!(library_dir(root.path()).is_dir());
    }
}
