//! One `.ftl` text turned into messages a QML host can show without fluent: terms and message references are
//! resolved here, a variable stays as `{ $name }`, and the one selector a message may hold is lifted to the top,
//! so every variant is a whole sentence.

use std::collections::{BTreeMap, BTreeSet};

use fluent_syntax::ast::{
    Entry, Expression, InlineExpression, Pattern, PatternElement, Variant, VariantKey,
};
use fluent_syntax::parser;
use fluent_syntax::unicode::unescape_unicode_to_string;
use serde::Serialize;

/// A reference chain longer than this is a cycle.
const DEPTH_LIMIT: usize = 16;

/// The text of a message as a host gets it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum Text {
    /// No selector: the text with its `{ $name }` placeholders.
    Plain(String),
    /// One selector: the variant is chosen by the value of the argument `by`, first by the value itself, then
    /// by its plural category under the rules of the language `rules`, then `other`.
    Select {
        by: String,
        rules: String,
        when: BTreeMap<String, String>,
        other: String,
    },
}

/// One message: its text and the arguments it names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub text: Text,
    pub arguments: BTreeSet<String>,
}

/// What one `.ftl` text holds: the messages that can be shown and what is wrong with the rest.
#[derive(Debug, Default)]
pub struct Source {
    pub messages: BTreeMap<String, Message>,
    /// A message that cannot be shown, by id (empty for a syntax error), with the reason.
    pub problems: Vec<(String, String)>,
}

type Patterns<'text> = BTreeMap<String, &'text Pattern<&'text str>>;

struct Scope<'text> {
    messages: Patterns<'text>,
    terms: Patterns<'text>,
}

/// One variant of a selector: its key, its text, whether it is the default.
type Choice = (String, String, bool);

#[derive(Default)]
struct Shape {
    before: String,
    select: Option<(String, Vec<Choice>)>,
    after: String,
    arguments: BTreeSet<String>,
}

impl Shape {
    fn push(&mut self, text: &str) {
        if self.select.is_some() {
            self.after.push_str(text);
        } else {
            self.before.push_str(text);
        }
    }
}

fn key_of(variant: &Variant<&str>) -> String {
    match &variant.key {
        VariantKey::Identifier { name } => (*name).to_owned(),
        VariantKey::NumberLiteral { value } => (*value).to_owned(),
    }
}

