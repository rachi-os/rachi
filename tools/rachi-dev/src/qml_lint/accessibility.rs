//! Accessibility rules of `Rachi.Ui` (components README, rule 5 and API convention 2; 17.2): an interactive
//! component sets `Accessible.role` and `Accessible.name`, and the name comes from the one property
//! `accessibleName`.

use super::rules::is_ui_file;
use super::tokens::{Kind, Token, tokenize};
use super::{Finding, QmlLintRule};

/// Interactive when written without a prefix: the Qt Quick input items.
const QUICK_INTERACTIVE: &[&str] = &["MouseArea", "TapHandler", "TextInput", "TextEdit"];

/// Interactive when written with a module prefix (`Basic.Button`): `Rachi.Ui` imports `QtQuick.Controls.Basic`
/// only with a prefix (API convention 3), and a bare `Button` is a `Rachi.Ui` component with its own checks.
const CONTROLS_INTERACTIVE: &[&str] = &[
    "Control",
    "AbstractButton",
    "Button",
    "ToolButton",
    "TabButton",
    "CheckBox",
    "RadioButton",
    "Switch",
    "Slider",
    "RangeSlider",
    "Dial",
    "SpinBox",
    "ComboBox",
    "TextField",
    "TextArea",
    "ItemDelegate",
    "SwipeDelegate",
    "MenuItem",
];

/// The single property that carries the accessible name (API convention 2).
const NAME_PROPERTY: &str = "accessibleName";

pub fn check_accessibility(relative_file: &str, source: &str) -> Vec<Finding> {
    if !is_ui_file(relative_file) {
        return Vec::new();
    }
    let tokens = tokenize(source);
    let Some((line, what)) = first_interactive(&tokens) else {
        return Vec::new();
    };
    let missing = QmlLintRule::InteractiveWithoutAccessible;
    let mut hits: Vec<(usize, QmlLintRule, String)> = Vec::new();
    if !sets_accessible(&tokens, "role") {
        hits.push((
            line,
            missing,
            format!("{what} is interactive but the file never sets Accessible.role"),
        ));
    }
    match accessible_name_binding(&tokens) {
        None => hits.push((line, missing, format!("{what} is interactive but the file never sets Accessible.name"))),
        Some(at) if !binds_name_property(&tokens, at) => hits.push((
            tokens[at].line,
            QmlLintRule::AccessibleNameSource,
            format!("Accessible.name must be bound to `{NAME_PROPERTY}` alone: it is the one property for the accessible name"),
        )),
        Some(at) if !declares_name_property(&tokens) => hits.push((
            tokens[at].line,
            QmlLintRule::AccessibleNameSource,
            format!("Accessible.name reads `{NAME_PROPERTY}` but the file declares no `property <type> {NAME_PROPERTY}`"),
        )),
        Some(_) => {}
    }
    hits.into_iter()
        .map(|(line, rule, message)| Finding {
            file: relative_file.to_owned(),
            line,
            rule,
            message,
        })
        .collect()
}

/// The first interactive element of the file: its line and a description.
fn first_interactive(tokens: &[Token]) -> Option<(usize, String)> {
    (0..tokens.len()).find_map(|index| interactive_at(tokens, index))
}

fn interactive_at(tokens: &[Token], index: usize) -> Option<(usize, String)> {
    let token = &tokens[index];
    if token.kind != Kind::Ident {
        return None;
    }
    let opens_block = tokens.get(index + 1).is_some_and(|next| next.is("{"));
    let prefixed = index >= 2 && tokens[index - 1].is(".") && tokens[index - 2].kind == Kind::Ident;
    let name = token.text.as_str();
    let by_type = opens_block
        && if prefixed {
            CONTROLS_INTERACTIVE.contains(&name)
        } else {
            QUICK_INTERACTIVE.contains(&name)
        };
    if by_type {
        return Some((token.line, format!("`{name}`")));
    }
    let focus_on_tab = name == "activeFocusOnTab"
        && tokens.get(index + 1).is_some_and(|next| next.is(":"))
        && tokens.get(index + 2).is_some_and(|value| value.is("true"));
    focus_on_tab.then(|| (token.line, "`activeFocusOnTab: true`".to_owned()))
}

/// The index of the property name in `Accessible.<property>:`.
fn accessible_binding(tokens: &[Token], property: &str) -> Option<usize> {
    (0..tokens.len().saturating_sub(3)).find_map(|index| {
        let matches = tokens[index].is("Accessible")
            && tokens[index + 1].is(".")
            && tokens[index + 2].is(property)
            && tokens[index + 3].is(":");
        matches.then_some(index + 2)
    })
}

