//! The catalog of one language as a host gets it: every message it can show, each from the first language of
//! the chain that has it (the user's locale, its language, `en`; 23.2), and the plural tables of the languages
//! the selectors come from. The chain is walked here; a host walks nothing.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::{Map, Value};
use unic_langid::LanguageIdentifier;

use crate::FALLBACK_LANGUAGE;
use crate::plural::{plural_index, plural_table};
use crate::source::Text;
use crate::tree::Tree;

/// The version of the JSON form of [`Catalog`].
pub const FORMAT: u32 = 1;

const OPEN: &str = "{ $";
const CLOSE: &str = " }";

/// A language tag in its canonical spelling (`pt_BR.UTF-8` is `pt-BR`); `None` for what is not a language
/// (`C`, `POSIX`, an empty or broken tag).
pub fn normalize(tag: &str) -> Option<String> {
    let bare = tag.split(['.', '@']).next().unwrap_or_default();
    if bare.is_empty() || bare == "C" || bare == "POSIX" {
        return None;
    }
    let parsed: LanguageIdentifier = bare.parse().ok()?;
    Some(parsed.to_string())
}

/// The languages asked for a message, in order: the locale, its language, `en`. A tag that is not a language
/// gives `en` alone.
pub fn chain(tag: &str) -> Vec<String> {
    let mut languages = Vec::new();
    if let Some(locale) = normalize(tag) {
        let language = locale.split('-').next().unwrap_or_default().to_owned();
        languages.push(locale);
        languages.push(language);
    }
    languages.push(FALLBACK_LANGUAGE.to_owned());
    languages.dedup();
    let mut seen = Vec::new();
    languages.retain(|language| {
        let fresh = !seen.contains(language);
        seen.push(language.clone());
        fresh
    });
    languages
}

/// What a host puts into `I18n`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Catalog {
    pub format: u32,
    /// The language asked for, canonical; `en` when the tag was not a language.
    pub lang: String,
    /// The languages a message was looked for in, in order.
    pub chain: Vec<String>,
    pub messages: BTreeMap<String, Text>,
    /// By language: the plural category of a whole number, see [`plural_index`].
    pub plurals: BTreeMap<String, Vec<&'static str>>,
}

/// The catalog of `tag` from what was read.
pub fn catalog(tree: &Tree, tag: &str) -> Catalog {
    let chain = chain(tag);
    let mut messages = BTreeMap::new();
    let mut plurals = BTreeMap::new();
    for language in &chain {
        let Some(known) = tree.locales.get(language) else {
            continue;
        };
        for (id, message) in known {
            if messages.contains_key(id) {
                continue;
            }
            if let Text::Select { rules, .. } = &message.text
                && !plurals.contains_key(rules)
                && let Some(table) = plural_table(rules)
            {
                plurals.insert(rules.clone(), table);
            }
            messages.insert(id.clone(), message.text.clone());
        }
    }
    Catalog {
        format: FORMAT,
        lang: chain[0].clone(),
        chain,
        messages,
        plurals,
    }
}

fn spoken(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

fn filled(text: &str, arguments: &Map<String, Value>) -> String {
    let mut result = String::new();
    let mut rest = text;
    while let Some(start) = rest.find(OPEN) {
        let (before, placeholder) = rest.split_at(start);
        result.push_str(before);
        let Some(end) = placeholder.find(CLOSE) else {
            break;
        };
        let name = &placeholder[OPEN.len()..end];
        match arguments.get(name).and_then(spoken) {
            Some(value) => result.push_str(&value),
            None => result.push_str(&placeholder[..end + CLOSE.len()]),
        }
        rest = &placeholder[end + CLOSE.len()..];
    }
    result.push_str(rest);
    result
}

impl Catalog {
    /// The text of `id` with `arguments`, by the rule `I18n.t` of `Rachi.Ui` follows: an unknown id is the id
    /// itself, an argument that was not given leaves its placeholder, a variant is chosen by the value, then
    /// by its plural category, then the default.
    pub fn format(&self, id: &str, arguments: &Map<String, Value>) -> String {
        let text = match self.messages.get(id) {
            None => return id.to_owned(),
            Some(Text::Plain(text)) => text,
            Some(Text::Select {
                by,
                rules,
                when,
                other,
            }) => {
                let value = arguments.get(by);
                let exact = value.and_then(spoken).and_then(|key| when.get(&key));
                let category = value
                    .and_then(Value::as_u64)
                    .and_then(|number| self.plurals.get(rules)?.get(plural_index(number)))
                    .and_then(|category| when.get(*category));
                exact.or(category).unwrap_or(other)
            }
        };
        filled(text, arguments)
    }
}

#[cfg(test)]
mod tests {
    use super::{chain, normalize};

    #[test]
    fn tags_are_normalized() {
        assert_eq!(normalize("pt_BR.UTF-8").as_deref(), Some("pt-BR"));
        assert_eq!(normalize("ru_RU@euro").as_deref(), Some("ru-RU"));
        assert_eq!(normalize("EN").as_deref(), Some("en"));
        assert_eq!(normalize("C"), None);
        assert_eq!(normalize("C.UTF-8"), None);
        assert_eq!(normalize(""), None);
        assert_eq!(normalize("not a tag"), None);
    }

    #[test]
    fn the_chain_is_locale_then_language_then_english() {
        assert_eq!(chain("pt-BR"), ["pt-BR", "pt", "en"]);
        assert_eq!(chain("ru_RU.UTF-8"), ["ru-RU", "ru", "en"]);
        assert_eq!(chain("ru"), ["ru", "en"]);
        assert_eq!(chain("en-GB"), ["en-GB", "en"]);
        assert_eq!(chain("en"), ["en"]);
        assert_eq!(chain("POSIX"), ["en"]);
    }
}
