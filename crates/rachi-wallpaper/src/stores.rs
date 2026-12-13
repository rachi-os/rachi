//! Storage repositories: the `[[store]]` blocks of `wall.toml` and of the git-ignored `local/stores.toml`.
//!
//! A store is a GitHub repository whose releases hold the objects, plus the sources file listing its images.
//! `licences = "open"` is the ADR policy; `"any"` also lets an unknown licence in, for private stores only.
//! No `[[store]]` block in `wall.toml` means the one built-in public store. The local stores are added to
//! the shared ones and never written back to `wall.toml`.

use std::path::Path;

use rachi_agent::AgentError;
use serde::Deserialize;

use crate::error::io_failure;

pub const WALL_FILE: &str = "wall.toml";
pub const LOCAL_STORES_FILE: &str = "local/stores.toml";
pub const DEFAULT_NAME: &str = "public";
pub const BUILT_IN_REPO: &str = "rachi-os/rachi-wallpapers";
pub const BUILT_IN_SOURCES: &str = "sources.toml";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    Public,
    Private,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Policy {
    Open,
    Any,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Store {
    pub name: String,
    pub repo: String,
    pub sources: String,
    pub visibility: Visibility,
    pub licences: Policy,
}

impl Store {
    pub fn open_policy(&self) -> bool {
        self.licences == Policy::Open
    }

    /// The store used when `wall.toml` names none.
    pub fn built_in() -> Self {
        Self {
            name: DEFAULT_NAME.into(),
            repo: BUILT_IN_REPO.into(),
            sources: BUILT_IN_SOURCES.into(),
            visibility: Visibility::Public,
            licences: Policy::Open,
        }
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct RawStore {
    name: Option<String>,
    repo: Option<String>,
    sources: Option<String>,
    visibility: Option<String>,
    licences: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct StoreDocument {
    #[serde(default)]
    pub store: Vec<RawStore>,
}

fn invalid(message: String) -> AgentError {
    AgentError::invalid_input(message)
}

fn parse_store(block: RawStore) -> Result<Store, AgentError> {
    let present = |value: Option<String>| value.filter(|text| !text.is_empty());
    let (name, repo, sources) = (
        present(block.name),
        present(block.repo),
        present(block.sources),
    );
    let missing: Vec<&str> = [
        ("name", name.is_none()),
        ("repo", repo.is_none()),
        ("sources", sources.is_none()),
    ]
    .iter()
    .filter_map(|(key, absent)| absent.then_some(*key))
    .collect();
    let (Some(name), Some(repo), Some(sources)) = (name, repo, sources) else {
        return Err(invalid(format!("[[store]] needs {}", missing.join(", "))));
    };
    let visibility = match block.visibility.as_deref().unwrap_or("public") {
        "public" => Visibility::Public,
        "private" => Visibility::Private,
        _ => {
            return Err(invalid(format!(
                "store {name}: visibility must be one of public, private"
            )));
        }
    };
    let licences = match block.licences.as_deref().unwrap_or("open") {
        "open" => Policy::Open,
        "any" => Policy::Any,
        _ => {
            return Err(invalid(format!(
                "store {name}: licences must be one of open, any"
            )));
        }
    };
    if licences == Policy::Any && visibility != Visibility::Private {
        return Err(invalid(format!(
            "store {name}: licences = \"any\" is only for private stores"
        )));
    }
    Ok(Store {
        name,
        repo,
        sources,
        visibility,
        licences,
    })
}

pub(crate) fn parse_stores(blocks: Vec<RawStore>) -> Result<Vec<Store>, AgentError> {
    blocks.into_iter().map(parse_store).collect()
}

fn read_blocks(path: &Path) -> Result<Vec<RawStore>, AgentError> {
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let text = std::fs::read_to_string(path).map_err(|error| io_failure(path, error))?;
    let document: StoreDocument =
        toml::from_str(&text).map_err(|error| invalid(format!("{}: {error}", path.display())))?;
    Ok(document.store)
}

/// The stores of `wall.toml` (or the built-in public one), then those of `local/stores.toml`.
pub fn load_stores(root: &Path) -> Result<Vec<Store>, AgentError> {
    let mut found = parse_stores(read_blocks(&root.join(WALL_FILE))?)?;
    if found.is_empty() {
        found.push(Store::built_in());
    }
    found.extend(parse_stores(read_blocks(&root.join(LOCAL_STORES_FILE))?)?);
    for (index, store) in found.iter().enumerate() {
        if found[..index]
            .iter()
            .any(|earlier| earlier.name == store.name)
        {
            return Err(invalid(format!(
                "store {} is defined twice (wall.toml, {LOCAL_STORES_FILE})",
                store.name
            )));
        }
    }
    Ok(found)
}

/// The store called `name`, or the public one when no name is given.
pub fn get_store(root: &Path, name: Option<&str>) -> Result<Store, AgentError> {
    let found = load_stores(root)?;
    let wanted = name.unwrap_or(DEFAULT_NAME);
    match found.iter().position(|store| store.name == wanted) {
        Some(index) => Ok(found.into_iter().nth(index).unwrap_or_else(Store::built_in)),
        None => {
            let names: Vec<&str> = found.iter().map(|store| store.name.as_str()).collect();
            Err(invalid(format!(
                "unknown store {wanted}; one of: {}",
                names.join(", ")
            )))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    const PRIVATE: &str = "[[store]]\nname = \"private\"\nrepo = \"fake/x-private\"\nsources = \"local/sources-private.toml\"\nvisibility = \"private\"\nlicences = \"any\"\n";
    const PUBLIC: &str =
        "[[store]]\nname = \"public\"\nrepo = \"fake/x\"\nsources = \"sources.toml\"\n";

    fn root_with(wall: &str) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join(WALL_FILE), wall).unwrap();
        root
    }

    fn names(root: &Path) -> Vec<String> {
        load_stores(root)
            .unwrap()
            .into_iter()
            .map(|store| store.name)
            .collect()
    }

    #[test]
    fn default_is_the_built_in_public_store() {
        let root = tempfile::tempdir().unwrap();
        let chosen = get_store(root.path(), None).unwrap();
        assert_eq!(
            (
                chosen.name.as_str(),
                chosen.repo.as_str(),
                chosen.sources.as_str(),
                chosen.open_policy()
            ),
            ("public", "rachi-os/rachi-wallpapers", "sources.toml", true)
        );
    }

    #[test]
    fn blocks_are_read_and_default_is_public() {
        let root = root_with(&format!("{PUBLIC}\n{PRIVATE}"));
        assert_eq!(get_store(root.path(), None).unwrap().repo, "fake/x");
        let private = get_store(root.path(), Some("private")).unwrap();
        assert_eq!(
            (
                private.visibility,
                private.open_policy(),
                private.sources.as_str()
            ),
            (Visibility::Private, false, "local/sources-private.toml")
        );
    }

    #[test]
    fn local_stores_add_to_the_shared_ones() {
        let root = root_with(PUBLIC);
        fs::create_dir_all(root.path().join("local")).unwrap();
        let local = root.path().join(LOCAL_STORES_FILE);
        fs::write(&local, PRIVATE).unwrap();
        assert_eq!(names(root.path()), ["public", "private"]);
        let wall = fs::read_to_string(root.path().join(WALL_FILE)).unwrap();
        assert!(!wall.contains("private"));
        fs::write(&local, PUBLIC).unwrap();
        assert_eq!(load_stores(root.path()).unwrap_err().id(), "input.invalid");
    }

    #[test]
    fn local_stores_without_shared_blocks_keep_the_built_in_one() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("local")).unwrap();
        fs::write(root.path().join(LOCAL_STORES_FILE), PRIVATE).unwrap();
        assert_eq!(names(root.path()), ["public", "private"]);
    }

    #[test]
    fn unknown_duplicate_and_bad_stores_are_invalid_input() {
        let root = root_with(&format!("{PUBLIC}\n{PRIVATE}"));
        let error = get_store(root.path(), Some("nope")).unwrap_err();
        assert_eq!(error.id(), "input.invalid");
        assert!(
            error.to_string().contains("one of: public, private"),
            "{error}"
        );
        let bad = [
            format!("{PUBLIC}\n{PUBLIC}"),
            "[[store]]\nname = \"a\"\nrepo = \"o/a\"\n".to_owned(),
            PUBLIC.replace("sources.toml\"", "sources.toml\"\nlicences = \"any\""),
            PUBLIC.replace("sources.toml\"", "sources.toml\"\nvisibility = \"secret\""),
            PUBLIC.replace("sources.toml\"", "sources.toml\"\nlicences = \"some\""),
            "[[store".to_owned(),
        ];
        for text in bad {
            let root = root_with(&text);
            assert_eq!(
                load_stores(root.path()).unwrap_err().id(),
                "input.invalid",
                "{text}"
            );
        }
    }

    #[test]
    fn missing_keys_are_named() {
        let root = root_with("[[store]]\nname = \"a\"\n");
        let error = load_stores(root.path()).unwrap_err();
        assert!(error.to_string().contains("needs repo, sources"), "{error}");
    }

    #[test]
    fn repo_wall_toml_names_only_the_public_repository() {
        let text = include_str!("../tests/fixtures/wall.toml");
        let root = root_with(text);
        let found = load_stores(root.path()).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].repo, BUILT_IN_REPO);
    }
}
