//! W3C Design Tokens as `design/tokens` holds them: nested groups, a leaf is `{"$value": .., "$type": ..}`,
//! `$type` is inherited from the nearest group, `{a.b}` refers to another token. A flat map is refused.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::error::ThemeError;

/// One token before its references are followed.
#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: Option<String>,
    pub value: Value,
}

/// The tokens of the files added, by dotted path.
#[derive(Debug, Default)]
pub struct TokenSet {
    tokens: BTreeMap<String, Token>,
}

fn reference_of(text: &str) -> Option<&str> {
    let inner = text.strip_prefix('{')?.strip_suffix('}')?;
    (!inner.is_empty() && !inner.contains(['{', '}'])).then_some(inner)
}

impl TokenSet {
    /// Adds the tokens of one file; `file` is only for messages.
    pub fn add_file(&mut self, file: &str, text: &str) -> Result<(), ThemeError> {
        let not_json = |reason: String| ThemeError::NotJson {
            file: file.to_owned(),
            reason,
        };
        let parsed: Value =
            serde_json::from_str(text).map_err(|failure| not_json(failure.to_string()))?;
        let Value::Object(root) = parsed else {
            return Err(not_json("the root is not an object".to_owned()));
        };
        self.add_group(file, "", &root, None)
    }

    fn add_group(
        &mut self,
        file: &str,
        prefix: &str,
        group: &serde_json::Map<String, Value>,
        inherited: Option<&str>,
    ) -> Result<(), ThemeError> {
        let own_kind = group.get("$type").and_then(Value::as_str).or(inherited);
        for (name, child) in group.iter().filter(|(name, _)| !name.starts_with('$')) {
            let path = if prefix.is_empty() {
                name.clone()
            } else {
                format!("{prefix}.{name}")
            };
            let flat = || ThemeError::FlatMap {
                file: file.to_owned(),
                key: path.clone(),
            };
            let Value::Object(members) = child else {
                return Err(flat());
            };
            if name.contains('.') {
                return Err(flat());
            }
            match members.get("$value") {
                Some(value) => {
                    let kind = members.get("$type").and_then(Value::as_str).or(own_kind);
                    let token = Token {
                        kind: kind.map(str::to_owned),
                        value: value.clone(),
                    };
                    if self.tokens.insert(path.clone(), token).is_some() {
                        return Err(ThemeError::Duplicate { key: path });
                    }
                }
                None => self.add_group(file, &path, members, own_kind)?,
            }
        }
        Ok(())
    }

