//! The `Exec` line of a desktop entry as an argument list (Desktop Entry Specification, "The Exec key").
//!
//! No shell is involved. The value is first unescaped as a string (`\s \n \t \r \\`), then split on
//! white space outside double quotes; inside quotes `\"`, `` \` ``, `\$` and `\\` give the character
//! itself. Field codes: `%f %F %u %U %d %D %n %N %v %m` (files, urls, deprecated ones) are dropped
//! because summoning opens nothing; `%i` becomes `--icon <Icon>` (nothing without an icon); `%c` is the
//! name, `%k` the path of the desktop file, `%%` a percent sign. An unknown code, an unbalanced
//! quote or an empty line is refused.

use rachi_agent::AgentError;

/// What the field codes `%i %c %k` stand for.
pub struct Fields<'a> {
    pub icon: Option<&'a str>,
    pub name: &'a str,
    pub path: &'a str,
}

struct Word {
    text: String,
    quoted: bool,
}

fn refused(message: &str, exec: &str) -> AgentError {
    AgentError::invalid_input(message.to_owned())
        .detail("argument", "Exec")
        .detail("value", exec)
}

fn unescape_string(exec: &str) -> String {
    let mut out = String::with_capacity(exec.len());
    let mut chars = exec.chars();
    while let Some(char) = chars.next() {
        if char != '\\' {
            out.push(char);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

fn split(text: &str, exec: &str) -> Result<Vec<Word>, AgentError> {
    let mut words = Vec::new();
    let mut current: Option<Word> = None;
    let mut in_quotes = false;
    let mut chars = text.chars();
    while let Some(char) = chars.next() {
        match char {
            '"' => {
                in_quotes = !in_quotes;
                current
                    .get_or_insert(Word {
                        text: String::new(),
                        quoted: false,
                    })
                    .quoted = true;
            }
            '\\' => {
                let word = current.get_or_insert(Word {
                    text: String::new(),
                    quoted: false,
                });
                match chars.next() {
                    Some(next @ ('"' | '`' | '$' | '\\')) => word.text.push(next),
                    Some(other) => {
                        word.text.push('\\');
                        word.text.push(other);
                    }
                    None => word.text.push('\\'),
                }
            }
            blank if !in_quotes && blank.is_whitespace() => words.extend(current.take()),
            other => current
                .get_or_insert(Word {
                    text: String::new(),
                    quoted: false,
                })
                .text
                .push(other),
        }
    }
    if in_quotes {
        return Err(refused("the Exec line has an unbalanced quote", exec));
    }
    words.extend(current);
    Ok(words)
}

fn expand(word: &Word, fields: &Fields, exec: &str) -> Result<Vec<String>, AgentError> {
    if !word.quoted && word.text == "%i" {
        return Ok(fields
            .icon
            .map(|icon| vec!["--icon".to_owned(), icon.to_owned()])
            .unwrap_or_default());
    }
    let mut out = String::new();
    let mut chars = word.text.chars();
    let mut had_code = false;
    while let Some(char) = chars.next() {
        if char != '%' {
            out.push(char);
            continue;
        }
        had_code = true;
        match chars.next() {
            Some('%') => out.push('%'),
            Some('c') => out.push_str(fields.name),
            Some('k') => out.push_str(fields.path),
            Some('f' | 'F' | 'u' | 'U' | 'd' | 'D' | 'n' | 'N' | 'v' | 'm' | 'i') => {}
            _ => return Err(refused("the Exec line has an unknown field code", exec)),
        }
    }
    if out.is_empty() && had_code && !word.quoted {
        return Ok(Vec::new());
    }
    Ok(vec![out])
}

/// The argument list of an `Exec` value.
pub fn argv(exec: &str, fields: &Fields) -> Result<Vec<String>, AgentError> {
    let words = split(&unescape_string(exec), exec)?;
    let mut argv = Vec::new();
    for word in &words {
        argv.extend(expand(word, fields, exec)?);
    }
    if argv.first().is_none_or(String::is_empty) {
        return Err(refused("the Exec line names no program", exec));
    }
    Ok(argv)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIELDS: Fields = Fields {
        icon: Some("fox"),
        name: "Fox Browser",
        path: "/apps/fox.desktop",
    };

    fn parsed(exec: &str) -> Vec<String> {
        argv(exec, &FIELDS).unwrap()
    }

    #[test]
    fn plain_words_split_on_blanks() {
        assert_eq!(parsed("fox  --private\t-x"), ["fox", "--private", "-x"]);
    }

    #[test]
    fn quotes_keep_blanks_and_empty_arguments() {
        assert_eq!(
            parsed(r#"sh -c "echo a  b" "" 'x'"#),
            ["sh", "-c", "echo a  b", "", "'x'"]
        );
    }

    #[test]
    fn escapes_inside_quotes_give_the_character() {
        assert_eq!(
            parsed(r#"p "a\\\\b" "q\\"r" "\\$HOME""#),
            ["p", r"a\b", r#"q"r"#, "$HOME"]
        );
    }

    #[test]
    fn string_escapes_apply_before_splitting() {
        assert_eq!(parsed(r#"p "a\sb" c\td"#), ["p", "a b", "c", "d"]);
    }

    #[test]
    fn file_and_url_codes_are_dropped_with_their_argument() {
        assert_eq!(parsed("fox %u %U %f %F %d %D %n %N %v %m"), ["fox"]);
        assert_eq!(parsed("fox --new-window %U"), ["fox", "--new-window"]);
    }

    #[test]
    fn the_icon_code_gives_two_arguments_or_none() {
        assert_eq!(parsed("fox %i"), ["fox", "--icon", "fox"]);
        let bare = Fields {
            icon: None,
            ..FIELDS
        };
        assert_eq!(argv("fox %i", &bare).unwrap(), ["fox"]);
    }

    #[test]
    fn name_path_and_percent_are_text() {
        assert_eq!(
            parsed(r#"fox --class=%c --file=%k 100%% "%c""#),
            [
                "fox",
                "--class=Fox Browser",
                "--file=/apps/fox.desktop",
                "100%",
                "Fox Browser"
            ]
        );
    }

    #[test]
    fn an_unbalanced_quote_is_refused() {
        let error = argv(r#"fox "unclosed"#, &FIELDS).unwrap_err();
        assert!(error.to_string().contains("unbalanced"), "{error}");
    }

    #[test]
    fn an_unknown_code_or_a_lone_percent_is_refused() {
        assert!(argv("fox %z", &FIELDS).is_err());
        assert!(argv("fox 5%", &FIELDS).is_err());
    }

    #[test]
    fn a_line_without_a_program_is_refused() {
        assert!(argv("", &FIELDS).is_err());
        assert!(argv("   ", &FIELDS).is_err());
        assert!(argv("%U", &FIELDS).is_err());
        assert!(argv(r#""""#, &FIELDS).is_err());
    }

    #[test]
    fn nothing_is_run_by_a_shell_metacharacter() {
        assert_eq!(
            parsed("fox a;b $(x) `y` |"),
            ["fox", "a;b", "$(x)", "`y`", "|"]
        );
    }
}
