//! The prefix of the raw text selects the mode (05.1: "Лаунчер и меню — одно").

/// What the user is looking for. `Default` is the text without a prefix: every default provider answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    Default,
    /// `>` actions.
    Commands,
    /// `/` files.
    Files,
    /// `=` calculation.
    Calculator,
    /// `@` windows.
    Windows,
    /// `#` packages.
    Packages,
    /// `:` emoji.
    Emoji,
}

impl Mode {
    const PREFIXES: [(char, Mode); 6] = [
        ('>', Mode::Commands),
        ('/', Mode::Files),
        ('=', Mode::Calculator),
        ('@', Mode::Windows),
        ('#', Mode::Packages),
        (':', Mode::Emoji),
    ];

    /// The prefix character of the mode; `None` for `Default`.
    pub fn prefix(self) -> Option<char> {
        Self::PREFIXES
            .iter()
            .find(|(_, mode)| *mode == self)
            .map(|(prefix, _)| *prefix)
    }

    fn from_prefix(prefix: char) -> Option<Self> {
        Self::PREFIXES
            .iter()
            .find(|(candidate, _)| *candidate == prefix)
            .map(|(_, mode)| *mode)
    }
}

/// The raw text split into mode and search text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Query {
    pub mode: Mode,
    /// What follows the prefix, trimmed. The whole trimmed text in `Mode::Default`.
    pub text: String,
}

impl Query {
    /// A leading prefix character (after whitespace) selects the mode and is not part of the text.
    pub fn parse(raw: &str) -> Self {
        let trimmed = raw.trim();
        let mode_and_rest = trimmed
            .chars()
            .next()
            .and_then(Mode::from_prefix)
            .map(|mode| (mode, &trimmed[1..]));
        match mode_and_rest {
            Some((mode, rest)) => Self {
                mode,
                text: rest.trim().to_owned(),
            },
            None => Self {
                mode: Mode::Default,
                text: trimmed.to_owned(),
            },
        }
    }
}
