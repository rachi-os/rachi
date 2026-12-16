//! The themes of `qml/experiments/fixtures` differ from the base on purpose (the experiments look for the
//! changed values), so they are written by hand. The Qt bridge reads them in a workspace of its own; this
//! test says here, next to the schema, when a new key has not reached them.

use rachi_theme::{ThemeError, flatten};

const DARK: &str = include_str!("../../../qml/experiments/fixtures/Theme.json");
const LIGHT: &str = include_str!("../../../qml/experiments/fixtures/Theme-light.json");
const MISSING: &str = include_str!("../../../qml/experiments/fixtures/Theme-missing-key.json");

#[test]
fn experiment_themes_have_every_key() {
    for (name, text) in [("Theme.json", DARK), ("Theme-light.json", LIGHT)] {
        assert!(flatten(text).is_ok(), "{name}: {:?}", flatten(text).err());
    }
}

#[test]
fn experiment_theme_without_a_key_lacks_only_that_one() {
    assert_eq!(
        flatten(MISSING).unwrap_err(),
        ThemeError::MissingKeys(vec!["color.fg.primary".to_owned()])
    );
}
