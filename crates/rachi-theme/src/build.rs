//! Builds the base theme from `design/tokens`: follows references, turns W3C units into the numbers of
//! `Theme.json`, and gives one whole theme per scheme. It writes nothing; the caller decides where it goes.

use std::fs;
use std::path::Path;

use serde_json::{Map, Number, Value, json};

use crate::check::check;
use crate::error::ThemeError;
use crate::schema::{Key, Kind, SCHEMES, Source, keys};
use crate::tokens::{Token, TokenSet};

/// Files of the token directory that are not token maps of every scheme.
pub const CONTRACT_FILE: &str = "contract.json";
pub const ALIASES_FILE: &str = "aliases.json";
const SCHEME_FILE_PREFIX: &str = "theme-";

/// The base layer: one whole theme per scheme, built by one contract.
#[derive(Debug, Clone, PartialEq)]
pub struct Base {
    pub contract: u64,
    pub aliases: usize,
    pub themes: Vec<(String, Value)>,
}

fn number(value: f64) -> Value {
    if value.fract() == 0.0 && value.abs() < 9.0e15 {
        #[allow(clippy::cast_possible_truncation)]
        return json!(value as i64);
    }
    Number::from_f64(value).map_or(Value::Null, Value::Number)
}

fn with_unit(value: &Value, unit: &str) -> Option<f64> {
    value
        .as_str()?
        .strip_suffix(unit)?
        .parse()
        .ok()
        .filter(|parsed: &f64| parsed.is_finite())
}

/// The W3C type a kind is built from, and the value of `Theme.json` made of the token's value.
fn converted(kind: Kind, token: &Token) -> Option<Value> {
    let typed = |name: &str| token.kind.as_deref() == Some(name);
    let value = &token.value;
    match kind {
        Kind::Color => typed("color")
            .then(|| value.clone())
            .filter(Value::is_string),
        Kind::Length => typed("dimension")
            .then(|| with_unit(value, "px"))
            .flatten()
            .map(number),
        Kind::Duration => typed("duration")
            .then(|| with_unit(value, "ms"))
            .flatten()
            .map(number),
        Kind::FontFamily => typed("fontFamily")
            .then(|| match value {
                Value::Array(families) => families.first().cloned(),
                other => Some(other.clone()),
            })
            .flatten()
            .filter(Value::is_string),
        Kind::FontWeight => typed("fontWeight")
            .then(|| value.clone())
            .filter(Value::is_number),
        Kind::Multiplier | Kind::Fraction => typed("number")
            .then(|| value.clone())
            .filter(Value::is_number),
        Kind::Easing => typed("cubicBezier")
            .then(|| value.clone())
            .filter(Value::is_array),
        Kind::Shadow => {
            let part = |name: &str| with_unit(value.get(name)?, "px").map(number);
            typed("shadow")
                .then(|| {
                    Some(json!({
                        "offsetX": part("offsetX")?,
                        "offsetY": part("offsetY")?,
                        "blur": part("blur")?,
                        "spread": part("spread")?,
                        "color": value.get("color")?.as_str()?,
                    }))
                })
                .flatten()
        }
        Kind::Spring | Kind::Word(_) => None,
    }
}

fn token_type(kind: Kind) -> &'static str {
    match kind {
        Kind::Color => "color",
        Kind::Length => "dimension, like 8px",
        Kind::Duration => "duration, like 120ms",
        Kind::FontFamily => "fontFamily",
        Kind::FontWeight => "fontWeight",
        Kind::Multiplier | Kind::Fraction | Kind::Spring => "number",
        Kind::Easing => "cubicBezier",
        Kind::Shadow => "shadow with px offsets",
        Kind::Word(_) => "string",
    }
}

fn token_value(key: &Key, kind: Kind, path: &str, tokens: &TokenSet) -> Result<Value, ThemeError> {
    let token = tokens
        .resolve(path)?
        .ok_or_else(|| ThemeError::MissingToken {
            key: key.key.clone(),
            token: path.to_owned(),
        })?;
    converted(kind, &token).ok_or_else(|| ThemeError::WrongType {
        key: key.key.clone(),
        expected: format!("the token {path} of type {}", token_type(kind)),
    })
}

fn value_of(key: &Key, scheme: &str, tokens: &TokenSet) -> Result<Value, ThemeError> {
    let value = match (&key.source, key.kind) {
        (Source::Scheme, _) => json!(scheme),
        (Source::State(word), _) => json!(word),
        (Source::Token(path), Kind::Spring) => {
            let part =
                |name: &str| token_value(key, Kind::Multiplier, &format!("{path}.{name}"), tokens);
            json!({"stiffness": part("stiffness")?, "damping": part("damping")?})
        }
        (Source::Token(path), kind) => token_value(key, kind, path, tokens)?,
    };
    key.kind.check(&key.key, &value)?;
    Ok(value)
}

