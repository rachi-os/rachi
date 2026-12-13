//! `wall.toml`: the network politeness (`[throttle]`), the content filter (`[filter]`) and the stores.
//!
//! Every key is optional; what is absent keeps the built-in value, which is the same as the one in the
//! public repository's own `wall.toml` (the Python tool's `DEFAULT_CONFIG` and `contentfilter.py` lists).

use std::collections::BTreeMap;
use std::path::Path;

use rachi_agent::AgentError;
use serde::Deserialize;

use crate::error::io_failure;
use crate::stores::{RawStore, Store, WALL_FILE, parse_stores};

const DEFAULT_HOSTS: [(&str, f64); 8] = [
    ("wallhaven.cc", 1.5),
    ("w.wallhaven.cc", 1.0),
    ("api.pexels.com", 1.0),
    ("images.pexels.com", 1.0),
    ("zastavok.net", 3.0),
    ("pinterest.com", 3.0),
    ("i.pinimg.com", 3.0),
    ("api.github.com", 1.0),
];

const DEFAULT_EXCLUDE_TAGS: [&str; 21] = [
    "video game",
    "grand theft auto",
    "movie",
    "film still",
    "tv series",
    "star wars",
    "doctor who",
    "mass effect",
    "resident evil",
    "life is strange",
    "how to train your dragon",
    "tombstone",
    "gravestone",
    "graveyard",
    "graves",
    "cemetery",
    "skull",
    "creepy",
    "horror",
    "celebrity",
    "actress",
];

const DEFAULT_EXCLUDE_EXACT_TAGS: [&str; 22] = [
    "logo",
    "windows logo",
    "windows 10",
    "windows 11",
    "typography",
    "text",
    "quote",
    "neon sign",
    "soft gradient",
    "solid color",
    "wavy lines",
    "plexus",
    "solar system",
    "toys",
    "action figures",
    "pokémon",
    "walter wick",
    "can you see what i see?",
    "seashells",
    "deck chairs",
    "religion",
    "death",
];

const DEFAULT_EXCLUDE_NAME_WORDS: [&str; 11] = [
    "plyazh",
    "pesok",
    "shezlong",
    "shezlongi",
    "tyulpany",
    "tyulpan",
    "sakura",
    "tsvetenie",
    "nadpis",
    "kladbishche",
    "cherep",
];

/// Per-host request intervals in seconds, with jitter and the per-run download cap.
#[derive(Debug, Clone, PartialEq)]
pub struct Throttle {
    pub default: f64,
    pub jitter: f64,
    pub max_downloads: u32,
    pub hosts: BTreeMap<String, f64>,
}

impl Default for Throttle {
    fn default() -> Self {
        Self {
            default: 2.0,
            jitter: 0.2,
            max_downloads: 200,
            hosts: DEFAULT_HOSTS
                .iter()
                .map(|(host, seconds)| ((*host).to_owned(), *seconds))
                .collect(),
        }
    }
}

/// The word lists of the content filter, lower-cased. An empty list turns that part of the filter off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filter {
    pub exclude_tags: Vec<String>,
    pub exclude_exact_tags: Vec<String>,
    pub exclude_name_words: Vec<String>,
}