impl Scope<'_> {
    /// A pattern that may hold no selector: the text of a variant, of a term, of a referenced message.
    fn flat(
        &self,
        pattern: &Pattern<&str>,
        arguments: &mut BTreeSet<String>,
        depth: usize,
    ) -> Result<String, String> {
        let mut shape = Shape::default();
        self.walk(pattern, &mut shape, depth, false)?;
        arguments.append(&mut shape.arguments);
        Ok(shape.before)
    }

    fn walk(
        &self,
        pattern: &Pattern<&str>,
        shape: &mut Shape,
        depth: usize,
        selector_allowed: bool,
    ) -> Result<(), String> {
        for element in &pattern.elements {
            match element {
                PatternElement::TextElement { value } => shape.push(value),
                PatternElement::Placeable {
                    expression: Expression::Inline(inline),
                } => {
                    let text = self.inline(inline, &mut shape.arguments, depth)?;
                    shape.push(&text);
                }
                PatternElement::Placeable {
                    expression: Expression::Select { selector, variants },
                } => {
                    if !selector_allowed || shape.select.is_some() {
                        return Err(
                            "more than one selector, or a selector inside another text; \
                                    a message may hold one, at its top"
                                .to_owned(),
                        );
                    }
                    let InlineExpression::VariableReference { id } = selector else {
                        return Err(
                            "the selector must be a variable (`{ $name -> ... }`)".to_owned()
                        );
                    };
                    shape.arguments.insert(id.name.to_owned());
                    let mut chosen = Vec::new();
                    for variant in variants {
                        let text = self.flat(&variant.value, &mut shape.arguments, depth)?;
                        chosen.push((key_of(variant), text, variant.default));
                    }
                    shape.select = Some((id.name.to_owned(), chosen));
                }
            }
        }
        Ok(())
    }

    fn inline(
        &self,
        inline: &InlineExpression<&str>,
        arguments: &mut BTreeSet<String>,
        depth: usize,
    ) -> Result<String, String> {
        if depth > DEPTH_LIMIT {
            return Err("a reference that comes back to itself".to_owned());
        }
        match inline {
            InlineExpression::StringLiteral { value } => {
                Ok(unescape_unicode_to_string(value).into_owned())
            }
            InlineExpression::NumberLiteral { value } => Ok((*value).to_owned()),
            InlineExpression::VariableReference { id } => {
                arguments.insert(id.name.to_owned());
                Ok(format!("{{ ${} }}", id.name))
            }
            InlineExpression::TermReference {
                id,
                attribute: None,
                arguments: None,
            } => match self.terms.get(id.name) {
                Some(term) => self.flat(term, arguments, depth + 1),
                None => Err(format!("unknown term -{}", id.name)),
            },
            InlineExpression::MessageReference {
                id,
                attribute: None,
            } => match self.messages.get(id.name) {
                Some(message) => self.flat(message, arguments, depth + 1),
                None => Err(format!("unknown message {}", id.name)),
            },
            InlineExpression::TermReference { id, .. } => Err(format!(
                "the term -{} is used with an attribute or arguments, which a host cannot show",
                id.name
            )),
            InlineExpression::MessageReference { id, .. } => Err(format!(
                "an attribute of {} is referenced, which a host cannot show",
                id.name
            )),
            InlineExpression::FunctionReference { id, .. } => Err(format!(
                "the function {} needs fluent in the host, which the QML hosts do not have",
                id.name
            )),
            InlineExpression::Placeable { expression } => match &**expression {
                Expression::Inline(inner) => self.inline(inner, arguments, depth),
                Expression::Select { .. } => Err("a selector inside another placeable".to_owned()),
            },
        }
    }

    fn message(&self, pattern: &Pattern<&str>, rules: &str) -> Result<Message, String> {
        let mut shape = Shape::default();
        self.walk(pattern, &mut shape, 0, true)?;
        let Shape {
            before,
            select,
            after,
            arguments,
        } = shape;
        let whole = |text: &str| format!("{before}{text}{after}");
        let text = match select {
            None => Text::Plain(before),
            Some((by, variants)) => {
                let other = variants
                    .iter()
                    .find(|(_, _, default)| *default)
                    .map(|(_, text, _)| whole(text))
                    .ok_or("a selector without a default variant")?;
                let when = variants
                    .iter()
                    .map(|(key, text, _)| (key.clone(), whole(text)))
                    .collect();
                Text::Select {
                    by,
                    rules: rules.to_owned(),
                    when,
                    other,
                }
            }
        };
        Ok(Message { text, arguments })
    }
}

fn line_of(text: &str, offset: usize) -> usize {
    text[..offset.min(text.len())].matches('\n').count() + 1
}

/// Reads one `.ftl` text. `rules` is the language whose plural rules its selectors follow. A broken entry is a
/// problem and the entries around it are still read.
pub fn parse(text: &str, rules: &str) -> Source {
    let mut source = Source::default();
    let resource = match parser::parse(text) {
        Ok(resource) => resource,
        Err((resource, errors)) => {
            for error in errors {
                // The entry the parser gave up on starts where its slice starts; the position alone is where it noticed.
                let start = error
                    .slice
                    .as_ref()
                    .map_or(error.pos.start, |slice| slice.start);
                let line = line_of(text, start);
                source
                    .problems
                    .push((String::new(), format!("line {line}: {error}")));
            }
            resource
        }
    };
    let mut scope = Scope {
        messages: Patterns::new(),
        terms: Patterns::new(),
    };
    let mut declared = Vec::new();
    for entry in &resource.body {
        match entry {
            Entry::Message(message) => {
                let name = message.id.name.to_owned();
                if !message.attributes.is_empty() {
                    source.problems.push((
                        name.clone(),
                        "attributes are not read; give each text an id of its own".to_owned(),
                    ));
                }
                let Some(pattern) = &message.value else {
                    source.problems.push((name, "no text".to_owned()));
                    continue;
                };
                if scope.messages.insert(name.clone(), pattern).is_some() {
                    source.problems.push((name, "declared twice".to_owned()));
                } else {
                    declared.push(name);
                }
            }
            Entry::Term(term) => {
                scope.terms.insert(term.id.name.to_owned(), &term.value);
            }
            _ => {}
        }
    }
    for name in declared {
        match scope.message(scope.messages[&name], rules) {
            Ok(message) => {
                source.messages.insert(name, message);
            }
            Err(reason) => source.problems.push((name, reason)),
        }
    }
    source
}

