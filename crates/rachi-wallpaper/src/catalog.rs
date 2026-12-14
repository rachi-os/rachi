//! The shape `repo add` expects of the `catalog.json` of a repository's latest set.
//!
//! Open question 5 of 05.9 leaves the full field list undecided; this is the part every repository of
//! the layout already has, the shape `set build` writes: an object whose `images` is a list of objects,
//! each with a text `id` and `sha256`.

use serde_json::Value;

/// Why the document is not a catalog, or `Ok` when it is.
pub fn check_catalog(document: &Value) -> Result<(), String> {
    let entries = document
        .get("images")
        .and_then(Value::as_array)
        .ok_or("catalog.json has no `images` list")?;
    for (position, entry) in entries.iter().enumerate() {
        for field in ["id", "sha256"] {
            let present = entry
                .get(field)
                .and_then(Value::as_str)
                .is_some_and(|text| !text.is_empty());
            if !present {
                return Err(format!(
                    "catalog.json: image {position} has no text `{field}`"
                ));
            }
        }
    }
    Ok(())
}

/// The `sha256` of every picture of a catalog that passed [`check_catalog`], each once, in order.
pub fn catalog_hashes(document: &Value) -> Vec<String> {
    let mut seen = Vec::new();
    for entry in document
        .get("images")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if let Some(hash) = entry.get("sha256").and_then(Value::as_str)
            && !seen.iter().any(|known| known == hash)
        {
            seen.push(hash.to_owned());
        }
    }
    seen
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_list_of_entries_with_id_and_sha256_is_a_catalog() {
        let document = json!({"images": [{"id": "a-001", "sha256": "aa", "extra": 1}]});
        assert_eq!(check_catalog(&document), Ok(()));
        assert_eq!(check_catalog(&json!({"images": []})), Ok(()));
    }

    #[test]
    fn the_hashes_come_once_each_in_order() {
        let document = json!({"images": [
            {"id": "a", "sha256": "bb"}, {"id": "b", "sha256": "aa"}, {"id": "c", "sha256": "bb"}
        ]});
        assert_eq!(catalog_hashes(&document), ["bb", "aa"]);
    }

    #[test]
    fn anything_else_is_not() {
        for document in [
            json!([]),
            json!({"sets": [1]}),
            json!({"images": {}}),
            json!({"images": [{"id": "a"}]}),
            json!({"images": [{"id": "a", "sha256": ""}]}),
            json!({"images": [5]}),
        ] {
            assert!(check_catalog(&document).is_err(), "{document}");
        }
    }
}
