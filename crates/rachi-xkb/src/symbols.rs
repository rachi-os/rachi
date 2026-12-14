//! `symbols/<file>`: `xkb_symbols "name" { include "file(section)"  key <AD01> { [ q, Q ] }; ... };`
//!
//! Only what a preview needs is read: the sections, `include` (followed, depth-limited, a missing
//! file is skipped) and the symbol list of each `key`. Types, actions and modifiers are ignored.

use std::collections::BTreeMap;

use crate::{LayoutRef, XkbData, XkbError};

const MAX_INCLUDE_DEPTH: usize = 8;
const NO_SYMBOL: &str = "NoSymbol";

/// The symbols of each key by xkb key name, level by level.
pub type Keys = BTreeMap<String, Vec<String>>;

struct Section {
    name: String,
    is_default: bool,
    body: String,
}

pub fn resolve(data: &XkbData, reference: &LayoutRef<'_>) -> Result<Keys, XkbError> {
    let mut keys = Keys::new();
    apply_file(data, reference.layout, reference.variant, 0, &mut keys);
    if keys.is_empty() {
        data.read(&format!("symbols/{}", reference.layout))?;
    }
    Ok(keys)
}

fn apply_file(data: &XkbData, file: &str, section: Option<&str>, depth: usize, keys: &mut Keys) {
    if depth > MAX_INCLUDE_DEPTH {
        return;
    }
    let Some(text) = data.read_symbols(file) else {
        return;
    };
    let sections = sections(&text);
    let chosen = match section {
        Some(name) => sections.iter().find(|candidate| candidate.name == name),
        None => sections
            .iter()
            .find(|candidate| candidate.is_default)
            .or(sections.first()),
    };
    if let Some(chosen) = chosen {
        apply_body(data, &chosen.body, depth, keys);
    }
}

fn apply_body(data: &XkbData, body: &str, depth: usize, keys: &mut Keys) {
    let mut rest = body;
    while let Some((position, word)) = next_statement(rest) {
        rest = &rest[position..];
        if word == "include" {
            rest = &rest["include".len()..];
            let Some((quoted, after)) = quoted(rest) else {
                break;
            };
            for part in quoted.split(['+', '|']) {
                let (file, section) = split_reference(part);
                apply_file(data, file, section, depth + 1, keys);
            }
            rest = after;
        } else {
            let Some((name, symbols, after)) = key_statement(rest) else {
                rest = &rest[word.len()..];
                continue;
            };
            if !symbols.is_empty() {
                keys.insert(name, symbols);
            }
            rest = after;
        }
    }
}

/// The next `include` or `key` word and where it starts.
fn next_statement(text: &str) -> Option<(usize, &'static str)> {
    let include = word_position(text, "include");
    let key = word_position(text, "key");
    match (include, key) {
        (Some(left), Some(right)) if left < right => Some((left, "include")),
        (_, Some(right)) => Some((right, "key")),
        (Some(left), None) => Some((left, "include")),
        (None, None) => None,
    }
}

fn word_position(text: &str, word: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(found) = text[from..].find(word) {
        let start = from + found;
        let end = start + word.len();
        let before_ok = text[..start]
            .chars()
            .next_back()
            .is_none_or(|character| !(character.is_alphanumeric() || character == '_'));
        let after_ok = text[end..]
            .chars()
            .next()
            .is_none_or(|character| !(character.is_alphanumeric() || character == '_'));
        if before_ok && after_ok {
            return Some(start);
        }
        from = end;
    }
    None
}

fn quoted(text: &str) -> Option<(&str, &str)> {
    let start = text.find('"')? + 1;
    let length = text[start..].find('"')?;
    Some((&text[start..start + length], &text[start + length + 1..]))
}

/// `ru(common)` -> (`ru`, `common`); `latin` -> (`latin`, none). A `:2` group suffix is dropped.
fn split_reference(part: &str) -> (&str, Option<&str>) {
    let part = part.split(':').next().unwrap_or(part).trim();
    match part.split_once('(') {
        Some((file, rest)) => (file.trim(), Some(rest.trim_end_matches(')').trim())),
        None => (part, None),
    }
}

/// `key <AD01> { [ q, Q ] };` or `key <AD01> { symbols[Group1] = [ q, Q ], type[Group1] = "X" };`
fn key_statement(text: &str) -> Option<(String, Vec<String>, &str)> {
    let after_key = &text["key".len()..];
    let open_name = after_key.find('<')?;
    let close_name = after_key.find('>')?;
    let name = after_key.get(open_name + 1..close_name)?.trim().to_owned();
    let open = close_name + after_key[close_name..].find('{')?;
    let close = open + after_key[open..].find('}')?;
    let inner = &after_key[open + 1..close];
    let list = match inner.find("symbols[") {
        Some(position) => inner[position..].split_once('=').map(|(_, tail)| tail),
        None => Some(inner),
    };
    let symbols = list.map(list_in_brackets).unwrap_or_default();
    Some((name, symbols, &after_key[close + 1..]))
}

fn list_in_brackets(text: &str) -> Vec<String> {
    let Some(start) = text.find('[') else {
        return Vec::new();
    };
    let Some(length) = text[start..].find(']') else {
        return Vec::new();
    };
    let inner = &text[start + 1..start + length];
    if inner.contains('=') {
        return Vec::new();
    }
    inner
        .split(',')
        .map(|symbol| symbol.trim().to_owned())
        .filter(|symbol| !symbol.is_empty() && symbol != NO_SYMBOL)
        .collect()
}

fn sections(text: &str) -> Vec<Section> {
    let clean = strip_comments(text);
    let mut result = Vec::new();
    let mut rest = clean.as_str();
    while let Some(found) = rest.find("xkb_symbols") {
        let header = &rest[..found];
        let after = &rest[found + "xkb_symbols".len()..];
        let Some((name, after_name)) = quoted(after) else {
            break;
        };
        let Some(open) = after_name.find('{') else {
            break;
        };
        let (body, remainder) = balanced(&after_name[open + 1..]);
        result.push(Section {
            name: name.to_owned(),
            is_default: header.split_whitespace().any(|word| word == "default"),
            body: body.to_owned(),
        });
        rest = remainder;
    }
    result
}

/// The text up to the `}` that closes an already opened `{`, and what follows it.
fn balanced(text: &str) -> (&str, &str) {
    let mut depth = 1usize;
    for (index, character) in text.char_indices() {
        match character {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return (&text[..index], &text[index + 1..]);
                }
            }
            _ => {}
        }
    }
    (text, "")
}

fn strip_comments(text: &str) -> String {
    text.lines()
        .map(|line| line.split("//").next().unwrap_or(line))
        .collect::<Vec<_>>()
        .join("\n")
}
