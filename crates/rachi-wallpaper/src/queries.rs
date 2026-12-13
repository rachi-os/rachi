//! `queries.toml`: the searches (`[[query]]`) and category crawls (`[[crawl]]`) that `pull` runs.

use std::path::Path;

use rachi_agent::AgentError;
use serde::Deserialize;

use crate::error::io_failure;

pub const CRAWL_SOURCE: &str = "zastavok";
const DEFAULT_LIMIT: u32 = 10;
const DEFAULT_SORTING: &str = "toplist";

/// One thing to pull: a crawl is a query of the source `zastavok` whose `q` is the page address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    pub source: String,
    pub q: String,
    pub genre: String,
    pub atleast: Option<String>,
    pub ratios: Option<String>,
    pub sorting: String,
    pub limit: u32,
    pub anime: bool,
    pub general: bool,
    pub ai_art: bool,
}

impl Query {
    /// What `state.json` calls this query: `genre/source/q`.
    pub fn key(&self) -> String {
        format!("{}/{}/{}", self.genre, self.source, self.q)
    }
}

#[derive(Deserialize)]
struct RawQuery {
    genre: Option<String>,
    source: Option<String>,
    q: Option<String>,
    atleast: Option<String>,
    ratios: Option<String>,
    sorting: Option<String>,
    limit: Option<u32>,
    anime: Option<bool>,
    general: Option<bool>,
    ai_art: Option<bool>,
}

#[derive(Deserialize)]
struct RawCrawl {
    genre: Option<String>,
    url: Option<String>,
    atleast: Option<String>,
    limit: Option<u32>,
}

#[derive(Deserialize, Default)]
struct Document {
    #[serde(default)]
    crawl: Vec<RawCrawl>,
    #[serde(default)]
    query: Vec<RawQuery>,
}

fn required(
    path: &Path,
    block: &str,
    key: &str,
    value: Option<String>,
) -> Result<String, AgentError> {
    value.ok_or_else(|| {
        AgentError::invalid_input(format!("{}: a [[{block}]] lacks `{key}`", path.display()))
    })
}

fn from_crawl(path: &Path, raw: RawCrawl) -> Result<Query, AgentError> {
    Ok(Query {
        source: CRAWL_SOURCE.into(),
        q: required(path, "crawl", "url", raw.url)?,
        genre: required(path, "crawl", "genre", raw.genre)?,
        atleast: raw.atleast,
        ratios: None,
        sorting: DEFAULT_SORTING.into(),
        limit: raw.limit.unwrap_or(DEFAULT_LIMIT),
        anime: false,
        general: true,
        ai_art: false,
    })
}

fn from_query(path: &Path, raw: RawQuery) -> Result<Query, AgentError> {
    Ok(Query {
        genre: required(path, "query", "genre", raw.genre)?,
        source: required(path, "query", "source", raw.source)?,
        q: required(path, "query", "q", raw.q)?,
        atleast: raw.atleast,
        ratios: raw.ratios,
        sorting: raw.sorting.unwrap_or_else(|| DEFAULT_SORTING.into()),
        limit: raw.limit.unwrap_or(DEFAULT_LIMIT),
        anime: raw.anime.unwrap_or(false),
        general: raw.general.unwrap_or(true),
        ai_art: raw.ai_art.unwrap_or(false),
    })
}

/// The crawls first, then the queries, each in file order. A missing file, bad TOML and a block without
/// its required keys are `input.invalid`.
pub fn load_queries(path: &Path) -> Result<Vec<Query>, AgentError> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| AgentError::invalid_input(io_failure(path, error).message().to_owned()))?;
    let document: Document = toml::from_str(&text)
        .map_err(|error| AgentError::invalid_input(format!("{}: {error}", path.display())))?;
    let crawls = document.crawl.into_iter().map(|raw| from_crawl(path, raw));
    let queries = document.query.into_iter().map(|raw| from_query(path, raw));
    crawls.chain(queries).collect()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn load(text: &str) -> Result<Vec<Query>, AgentError> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("queries.toml");
        fs::write(&path, text).unwrap();
        load_queries(&path)
    }

    #[test]
    fn queries_real_file_parses() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("queries.toml");
        fs::write(&path, include_str!("../tests/fixtures/queries.toml")).unwrap();
        let found = load_queries(&path).unwrap();
        assert_eq!(found.len(), 109);
        assert!(found.len() >= 12);
        assert!(found.iter().any(|query| query.source == "pexels"));
        assert_eq!(
            found
                .iter()
                .filter(|query| query.source == CRAWL_SOURCE)
                .count(),
            20
        );
    }

    #[test]
    fn defaults_and_overrides() {
        let found = load(
            "[[query]]\ngenre=\"night\"\nsource=\"wallhaven\"\nq=\"x\"\nlimit=3\nanime=true\n",
        )
        .unwrap();
        let query = &found[0];
        assert_eq!(
            (
                query.genre.as_str(),
                query.limit,
                query.anime,
                query.general
            ),
            ("night", 3, true, true)
        );
        assert_eq!((query.sorting.as_str(), query.ai_art), ("toplist", false));
    }

    #[test]
    fn crawls_come_first_as_zastavok_queries() {
        let found = load(
            "[[query]]\ngenre=\"a\"\nsource=\"pexels\"\nq=\"x\"\n[[crawl]]\ngenre=\"b\"\nurl=\"https://zastavok.net/c/\"\nlimit=7\n",
        )
        .unwrap();
        assert_eq!(
            (
                found[0].source.as_str(),
                found[0].q.as_str(),
                found[0].limit
            ),
            ("zastavok", "https://zastavok.net/c/", 7)
        );
        assert_eq!(found[1].source, "pexels");
    }

    #[test]
    fn missing_keys_file_and_bad_toml_are_invalid_input() {
        let error = load("[[query]]\ngenre=\"a\"\nsource=\"s\"\n").unwrap_err();
        assert_eq!(error.id(), "input.invalid");
        assert!(
            error.to_string().contains("a [[query]] lacks `q`"),
            "{error}"
        );
        assert!(
            load("[[crawl]]\ngenre=\"a\"\n")
                .unwrap_err()
                .to_string()
                .contains("lacks `url`")
        );
        assert_eq!(load("[[query").unwrap_err().id(), "input.invalid");
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            load_queries(&dir.path().join("none.toml"))
                .unwrap_err()
                .id(),
            "input.invalid"
        );
    }
}
