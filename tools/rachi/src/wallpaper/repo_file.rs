//! Edits of the user's `repos.toml` that keep what else is in the file: comments, order, other blocks.

use rachi_agent::AgentError;
use rachi_wallpaper::repos::{self, Kind};
use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, value};

const BLOCKS: &str = "repo";

fn parse(text: &str) -> Result<DocumentMut, AgentError> {
    text.parse::<DocumentMut>()
        .map_err(|error| AgentError::invalid_input(format!("repos.toml: {error}")))
}

fn blocks(document: &mut DocumentMut) -> &mut ArrayOfTables {
    let item = document
        .entry(BLOCKS)
        .or_insert_with(|| Item::ArrayOfTables(ArrayOfTables::new()));
    if let Some(array) = item.as_array_of_tables_mut() {
        return array;
    }
    unreachable!("the key `repo` of a file `repos.toml` that parsed is a list of blocks")
}

fn position(array: &ArrayOfTables, id: &str) -> Option<usize> {
    array
        .iter()
        .position(|table| table.get("id").and_then(Item::as_str) == Some(id))
}

/// The file's text with the new block appended, checked for the keys `repo list` accepts.
pub fn with_added(text: &str, id: &str, url: &str, kind: Kind) -> Result<String, AgentError> {
    let mut document = parse(text)?;
    let mut table = Table::new();
    table["id"] = value(id);
    table["url"] = value(url);
    if kind == Kind::Private {
        table["kind"] = value("private");
    }
    blocks(&mut document).push(table);
    checked(document)
}

/// The text with `enabled = false` in the block of `id` (the block is made when the file has none).
pub fn with_disabled(text: &str, id: &str) -> Result<String, AgentError> {
    let mut document = parse(text)?;
    let array = blocks(&mut document);
    match position(array, id) {
        Some(index) => {
            if let Some(table) = array.get_mut(index) {
                table["enabled"] = value(false);
            }
        }
        None => {
            let mut table = Table::new();
            table["id"] = value(id);
            table["enabled"] = value(false);
            array.push(table);
        }
    }
    checked(document)
}

/// The text without the block of `id`.
pub fn without(text: &str, id: &str) -> Result<String, AgentError> {
    let mut document = parse(text)?;
    let array = blocks(&mut document);
    if let Some(index) = position(array, id) {
        array.remove(index);
    }
    if array.is_empty() {
        document.remove(BLOCKS);
    }
    checked(document)
}

fn checked(document: DocumentMut) -> Result<String, AgentError> {
    let text = document.to_string();
    repos::parse(&text)?;
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_block_follows_the_comments_and_blocks_already_there() {
        let text = "# mine\n[[repo]]\nid = \"public\"\nmirror = \"a/b\"\n";
        let added = with_added(text, "walls", "ann/walls", Kind::Private).expect("added");
        assert!(added.starts_with(text), "{added}");
        assert!(added.contains("kind = \"private\""));
    }

    #[test]
    fn an_empty_file_becomes_one_block() {
        let added = with_added("", "walls", "ann/walls", Kind::Public).expect("added");
        assert_eq!(added, "[[repo]]\nid = \"walls\"\nurl = \"ann/walls\"\n");
    }

    #[test]
    fn disabling_names_the_block_or_makes_one() {
        let named = with_disabled("[[repo]]\nid = \"public\"\n", "public").expect("disabled");
        assert_eq!(named, "[[repo]]\nid = \"public\"\nenabled = false\n");
        let made = with_disabled("", "public").expect("disabled");
        assert_eq!(made, "[[repo]]\nid = \"public\"\nenabled = false\n");
    }

    #[test]
    fn removing_a_block_leaves_the_other_blocks_and_their_comments() {
        let text =
            "# keep\n[[repo]]\nid = \"a\"\nurl = \"x/y\"\n\n[[repo]]\nid = \"b\"\nurl = \"x/z\"\n";
        let removed = without(text, "b").expect("removed");
        assert!(
            removed.starts_with("# keep\n[[repo]]\nid = \"a\""),
            "{removed}"
        );
        assert!(!removed.contains("x/z"));
        assert_eq!(without(&removed, "a").expect("removed"), "");
    }
}
