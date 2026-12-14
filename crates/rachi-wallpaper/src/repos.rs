//! `repos.toml`: the wallpaper repositories a user follows.
//!
//! The package `rachi-wallpapers` ships one built-in entry (a `repos.toml` of its own in the system layer);
//! without the package the same entry is built in. The user's file is merged over it by `id`: an entry
//! with a known `id` changes only the fields it names, any other entry is added after the built-in one.
//! The file never holds a token.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use rachi_agent::AgentError;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::error::io_failure;
use crate::stores::{BUILT_IN_REPO, DEFAULT_NAME};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Public,
    Private,
}

/// One followed repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Repo {
    pub id: String,
    /// `owner/name`
    pub url: String,
    pub kind: Kind,
    pub enabled: bool,
    pub mirror: Option<String>,
}

/// One `[[repo]]` block as written; in the user's file only `id` is required for a known repository.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RepoBlock {
    /// Short name; the key of the merge
    pub id: String,
    /// `owner/name`; required for a repository the built-in list does not know
    pub url: Option<String>,
    /// `public` (default) or `private` (needs a GitHub token)
    pub kind: Option<Kind>,
    /// Default `true`
    pub enabled: Option<bool>,
    /// A mirror of the objects, tried before the source
    pub mirror: Option<String>,
}

/// The file `repos.toml`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReposFile {
    #[serde(default)]
    pub repo: Vec<RepoBlock>,
}

impl Repo {
    /// The public repository of the project.
    pub fn built_in() -> Self {
        Self {
            id: DEFAULT_NAME.into(),
            url: BUILT_IN_REPO.into(),
            kind: Kind::Public,
            enabled: true,
            mirror: None,
        }
    }

    fn from_block(block: RepoBlock) -> Result<Self, AgentError> {
        let url = block.url.ok_or_else(|| {
            invalid(format!(
                "repos.toml: the repository {:?} needs a url (owner/name)",
                block.id
            ))
        })?;
        Ok(Self {
            id: block.id,
            url,
            kind: block.kind.unwrap_or(Kind::Public),
            enabled: block.enabled.unwrap_or(true),
            mirror: block.mirror,
        })
    }

    fn apply(&mut self, block: RepoBlock) {
        if let Some(url) = block.url {
            self.url = url;
        }
        if let Some(kind) = block.kind {
            self.kind = kind;
        }
        if let Some(enabled) = block.enabled {
            self.enabled = enabled;
        }
        if block.mirror.is_some() {
            self.mirror = block.mirror;
        }
    }
}

fn invalid(message: String) -> AgentError {
    AgentError::invalid_input(message)
}

fn is_id(text: &str) -> bool {
    !text.is_empty()
        && text.chars().all(|character| {
            character.is_ascii_lowercase()
                || character.is_ascii_digit()
                || matches!(character, '-' | '_' | '.')
        })
        && !text.starts_with('.')
}

fn is_slug(text: &str) -> bool {
    let part = |piece: &str| {
        !piece.is_empty()
            && piece.chars().all(|character| {
                character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.')
            })
    };
    text.split_once('/')
        .is_some_and(|(owner, name)| part(owner) && part(name))
}

fn validated(repo: Repo) -> Result<Repo, AgentError> {
    if !is_id(&repo.id) {
        return Err(invalid(format!(
            "repos.toml: id {:?}: lowercase letters, digits, . _ -",
            repo.id
        )));
    }
    if !is_slug(&repo.url) {
        return Err(invalid(format!(
            "repos.toml: the url of {:?} must be owner/name",
            repo.id
        )));
    }
    Ok(repo)
}

/// Parses `repos.toml`; the blocks keep their order.
pub fn parse(text: &str) -> Result<Vec<RepoBlock>, AgentError> {
    toml::from_str::<ReposFile>(text)
        .map(|file| file.repo)
        .map_err(|error| invalid(format!("repos.toml: {error}")))
}

