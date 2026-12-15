//! The I18n catalog `Rachi.Core` hands to QML. The reading of `.ftl`, the fallback chain and the form of the
//! answer live in `rachi-i18n`, one home for every host; nothing of it is repeated here. The catalogs are the
//! ones of the experiment probe, beside this crate (`i18n/<locale>/probe.ftl`).

use std::path::Path;

use rachi_i18n::Tree;

const CATALOGS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/i18n");

/// Returns the messages of `language` as JSON `{"id": text}`, each from the first language of its fallback
/// chain that has it; a language without a catalog gives the English texts.
pub fn catalog_json(language: &str) -> String {
    let tree = Tree::read(&[Path::new(CATALOGS).to_owned()]);
    let catalog = rachi_i18n::catalog(&tree, language);
    serde_json::to_string(&catalog.messages).unwrap_or_else(|_| "{}".to_owned())
}

#[cfg(test)]
mod tests {
    use super::catalog_json;

    #[test]
    fn known_language_has_the_hello_text() {
        assert_eq!(catalog_json("en"), r#"{"hello":"Hello, { $name }"}"#);
        assert_eq!(catalog_json("ru"), r#"{"hello":"Privet, { $name }"}"#);
    }

    #[test]
    fn unknown_language_falls_back_to_english() {
        assert_eq!(catalog_json("xx"), catalog_json("en"));
        assert_eq!(catalog_json("ru-RU"), catalog_json("ru"));
    }
}