fn insert(node: &mut Map<String, Value>, parts: &[&str], value: Value) {
    if let [name] = parts {
        node.insert((*name).to_owned(), value);
        return;
    }
    let child = node.entry(parts[0]).or_insert_with(|| json!({}));
    if let Value::Object(members) = child {
        insert(members, &parts[1..], value);
    }
}

/// One whole theme of `scheme` from tokens that already hold that scheme's roles.
pub fn build_scheme(tokens: &TokenSet, scheme: &str, contract: u64) -> Result<Value, ThemeError> {
    let mut root = Map::new();
    root.insert("contract".to_owned(), json!(contract));
    for key in keys() {
        let value = value_of(&key, scheme, tokens)?;
        insert(&mut root, &key.key.split('.').collect::<Vec<_>>(), value);
    }
    let theme = Value::Object(root);
    check(&theme)?;
    Ok(theme)
}

fn read(dir: &Path, name: &str) -> Result<String, ThemeError> {
    fs::read_to_string(dir.join(name)).map_err(|failure| ThemeError::Unreadable {
        file: name.to_owned(),
        reason: failure.to_string(),
    })
}

/// `contract.json`: `{"contract": N}`, N from 1.
pub fn contract_of(text: &str) -> Result<u64, ThemeError> {
    serde_json::from_str::<Value>(text)
        .ok()
        .and_then(|parsed| parsed.get("contract")?.as_u64())
        .filter(|contract| *contract >= 1)
        .ok_or_else(|| ThemeError::BadContract {
            key: "contract".to_owned(),
            reason: format!("{CONTRACT_FILE} must be {{\"contract\": N}} with N from 1"),
        })
}

/// `aliases.json`: `"old.key": {"to": "new.key", "since": "<release>"}`; `to` is a key of the schema and the
/// old name is not. Returns how many there are.
pub fn aliases_of(text: &str) -> Result<usize, ThemeError> {
    let bad = |key: &str, reason: &str| ThemeError::BadContract {
        key: key.to_owned(),
        reason: format!("{ALIASES_FILE}: {reason}"),
    };
    let parsed: Value =
        serde_json::from_str(text).map_err(|failure| bad("aliases", &failure.to_string()))?;
    let aliases = parsed
        .as_object()
        .ok_or_else(|| bad("aliases", "the root is not an object"))?;
    let known: Vec<String> = keys().into_iter().map(|key| key.key).collect();
    for (old, alias) in aliases {
        let target = alias
            .get("to")
            .and_then(Value::as_str)
            .ok_or_else(|| bad(old, "an alias needs `to`"))?;
        if alias.get("since").and_then(Value::as_str).is_none() {
            return Err(bad(old, "an alias needs `since`"));
        }
        if !known.iter().any(|key| key == target) {
            return Err(bad(
                old,
                &format!("`to` names {target}, which is not a key of the schema"),
            ));
        }
        if known.iter().any(|key| key == old) {
            return Err(bad(old, "the old name is still a key of the schema"));
        }
    }
    Ok(aliases.len())
}

/// The token files of the directory, sorted: every `*.json` but the contract, the aliases and the scheme files.
fn shared_files(dir: &Path) -> Result<Vec<String>, ThemeError> {
    let unreadable = |failure: std::io::Error| ThemeError::Unreadable {
        file: dir.display().to_string(),
        reason: failure.to_string(),
    };
    let mut names = Vec::new();
    for entry in fs::read_dir(dir).map_err(unreadable)? {
        let name = entry
            .map_err(unreadable)?
            .file_name()
            .to_string_lossy()
            .into_owned();
        let shared = name.ends_with(".json")
            && name != CONTRACT_FILE
            && name != ALIASES_FILE
            && !name.starts_with(SCHEME_FILE_PREFIX);
        if shared {
            names.push(name);
        }
    }
    names.sort();
    Ok(names)
}

/// Builds the base of both schemes from the token directory.
pub fn build(dir: &Path) -> Result<Base, ThemeError> {
    let contract = contract_of(&read(dir, CONTRACT_FILE)?)?;
    let aliases = aliases_of(&read(dir, ALIASES_FILE)?)?;
    let shared = shared_files(dir)?;
    let mut themes = Vec::new();
    for scheme in SCHEMES {
        let mut tokens = TokenSet::default();
        for name in &shared {
            tokens.add_file(name, &read(dir, name)?)?;
        }
        let scheme_file = format!("{SCHEME_FILE_PREFIX}{scheme}.json");
        tokens.add_file(&scheme_file, &read(dir, &scheme_file)?)?;
        themes.push((scheme.to_owned(), build_scheme(&tokens, scheme, contract)?));
    }
    Ok(Base {
        contract,
        aliases,
        themes,
    })
}
