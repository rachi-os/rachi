//! The schema `Theme` (05.6): every key `Rachi.Ui` reads, its type, and the token it is built from.
//! This list is the contract; `design/tokens` must supply each key and a theme must hold each one.

use serde_json::{Map, Value, json};

use crate::error::ThemeError;

/// The levels `ui.effects` and `ui.motion` take, and the schemes.
pub const SCHEMES: [&str; 2] = ["dark", "light"];
pub const EFFECT_LEVELS: [&str; 3] = ["full", "reduced", "none"];
pub const MOTION_LEVELS: [&str; 3] = ["normal", "reduced", "none"];

/// The type of a value in `Theme.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// `#RRGGBB` or `#RRGGBBAA`.
    Color,
    /// Logical pixels, not negative.
    Length,
    /// The first family of the token's list.
    FontFamily,
    /// An integer from 100 to 900.
    FontWeight,
    /// A multiplier above zero.
    Multiplier,
    /// A share from 0 to 1.
    Fraction,
    /// Whole milliseconds, not negative.
    Duration,
    /// Four numbers of a cubic bezier; the first and the third from 0 to 1.
    Easing,
    /// `{stiffness, damping}`, both above zero.
    Spring,
    /// `{offsetX, offsetY, blur, spread, color}`.
    Shadow,
    /// One of the listed words.
    Word(&'static [&'static str]),
}

/// Where the value of a key comes from when the base is built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// One token of `design/tokens`.
    Token(String),
    /// The scheme being built.
    Scheme,
    /// State the host overwrites when it loads the theme; the base holds this word.
    State(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    pub key: String,
    pub kind: Kind,
    pub source: Source,
}

fn group(keys: &mut Vec<Key>, theme: &str, tokens: &str, kind: Kind, names: &[&str]) {
    for name in names {
        keys.push(Key {
            key: format!("{theme}.{name}"),
            kind,
            source: Source::Token(format!("{tokens}.{name}")),
        });
    }
}

