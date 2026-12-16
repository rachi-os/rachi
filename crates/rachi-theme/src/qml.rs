//! The QML the schema generates: the `Theme` interface of `Rachi.Ui` (typed groups, no defaults) and the
//! function a host fills it with (one assignment per property, 05.2). Both are files of the repository; the
//! tests of this crate keep them equal to what is rendered here.

use std::fmt::Write as _;

use crate::check::leaf_of;
use crate::schema::{Key, Kind, keys};

struct Node {
    name: String,
    path: Vec<String>,
    kind: Option<&'static str>,
    children: Vec<Node>,
}

fn property_type(kind: Kind) -> &'static str {
    match kind {
        Kind::Color => "color",
        Kind::Length | Kind::Multiplier | Kind::Fraction => "real",
        Kind::FontWeight | Kind::Duration => "int",
        Kind::FontFamily | Kind::Word(_) => "string",
        Kind::Easing | Kind::Spring | Kind::Shadow => "var",
    }
}

/// The properties of the interface, in schema order: path and QML type.
pub fn properties() -> Vec<(String, &'static str)> {
    let mut found: Vec<(String, &'static str)> = Vec::new();
    for key in keys() {
        let leaf = leaf_of(&key.key);
        if found.iter().any(|(path, _)| path == leaf) {
            continue;
        }
        let kind = if leaf == key.key {
            property_type(key.kind)
        } else {
            "var"
        };
        found.push((leaf.to_owned(), kind));
    }
    found
}

fn tree() -> Node {
    let mut root = Node {
        name: String::new(),
        path: Vec::new(),
        kind: None,
        children: Vec::new(),
    };
    for (path, kind) in properties() {
        let mut node = &mut root;
        let parts: Vec<&str> = path.split('.').collect();
        for (depth, part) in parts.iter().enumerate() {
            let position = match node.children.iter().position(|child| child.name == *part) {
                Some(position) => position,
                None => {
                    node.children.push(Node {
                        name: (*part).to_owned(),
                        path: parts[..=depth]
                            .iter()
                            .map(|name| (*name).to_owned())
                            .collect(),
                        kind: None,
                        children: Vec::new(),
                    });
                    node.children.len() - 1
                }
            };
            node = &mut node.children[position];
        }
        node.kind = Some(kind);
    }
    root
}

fn component_name(path: &[String]) -> String {
    let mut name = String::new();
    for part in path {
        let mut letters = part.chars();
        if let Some(first) = letters.next() {
            name.extend(first.to_uppercase());
            name.push_str(letters.as_str());
        }
    }
    name.push_str("Tokens");
    name
}

fn declaration(child: &Node) -> String {
    match child.kind {
        Some(kind) => format!("property {kind} {}", child.name),
        None => {
            let component = component_name(&child.path);
            format!("property {component} {}: {component} {{}}", child.name)
        }
    }
}

fn components(node: &Node, text: &mut String) {
    for child in node.children.iter().filter(|child| child.kind.is_none()) {
        components(child, text);
        let _ = writeln!(
            text,
            "    component {}: QtObject {{",
            component_name(&child.path)
        );
        for member in &child.children {
            let _ = writeln!(text, "        {}", declaration(member));
        }
        text.push_str("    }\n");
    }
}

const GENERATED: &str =
    "// Generated from the schema of crates/rachi-theme (see its README); do not edit by hand.\n";

/// The text of `qml/Rachi/Ui/Theme.qml`.
pub fn interface() -> String {
    let root = tree();
    let mut text = String::from("pragma Singleton\nimport QtQuick\n\n");
    text.push_str("// Interface only: the host fills it from Theme.json (05.6). No default values on purpose.\n");
    text.push_str("// Groups are inline components so that qmllint sees every key (`Theme.color.bg.base` is typed).\n");
    text.push_str(GENERATED);
    text.push_str("QtObject {\n");
    components(&root, &mut text);
    text.push('\n');
    for child in &root.children {
        let _ = writeln!(text, "    {}", declaration(child));
    }
    text.push_str("}\n");
    text
}

/// The value a property is filled with. Theme.json and `rachi theme show` write a colour with alpha as
/// `#RRGGBBAA`; QML reads eight digits as `#AARRGGBB`. The fill is the one step every QML host passes
/// through, so the notation is turned here and nowhere else: a colour property, and the colour of every
/// shadow of a group that is filled as one object.
fn filled(path: &str) -> String {
    let members: Vec<Key> = keys()
        .into_iter()
        .filter(|key| leaf_of(&key.key) == path)
        .collect();
    let value = format!("flat[\"{path}\"]");
    match members.as_slice() {
        [only] if only.key == path && only.kind == Kind::Color => format!("color({value})"),
        [first, ..] if first.key != path && first.kind == Kind::Shadow => {
            let shadows: Vec<String> = members
                .iter()
                .map(|key| {
                    let name = &key.key[path.len() + 1..];
                    format!("\"{name}\": shadow({value}[\"{name}\"])")
                })
                .collect();
            format!("({{ {} }})", shadows.join(", "))
        }
        _ => value,
    }
}

/// The text of the host's fill component: `fill(flat)` writes every property from the flat checked theme.
pub fn fill() -> String {
    let mut text = String::from(GENERATED);
    text.push_str("import QtQml\nimport Rachi.Ui\n\n");
    text.push_str("// One assignment per property of the Theme interface; `flat` is the checked theme by property path.\n");
    text.push_str("QtObject {\n");
    text.push_str("    // The theme writes a colour with alpha as #RRGGBBAA, QML reads eight digits as #AARRGGBB.\n");
    text.push_str("    function color(text) {\n        return text.length === 9 ? \"#\" + text.slice(7) + text.slice(1, 7) : text\n    }\n\n");
    text.push_str("    function shadow(value) {\n        return Object.assign({}, value, { color: color(value.color) })\n    }\n\n");
    text.push_str("    function fill(flat) {\n");
    for (path, _) in properties() {
        let _ = writeln!(text, "        Theme.{path} = {}", filled(&path));
    }
    text.push_str("    }\n}\n");
    text
}

#[cfg(test)]
mod tests {
    use super::{fill, interface, properties};

    #[test]
    fn numbered_keys_are_one_var_property() {
        let found = properties();
        assert!(found.contains(&("effects.elevation".to_owned(), "var")));
        assert!(
            !found
                .iter()
                .any(|(path, _)| path.starts_with("effects.elevation."))
        );
        assert!(found.contains(&("color.bg.base".to_owned(), "color")));
    }

    #[test]
    fn interface_declares_groups_before_the_root_properties() {
        let text = interface();
        assert!(
            text.contains("    component ColorBgTokens: QtObject {\n        property color base\n")
        );
        assert!(text.contains("        property ColorBgTokens bg: ColorBgTokens {}\n"));
        assert!(text.contains("\n    property ColorTokens color: ColorTokens {}\n"));
        assert!(text.contains("        property var elevation\n"));
    }

    #[test]
    fn fill_assigns_every_property_once() {
        let text = fill();
        for (path, _) in properties() {
            assert_eq!(
                text.matches(&format!("        Theme.{path} = ")).count(),
                1,
                "{path}"
            );
        }
    }

    #[test]
    fn fill_turns_the_alpha_notation_for_colours_and_shadows_only() {
        let text = fill();
        assert!(
            text.contains("Theme.color.state.selected = color(flat[\"color.state.selected\"])\n")
        );
        assert!(text.contains("Theme.space.m = flat[\"space.m\"]\n"));
        assert!(text.contains("Theme.motion.spring.snappy = flat[\"motion.spring.snappy\"]\n"));
        assert!(text.contains(
            "Theme.effects.elevation = ({ \"0\": shadow(flat[\"effects.elevation\"][\"0\"]), "
        ));
        assert!(text.contains("\"4\": shadow(flat[\"effects.elevation\"][\"4\"]) })\n"));
    }
}
