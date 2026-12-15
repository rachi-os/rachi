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

/// From the bridge to the QML.
///
/// `Granted` and `Denied` answer one `check`. `Paused` says that input is closed and for how many
/// more seconds (rounded up): sent when the bridge starts into a running pause, when a wrong
/// password begins one, and instead of an answer to a `check` that came during one (the password
/// is not looked at). `Resumed` says the pause is over. The lines carry no count of attempts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Granted,
    Denied,
    Paused(u64),
    Resumed,
}

impl Answer {
    pub fn line(self) -> String {
        match self {
            Self::Granted => "granted\n".to_owned(),
            Self::Denied => "denied\n".to_owned(),
            Self::Paused(seconds) => format!("paused {seconds}\n"),
            Self::Resumed => "resumed\n".to_owned(),
        }
    }

    /// The other end of [`Answer::line`]; `None` for any other line.
    pub fn parse(line: &str) -> Option<Self> {
        let line = line.strip_suffix('\n').unwrap_or(line);
        match line {
            "granted" => Some(Self::Granted),
            "denied" => Some(Self::Denied),
            "resumed" => Some(Self::Resumed),
            _ => line
                .strip_prefix("paused ")
                .and_then(|seconds| seconds.parse().ok())
                .map(Self::Paused),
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
    fn an_answer_is_one_line_and_reads_back() {
        for (answer, line) in [
            (Answer::Granted, "granted\n"),
            (Answer::Denied, "denied\n"),
            (Answer::Paused(300), "paused 300\n"),
            (Answer::Resumed, "resumed\n"),
        ] {
            assert_eq!(answer.line(), line);
            assert_eq!(Answer::parse(line), Some(answer));
        }
        assert_eq!(Answer::parse("paused"), None);
        assert_eq!(Answer::parse("paused x"), None);
        assert_eq!(Answer::parse("grantedx"), None);
    }
}
