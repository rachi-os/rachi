//! Literal rules of `Rachi.Ui` (17.2, 23.2): values come from tokens, text from `I18n.t`, direction from
//! the root through `LayoutMirroring`.

use crate::imports::parse_header;
use crate::rules::is_ui_file;
use crate::tokens::{Kind, Token, tokenize};
use crate::{Finding, QmlLintRule};

/// Allowed everywhere: 0 and 1 (indexes, flags, opacity 0 and 1, scale 1). Any other number is a finding,
/// except the accessibility minima below.
const ALWAYS_ALLOWED: &[f64] = &[0.0, 1.0];

/// The accessibility minima (17.2): a hit target of 24 or 44.
const MINIMA: &[f64] = &[24.0, 44.0];

/// The only bindings where a minimum may be written as a bare number.
const MINIMUM_PROPERTIES: &[&str] = &[
    "width",
    "height",
    "implicitWidth",
    "implicitHeight",
    "minimumWidth",
    "minimumHeight",
];

/// The properties of `Rachi.Ui` that hold text for the user (23.2, from the component specs 24.NN),
/// and the same for the attached `Accessible` and `ToolTip` (`Accessible.name`, `ToolTip.text`).
const USER_PROPERTIES: &[&str] = &[
    "text",
    "title",
    "subtitle",
    "label",
    "description",
    "placeholder",
    "placeholderText",
    "helperText",
    "errorText",
    "hint",
    "body",
    "detail",
    "value",
    "valueText",
    "actionText",
    "stateText",
    "noneLabel",
    "badge",
    "disabledReason",
    "accessibleName",
];
const ATTACHED_USER_PROPERTIES: &[(&str, &str)] = &[
    ("Accessible", "name"),
    ("Accessible", "description"),
    ("ToolTip", "text"),
];

const QT_TRANSLATION: &[&str] = &[
    "qsTr",
    "qsTrId",
    "qsTranslate",
    "QT_TR_NOOP",
    "QT_TRID_NOOP",
];
const COMPARISONS: &[&str] = &["==", "===", "!=", "!=="];
const CONTINUATIONS: &[&str] = &[
    "+", "-", "*", "/", "?", ":", "&&", "||", "??", ",", "=", ".",
];

pub fn check_literals(relative_file: &str, source: &str) -> Vec<Finding> {
    if !is_ui_file(relative_file) {
        return Vec::new();
    }
    let import_lines: Vec<usize> = parse_header(source)
        .imports
        .iter()
        .map(|import| import.line)
        .collect();
    let tokens: Vec<Token> = tokenize(source)
        .into_iter()
        .filter(|token| !import_lines.contains(&token.line))
        .collect();
    let mut findings = Vec::new();
    for index in 0..tokens.len() {
        let found = number(&tokens, index)
            .or_else(|| horizontal_x(&tokens, index))
            .or_else(|| direction(&tokens, index))
            .or_else(|| translation(&tokens, index))
            .or_else(|| user_text(&tokens, index));
        if let Some((line, rule, message)) = found {
            findings.push(Finding {
                file: relative_file.to_owned(),
                line,
                rule,
                message,
            });
        }
    }
    findings
}

type Hit = (usize, QmlLintRule, String);

fn number(tokens: &[Token], index: usize) -> Option<Hit> {
    let token = &tokens[index];
    if token.kind != Kind::Number || ALWAYS_ALLOWED.contains(&token.value) {
        return None;
    }
    if MINIMA.contains(&token.value) && is_minimum_binding(tokens, index) {
        return None;
    }
    Some((
        token.line,
        QmlLintRule::NumericLiteral,
        format!(
            "number {}: values come from Theme tokens; only 0, 1 and a bare 24 or 44 as width or height are literal",
            token.text
        ),
    ))
}

/// `width: 24` (also `Layout.minimumHeight: 44`): the number alone is the whole value.
fn is_minimum_binding(tokens: &[Token], index: usize) -> bool {
    let Some(name) = index.checked_sub(2).map(|at| &tokens[at]) else {
        return false;
    };
    let value_ends = tokens
        .get(index + 1)
        .is_none_or(|next| next.starts_line || next.is(";") || next.is("}"));
    tokens[index - 1].is(":")
        && name.kind == Kind::Ident
        && MINIMUM_PROPERTIES.contains(&name.text.as_str())
        && value_ends
}