#[cfg(test)]
mod tests {
    use super::{Text, parse};

    fn plain(text: &str) -> Text {
        Text::Plain(text.to_owned())
    }

    #[test]
    fn a_variable_stays_a_placeholder_and_is_an_argument() {
        let source = parse("greeting = Hello, { $name }!\n", "en");
        assert!(source.problems.is_empty(), "{:?}", source.problems);
        let message = &source.messages["greeting"];
        assert_eq!(message.text, plain("Hello, { $name }!"));
        assert_eq!(message.arguments.iter().collect::<Vec<_>>(), ["name"]);
    }

    #[test]
    fn terms_and_message_references_are_resolved() {
        let source = parse(
            "-brand = RachiOS\nabout = About { -brand }\nmore = { about }: { $detail }\n",
            "en",
        );
        assert!(source.problems.is_empty(), "{:?}", source.problems);
        assert_eq!(source.messages["about"].text, plain("About RachiOS"));
        assert_eq!(
            source.messages["more"].text,
            plain("About RachiOS: { $detail }")
        );
        assert!(!source.messages.contains_key("brand"));
    }

    #[test]
    fn a_selector_is_lifted_so_each_variant_is_a_whole_sentence() {
        let source = parse(
            "pages = Shown: { $count ->\n    [0] nothing\n    [one] { $count } page\n   *[other] { $count } pages\n} of { $total }\n",
            "en",
        );
        assert!(source.problems.is_empty(), "{:?}", source.problems);
        let Text::Select {
            by,
            rules,
            when,
            other,
        } = &source.messages["pages"].text
        else {
            panic!("not a selector");
        };
        assert_eq!((by.as_str(), rules.as_str()), ("count", "en"));
        assert_eq!(when["0"], "Shown: nothing of { $total }");
        assert_eq!(when["one"], "Shown: { $count } page of { $total }");
        assert_eq!(other, "Shown: { $count } pages of { $total }");
        let arguments: Vec<_> = source.messages["pages"].arguments.iter().collect();
        assert_eq!(arguments, ["count", "total"]);
    }

    #[test]
    fn a_broken_entry_is_a_problem_and_the_rest_is_read() {
        let source = parse("good = Fine\nbad = { $name\nalso-good = Still fine\n", "en");
        assert_eq!(source.messages["good"].text, plain("Fine"));
        assert_eq!(source.messages["also-good"].text, plain("Still fine"));
        assert!(!source.messages.contains_key("bad"));
        assert_eq!(source.problems.len(), 1, "{:?}", source.problems);
        assert!(
            source.problems[0].1.starts_with("line 2: "),
            "{:?}",
            source.problems
        );
    }

    #[test]
    fn what_a_host_cannot_show_is_refused_with_the_id() {
        let cases = [
            ("when = { DATETIME($date) }\n", "when", "function DATETIME"),
            (
                "two = { $a ->\n   *[x] a\n} { $b ->\n   *[y] b\n}\n",
                "two",
                "more than one selector",
            ),
            (
                "by = { NUMBER($count) ->\n *[other] many\n}\n",
                "by",
                "must be a variable",
            ),
            ("lost = { -nobody }\n", "lost", "unknown term -nobody"),
            ("loop = { loop }\n", "loop", "comes back to itself"),
            (
                "button = Save\n    .tooltip = Saves\n",
                "button",
                "attributes are not read",
            ),
            ("twice = One\ntwice = Two\n", "twice", "declared twice"),
        ];
        for (text, id, reason) in cases {
            let source = parse(text, "en");
            assert!(
                source
                    .problems
                    .iter()
                    .any(|(name, problem)| name == id && problem.contains(reason)),
                "{text}: {:?}",
                source.problems
            );
        }
    }
}