/// Every key of the schema, in the order the interface declares them.
pub fn keys() -> Vec<Key> {
    let mut keys = Vec::new();
    group(
        &mut keys,
        "color.bg",
        "role.bg",
        Kind::Color,
        &["base", "sunken", "raised", "overlay", "scrim"],
    );
    group(
        &mut keys,
        "color.fg",
        "role.fg",
        Kind::Color,
        &["primary", "secondary", "muted", "onAccent", "disabled"],
    );
    group(
        &mut keys,
        "color.border",
        "role.border",
        Kind::Color,
        &["subtle", "strong", "focus"],
    );
    group(
        &mut keys,
        "color.accent",
        "role.accent",
        Kind::Color,
        &["fg", "bg", "hover", "press"],
    );
    group(
        &mut keys,
        "color.state",
        "role.state",
        Kind::Color,
        &["hover", "press", "selected", "focusRing"],
    );
    group(
        &mut keys,
        "color.island",
        "role.island",
        Kind::Color,
        &[
            "bg",
            "primary",
            "secondary",
            "muted",
            "accent",
            "danger",
            "selected",
            "selectedText",
            "raised",
            "hover",
            "line",
            "lineStrong",
            "focus",
        ],
    );
    for status in ["success", "warning", "danger", "info"] {
        let theme = format!("color.status.{status}");
        let tokens = format!("role.status.{status}");
        group(
            &mut keys,
            &theme,
            &tokens,
            Kind::Color,
            &["fg", "bg", "border"],
        );
    }
    group(
        &mut keys,
        "space",
        "space",
        Kind::Length,
        &["xxs", "xs", "s", "m", "l", "xl"],
    );
    group(
        &mut keys,
        "radius",
        "radius",
        Kind::Length,
        &["xs", "s", "m", "l", "full"],
    );
    group(
        &mut keys,
        "type.family",
        "font.family",
        Kind::FontFamily,
        &["sans", "mono"],
    );
    group(
        &mut keys,
        "type.size",
        "font.size",
        Kind::Length,
        &[
            "caption", "bodyS", "body", "bodyL", "titleS", "title", "display",
        ],
    );
    group(
        &mut keys,
        "type.weight",
        "font.weight",
        Kind::FontWeight,
        &["regular", "medium", "semibold"],
    );
    group(
        &mut keys,
        "type.lineHeight",
        "font.lineHeight",
        Kind::Multiplier,
        &["tight", "normal", "relaxed"],
    );
    group(
        &mut keys,
        "motion.duration",
        "motion.duration",
        Kind::Duration,
        &["instant", "fast", "normal", "slow", "island", "wave"],
    );
    group(
        &mut keys,
        "motion.delay",
        "motion.delay",
        Kind::Duration,
        &["show", "hide", "grace", "hold"],
    );
    group(
        &mut keys,
        "motion.easing",
        "motion.easing",
        Kind::Easing,
        &["standard", "decelerate", "accelerate", "linear", "island"],
    );
    group(
        &mut keys,
        "motion.spring",
        "motion.spring",
        Kind::Spring,
        &["snappy"],
    );
    group(
        &mut keys,
        "effects.elevation",
        "elevation",
        Kind::Shadow,
        &["0", "1", "2", "3", "4"],
    );
    group(
        &mut keys,
        "effects.blur",
        "blur",
        Kind::Length,
        &["panel", "overlay"],
    );
    group(
        &mut keys,
        "effects.opacity",
        "opacity",
        Kind::Fraction,
        &["bar", "island"],
    );
    group(
        &mut keys,
        "component.barPanel.height",
        "component.barPanel.height",
        Kind::Length,
        &["s", "m", "l"],
    );
    group(
        &mut keys,
        "component.barPanel.textSize",
        "component.barPanel.textSize",
        Kind::Length,
        &["s", "m", "l"],
    );
    group(
        &mut keys,
        "component.barPanel",
        "component.barPanel",
        Kind::Length,
        &[
            "padding",
            "paddingTight",
            "gap",
            "islandGap",
            "zoneGap",
            "radius",
            "floatingInset",
        ],
    );
    group(
        &mut keys,
        "component.barPanel.border",
        "component.barPanel.border",
        Kind::Length,
        &["width"],
    );
    group(
        &mut keys,
        "component.island",
        "component.island",
        Kind::Length,
        &[
            "openWidthCenter",
            "openWidthSide",
            "openRadius",
            "buttonSize",
            "buttonGap",
            "buttonPitch",
            "tileHeight",
            "tileGap",
            "tileRadius",
            "padding",
            "paddingEnd",
            "closeSize",
        ],
    );
    group(
        &mut keys,
        "component.island",
        "component.island",
        Kind::Multiplier,
        &["columns"],
    );
    group(
        &mut keys,
        "component.island",
        "component.island",
        Kind::Fraction,
        &["fadeStart"],
    );
    group(
        &mut keys,
        "component.icon.size",
        "component.icon.size",
        Kind::Length,
        &["s", "m", "l"],
    );
    let state = |key: &str, kind: Kind, source: Source| Key {
        key: key.to_owned(),
        kind,
        source,
    };
    keys.push(state("ui.scheme", Kind::Word(&SCHEMES), Source::Scheme));
    keys.push(state(
        "ui.effects",
        Kind::Word(&EFFECT_LEVELS),
        Source::State("full"),
    ));
    keys.push(state(
        "ui.motion",
        Kind::Word(&MOTION_LEVELS),
        Source::State("normal"),
    ));
    keys
}