/// A binding or an assignment of `x`: `x: ...`, `item.x = ...`. Reading `item.x` is fine.
fn horizontal_x(tokens: &[Token], index: usize) -> Option<Hit> {
    let token = &tokens[index];
    if !token.is("x") || token.kind != Kind::Ident {
        return None;
    }
    let previous = index.checked_sub(1).map(|at| &tokens[at]);
    let next = tokens.get(index + 1)?;
    let binding = next.is(":") && previous.is_none_or(|before| !before.is(".") && !before.is("?"));
    let assignment = previous.is_some_and(|before| before.is("."))
        && ["=", "+=", "-="].iter().any(|op| next.is(op));
    (binding || assignment).then(|| {
        (
            token.line,
            QmlLintRule::HorizontalX,
            "horizontal position through `x`: use anchors (left/right/horizontalCenter) or a Row/Layout, so LayoutMirroring mirrors it".to_owned(),
        )
    })
}

fn direction(tokens: &[Token], index: usize) -> Option<Hit> {
    let token = &tokens[index];
    let is_direction = token.is("Qt")
        && tokens.get(index + 1).is_some_and(|dot| dot.is("."))
        && tokens
            .get(index + 2)
            .is_some_and(|name| name.is("LeftToRight") || name.is("RightToLeft"));
    let before = index.checked_sub(1).map(|at| &tokens[at]);
    let after = tokens.get(index + 3);
    let compared = before.is_some_and(|op| COMPARISONS.iter().any(|text| op.is(text)))
        || after.is_some_and(|op| COMPARISONS.iter().any(|text| op.is(text)));
    (is_direction && compared).then(|| {
        (
            token.line,
            QmlLintRule::DirectionCompare,
            "comparison with Qt.LeftToRight/Qt.RightToLeft: only the root knows the direction; use LayoutMirroring and anchors".to_owned(),
        )
    })
}

fn translation(tokens: &[Token], index: usize) -> Option<Hit> {
    let token = &tokens[index];
    (token.kind == Kind::Ident && QT_TRANSLATION.contains(&token.text.as_str())).then(|| {
        (
            token.line,
            QmlLintRule::QtTranslation,
            format!(
                "{}: the catalog is I18n.t(id), qsTr is not used (23.2)",
                token.text
            ),
        )
    })
}

/// The name of the binding at `index` if it is in the user-facing set: `text:` or `Accessible.name:`.
fn user_binding(tokens: &[Token], index: usize) -> Option<&str> {
    let token = &tokens[index];
    if token.kind != Kind::Ident || !tokens.get(index + 1)?.is(":") {
        return None;
    }
    let qualifier = index
        .checked_sub(2)
        .filter(|&at| tokens[at + 1].is("."))
        .map(|at| tokens[at].text.as_str());
    let listed = match qualifier {
        Some(owner) => ATTACHED_USER_PROPERTIES.contains(&(owner, token.text.as_str())),
        None => {
            let after_dot = index > 0 && tokens[index - 1].is(".");
            !after_dot && USER_PROPERTIES.contains(&token.text.as_str())
        }
    };
    listed.then_some(token.text.as_str())
}

/// A string at the top level of the value of a user-facing binding; inside `I18n.t(...)` it sits deeper.
/// The value ends at `;`, at a closing bracket of the enclosing block, or at a new line that continues
/// nothing (no operator on either side).
fn user_text(tokens: &[Token], index: usize) -> Option<Hit> {
    let name = user_binding(tokens, index)?;
    let first = index + 2;
    let mut depth = 0_usize;
    for at in first..tokens.len() {
        let token = &tokens[at];
        let continues = CONTINUATIONS
            .iter()
            .any(|op| token.is(op) || tokens[at - 1].is(op));
        if at > first && depth == 0 && token.starts_line && !continues {
            return None;
        }
        if depth == 0 && token.kind == Kind::Text {
            return Some(literal_hit(token, name));
        }
        if token.is("(") || token.is("[") || token.is("{") {
            depth += 1;
        } else if token.is(")") || token.is("]") || token.is("}") {
            depth = depth.checked_sub(1)?;
        } else if token.is(";") && depth == 0 {
            return None;
        }
    }
    None
}