fn sets_accessible(tokens: &[Token], property: &str) -> bool {
    accessible_binding(tokens, property).is_some()
}

fn accessible_name_binding(tokens: &[Token]) -> Option<usize> {
    accessible_binding(tokens, "name")
}

/// `Accessible.name: accessibleName` and nothing after the identifier on the value.
fn binds_name_property(tokens: &[Token], name_index: usize) -> bool {
    let value = tokens.get(name_index + 2);
    let after = tokens.get(name_index + 3);
    value.is_some_and(|token| token.is(NAME_PROPERTY))
        && after.is_none_or(|token| token.starts_line || token.is(";") || token.is("}"))
}

/// `property string accessibleName`, with or without `required`, `readonly` or a default.
fn declares_name_property(tokens: &[Token]) -> bool {
    tokens
        .windows(3)
        .any(|window| window[0].is("property") && window[2].is(NAME_PROPERTY))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDGET: &str = "qml/Rachi/Ui/Button.qml";

    fn rules(source: &str) -> Vec<QmlLintRule> {
        check_accessibility(WIDGET, source)
            .into_iter()
            .map(|finding| finding.rule)
            .collect()
    }

    const ACCESSIBLE: &str = "Item {\n    required property string accessibleName\n    Accessible.role: Accessible.Button\n    Accessible.name: accessibleName\n";

    #[test]
    fn interactive_without_accessible_is_a_finding() {
        assert_eq!(
            rules("Item { MouseArea { anchors.fill: parent } }"),
            [QmlLintRule::InteractiveWithoutAccessible; 2]
        );
        assert_eq!(
            rules(
                "Item { Accessible.name: accessibleName; property string accessibleName; TapHandler {} }"
            ),
            [QmlLintRule::InteractiveWithoutAccessible]
        );
        assert!(
            rules("Basic.Button { Accessible.role: Accessible.Button; property string accessibleName; Accessible.name: accessibleName }")
                .is_empty()
        );
    }

    #[test]
    fn every_interactive_form_is_recognised() {
        for source in [
            "Item { TextInput {} }",
            "Item { TextEdit {} }",
            "Item { TapHandler {} }",
            "Basic.Button {}",
            "Basic.TextField {}",
            "Basic.Control {}",
            "Item { activeFocusOnTab: true }",
        ] {
            assert_eq!(
                rules(source),
                [QmlLintRule::InteractiveWithoutAccessible; 2],
                "{source}"
            );
        }
    }

    #[test]
    fn display_items_and_own_components_are_not_interactive() {
        for source in [
            "Item { Text {} Rectangle {} Image {} }",
            "Item { Button {} TextField {} }",
            "Item { activeFocusOnTab: false }",
            "Item { Accessible.role: Accessible.Button }",
        ] {
            assert!(rules(source).is_empty(), "{source}");
        }
    }

    #[test]
    fn role_and_name_from_accessible_name_pass() {
        let source = format!("{ACCESSIBLE}    MouseArea {{}}\n}}");
        assert!(rules(&source).is_empty());
    }

    #[test]
    fn the_name_comes_from_accessible_name_only() {
        for name in ["label", "text", "I18n.t(\"x\")", "accessibleName + text"] {
            let source = format!(
                "Item {{\n    property string accessibleName\n    Accessible.role: Accessible.Button\n    Accessible.name: {name}\n    MouseArea {{}}\n}}"
            );
            assert_eq!(
                rules(&source),
                [QmlLintRule::AccessibleNameSource],
                "{name}"
            );
        }
        let undeclared = "Item {\n    Accessible.role: Accessible.Button\n    Accessible.name: accessibleName\n    MouseArea {}\n}";
        assert_eq!(rules(undeclared), [QmlLintRule::AccessibleNameSource]);
    }

    #[test]
    fn a_property_named_required_is_not_touched() {
        let source = format!("{ACCESSIBLE}    property int required: 0\n    MouseArea {{}}\n}}");
        assert!(rules(&source).is_empty());
    }

    #[test]
    fn files_outside_the_module_and_the_testing_helpers_are_not_checked() {
        for file in [
            "qml/experiments/Probe.qml",
            "qml/Rachi/Ui/testing/GeometryCase.qml",
        ] {
            assert!(check_accessibility(file, "Item { MouseArea {} }").is_empty());
        }
    }
}
