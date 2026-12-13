//! Reading a transcript (JSONL): finding it, its head and its tail, both
//! byte-bounded so a huge conversation costs one small read.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::SessionDirs;

/// How many bytes of the end (or the start) of a transcript are read.
pub const TAIL_BYTES: u64 = 256 * 1024;

/// Title, latest prompt and the last message, gathered in one backward pass.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TailFacts {
    pub title: String,
    pub last_prompt: String,
    /// The last `user` or `assistant` entry.
    pub entry: Option<Value>,
}

/// The transcript of a session: first where its working directory says it
/// should be, then in any project folder. `None` when there is none.
pub fn find_transcript(dirs: &SessionDirs, session_id: &str, cwd: &str) -> Option<PathBuf> {
    if session_id.is_empty() || session_id.contains(['/', '\\']) {
        return None;
    }
    let file_name = format!("{session_id}.jsonl");
    if !cwd.is_empty() {
        let slug: String = cwd
            .chars()
            .map(|char| {
                if char.is_ascii_alphanumeric() {
                    char
                } else {
                    '-'
                }
            })
            .collect();
        let guess = dirs.projects.join(slug).join(&file_name);
        if guess.exists() {
            return Some(guess);
        }
    }
    let mut folders: Vec<PathBuf> = std::fs::read_dir(&dirs.projects)
        .ok()?
        .filter_map(|entry| entry.ok().map(|found| found.path()))
        .collect();
    folders.sort();
    folders
        .into_iter()
        .map(|folder| folder.join(&file_name))
        .find(|candidate| candidate.is_file())
}

/// The lines of the last `size` bytes (the first may be cut and then simply
/// fails to parse) or of the first `size` bytes. Unreadable means no lines.
fn lines(transcript: &Path, from_end: bool, size: u64) -> Vec<Vec<u8>> {
    let read = || -> std::io::Result<Vec<u8>> {
        let mut file = File::open(transcript)?;
        if from_end {
            let length = file.seek(SeekFrom::End(0))?;
            file.seek(SeekFrom::Start(length.saturating_sub(size)))?;
        }
        let mut chunk = Vec::new();
        file.take(size).read_to_end(&mut chunk)?;
        Ok(chunk)
    };
    read()
        .map(|chunk| {
            chunk
                .split(|byte| *byte == b'\n')
                .map(|line| line.strip_suffix(b"\r").unwrap_or(line).to_vec())
                .collect()
        })
        .unwrap_or_default()
}

/// The JSON objects among the lines, in order; anything else is skipped.
fn entries(lines: Vec<Vec<u8>>) -> impl DoubleEndedIterator<Item = Value> {
    lines.into_iter().filter_map(|line| {
        serde_json::from_slice::<Value>(&line)
            .ok()
            .filter(Value::is_object)
    })
}

/// The first entries of a transcript (its head), for the one who started it.
pub(super) fn head_entries(transcript: &Path) -> impl Iterator<Item = Value> {
    entries(lines(transcript, false, TAIL_BYTES))
}

/// The last user or assistant message of a transcript.
pub fn last_entry(transcript: &Path) -> Option<Value> {
    entries(lines(transcript, true, TAIL_BYTES))
        .rev()
        .find(is_message)
}

fn is_message(entry: &Value) -> bool {
    matches!(entry["type"].as_str(), Some("user" | "assistant"))
}

/// The text of the first `<command-name>` and `<command-args>` pair, if any.
fn command_text(text: &str) -> Option<String> {
    let after_name = text.split_once("<command-name>")?.1;
    let (name, rest) = after_name.split_once("</command-name>")?;
    let args = rest
        .split_once("<command-args>")?
        .1
        .split_once("</command-args>")?
        .0;
    Some(format!("{name} {args}").trim().to_string())
}

/// What the person typed, without Claude Code's own wrappers; empty for tool
/// results, meta messages and system notices.
pub fn prompt_text(entry: &Value) -> String {
    if entry["type"] != "user" || entry["isMeta"].as_bool().unwrap_or(false) {
        return String::new();
    }
    let content = &entry["message"]["content"];
    let joined = match content {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter(|part| part["type"] == "text")
            .map(|part| part["text"].as_str().unwrap_or_default())
            .collect::<Vec<_>>()
            .join(" "),
        _ => String::new(),
    };
    let text = joined.trim();
    let text = match command_text(text) {
        Some(command) => command,
        None if text.starts_with('<') || text.starts_with("[Request interrupted") => {
            return String::new();
        }
        None => text.to_string(),
    };
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The first thing the person asked in this conversation.
pub fn first_prompt(transcript: &Path) -> String {
    head_entries(transcript)
        .map(|entry| prompt_text(&entry))
        .find(|text| !text.is_empty())
        .unwrap_or_default()
}

fn text_field(entry: &Value, key: &str) -> String {
    entry[key].as_str().unwrap_or_default().to_string()
}

/// Title, latest prompt and last message from the end of a transcript, in one read.
pub fn tail_facts(transcript: &Path) -> TailFacts {
    let mut facts = TailFacts::default();
    for entry in entries(lines(transcript, true, TAIL_BYTES)).rev() {
        if facts.entry.is_none() && is_message(&entry) {
            facts.entry = Some(entry.clone());
        }
        if facts.title.is_empty() {
            facts.title = Some(text_field(&entry, "customTitle"))
                .filter(|title| !title.is_empty())
                .unwrap_or_else(|| text_field(&entry, "aiTitle"));
        }
        if facts.last_prompt.is_empty() {
            facts.last_prompt = if entry["type"] == "last-prompt" {
                text_field(&entry, "lastPrompt")
            } else {
                prompt_text(&entry)
            };
        }
        if facts.entry.is_some() && !facts.title.is_empty() && !facts.last_prompt.is_empty() {
            break;
        }
    }
    facts.last_prompt = facts
        .last_prompt
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    facts
}
