//! The whole-theme check every host runs before it fills the `Theme` singleton (05.6 rules 1 and 2): a theme
//! holds every key of the schema with a value of its type, or it is refused and the key is named.

use serde_json::{Map, Value};

use crate::error::ThemeError;
use crate::schema::keys;

fn value_at<'theme>(root: &'theme Value, path: &str) -> Option<&'theme Value> {
    path.split('.').try_fold(root, |node, part| node.get(part))
}

/// The property of the `Theme` interface a key is read through. A name that starts with a digit cannot be a
/// QML property, so such keys (`effects.elevation.0`) are read as members of their group: `effects.elevation`.
pub fn leaf_of(key: &str) -> &str {
    let mut end = 0;
    for part in key.split('.') {
        if part.starts_with(|first: char| first.is_ascii_digit()) {
            return key[..end].trim_end_matches('.');
        }
        end += part.len() + 1;
    }
    key
}

/// Refuses a theme that lacks a key (all missing keys are named) or holds a value of the wrong type or range.
pub fn check(theme: &Value) -> Result<(), ThemeError> {
    let keys = keys();
    let missing: Vec<String> = keys
        .iter()
        .filter(|key| value_at(theme, &key.key).is_none())
        .map(|key| key.key.clone())
        .collect();
    if !missing.is_empty() {
        return Err(ThemeError::MissingKeys(missing));
    }
    keys.iter().try_for_each(|key| {
        let value = value_at(theme, &key.key).expect("presence was checked above");
        key.kind.check(&key.key, value)
    })
}

/// Parses and checks the text of a `Theme.json`.
pub fn parse(text: &str) -> Result<Value, ThemeError> {
    let theme: Value = serde_json::from_str(text).map_err(|failure| ThemeError::NotJson {
        file: "the theme".to_owned(),
        reason: failure.to_string(),
    })?;
    check(&theme)?;
    Ok(theme)
}

/// The checked theme as `{"<property path>": value}`, one entry per property of the `Theme` interface: what a
/// host writes into the singleton.
pub fn flatten(text: &str) -> Result<Map<String, Value>, ThemeError> {
    let theme = parse(text)?;
    let mut flat = Map::new();
    for key in keys() {
        let leaf = leaf_of(&key.key);
        if !flat.contains_key(leaf) {
            let value = value_at(&theme, leaf).expect("the check found every key");
            flat.insert(leaf.to_owned(), value.clone());
        }
    }
    Ok(flat)
}

#[cfg(test)]
mod tests {
    use super::leaf_of;

    #[test]
    fn leaf_stops_before_a_name_that_is_not_an_identifier() {
        assert_eq!(leaf_of("color.bg.base"), "color.bg.base");
        assert_eq!(leaf_of("effects.elevation.0"), "effects.elevation");
        assert_eq!(leaf_of("ui.scheme"), "ui.scheme");
    }
}
