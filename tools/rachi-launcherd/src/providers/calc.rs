//! The calculator (`=`): a small parser over `f64`, no `eval`, nothing outside arithmetic.
//!
//! ```text
//! expression = term { ("+" | "-" | "−") term }
//! term       = unary { ("*" | "×" | "/" | "÷") unary }
//! unary      = ("-" | "−") unary | primary
//! primary    = number | "(" expression ")"
//! number     = digits [ "." digits ] | "." digits
//! ```
//!
//! Spaces between tokens are ignored. Anything else (letters, `e` exponents, `**`, `%`, a unary plus)
//! is refused with the character that was not expected.

use std::fmt;

use rachi_launcher_core::{Item, ItemKind, Mode, Provider, ProviderError, Query};

/// The longest expression taken, in characters.
pub const MAX_LENGTH: usize = 200;
/// The deepest nesting of parentheses and unary minus.
pub const MAX_DEPTH: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CalcError {
    Empty,
    TooLong,
    TooDeep,
    Unexpected(char),
    UnexpectedEnd,
    DivisionByZero,
    NotFinite,
}

impl fmt::Display for CalcError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(formatter, "nothing to calculate"),
            Self::TooLong => write!(formatter, "longer than {MAX_LENGTH} characters"),
            Self::TooDeep => write!(formatter, "nested deeper than {MAX_DEPTH}"),
            Self::Unexpected(found) => write!(formatter, "`{found}` is not arithmetic"),
            Self::UnexpectedEnd => write!(formatter, "the expression ends too early"),
            Self::DivisionByZero => write!(formatter, "division by zero"),
            Self::NotFinite => write!(formatter, "the result is not a finite number"),
        }
    }
}

impl std::error::Error for CalcError {}

/// The value of `text`, written without a trailing zero: `0.1+0.2` is `0.3`, `6/3` is `2`.
pub fn evaluate(text: &str) -> Result<String, CalcError> {
    if text.trim().is_empty() {
        return Err(CalcError::Empty);
    }
    if text.chars().count() > MAX_LENGTH {
        return Err(CalcError::TooLong);
    }
    let mut parser = Parser {
        chars: text.chars().collect(),
        position: 0,
    };
    let value = parser.expression(0)?;
    parser.skip_spaces();
    if let Some(found) = parser.peek() {
        return Err(CalcError::Unexpected(found));
    }
    if !value.is_finite() {
        return Err(CalcError::NotFinite);
    }
    Ok(format_value(value))
}

fn format_value(value: f64) -> String {
    let fixed = format!("{value:.10}");
    let trimmed = fixed.trim_end_matches('0').trim_end_matches('.');
    match trimmed {
        "" | "-0" => "0".to_owned(),
        other => other.to_owned(),
    }
}