/// The base list with the user's blocks merged over it: same `id` changes the named fields, a new `id` is added.
pub fn merge(base: Vec<Repo>, user: Vec<RepoBlock>) -> Result<Vec<Repo>, AgentError> {
    let mut merged = base;
    for block in user {
        match merged.iter_mut().find(|repo| repo.id == block.id) {
            Some(known) => known.apply(block),
            None => merged.push(Repo::from_block(block)?),
        }
    }
    merged.into_iter().map(validated).collect()
}

fn read_optional(path: &Path) -> Result<Option<String>, AgentError> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(io_failure(path, error)),
    }
}

/// The repositories the package ships: its file, or the one built-in entry without the package.
pub fn load_shipped(package_file: &Path) -> Result<Vec<Repo>, AgentError> {
    match read_optional(package_file)? {
        Some(text) => merge(Vec::new(), parse(&text)?),
        None => Ok(vec![Repo::built_in()]),
    }
}

/// The repositories of a user: the package's file (or the built-in entry) with the user's file merged over it.
pub fn load(package_file: &Path, user_file: &Path) -> Result<Vec<Repo>, AgentError> {
    let base = load_shipped(package_file)?;
    let user = match read_optional(user_file)? {
        Some(text) => parse(&text)?,
        None => Vec::new(),
    };
    merge(base, user)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(text: &str) -> Vec<RepoBlock> {
        parse(text).expect("a valid file")
    }

    #[test]
    fn merge_adds_a_user_entry_after_the_built_in_one() {
        let merged = merge(
            vec![Repo::built_in()],
            user("[[repo]]\nid = \"mine\"\nurl = \"ann/walls\"\nkind = \"private\"\n"),
        )
        .expect("merged");
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0], Repo::built_in());
        assert_eq!(merged[1].url, "ann/walls");
        assert_eq!(merged[1].kind, Kind::Private);
        assert!(merged[1].enabled);
    }

    #[test]
    fn merge_overrides_only_the_named_fields_of_a_known_id() {
        let merged = merge(
            vec![Repo::built_in()],
            user("[[repo]]\nid = \"public\"\nenabled = false\nmirror = \"ann/mirror\"\n"),
        )
        .expect("merged");
        assert_eq!(merged.len(), 1);
        assert!(!merged[0].enabled);
        assert_eq!(merged[0].mirror.as_deref(), Some("ann/mirror"));
        assert_eq!(merged[0].url, BUILT_IN_REPO);
    }

    #[test]
    fn a_new_entry_without_url_is_invalid() {
        let refused = merge(Vec::new(), user("[[repo]]\nid = \"mine\"\n"));
        assert!(refused.is_err());
    }

    #[test]
    fn bad_id_url_and_unknown_keys_are_invalid() {
        for text in [
            "[[repo]]\nid = \"Bad Id\"\nurl = \"a/b\"\n",
            "[[repo]]\nid = \"x\"\nurl = \"not a slug\"\n",
            "[[repo]]\nid = \"x\"\nurl = \"a/b\"\ntoken = \"nope\"\n",
            "[[repo]]\nid = \"x\"\nurl = \"a/b\"\nkind = \"secret\"\n",
        ] {
            let outcome = parse(text).and_then(|blocks| merge(Vec::new(), blocks));
            assert!(outcome.is_err(), "{text}");
        }
    }

    #[test]
    fn load_without_any_file_is_the_built_in_entry() {
        let folder = tempfile::tempdir().expect("a folder");
        let repos =
            load(&folder.path().join("a.toml"), &folder.path().join("b.toml")).expect("repos");
        assert_eq!(repos, vec![Repo::built_in()]);
    }

    #[test]
    fn load_reads_the_package_file_then_the_user_file() {
        let folder = tempfile::tempdir().expect("a folder");
        let package = folder.path().join("package.toml");
        let own = folder.path().join("own.toml");
        fs::write(
            &package,
            "[[repo]]\nid = \"public\"\nurl = \"rachi-os/rachi-wallpapers\"\n",
        )
        .expect("write");
        fs::write(&own, "[[repo]]\nid = \"public\"\nurl = \"ann/fork\"\n").expect("write");
        let repos = load(&package, &own).expect("repos");
        assert_eq!(repos.len(), 1);
        assert_eq!(repos[0].url, "ann/fork");
    }
}