    pub fn contains(&self, path: &str) -> bool {
        self.tokens.contains_key(path)
    }

    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.tokens.keys().map(String::as_str)
    }

    /// The token with every reference followed: its type (its own, or the one of the token it refers to)
    /// and its value. `None` when there is no such token.
    pub fn resolve(&self, path: &str) -> Result<Option<Token>, ThemeError> {
        if !self.contains(path) {
            return Ok(None);
        }
        self.follow(path, &mut Vec::new()).map(Some)
    }

    fn follow(&self, path: &str, trail: &mut Vec<String>) -> Result<Token, ThemeError> {
        if trail.iter().any(|seen| seen == path) {
            return Err(ThemeError::ReferenceCycle {
                key: trail[0].clone(),
            });
        }
        trail.push(path.to_owned());
        let token = &self.tokens[path];
        let mut kind = token.kind.clone();
        let value = self.follow_value(path, &token.value, &mut kind, trail)?;
        trail.pop();
        Ok(Token { kind, value })
    }

    fn follow_value(
        &self,
        path: &str,
        value: &Value,
        kind: &mut Option<String>,
        trail: &mut Vec<String>,
    ) -> Result<Value, ThemeError> {
        match value {
            Value::String(text) => match reference_of(text) {
                Some(reference) if self.contains(reference) => {
                    let target = self.follow(reference, trail)?;
                    if kind.is_none() {
                        kind.clone_from(&target.kind);
                    }
                    Ok(target.value)
                }
                Some(reference) => Err(ThemeError::UnknownReference {
                    key: path.to_owned(),
                    reference: reference.to_owned(),
                }),
                None => Ok(value.clone()),
            },
            Value::Array(items) => items
                .iter()
                .map(|item| self.follow_value(path, item, &mut None, trail))
                .collect::<Result<Vec<_>, _>>()
                .map(Value::Array),
            Value::Object(members) => members
                .iter()
                .map(|(name, member)| {
                    Ok((
                        name.clone(),
                        self.follow_value(path, member, &mut None, trail)?,
                    ))
                })
                .collect::<Result<serde_json::Map<_, _>, _>>()
                .map(Value::Object),
            _ => Ok(value.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::TokenSet;
    use crate::error::ThemeError;

    fn set(text: &str) -> Result<TokenSet, ThemeError> {
        let mut tokens = TokenSet::default();
        tokens.add_file("tokens.json", text).map(|()| tokens)
    }

    #[test]
    fn nested_map_gives_dotted_paths_with_inherited_type() {
        let tokens = set(r##"{"space": {"$type": "dimension", "m": {"$value": "8px"}, "deep": {"x": {"$value": "1px", "$type": "other"}}}}"##).unwrap();
        let token = tokens.resolve("space.m").unwrap().unwrap();
        assert_eq!(token.kind.as_deref(), Some("dimension"));
        assert_eq!(token.value, json!("8px"));
        assert_eq!(
            tokens
                .resolve("space.deep.x")
                .unwrap()
                .unwrap()
                .kind
                .as_deref(),
            Some("other")
        );
        assert_eq!(tokens.resolve("space.none").unwrap(), None);
    }

    #[test]
    fn flat_map_is_refused_with_the_key() {
        let dotted = set(r##"{"color.bg.base": {"$value": "#000000"}}"##).unwrap_err();
        assert_eq!(
            dotted,
            ThemeError::FlatMap {
                file: "tokens.json".into(),
                key: "color.bg.base".into()
            }
        );
        let bare = set(r##"{"color": {"base": "#000000"}}"##).unwrap_err();
        assert_eq!(
            bare,
            ThemeError::FlatMap {
                file: "tokens.json".into(),
                key: "color.base".into()
            }
        );
    }

    #[test]
    fn reference_takes_value_and_type_of_its_target() {
        let tokens = set(r##"{"color": {"$type": "color", "ink": {"$value": "#101317"}}, "role": {"fg": {"$value": "{color.ink}"}, "again": {"$value": "{role.fg}"}}}"##).unwrap();
        let token = tokens.resolve("role.again").unwrap().unwrap();
        assert_eq!(token.value, json!("#101317"));
        assert_eq!(token.kind.as_deref(), Some("color"));
    }

    #[test]
    fn unknown_reference_names_the_key_and_the_target() {
        let tokens = set(r#"{"role": {"fg": {"$value": "{color.none}"}}}"#).unwrap();
        assert_eq!(
            tokens.resolve("role.fg").unwrap_err(),
            ThemeError::UnknownReference {
                key: "role.fg".into(),
                reference: "color.none".into()
            }
        );
    }

    #[test]
    fn reference_cycle_names_the_key() {
        let tokens = set(r#"{"one": {"$value": "{two}"}, "two": {"$value": "{three}"}, "three": {"$value": "{one}"}}"#).unwrap();
        assert_eq!(
            tokens.resolve("two").unwrap_err(),
            ThemeError::ReferenceCycle { key: "two".into() }
        );
    }

    #[test]
    fn token_defined_in_two_files_is_refused() {
        let mut tokens = set(r#"{"one": {"$value": 1}}"#).unwrap();
        assert_eq!(
            tokens
                .add_file("more.json", r#"{"one": {"$value": 2}}"#)
                .unwrap_err(),
            ThemeError::Duplicate { key: "one".into() }
        );
    }
}
