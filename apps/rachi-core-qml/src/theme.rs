//! The whole-theme check of `Theme.json` (05.6 rule 1) in the text form the Qt side passes on. The check and
//! the key list live in `rachi-theme`, one home for every host; nothing of it is repeated here.

pub use rachi_theme::ThemeError;

/// Checks the whole theme and returns `{"<property path>": value, ...}` as JSON text, one entry per property
/// of the `Theme` interface.
pub fn flatten(text: &str) -> Result<String, ThemeError> {
    rachi_theme::flatten(text).map(|flat| serde_json::Value::Object(flat).to_string())
}

#[cfg(test)]
mod tests {
    use super::{ThemeError, flatten};

    const FULL: &str = include_str!("../../../qml/experiments/fixtures/Theme.json");
    const MISSING: &str = include_str!("../../../qml/experiments/fixtures/Theme-missing-key.json");

    #[test]
    fn full_theme_flattens_to_every_property() {
        let flat: serde_json::Value = serde_json::from_str(&flatten(FULL).unwrap()).unwrap();
        assert_eq!(
            flat.as_object().unwrap().len(),
            rachi_theme::qml::properties().len()
        );
        assert_eq!(flat["color.bg.base"], "#0B0D10");
        assert_eq!(flat["space.m"], 8);
    }

    #[test]
    fn missing_key_is_named_in_the_error() {
        let error = flatten(MISSING).unwrap_err();
        assert_eq!(
            error,
            ThemeError::MissingKeys(vec!["color.fg.primary".to_owned()])
        );
        assert!(error.to_string().contains("color.fg.primary"));
    }

    #[test]
    fn broken_json_is_an_error() {
        assert!(matches!(flatten("{"), Err(ThemeError::NotJson { .. })));
    }
}
