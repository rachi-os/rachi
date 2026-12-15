//! A small QML/JavaScript tokenizer: identifiers, numbers, strings and punctuation, with comments
//! dropped and every token carrying its line. It is not a parser; the rules read token patterns.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Ident,
    Number,
    /// A quoted string, a template literal or a regular expression literal.
    Text,
    Punct,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub kind: Kind,
    pub text: String,
    pub line: usize,
    /// The first token on its line.
    pub starts_line: bool,
    /// The value of a `Number`.
    pub value: f64,
}

impl Token {
    pub fn is(&self, text: &str) -> bool {
        self.kind != Kind::Text && self.text == text
    }
}

const THREE_CHAR: &[&str] = &["===", "!=="];
const TWO_CHAR: &[&str] = &[
    "==", "!=", "<=", ">=", "&&", "||", "+=", "-=", "*=", "/=", "=>", "??", "?.",
];

pub fn tokenize(source: &str) -> Vec<Token> {
    let chars: Vec<char> = source.chars().collect();
    let mut tokens: Vec<Token> = Vec::new();
    let mut index = 0;
    let mut line = 1;
    let mut last_line_with_token = 0;
    while index < chars.len() {
        let current = chars[index];
        if current == '\n' {
            line += 1;
            index += 1;
        } else if current.is_whitespace() {
            index += 1;
        } else if current == '/' && chars.get(index + 1) == Some(&'/') {
            while index < chars.len() && chars[index] != '\n' {
                index += 1;
            }
        } else if current == '/' && chars.get(index + 1) == Some(&'*') {
            index += 2;
            while index < chars.len()
                && !(chars[index] == '*' && chars.get(index + 1) == Some(&'/'))
            {
                line += usize::from(chars[index] == '\n');
                index += 1;
            }
            index += 2;
        } else {
            let start_line = line;
            let (kind, text, end, lines) = if current == '"' || current == '\'' || current == '`' {
                read_quoted(&chars, index)
            } else if current == '/' && regex_allowed(tokens.last()) {
                read_regex(&chars, index)
            } else if current.is_ascii_digit() {
                read_number(&chars, index)
            } else if current.is_alphabetic() || current == '_' || current == '$' {
                read_ident(&chars, index)
            } else {
                read_punct(&chars, index)
            };
            let value = if kind == Kind::Number {
                number_value(&text)
            } else {
                0.0
            };
            tokens.push(Token {
                kind,
                text,
                line: start_line,
                starts_line: last_line_with_token != start_line,
                value,
            });
            last_line_with_token = line + lines;
            line += lines;
            index = end;
        }
    }
    tokens
}

type Read = (Kind, String, usize, usize);

fn read_quoted(chars: &[char], start: usize) -> Read {
    let quote = chars[start];
    let mut index = start + 1;
    let mut lines = 0;
    while index < chars.len() && chars[index] != quote {
        if chars[index] == '\\' {
            index += 1;
        }
        if chars.get(index) == Some(&'\n') {
            lines += 1;
        }
        index += 1;
    }
    let end = (index + 1).min(chars.len());
    (Kind::Text, chars[start..end].iter().collect(), end, lines)
}

fn read_regex(chars: &[char], start: usize) -> Read {
    let mut index = start + 1;
    let mut in_class = false;
    while index < chars.len() && chars[index] != '\n' {
        match chars[index] {
            '\\' => index += 1,
            '[' => in_class = true,
            ']' => in_class = false,
            '/' if !in_class => break,
            _ => {}
        }
        index += 1;
    }
    index = (index + 1).min(chars.len());
    while index < chars.len() && chars[index].is_ascii_alphabetic() {
        index += 1;
    }
    (Kind::Text, chars[start..index].iter().collect(), index, 0)
}

/// A `/` opens a regular expression where a value cannot end: after an operator or an opening bracket.
fn regex_allowed(previous: Option<&Token>) -> bool {
    match previous {
        None => true,
        Some(token) => match token.kind {
            Kind::Number | Kind::Text => false,
            Kind::Ident => matches!(token.text.as_str(), "return" | "typeof" | "case"),
            Kind::Punct => !matches!(token.text.as_str(), ")" | "]" | "}"),
        },
    }
}

fn read_number(chars: &[char], start: usize) -> Read {
    let mut index = start;
    while index < chars.len() {
        let current = chars[index];
        let exponent_sign = matches!(current, '+' | '-')
            && matches!(chars[index - 1], 'e' | 'E')
            && index > start + 1;
        if current.is_ascii_alphanumeric() || current == '.' || current == '_' || exponent_sign {
            index += 1;
        } else {
            break;
        }
    }
    (Kind::Number, chars[start..index].iter().collect(), index, 0)
}

fn read_ident(chars: &[char], start: usize) -> Read {
    let mut index = start;
    while index < chars.len()
        && (chars[index].is_alphanumeric() || chars[index] == '_' || chars[index] == '$')
    {
        index += 1;
    }
    (Kind::Ident, chars[start..index].iter().collect(), index, 0)
}

fn read_punct(chars: &[char], start: usize) -> Read {
    for (length, table) in [(3, THREE_CHAR), (2, TWO_CHAR)] {
        if start + length <= chars.len() {
            let candidate: String = chars[start..start + length].iter().collect();
            if table.contains(&candidate.as_str()) {
                return (Kind::Punct, candidate, start + length, 0);
            }
        }
    }
    (Kind::Punct, chars[start].to_string(), start + 1, 0)
}

fn number_value(text: &str) -> f64 {
    let clean = text.replace('_', "");
    let lower = clean.to_ascii_lowercase();
    if let Some(hex) = lower.strip_prefix("0x") {
        return u64::from_str_radix(hex, 16).map_or(f64::NAN, |value| value as f64);
    }
    clean.parse().unwrap_or(f64::NAN)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(source: &str) -> Vec<String> {
        tokenize(source)
            .into_iter()
            .map(|token| token.text)
            .collect()
    }

    #[test]
    fn comments_are_dropped_and_lines_counted() {
        let tokens = tokenize("a // x\n/* b\nc */ d");
        assert_eq!(tokens[0].line, 1);
        assert_eq!(tokens[1].text, "d");
        assert_eq!(tokens[1].line, 3);
    }

    #[test]
    fn strings_hide_their_content() {
        assert_eq!(
            texts("a: \"x // y\" + 'z'"),
            ["a", ":", "\"x // y\"", "+", "'z'"]
        );
    }

    #[test]
    fn numbers_keep_their_value() {
        let tokens = tokenize("0 1.0 24 0x10 1e3 .5");
        let values: Vec<f64> = tokens
            .iter()
            .filter(|token| token.kind == Kind::Number)
            .map(|token| token.value)
            .collect();
        assert_eq!(values, [0.0, 1.0, 24.0, 16.0, 1000.0, 5.0]);
    }

    #[test]
    fn a_regular_expression_is_one_token_and_division_is_not() {
        assert_eq!(texts("t.replace(/a\\/(\\d)/g, b)")[4], "/a\\/(\\d)/g");
        assert_eq!(texts("a / b / c"), ["a", "/", "b", "/", "c"]);
    }

    #[test]
    fn operators_stay_whole() {
        assert_eq!(texts("a === b"), ["a", "===", "b"]);
    }

    #[test]
    fn starts_line_marks_the_first_token() {
        let tokens = tokenize("a b\nc");
        assert_eq!(
            tokens
                .iter()
                .map(|token| token.starts_line)
                .collect::<Vec<_>>(),
            [true, false, true]
        );
    }
}