fn defaults(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

impl Default for Filter {
    fn default() -> Self {
        Self {
            exclude_tags: defaults(&DEFAULT_EXCLUDE_TAGS),
            exclude_exact_tags: defaults(&DEFAULT_EXCLUDE_EXACT_TAGS),
            exclude_name_words: defaults(&DEFAULT_EXCLUDE_NAME_WORDS),
        }
    }
}

#[derive(Deserialize, Default)]
struct RawThrottle {
    default: Option<f64>,
    jitter: Option<f64>,
    max_downloads: Option<u32>,
    #[serde(default)]
    hosts: BTreeMap<String, f64>,
}

#[derive(Deserialize, Default)]
struct RawFilter {
    exclude_tags: Option<Vec<String>>,
    exclude_exact_tags: Option<Vec<String>>,
    exclude_name_words: Option<Vec<String>>,
}

#[derive(Deserialize, Default)]
struct RawWall {
    #[serde(default)]
    throttle: RawThrottle,
    #[serde(default)]
    filter: RawFilter,
    #[serde(default)]
    store: Vec<RawStore>,
}

fn lowered(words: Option<Vec<String>>, fallback: Vec<String>) -> Vec<String> {
    words.map_or(fallback, |list| {
        list.iter().map(|word| word.to_lowercase()).collect()
    })
}

/// The whole `wall.toml`. `stores` holds the shared blocks only (empty: the built-in store applies, see `stores`).
#[derive(Debug, Clone, PartialEq)]
pub struct WallConfig {
    pub throttle: Throttle,
    pub filter: Filter,
    pub stores: Vec<Store>,
}

impl WallConfig {
    pub fn parse(text: &str) -> Result<Self, AgentError> {
        let raw: RawWall = toml::from_str(text)
            .map_err(|error| AgentError::invalid_input(format!("{WALL_FILE}: {error}")))?;
        let mut throttle = Throttle::default();
        throttle.default = raw.throttle.default.unwrap_or(throttle.default);
        throttle.jitter = raw.throttle.jitter.unwrap_or(throttle.jitter);
        throttle.max_downloads = raw.throttle.max_downloads.unwrap_or(throttle.max_downloads);
        throttle.hosts.extend(raw.throttle.hosts);
        let fallback = Filter::default();
        let filter = Filter {
            exclude_tags: lowered(raw.filter.exclude_tags, fallback.exclude_tags),
            exclude_exact_tags: lowered(raw.filter.exclude_exact_tags, fallback.exclude_exact_tags),
            exclude_name_words: lowered(raw.filter.exclude_name_words, fallback.exclude_name_words),
        };
        Ok(Self {
            throttle,
            filter,
            stores: parse_stores(raw.store)?,
        })
    }

    /// `<root>/wall.toml`; without the file every value is the built-in one.
    pub fn load(root: &Path) -> Result<Self, AgentError> {
        let path = root.join(WALL_FILE);
        if !path.is_file() {
            return Self::parse("");
        }
        let text = std::fs::read_to_string(&path).map_err(|error| io_failure(&path, error))?;
        Self::parse(&text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REAL: &str = include_str!("../tests/fixtures/wall.toml");

    #[test]
    fn the_real_wall_toml_equals_the_built_in_defaults() {
        let config = WallConfig::parse(REAL).unwrap();
        assert_eq!(config.throttle, Throttle::default());
        assert_eq!(config.filter, Filter::default());
        assert_eq!(config.filter.exclude_tags.len(), 21);
        assert_eq!(config.filter.exclude_exact_tags.len(), 22);
        assert_eq!(config.filter.exclude_name_words.len(), 11);
    }

    #[test]
    fn an_empty_file_gives_the_defaults_and_no_stores() {
        let config = WallConfig::parse("").unwrap();
        assert_eq!(config.throttle.default, 2.0);
        assert_eq!(config.throttle.max_downloads, 200);
        assert!(config.stores.is_empty());
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(WallConfig::load(folder.path()).unwrap(), config);
    }

    #[test]
    fn throttle_overlays_the_defaults_and_hosts_merge() {
        let config = WallConfig::parse(
            "[throttle]\ndefault = 5.0\nmax_downloads = 10\n[throttle.hosts]\n\"wallhaven.cc\" = 9.0\n\"new.example\" = 4\n",
        )
        .unwrap();
        assert_eq!(
            (
                config.throttle.default,
                config.throttle.jitter,
                config.throttle.max_downloads
            ),
            (5.0, 0.2, 10)
        );
        assert_eq!(config.throttle.hosts["wallhaven.cc"], 9.0);
        assert_eq!(config.throttle.hosts["new.example"], 4.0);
        assert_eq!(config.throttle.hosts["zastavok.net"], 3.0);
    }

    #[test]
    fn filter_lists_are_lowercased_and_an_empty_list_turns_the_filter_off() {
        let config = WallConfig::parse(
            "[filter]\nexclude_tags = [\"Video GAME\"]\nexclude_exact_tags = []\n",
        )
        .unwrap();
        assert_eq!(config.filter.exclude_tags, ["video game"]);
        assert!(config.filter.exclude_exact_tags.is_empty());
        assert_eq!(config.filter.exclude_name_words.len(), 11);
    }

    #[test]
    fn bad_toml_and_bad_store_are_invalid_input() {
        assert_eq!(
            WallConfig::parse("[throttle").unwrap_err().id(),
            "input.invalid"
        );
        assert_eq!(
            WallConfig::parse("[[store]]\nname = \"a\"\n")
                .unwrap_err()
                .id(),
            "input.invalid"
        );
    }
}
