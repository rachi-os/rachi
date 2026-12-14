//! Whole-theme check and flattening of `Theme.json` (05.6 rule 1): the host either gets every key of the
//! interface or an error naming the missing ones, never a part. No Qt in here.

use serde_json::{Map, Value};

/// The keys `Rachi.Ui` `Theme` has in the experiment (the same list as `qml/experiments/FixtureHost.qml`).
pub const KEY_PATHS: [&str; 19] = [
    "color.bg.base",
    "color.bg.raised",
    "color.fg.primary",
    "color.border.focus",
    "space.xs",
    "space.m",
    "space.xl",
    "radius.s",
    "radius.m",
    "type.family.sans",
    "type.size.body",
    "type.weight.medium",
    "motion.duration.fast",
    "motion.easing.standard",
    "effects.blur.panel",
    "component.button.height",
    "ui.scheme",
    "ui.effects",
    "ui.motion",
];

#[derive(Debug, PartialEq, Eq)]
pub enum ThemeError {
    NotJson(String),
    MissingKeys(Vec<&'static str>),
}

impl std::fmt::Display for ThemeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotJson(reason) => write!(formatter, "theme is not JSON: {reason}"),
            Self::MissingKeys(keys) => write!(formatter, "theme key missing: {}", keys.join(", ")),
        }
    }
}

fn value_at<'a>(root: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.').try_fold(root, |node, part| node.get(part))
}

/// Checks the whole theme and returns `{"<path>": value, ...}` as JSON text, one entry per key.
pub fn flatten(text: &str) -> Result<String, ThemeError> {
    let parsed: Value =
        serde_json::from_str(text).map_err(|failure| ThemeError::NotJson(failure.to_string()))?;
    let mut flat = Map::new();
    let mut missing = Vec::new();
    for path in KEY_PATHS {
        match value_at(&parsed, path) {
            Some(value) => {
                flat.insert(path.to_owned(), value.clone());
            }
            None => missing.push(path),
        }
    }
    if missing.is_empty() {
        Ok(Value::Object(flat).to_string())
    } else {
        Err(ThemeError::MissingKeys(missing))
    }
}

#[cfg(test)]
mod tests {
    use super::{ThemeError, flatten};

    const FULL: &str = include_str!("../../../qml/experiments/fixtures/Theme.json");
    const MISSING: &str = include_str!("../../../qml/experiments/fixtures/Theme-missing-key.json");

    #[test]
    fn full_theme_flattens_to_every_key() {
        let flat: serde_json::Value = serde_json::from_str(&flatten(FULL).unwrap()).unwrap();
        assert_eq!(flat.as_object().unwrap().len(), 19);
        assert_eq!(flat["color.bg.base"], "#0B0D10");
        assert_eq!(flat["space.m"], 8);
    }

    #[test]
    fn missing_key_is_named_in_the_error() {
        let error = flatten(MISSING).unwrap_err();
        assert_eq!(error, ThemeError::MissingKeys(vec!["color.fg.primary"]));
        assert!(error.to_string().contains("color.fg.primary"));
    }

    #[test]
    fn broken_json_is_an_error() {
        assert!(matches!(flatten("{"), Err(ThemeError::NotJson(_))));
    }
}