fn literal_hit(token: &Token, name: &str) -> Hit {
    (
        token.line,
        QmlLintRule::UserStringLiteral,
        format!(
            "{} in `{name}`: user-facing text goes through I18n.t(...)",
            token.text
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDGET: &str = "qml/Rachi/Ui/Button.qml";

    fn rules(source: &str) -> Vec<QmlLintRule> {
        check_literals(WIDGET, source)
            .into_iter()
            .map(|finding| finding.rule)
            .collect()
    }

    #[test]
    fn zero_and_one_pass_anywhere_other_numbers_do_not() {
        assert!(rules("Item { opacity: 0; scale: 1; z: -1; property int n: 0 }").is_empty());
        assert_eq!(
            rules("Item { opacity: 0.5 }"),
            [QmlLintRule::NumericLiteral]
        );
        assert_eq!(rules("Item { spacing: 8 }"), [QmlLintRule::NumericLiteral]);
    }

    #[test]
    fn the_minima_pass_only_as_whole_width_or_height() {
        assert!(
            rules("Item {\n    width: 24\n    height: 44\n    Layout.minimumHeight: 44\n}")
                .is_empty()
        );
        assert!(rules("Item { implicitWidth: 44; }").is_empty());
        assert_eq!(rules("Item { spacing: 24 }"), [QmlLintRule::NumericLiteral]);
        assert_eq!(
            rules("Item { width: 24 * 2 }"),
            [QmlLintRule::NumericLiteral; 2]
        );
        assert_eq!(rules("Item { width: 25 }"), [QmlLintRule::NumericLiteral]);
    }

    #[test]
    fn version_numbers_of_imports_are_not_literals() {
        assert!(rules("import QtQuick.Layouts 1.15\nItem {}").is_empty());
    }

    #[test]
    fn x_is_a_finding_but_anchors_and_reads_are_not() {
        assert_eq!(
            rules("Item { x: parent.width }"),
            [QmlLintRule::HorizontalX]
        );
        assert_eq!(
            rules("Item { function f() { item.x = 0 } }"),
            [QmlLintRule::HorizontalX]
        );
        assert!(
            rules("Item { anchors.left: parent.left; anchors.right: parent.right; anchors.leftMargin: 0; property real p: item.x; y: 0 }")
                .is_empty()
        );
    }

    #[test]
    fn direction_comparisons_are_findings() {
        assert_eq!(
            rules("Item { visible: Qt.application.layoutDirection === Qt.RightToLeft }"),
            [QmlLintRule::DirectionCompare]
        );
        assert_eq!(
            rules("Item { visible: Qt.LeftToRight != dir }"),
            [QmlLintRule::DirectionCompare]
        );
        assert!(rules("Item { LayoutMirroring.enabled: mirrored }").is_empty());
    }

    #[test]
    fn qstr_family_is_a_finding() {
        assert_eq!(
            rules("Item { property string s: qsTr(a) }"),
            [QmlLintRule::QtTranslation]
        );
        assert_eq!(
            rules("Item { property string s: qsTrId(a) }"),
            [QmlLintRule::QtTranslation]
        );
    }

    #[test]
    fn user_facing_strings_must_go_through_i18n() {
        for source in [
            "Item { text: \"Save\" }",
            "Item { placeholderText: \"Name\" }",
            "Item { Accessible.name: \"Save\" }",
            "Item { ToolTip.text: \"Save\" }",
            "Item { text: ok ? \"a\" : I18n.t(\"b\") }",
            "Item { text: \"a\" + I18n.t(\"b\") }",
            "Item { text:\n  \"a\" }",
        ] {
            assert_eq!(rules(source), [QmlLintRule::UserStringLiteral], "{source}");
        }
    }

    #[test]
    fn i18n_calls_and_other_properties_pass() {
        for source in [
            "Item { text: I18n.t(\"save\") }",
            "Item { text: I18n.t(\"save\", { n: model.n }) }",
            "Item { Accessible.name: I18n.t(\"save\") }",
            "Item { objectName: \"save\"; color: \"red\" }",
            "Item { text: model.title\n    color: \"red\" }",
            "Item { text: label; font.family: \"x\" }",
            "Item { Accessible.role: Accessible.Button }",
            "Item { property string other: \"x\"; ToolTip.visible: true }",
        ] {
            assert!(rules(source).is_empty(), "{source}");
        }
    }

    #[test]
    fn files_outside_the_module_are_not_checked() {
        assert!(
            check_literals("qml/experiments/Probe.qml", "Item { x: 5; text: \"a\" }").is_empty()
        );
    }
}
