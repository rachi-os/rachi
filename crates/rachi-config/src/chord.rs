use std::collections::BTreeSet;
use std::fmt;

/// A modifier of a chord, in the order a chord is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Modifier {
    Super,
    Ctrl,
    Alt,
    Shift,
}

const MODIFIERS: [(&str, Modifier); 4] = [
    ("Super", Modifier::Super),
    ("Ctrl", Modifier::Ctrl),
    ("Alt", Modifier::Alt),
    ("Shift", Modifier::Shift),
];

fn modifier_named(name: &str) -> Option<Modifier> {
    MODIFIERS
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, modifier)| *modifier)
}

fn name_of(modifier: Modifier) -> &'static str {
    MODIFIERS
        .iter()
        .find(|(_, known)| *known == modifier)
        .map_or("", |(name, _)| name)
}

/// A key with its modifiers: `Super+Ctrl+L`. The modifiers are a set, so the
/// order they are written in does not tell chords apart; `Display` is the
/// canonical spelling (Super, Ctrl, Alt, Shift, then the key).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Chord {
    modifiers: BTreeSet<Modifier>,
    key: String,
}

impl Chord {
    /// Reads a chord. The message says what is wrong with a chord that is
    /// refused.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut words: Vec<&str> = text.split('+').collect();
        let key = words.pop().unwrap_or_default();
        let mut modifiers = BTreeSet::new();
        for word in words {
            let modifier = match modifier_named(word) {
                Some(modifier) => modifier,
                None if word == "Mod" => {
                    return Err(format!(
                        "`Mod` is a word of one compositor; write `Super` in `{text}`"
                    ));
                }
                None => {
                    return Err(format!(
                        "`{word}` is not a modifier in `{text}`; the modifiers are Super, Ctrl, Alt and Shift, and the key comes last"
                    ));
                }
            };
            if !modifiers.insert(modifier) {
                return Err(format!("`{word}` is written twice in `{text}`"));
            }
        }
        if key.is_empty()
            || !key
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
        {
            return Err(format!(
                "`{text}` does not end with a key (letters, digits and `_`, for example `Return`)"
            ));
        }
        if modifier_named(key).is_some() {
            return Err(format!("`{text}` ends with a modifier, the key comes last"));
        }
        Ok(Self {
            modifiers,
            key: key.to_owned(),
        })
    }
}

impl fmt::Display for Chord {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for modifier in &self.modifiers {
            write!(formatter, "{}+", name_of(*modifier))?;
        }
        formatter.write_str(&self.key)
    }
}
