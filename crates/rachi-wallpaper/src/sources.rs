//! `sources.toml`: the list of every image of a store, the source of truth of the repository.
//!
//! The file is read with all its comments kept (`SourcesFile::text`) and only ever grows by one
//! `[[image]]` block at the end, written key by key in the order of the Python tool (`addentry.py`),
//! so existing bytes never change. Unknown keys are tolerated and ignored on read.

use std::path::Path;

use rachi_agent::AgentError;
use serde::Deserialize;

use crate::error::io_failure;

/// A withdrawn image: `withdrawn = { reason = "…", date = "YYYY-MM-DD" }`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Withdrawn {
    pub reason: Option<String>,
    pub date: Option<String>,
}

/// One `[[image]]` entry. Every key is optional on read, as the Python tool reads with `.get`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Image {
    pub id: Option<String>,
    pub genre: Option<String>,
    pub title: Option<String>,
    pub licence: Option<String>,
    pub author: Option<String>,
    pub source: Option<String>,
    pub permission_date: Option<String>,
    pub exception: Option<String>,
    pub exception_date: Option<String>,
    pub base: Option<bool>,
    pub sha256: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub scene: Option<String>,
    pub superseded_by: Option<String>,
    pub withdrawn: Option<Withdrawn>,
}

#[derive(Deserialize)]
struct Document {
    #[serde(default)]
    image: Vec<Image>,
}

/// A TOML basic string the way the Python tool writes it (`json.dumps`, UTF-8 kept as is).
fn toml_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            control if control < ' ' || control == '\u{7f}' => {
                out.push_str(&format!("\\u{:04x}", u32::from(control)));
            }
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

impl Image {
    /// The entry as the text block `wall add` writes: fixed key order, absent keys left out, ends with a newline.
    pub fn to_block(&self) -> String {
        let mut lines = vec!["[[image]]".to_owned()];
        let strings = [
            ("id", &self.id),
            ("genre", &self.genre),
            ("title", &self.title),
            ("licence", &self.licence),
            ("author", &self.author),
            ("source", &self.source),
            ("permission_date", &self.permission_date),
            ("exception", &self.exception),
            ("exception_date", &self.exception_date),
        ];
        push_strings(&mut lines, &strings);
        if self.base == Some(true) {
            lines.push("base = true".to_owned());
        }
        push_strings(&mut lines, &[("sha256", &self.sha256)]);
        for (key, value) in [("width", self.width), ("height", self.height)] {
            if let Some(number) = value {
                lines.push(format!("{key} = {number}"));
            }
        }
        push_strings(
            &mut lines,
            &[
                ("scene", &self.scene),
                ("superseded_by", &self.superseded_by),
            ],
        );
        if let Some(withdrawn) = &self.withdrawn {
            let parts: Vec<String> = [("reason", &withdrawn.reason), ("date", &withdrawn.date)]
                .iter()
                .filter_map(|(key, value)| {
                    Some(format!("{key} = {}", toml_string(value.as_ref()?)))
                })
                .collect();
            lines.push(format!("withdrawn = {{ {} }}", parts.join(", ")));
        }
        lines.join("\n") + "\n"
    }
}

fn push_strings(lines: &mut Vec<String>, pairs: &[(&str, &Option<String>)]) {
    for (key, value) in pairs {
        if let Some(text) = value {
            lines.push(format!("{key} = {}", toml_string(text)));
        }
    }
}

/// A parsed `sources.toml`: the raw text (comments and all) and its entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourcesFile {
    text: String,
    images: Vec<Image>,
}

impl SourcesFile {
    pub fn parse(text: &str) -> Result<Self, AgentError> {
        let document: Document = toml::from_str(text)
            .map_err(|error| AgentError::invalid_input(format!("sources file: {error}")))?;
        Ok(Self {
            text: text.to_owned(),
            images: document.image,
        })
    }

