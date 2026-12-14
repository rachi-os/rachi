//! What a keysym name shows on a key cap. Names the table does not know are shown as they are.

/// Punctuation keysyms by name.
const PUNCTUATION: [(&str, char); 31] = [
    ("space", ' '),
    ("exclam", '!'),
    ("quotedbl", '"'),
    ("numbersign", '#'),
    ("dollar", '$'),
    ("percent", '%'),
    ("ampersand", '&'),
    ("apostrophe", '\''),
    ("parenleft", '('),
    ("parenright", ')'),
    ("asterisk", '*'),
    ("plus", '+'),
    ("comma", ','),
    ("minus", '-'),
    ("period", '.'),
    ("slash", '/'),
    ("colon", ':'),
    ("semicolon", ';'),
    ("less", '<'),
    ("equal", '='),
    ("greater", '>'),
    ("question", '?'),
    ("at", '@'),
    ("bracketleft", '['),
    ("backslash", '\\'),
    ("bracketright", ']'),
    ("asciicircum", '^'),
    ("underscore", '_'),
    ("grave", '`'),
    ("braceleft", '{'),
    ("braceright", '}'),
];

/// More punctuation, kept apart so each table stays one screen.
const MORE_PUNCTUATION: [(&str, char); 5] = [
    ("bar", '|'),
    ("asciitilde", '~'),
    ("degree", '\u{b0}'),
    ("numerosign", '\u{2116}'),
    ("udiaeresis", '\u{fc}'),
];

/// The Russian letters, lower case: `Cyrillic_<name>`; the upper case is spelled in capitals.
const CYRILLIC: [(&str, char); 33] = [
    ("a", 'а'),
    ("be", 'б'),
    ("ve", 'в'),
    ("ghe", 'г'),
    ("de", 'д'),
    ("ie", 'е'),
    ("io", 'ё'),
    ("zhe", 'ж'),
    ("ze", 'з'),
    ("i", 'и'),
    ("shorti", 'й'),
    ("ka", 'к'),
    ("el", 'л'),
    ("em", 'м'),
    ("en", 'н'),
    ("o", 'о'),
    ("pe", 'п'),
    ("er", 'р'),
    ("es", 'с'),
    ("te", 'т'),
    ("u", 'у'),
    ("ef", 'ф'),
    ("ha", 'х'),
    ("tse", 'ц'),
    ("che", 'ч'),
    ("sha", 'ш'),
    ("shcha", 'щ'),
    ("hardsign", 'ъ'),
    ("yeru", 'ы'),
    ("softsign", 'ь'),
    ("e", 'э'),
    ("yu", 'ю'),
    ("ya", 'я'),
];

pub fn label(name: &str) -> String {
    if let Some(character) = single_character(name) {
        return character.to_string();
    }
    if let Some(character) = lookup(&PUNCTUATION, name).or_else(|| lookup(&MORE_PUNCTUATION, name))
    {
        return character.to_string();
    }
    if let Some(suffix) = name.strip_prefix("Cyrillic_") {
        let lower = suffix.to_ascii_lowercase();
        if let Some(letter) = lookup(&CYRILLIC, &lower) {
            let capital = suffix.bytes().any(|byte| byte.is_ascii_uppercase());
            return if capital {
                letter.to_uppercase().collect()
            } else {
                letter.to_string()
            };
        }
    }
    if let Some(hex) = name.strip_prefix('U')
        && (4..=6).contains(&hex.len())
        && let Ok(code) = u32::from_str_radix(hex, 16)
        && let Some(character) = char::from_u32(code)
    {
        return character.to_string();
    }
    name.to_owned()
}

fn single_character(name: &str) -> Option<char> {
    let mut characters = name.chars();
    let first = characters.next()?;
    (characters.next().is_none() && first.is_ascii_alphanumeric()).then_some(first)
}

fn lookup(table: &[(&str, char)], name: &str) -> Option<char> {
    table
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, character)| *character)
}

#[cfg(test)]
mod tests {
    use super::label;

    #[test]
    fn names_become_the_character_they_show() {
        assert_eq!(label("q"), "q");
        assert_eq!(label("comma"), ",");
        assert_eq!(label("Cyrillic_ya"), "я");
        assert_eq!(label("Cyrillic_SHCHA"), "Щ");
        assert_eq!(label("U20BD"), "₽");
        assert_eq!(label("dead_grave"), "dead_grave");
    }
}
