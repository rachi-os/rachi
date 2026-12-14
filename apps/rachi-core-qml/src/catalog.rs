//! The I18n catalogs of the experiment, a Rust map (production: JSON catalogs of `rachi-i18n`).

/// Returns the catalog of `language` as JSON `{"id": "text"}`; an unknown language gives `{}`.
pub fn catalog_json(language: &str) -> &'static str {
    match language {
        "en" => r#"{"hello":"Hello, { $name }"}"#,
        "ru" => r#"{"hello":"Privet, { $name }"}"#,
        _ => "{}",
    }
}

#[cfg(test)]
mod tests {
    use super::catalog_json;

    #[test]
    fn known_language_has_the_hello_text() {
        assert!(catalog_json("en").contains("Hello"));
    }

    #[test]
    fn unknown_language_is_empty() {
        assert_eq!(catalog_json("xx"), "{}");
    }
}