    /// Reads the file; a file that does not exist is an empty list.
    pub fn read(path: &Path) -> Result<Self, AgentError> {
        if !path.is_file() {
            return Self::parse("");
        }
        let text = std::fs::read_to_string(path).map_err(|error| io_failure(path, error))?;
        Self::parse(&text)
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn images(&self) -> &[Image] {
        &self.images
    }

    /// The text with the new block at the end, one blank line before it; the old bytes stay as they are
    /// (only trailing newlines are normalised, as in `addentry.py`). The result is checked to parse.
    pub fn with_appended(&self, image: &Image) -> Result<Self, AgentError> {
        let text = format!(
            "{}\n\n{}",
            self.text.trim_end_matches('\n'),
            image.to_block()
        );
        Self::parse(&text)
    }

    /// The file rebuilt from the entries alone: the header comment up to the first `[[image]]` line, then
    /// every block. Equal to `text()` for a file that only `wall add` wrote (no comments between entries).
    pub fn regenerated(&self) -> String {
        let header_end = if self.text.starts_with("[[image]]") {
            0
        } else {
            self.text
                .find("\n[[image]]")
                .map_or(self.text.len(), |at| at + 1)
        };
        let blocks: Vec<String> = self.images.iter().map(Image::to_block).collect();
        format!("{}{}", &self.text[..header_end], blocks.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REAL: &str = include_str!("../tests/fixtures/sources.toml");

    fn sample() -> Image {
        Image {
            id: Some("landscape-001".into()),
            genre: Some("landscape".into()),
            title: Some("A \"quoted\" title".into()),
            licence: Some("CC0-1.0".into()),
            author: Some("Ann".into()),
            source: Some("https://example.org/1".into()),
            base: Some(true),
            sha256: Some("a".repeat(64)),
            width: Some(3840),
            height: Some(2160),
            ..Image::default()
        }
    }

    #[test]
    fn sources_real_file_roundtrip_count() {
        let file = SourcesFile::parse(REAL).unwrap();
        assert_eq!(file.images().len(), 40);
        assert_eq!(file.regenerated(), REAL);
        assert_eq!(file.text(), REAL);
    }

    #[test]
    fn real_file_owner_exceptions_are_read() {
        let file = SourcesFile::parse(REAL).unwrap();
        let first = &file.images()[0];
        assert_eq!(first.licence.as_deref(), Some("unknown"));
        assert_eq!(first.exception.as_deref(), Some("owner"));
        assert_eq!(first.exception_date.as_deref(), Some("2026-12-13"));
        assert_eq!(first.width, Some(4367));
    }

    #[test]
    fn append_block_keeps_existing_bytes() {
        let file = SourcesFile::parse(REAL).unwrap();
        let grown = file.with_appended(&sample()).unwrap();
        assert!(grown.text().starts_with(REAL.trim_end_matches('\n')));
        assert_eq!(grown.images().len(), 41);
        assert_eq!(grown.images()[40], sample());
        assert!(grown.text().ends_with("width = 3840\nheight = 2160\n"));
    }

    #[test]
    fn block_matches_the_python_writer() {
        let expected = "[[image]]\nid = \"landscape-001\"\ngenre = \"landscape\"\n\
title = \"A \\\"quoted\\\" title\"\nlicence = \"CC0-1.0\"\nauthor = \"Ann\"\n\
source = \"https://example.org/1\"\nbase = true\nsha256 = \"";
        let block = sample().to_block();
        assert!(block.starts_with(expected), "{block}");
        assert!(block.ends_with("\"\nwidth = 3840\nheight = 2160\n"));
    }

    #[test]
    fn optional_keys_roundtrip_through_a_block() {
        let image = Image {
            permission_date: Some("2026-01-02".into()),
            scene: Some("scenes/a.toml".into()),
            superseded_by: Some("b".repeat(64)),
            withdrawn: Some(Withdrawn {
                reason: Some("takedown".into()),
                date: Some("2026-02-03".into()),
            }),
            title: Some("Ünï\tcode".into()),
            ..sample()
        };
        let parsed = SourcesFile::parse(&image.to_block()).unwrap();
        assert_eq!(parsed.images(), &[image]);
    }

    #[test]
    fn unknown_keys_are_ignored_and_bad_toml_is_invalid_input() {
        let file = SourcesFile::parse("[[image]]\nid = \"a-1\"\nfuture = 5\n").unwrap();
        assert_eq!(file.images()[0].id.as_deref(), Some("a-1"));
        assert_eq!(
            SourcesFile::parse("[[image]\n").unwrap_err().id(),
            "input.invalid"
        );
    }

    #[test]
    fn a_missing_file_is_an_empty_list() {
        let folder = tempfile::tempdir().unwrap();
        let file = SourcesFile::read(&folder.path().join("sources.toml")).unwrap();
        assert!(file.images().is_empty());
    }
}
