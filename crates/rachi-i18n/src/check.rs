//! The check of the catalogs against each other (23.1, `rachi i18n check`): the languages kept at 100 % hold
//! the same ids, no language holds an id English does not, a message names the same arguments in every
//! language, and nothing a host cannot show is in a catalog.

use std::collections::BTreeSet;

use crate::FALLBACK_LANGUAGE;
use crate::plural::plural_table_fits;
use crate::source::Text;
use crate::tree::{Problem, Tree};

/// The languages every id must be in (23.1).
pub const FULL_LANGUAGES: [&str; 2] = ["en", "ru"];

fn problem(locale: &str, id: &str, message: String) -> Problem {
    Problem {
        locale: locale.to_owned(),
        file: String::new(),
        id: id.to_owned(),
        message,
    }
}

/// Everything wrong with what was read, the problems of reading first. Empty means the catalogs hold.
pub fn check(tree: &Tree, full: &[&str]) -> Vec<Problem> {
    let mut problems = tree.problems.clone();
    let empty = Default::default();
    let reference = tree.locales.get(FALLBACK_LANGUAGE).unwrap_or(&empty);
    let mut required: BTreeSet<&String> = reference.keys().collect();
    for language in full {
        match tree.locales.get(*language) {
            Some(known) => required.extend(known.keys()),
            None => problems.push(problem(
                language,
                "",
                "no catalog for this language".to_owned(),
            )),
        }
    }
    for language in full {
        let Some(known) = tree.locales.get(*language) else {
            continue;
        };
        for id in required.iter().filter(|id| !known.contains_key(**id)) {
            problems.push(problem(language, id, "missing".to_owned()));
        }
    }
    for (locale, known) in &tree.locales {
        let mut selects = false;
        for (id, message) in known {
            selects |= matches!(message.text, Text::Select { .. });
            let Some(original) = reference.get(id) else {
                if !full.contains(&locale.as_str()) {
                    let message = format!("not in the {FALLBACK_LANGUAGE} catalog");
                    problems.push(problem(locale, id, message));
                }
                continue;
            };
            if original.arguments != message.arguments {
                let named = |arguments: &BTreeSet<String>| {
                    arguments
                        .iter()
                        .map(|name| format!("${name}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                problems.push(problem(
                    locale,
                    id,
                    format!(
                        "names the arguments [{}], the {FALLBACK_LANGUAGE} catalog names [{}]",
                        named(&message.arguments),
                        named(&original.arguments)
                    ),
                ));
            }
        }
        if selects && !plural_table_fits(locale) {
            problems.push(problem(
                locale,
                "",
                "has selectors, and the plural rules of this language are unknown or do not fit the \
                 table a host gets"
                    .to_owned(),
            ));
        }
    }
    problems
}