fn is_color(text: &str) -> bool {
    let Some(digits) = text.strip_prefix('#') else {
        return false;
    };
    matches!(digits.len(), 6 | 8) && digits.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn numbers(value: &Value, names: &[&str]) -> Option<Vec<f64>> {
    names.iter().map(|name| value.get(name)?.as_f64()).collect()
}

impl Kind {
    /// What a value of this kind looks like, for messages and for `rachi schema theme`.
    pub fn expected(self) -> String {
        match self {
            Self::Color => "a colour string #RRGGBB or #RRGGBBAA".to_owned(),
            Self::Length => "a number of logical pixels, 0 or more".to_owned(),
            Self::FontFamily => "a font family name".to_owned(),
            Self::FontWeight => "an integer from 100 to 900".to_owned(),
            Self::Multiplier => "a number above 0".to_owned(),
            Self::Fraction => "a number from 0 to 1".to_owned(),
            Self::Duration => "whole milliseconds, 0 or more".to_owned(),
            Self::Easing => {
                "four numbers of a cubic bezier, the first and the third from 0 to 1".to_owned()
            }
            Self::Spring => "an object {stiffness, damping} with numbers above 0".to_owned(),
            Self::Shadow => {
                "an object {offsetX, offsetY, blur, spread, color}, blur 0 or more".to_owned()
            }
            Self::Word(words) => format!("one of {}", words.join(", ")),
        }
    }

    /// Checks a value of `Theme.json`: first its type, then its range.
    pub fn check(self, key: &str, value: &Value) -> Result<(), ThemeError> {
        let wrong_type = || ThemeError::WrongType {
            key: key.to_owned(),
            expected: self.expected(),
        };
        let in_range = |holds: bool| {
            holds.then_some(()).ok_or_else(|| ThemeError::OutOfRange {
                key: key.to_owned(),
                expected: self.expected(),
            })
        };
        match self {
            Self::Color => in_range(is_color(value.as_str().ok_or_else(wrong_type)?)),
            Self::Length => in_range(value.as_f64().ok_or_else(wrong_type)? >= 0.0),
            Self::FontFamily => in_range(!value.as_str().ok_or_else(wrong_type)?.trim().is_empty()),
            Self::FontWeight => {
                in_range((100..=900).contains(&value.as_i64().ok_or_else(wrong_type)?))
            }
            Self::Multiplier => in_range(value.as_f64().ok_or_else(wrong_type)? > 0.0),
            Self::Fraction => {
                in_range((0.0..=1.0).contains(&value.as_f64().ok_or_else(wrong_type)?))
            }
            Self::Duration => in_range(value.as_i64().ok_or_else(wrong_type)? >= 0),
            Self::Easing => {
                let points: Vec<f64> = value
                    .as_array()
                    .filter(|points| points.len() == 4)
                    .and_then(|points| points.iter().map(Value::as_f64).collect())
                    .ok_or_else(wrong_type)?;
                in_range((0.0..=1.0).contains(&points[0]) && (0.0..=1.0).contains(&points[2]))
            }
            Self::Spring => {
                let parts = numbers(value, &["stiffness", "damping"]).ok_or_else(wrong_type)?;
                in_range(parts.iter().all(|part| *part > 0.0))
            }
            Self::Shadow => {
                let parts = numbers(value, &["offsetX", "offsetY", "blur", "spread"])
                    .ok_or_else(wrong_type)?;
                let color = value
                    .get("color")
                    .and_then(Value::as_str)
                    .ok_or_else(wrong_type)?;
                in_range(parts[2] >= 0.0 && is_color(color))
            }
            Self::Word(words) => in_range(words.contains(&value.as_str().ok_or_else(wrong_type)?)),
        }
    }

    fn json_schema(self) -> Value {
        let described = |mut schema: Value| {
            schema["description"] = json!(self.expected());
            schema
        };
        match self {
            Self::Color => described(
                json!({"type": "string", "pattern": "^#([0-9A-Fa-f]{6}|[0-9A-Fa-f]{8})$"}),
            ),
            Self::Length => described(json!({"type": "number", "minimum": 0})),
            Self::FontFamily => described(json!({"type": "string", "minLength": 1})),
            Self::FontWeight => {
                described(json!({"type": "integer", "minimum": 100, "maximum": 900}))
            }
            Self::Multiplier => described(json!({"type": "number", "exclusiveMinimum": 0})),
            Self::Fraction => described(json!({"type": "number", "minimum": 0, "maximum": 1})),
            Self::Duration => described(json!({"type": "integer", "minimum": 0})),
            Self::Easing => described(
                json!({"type": "array", "items": {"type": "number"}, "minItems": 4, "maxItems": 4}),
            ),
            Self::Spring => described(json!({
                "type": "object",
                "required": ["stiffness", "damping"],
                "properties": {"stiffness": {"type": "number", "exclusiveMinimum": 0}, "damping": {"type": "number", "exclusiveMinimum": 0}},
            })),
            Self::Shadow => described(json!({
                "type": "object",
                "required": ["offsetX", "offsetY", "blur", "spread", "color"],
                "properties": {
                    "offsetX": {"type": "number"}, "offsetY": {"type": "number"},
                    "blur": {"type": "number", "minimum": 0}, "spread": {"type": "number"},
                    "color": {"type": "string", "pattern": "^#([0-9A-Fa-f]{6}|[0-9A-Fa-f]{8})$"},
                },
            })),
            Self::Word(words) => json!({"type": "string", "enum": words}),
        }
    }
}

fn insert_schema(node: &mut Map<String, Value>, parts: &[&str], leaf: Value) {
    let properties = node
        .entry("properties")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .expect("properties is an object");
    if let [name] = parts {
        properties.insert((*name).to_owned(), leaf);
    } else {
        let child = properties
            .entry(parts[0])
            .or_insert_with(|| json!({"type": "object"}))
            .as_object_mut()
            .expect("a group is an object");
        insert_schema(child, &parts[1..], leaf);
    }
    let required = node
        .entry("required")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .expect("required is a list");
    if !required.iter().any(|name| name == parts[0]) {
        required.push(json!(parts[0]));
    }
}

/// The JSON Schema of `Theme.json`: what `rachi schema theme` prints.
pub fn json_schema() -> Value {
    let mut root = Map::new();
    root.insert(
        "$schema".to_owned(),
        json!("https://json-schema.org/draft/2020-12/schema"),
    );
    root.insert("title".to_owned(), json!("Theme"));
    root.insert("type".to_owned(), json!("object"));
    for key in keys() {
        let parts: Vec<&str> = key.key.split('.').collect();
        insert_schema(&mut root, &parts, key.kind.json_schema());
    }
    insert_schema(
        &mut root,
        &["contract"],
        json!({"type": "integer", "minimum": 1}),
    );
    Value::Object(root)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Kind, json_schema, keys};
    use crate::error::ThemeError;

    #[test]
    fn keys_are_unique() {
        let mut names: Vec<String> = keys().into_iter().map(|key| key.key).collect();
        let count = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), count);
    }

    #[test]
    fn check_tells_wrong_type_from_out_of_range() {
        let wrong = Kind::Color.check("color.bg.base", &json!(12)).unwrap_err();
        assert!(matches!(wrong, ThemeError::WrongType { ref key, .. } if key == "color.bg.base"));
        let range = Kind::Color
            .check("color.bg.base", &json!("#12345"))
            .unwrap_err();
        assert!(matches!(range, ThemeError::OutOfRange { ref key, .. } if key == "color.bg.base"));
        assert!(matches!(
            Kind::Length.check("space.m", &json!(-1)),
            Err(ThemeError::OutOfRange { .. })
        ));
        assert!(matches!(
            Kind::FontWeight.check("type.weight.medium", &json!(950)),
            Err(ThemeError::OutOfRange { .. })
        ));
        assert!(matches!(
            Kind::FontWeight.check("type.weight.medium", &json!(450.5)),
            Err(ThemeError::WrongType { .. })
        ));
        assert!(matches!(
            Kind::Fraction.check("effects.opacity.bar", &json!(1.2)),
            Err(ThemeError::OutOfRange { .. })
        ));
        assert!(matches!(
            Kind::Duration.check("motion.duration.fast", &json!("120ms")),
            Err(ThemeError::WrongType { .. })
        ));
        assert!(matches!(
            Kind::Easing.check("motion.easing.standard", &json!([0, 0, 1])),
            Err(ThemeError::WrongType { .. })
        ));
        assert!(matches!(
            Kind::Easing.check("motion.easing.standard", &json!([2, 0, 1, 1])),
            Err(ThemeError::OutOfRange { .. })
        ));
        assert!(matches!(
            Kind::Spring.check(
                "motion.spring.snappy",
                &json!({"stiffness": 300, "damping": 0})
            ),
            Err(ThemeError::OutOfRange { .. })
        ));
        assert!(
            Kind::Word(&["dark", "light"])
                .check("ui.scheme", &json!("dark"))
                .is_ok()
        );
        assert!(matches!(
            Kind::Word(&["dark", "light"]).check("ui.scheme", &json!("sepia")),
            Err(ThemeError::OutOfRange { .. })
        ));
    }

    #[test]
    fn json_schema_requires_every_group_and_key() {
        let schema = json_schema();
        assert_eq!(
            schema["properties"]["color"]["properties"]["bg"]["properties"]["base"]["type"],
            "string"
        );
        let required: Vec<&str> = schema["required"]
            .as_array()
            .unwrap()
            .iter()
            .map(|name| name.as_str().unwrap())
            .collect();
        assert_eq!(
            required,
            [
                "color",
                "space",
                "radius",
                "type",
                "motion",
                "effects",
                "component",
                "ui",
                "contract"
            ]
        );
        assert!(schema["properties"]["component"]["properties"]["barPanel"]["properties"]["height"]["required"]
            .as_array()
            .unwrap()
            .contains(&json!("m")));
    }
}
