//! The lines between the QML of the lock and `rachi-lock-bridge`.
//!
//! The QML starts the bridge with a `Process` and talks to it over that process's anonymous
//! standard input and output: no named socket carries a password, so no other process of the
//! user can send attempts (22.2). One line is one message, ended by `\n`.

/// From the QML to the bridge.
#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    /// The compositor confirmed the lock.
    Locked,
    /// The lock is gone (after a granted password).
    Unlocked,
    /// A password attempt: everything after `check `, taken as it is.
    Check(String),
}

const LOCKED: &str = "locked";
const UNLOCKED: &str = "unlocked";
const CHECK: &str = "check ";

impl Request {
    /// `None` for a line that is none of them; a password never reaches an error text.
    pub fn parse(line: &str) -> Option<Self> {
        let line = line.strip_suffix('\n').unwrap_or(line);
        match line {
            LOCKED => Some(Self::Locked),
            UNLOCKED => Some(Self::Unlocked),
            _ => line
                .strip_prefix(CHECK)
                .map(|password| Self::Check(password.to_owned())),
        }
    }
}

/// From the bridge to the QML: the answer to one `check`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Granted,
    Denied,
}

impl Answer {
    pub fn line(self) -> &'static str {
        match self {
            Self::Granted => "granted\n",
            Self::Denied => "denied\n",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_three_requests_parse_and_a_password_keeps_its_spaces() {
        assert_eq!(Request::parse("locked\n"), Some(Request::Locked));
        assert_eq!(Request::parse("unlocked"), Some(Request::Unlocked));
        assert_eq!(
            Request::parse("check  a b \n"),
            Some(Request::Check(" a b ".to_owned()))
        );
        assert_eq!(
            Request::parse("check "),
            Some(Request::Check(String::new()))
        );
        assert_eq!(Request::parse("lock"), None);
        assert_eq!(Request::parse("checkx"), None);
    }

    #[test]
    fn an_answer_is_one_line() {
        assert_eq!(Answer::Granted.line(), "granted\n");
        assert_eq!(Answer::Denied.line(), "denied\n");
    }
}