struct Parser {
    chars: Vec<char>,
    position: usize,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.position).copied()
    }

    fn skip_spaces(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.position += 1;
        }
    }

    fn take_if(&mut self, accepted: &[char]) -> Option<char> {
        self.skip_spaces();
        let found = self
            .peek()
            .filter(|candidate| accepted.contains(candidate))?;
        self.position += 1;
        Some(found)
    }

    fn expression(&mut self, depth: usize) -> Result<f64, CalcError> {
        let mut value = self.term(depth)?;
        while let Some(operator) = self.take_if(&['+', '-', '−']) {
            let right = self.term(depth)?;
            value = if operator == '+' {
                value + right
            } else {
                value - right
            };
        }
        Ok(value)
    }

    fn term(&mut self, depth: usize) -> Result<f64, CalcError> {
        let mut value = self.unary(depth)?;
        while let Some(operator) = self.take_if(&['*', '×', '/', '÷']) {
            let right = self.unary(depth)?;
            if matches!(operator, '/' | '÷') {
                if right == 0.0 {
                    return Err(CalcError::DivisionByZero);
                }
                value /= right;
            } else {
                value *= right;
            }
        }
        Ok(value)
    }

    fn unary(&mut self, depth: usize) -> Result<f64, CalcError> {
        if depth >= MAX_DEPTH {
            return Err(CalcError::TooDeep);
        }
        if self.take_if(&['-', '−']).is_some() {
            return self.unary(depth + 1).map(|value| -value);
        }
        self.primary(depth)
    }

    fn primary(&mut self, depth: usize) -> Result<f64, CalcError> {
        self.skip_spaces();
        match self.peek() {
            None => Err(CalcError::UnexpectedEnd),
            Some('(') => {
                self.position += 1;
                let value = self.expression(depth + 1)?;
                match self.take_if(&[')']) {
                    Some(_) => Ok(value),
                    None => Err(self
                        .peek()
                        .map_or(CalcError::UnexpectedEnd, CalcError::Unexpected)),
                }
            }
            Some(found) if found.is_ascii_digit() || found == '.' => self.number(),
            Some(found) => Err(CalcError::Unexpected(found)),
        }
    }

    fn number(&mut self) -> Result<f64, CalcError> {
        let start = self.position;
        let mut seen_dot = false;
        let mut seen_digit = false;
        while let Some(found) = self.peek() {
            match found {
                '0'..='9' => seen_digit = true,
                '.' if !seen_dot => seen_dot = true,
                _ => break,
            }
            self.position += 1;
        }
        let text: String = self.chars[start..self.position].iter().collect();
        if !seen_digit {
            return Err(self
                .peek()
                .map_or(CalcError::UnexpectedEnd, CalcError::Unexpected));
        }
        text.parse::<f64>().map_err(|_| CalcError::Unexpected('.'))
    }
}

/// The provider of mode `=`: one row with the result; text that is not (yet) arithmetic gives no row.
pub struct CalculatorProvider;

impl Provider for CalculatorProvider {
    fn name(&self) -> &str {
        "calculator"
    }

    fn modes(&self) -> &[Mode] {
        &[Mode::Calculator]
    }

    fn query(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        Ok(evaluate(&query.text)
            .map(|result| {
                vec![Item {
                    kind: ItemKind::Calculation,
                    action_id: format!("calc:{result}"),
                    subtitle: query.text.clone(),
                    icon_name: "accessories-calculator".to_owned(),
                    title: result,
                }]
            })
            .unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calc_rejects_non_arithmetic() {
        for text in [
            "1+a",
            "system(\"id\")",
            "1;2",
            "2**3",
            "1e5",
            "0x10",
            "+1",
            "5%2",
            "1 2",
            "(1+2",
            "1+2)",
            "1+",
            "()",
            "",
            "   ",
            "1..2",
            ".",
            "$(id)",
            "1/0",
            "NaN",
            "inf",
        ] {
            assert!(evaluate(text).is_err(), "`{text}` must be refused");
        }
        assert!(evaluate(&"(".repeat(MAX_DEPTH + 1)).is_err());
        assert_eq!(
            evaluate(&"1".repeat(MAX_LENGTH + 1)),
            Err(CalcError::TooLong)
        );
    }

    #[test]
    fn calc_evaluates_arithmetic() {
        for (text, expected) in [
            ("1+2", "3"),
            ("2 + 3 × 4", "14"),
            ("(2+3)*4", "20"),
            ("10 ÷ 4", "2.5"),
            ("-3 − -2", "-1"),
            ("0.1+0.2", "0.3"),
            (".5*2", "1"),
            ("--4", "4"),
            ("2-3", "-1"),
            ("0*-1", "0"),
            ("1/3", "0.3333333333"),
        ] {
            assert_eq!(evaluate(text).as_deref(), Ok(expected), "`{text}`");
        }
    }

    #[test]
    fn the_provider_gives_one_row_or_none() {
        let rows = CalculatorProvider.query(&Query::parse("=1+2")).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title, "3");
        assert_eq!(rows[0].action_id, "calc:3");
        assert!(
            CalculatorProvider
                .query(&Query::parse("=1+"))
                .unwrap()
                .is_empty()
        );
    }
}
