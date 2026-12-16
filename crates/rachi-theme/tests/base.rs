//! The base theme built from the real `design/tokens`, and the files generated from the schema.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use rachi_theme::contrast::{BLACK, Rgba, WHITE, ratio};
use rachi_theme::{Base, ThemeError, build, check, flatten, keys, qml};
use serde_json::{Value, json};

const AA_TEXT: f64 = 4.5;

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn base() -> Base {
    build(&repository().join("design/tokens")).expect("design/tokens builds")
}

fn value_at<'theme>(theme: &'theme Value, key: &str) -> Option<&'theme Value> {
    key.split('.').try_fold(theme, |node, part| node.get(part))
}

fn leaves(prefix: &str, node: &Value, found: &mut BTreeSet<String>) {
    for (name, child) in node.as_object().unwrap() {
        let path = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}.{name}")
        };
        let composite = child.get("stiffness").is_some() || child.get("offsetX").is_some();
        if child.is_object() && !composite {
            leaves(&path, child, found);
        } else {
            found.insert(path);
        }
    }
}

fn without(theme: &Value, key: &str) -> Value {
    let mut broken = theme.clone();
    let (group, name) = key.rsplit_once('.').unwrap();
    let pointer = format!("/{}", group.replace('.', "/"));
    broken
        .pointer_mut(&pointer)
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove(name)
        .unwrap();
    broken
}

fn with(theme: &Value, key: &str, value: Value) -> Value {
    let mut changed = theme.clone();
    *changed
        .pointer_mut(&format!("/{}", key.replace('.', "/")))
        .unwrap() = value;
    changed
}

fn color(theme: &Value, key: &str) -> Rgba {
    Rgba::parse(value_at(theme, key).unwrap().as_str().unwrap()).unwrap()
}

#[test]
fn theme_json_has_all_contract_keys() {
    let built = base();
    assert_eq!(built.contract, 1);
    assert_eq!(
        built
            .themes
            .iter()
            .map(|(scheme, _)| scheme.as_str())
            .collect::<Vec<_>>(),
        ["dark", "light"]
    );
    let mut expected: BTreeSet<String> = keys().into_iter().map(|key| key.key).collect();
    expected.insert("contract".to_owned());
    for (scheme, theme) in &built.themes {
        let mut found = BTreeSet::new();
        leaves("", theme, &mut found);
        assert_eq!(
            found, expected,
            "{scheme}: every key of the schema exactly once, and nothing else"
        );
        assert_eq!(theme["ui"]["scheme"], json!(scheme));
        check(theme).unwrap();
    }
}

#[test]
fn decided_values_reach_the_theme() {
    let built = base();
    let dark = &built.themes[0].1;
    assert_eq!(dark["effects"]["opacity"]["bar"], json!(0.9));
    assert_eq!(
        dark["component"]["barPanel"]["height"],
        json!({"s": 28, "m": 32, "l": 40})
    );
    assert_eq!(
        dark["component"]["barPanel"]["textSize"],
        json!({"s": 12, "m": 13, "l": 15})
    );
    let bar = &dark["component"]["barPanel"];
    let decided = [
        ("padding", 12),
        ("paddingTight", 4),
        ("gap", 12),
        ("islandGap", 8),
        ("zoneGap", 16),
        ("radius", 12),
        ("floatingInset", 8),
    ];
    for (name, pixels) in decided {
        assert_eq!(bar[name], json!(pixels), "D-006: {name}");
    }
    assert_eq!(bar["border"]["width"], json!(1));
    assert_eq!(
        dark["component"]["icon"]["size"],
        json!({"s": 16, "m": 20, "l": 24})
    );
    assert_eq!(dark["color"]["bg"]["base"], "#0B0D10");
    assert_eq!(built.themes[1].1["color"]["bg"]["base"], "#EDF0F4");
    assert_eq!(dark["type"]["family"]["sans"], "Inter");
    assert_eq!(dark["motion"]["duration"]["fast"], json!(120));
    assert_eq!(
        dark["motion"]["spring"]["snappy"],
        json!({"stiffness": 300, "damping": 30})
    );
    assert_eq!(dark["effects"]["elevation"]["1"]["offsetY"], json!(1));
}

#[test]
fn missing_key_of_every_group_is_a_load_error() {
    let theme = &base().themes[0].1;
    let one_per_group = [
        "color.status.danger.fg",
        "space.m",
        "radius.full",
        "type.lineHeight.normal",
        "motion.spring.snappy",
        "effects.elevation.3",
        "effects.opacity.bar",
        "component.barPanel.height.m",
        "ui.motion",
    ];
    for key in one_per_group {
        let error = check(&without(theme, key)).unwrap_err();
        assert_eq!(error, ThemeError::MissingKeys(vec![key.to_owned()]));
        assert!(error.to_string().contains(key));
        let text = without(theme, key).to_string();
        assert_eq!(flatten(&text).unwrap_err().key(), Some(key));
    }
}

#[test]
fn value_of_the_wrong_type_or_range_is_refused_with_its_key() {
    let theme = &base().themes[0].1;
    let wrong = [
        ("color.bg.base", json!(12)),
        ("space.m", json!("8px")),
        ("type.weight.medium", json!("bold")),
        ("motion.duration.fast", json!(120.5)),
        ("motion.easing.standard", json!("ease")),
        ("effects.elevation.2", json!({"blur": 8})),
        ("ui.scheme", json!(true)),
    ];
    for (key, value) in wrong {
        let error = check(&with(theme, key, value)).unwrap_err();
        assert!(
            matches!(error, ThemeError::WrongType { key: ref named, .. } if named == key),
            "{key}: {error}"
        );
    }
    let outside = [
        ("color.fg.primary", json!("#12")),
        ("radius.s", json!(-4)),
        ("type.weight.medium", json!(1000)),
        ("effects.opacity.bar", json!(1.5)),
        ("ui.effects", json!("some")),
    ];
    for (key, value) in outside {
        let error = check(&with(theme, key, value)).unwrap_err();
        assert!(
            matches!(error, ThemeError::OutOfRange { key: ref named, .. } if named == key),
            "{key}: {error}"
        );
    }
}

#[test]
fn flat_theme_has_one_entry_per_property_of_the_interface() {
    let text = base().themes[1].1.to_string();
    let flat = flatten(&text).unwrap();
    let expected: Vec<String> = qml::properties()
        .into_iter()
        .map(|(path, _)| path)
        .collect();
    assert_eq!(
        flat.keys().cloned().collect::<BTreeSet<_>>(),
        expected.iter().cloned().collect::<BTreeSet<_>>()
    );
    assert_eq!(flat["ui.scheme"], "light");
    assert_eq!(flat["effects.elevation"]["4"]["blur"], json!(40));
}

/// Text and the surfaces it may lie on. `fg.disabled` is absent: WCAG 1.4.3 exempts inactive controls.
const TEXT_ON_SURFACES: [(&[&str], &[&str]); 2] = [
    (
        &["color.fg.primary", "color.fg.secondary", "color.fg.muted"],
        &[
            "color.bg.base",
            "color.bg.sunken",
            "color.bg.raised",
            "color.bg.overlay",
        ],
    ),
    (&["color.fg.onAccent"], &["color.accent.bg"]),
];

#[test]
fn text_roles_hold_contrast_on_their_surfaces() {
    for (scheme, theme) in &base().themes {
        for (texts, surfaces) in TEXT_ON_SURFACES {
            for text in texts {
                for surface in surfaces {
                    let found = ratio(color(theme, text), color(theme, surface));
                    assert!(
                        found >= AA_TEXT,
                        "{scheme}: {text} on {surface} is {found:.2}, below {AA_TEXT}"
                    );
                }
            }
        }
    }
}

/// The pairs `Badge` draws (24.14): the number on the fill of its tone.
const BADGE_TONES: &[(&str, &str)] = &[
    ("color.fg.primary", "color.bg.overlay"),
    ("color.fg.onAccent", "color.accent.bg"),
    ("color.fg.onAccent", "color.status.success.bg"),
    ("color.fg.onAccent", "color.status.warning.bg"),
    ("color.fg.onAccent", "color.status.danger.bg"),
];

#[test]
fn badge_text_holds_contrast_in_every_tone() {
    for (scheme, theme) in &base().themes {
        for (text, fill) in BADGE_TONES {
            let found = ratio(color(theme, text), color(theme, fill));
            assert!(
                found >= AA_TEXT,
                "{scheme}: {text} on {fill} is {found:.2}, below {AA_TEXT}"
            );
        }
    }
}

/// D-005: the bar is `bg.base` at `effects.opacity.bar`; white and black bound any wallpaper.
fn lowest_bar_contrast(theme: &Value, opacity: f64) -> (f64, String) {
    let mut lowest = (f64::MAX, String::new());
    for text in ["color.fg.primary", "color.fg.secondary", "color.fg.muted"] {
        for (name, backdrop) in [("white", WHITE), ("black", BLACK)] {
            let surface = color(theme, "color.bg.base").faded(opacity).over(backdrop);
            let found = ratio(color(theme, text), surface);
            if found < lowest.0 {
                lowest = (found, format!("{text} over {name}"));
            }
        }
    }
    lowest
}

#[test]
fn bar_text_holds_contrast_at_the_bar_opacity_over_white_and_black() {
    for (scheme, theme) in &base().themes {
        let opacity = theme["effects"]["opacity"]["bar"].as_f64().unwrap();
        let (found, pair) = lowest_bar_contrast(theme, opacity);
        assert!(
            found >= AA_TEXT,
            "{scheme}: {pair} at opacity {opacity} is {found:.2}, below {AA_TEXT}"
        );
        let (too_clear, _) = lowest_bar_contrast(theme, 0.85);
        assert!(
            too_clear < AA_TEXT,
            "{scheme}: D-005 says 85 % fails; the bound no longer bites ({too_clear:.2})"
        );
    }
}

/// D-007: the island is `color.island.bg` in both schemes; open at full effects its lower part is that
/// colour at `effects.opacity.island` over the wallpaper, which white and black bound.
const ISLAND_TEXTS: [&str; 5] = [
    "color.island.primary",
    "color.island.secondary",
    "color.island.muted",
    "color.island.accent",
    "color.island.danger",
];

fn lowest_island_contrast(theme: &Value, opacity: f64) -> (f64, String) {
    let mut lowest = (f64::MAX, String::new());
    for text in ISLAND_TEXTS {
        for (name, backdrop) in [("white", WHITE), ("black", BLACK)] {
            let surface = color(theme, "color.island.bg")
                .faded(opacity)
                .over(backdrop);
            let found = ratio(color(theme, text), surface);
            if found < lowest.0 {
                lowest = (found, format!("{text} over {name}"));
            }
        }
    }
    lowest
}

#[test]
fn island_text_holds_contrast_closed_and_open_over_white_and_black() {
    for (scheme, theme) in &base().themes {
        let (closed, pair) = lowest_island_contrast(theme, 1.0);
        assert!(closed >= AA_TEXT, "{scheme}: {pair} is {closed:.2}");
        let opacity = theme["effects"]["opacity"]["island"].as_f64().unwrap();
        let (open, pair) = lowest_island_contrast(theme, opacity);
        assert!(
            open >= AA_TEXT,
            "{scheme}: {pair} at opacity {opacity} is {open:.2}, below {AA_TEXT}"
        );
        let selected = ratio(
            color(theme, "color.island.selectedText"),
            color(theme, "color.island.selected"),
        );
        assert!(
            selected >= AA_TEXT,
            "{scheme}: the workspace in use is {selected:.2}"
        );
    }
}

#[test]
fn the_island_is_the_same_in_both_schemes() {
    let built = base();
    assert_eq!(
        built.themes[0].1["color"]["island"],
        built.themes[1].1["color"]["island"]
    );
    assert_eq!(built.themes[0].1["color"]["island"]["bg"], "#000000");
}

#[test]
fn island_sizes_of_the_decision_reach_the_theme() {
    let built = base();
    let island = &built.themes[0].1["component"]["island"];
    let decided = [
        ("openWidthCenter", 560),
        ("openWidthSide", 400),
        ("openRadius", 28),
        ("buttonSize", 44),
        ("buttonGap", 12),
        ("buttonPitch", 54),
        ("tileHeight", 82),
        ("tileGap", 8),
        ("tileRadius", 16),
    ];
    for (name, pixels) in decided {
        assert_eq!(island[name], json!(pixels), "D-007: {name}");
    }
    assert_eq!(island["columns"], json!(5));
    assert_eq!(
        built.themes[0].1["motion"]["duration"]["island"],
        json!(420)
    );
    let easing = built.themes[0].1["motion"]["easing"]["island"]
        .as_array()
        .unwrap()
        .clone();
    assert!(
        easing[1].as_f64().unwrap() > 1.0,
        "D-007: a slight overshoot"
    );
}

const INTERFACE_FILE: &str = "qml/Rachi/Ui/Theme.qml";
const FILL_FILE: &str = "apps/rachi-shell/Rachi/Shell/Theme/ThemeFill.qml";
const REGENERATE: &str =
    "run `cargo test -p rachi-theme --test base -- --ignored write_generated_qml`";

#[test]
fn theme_qml_equals_the_schema() {
    let interface = fs::read_to_string(repository().join(INTERFACE_FILE)).unwrap();
    assert_eq!(
        interface,
        qml::interface(),
        "{INTERFACE_FILE} differs from the schema; {REGENERATE}"
    );
    let fill = fs::read_to_string(repository().join(FILL_FILE)).unwrap();
    assert_eq!(
        fill,
        qml::fill(),
        "{FILL_FILE} differs from the schema; {REGENERATE}"
    );
}

#[test]
#[ignore = "rewrites the generated QML files of the repository"]
fn write_generated_qml() {
    fs::write(repository().join(INTERFACE_FILE), qml::interface()).unwrap();
    fs::write(repository().join(FILL_FILE), qml::fill()).unwrap();
}

const GALLERY_THEMES: &str = "qml/gallery/fixtures/theme";
const REBUILD_FIXTURES: &str =
    "run `cargo test -p rachi-theme --test base -- --ignored write_gallery_theme_fixtures`";

fn gallery_theme(theme: &Value) -> String {
    format!("{}\n", serde_json::to_string_pretty(theme).unwrap())
}

/// The gallery and the QML tests draw with the base theme itself, not with a hand-made subset.
#[test]
fn gallery_theme_fixtures_equal_the_base() {
    for (scheme, theme) in &base().themes {
        let file = format!("{GALLERY_THEMES}/Theme-{scheme}.json");
        let found = fs::read_to_string(repository().join(&file)).unwrap_or_default();
        assert_eq!(
            found,
            gallery_theme(theme),
            "{file} is not the base built from design/tokens; {REBUILD_FIXTURES}"
        );
    }
}

#[test]
#[ignore = "rewrites the theme fixtures of the gallery"]
fn write_gallery_theme_fixtures() {
    let dir = repository().join(GALLERY_THEMES);
    fs::create_dir_all(&dir).unwrap();
    for (scheme, theme) in &base().themes {
        fs::write(
            dir.join(format!("Theme-{scheme}.json")),
            gallery_theme(theme),
        )
        .unwrap();
    }
}

fn tokens_with(file: &str, change: impl FnOnce(&str) -> String) -> tempfile::TempDir {
    let source = repository().join("design/tokens");
    let copy = tempfile::tempdir().unwrap();
    for entry in fs::read_dir(&source).unwrap() {
        let entry = entry.unwrap();
        fs::copy(entry.path(), copy.path().join(entry.file_name())).unwrap();
    }
    let path = copy.path().join(file);
    let changed = change(&fs::read_to_string(&path).unwrap_or_default());
    fs::write(path, changed).unwrap();
    copy
}

fn replaced(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "the token file no longer holds {from}");
    text.replacen(from, to, 1)
}

#[test]
fn broken_tokens_are_refused_with_the_key() {
    let cycle = tokens_with("typography.json", |text| {
        replaced(
            text,
            r#""body": { "$value": "13px""#,
            r#""body": { "$value": "{component.barPanel.textSize.m}""#,
        )
    });
    assert_eq!(
        build(cycle.path()).unwrap_err(),
        ThemeError::ReferenceCycle {
            key: "font.size.body".into()
        }
    );

    let unknown = tokens_with("theme-light.json", |text| {
        replaced(text, "{color.neutral.980}", "{color.neutral.985}")
    });
    assert_eq!(
        build(unknown.path()).unwrap_err(),
        ThemeError::UnknownReference {
            key: "role.bg.base".into(),
            reference: "color.neutral.985".into()
        }
    );

    let unit = tokens_with("space.json", |text| {
        replaced(
            text,
            r#""m": { "$value": "8px" }"#,
            r#""m": { "$value": "8" }"#,
        )
    });
    assert!(
        matches!(build(unit.path()).unwrap_err(), ThemeError::WrongType { ref key, .. } if key == "space.m")
    );

    let kind = tokens_with("theme-dark.json", |text| {
        replaced(text, r#""$type": "color""#, r#""$type": "dimension""#)
    });
    assert!(
        matches!(build(kind.path()).unwrap_err(), ThemeError::WrongType { ref key, .. } if key == "color.bg.base")
    );

    let range = tokens_with("effects.json", |text| {
        replaced(
            text,
            r#""bar": { "$value": 0.9"#,
            r#""bar": { "$value": 1.9"#,
        )
    });
    assert!(
        matches!(build(range.path()).unwrap_err(), ThemeError::OutOfRange { ref key, .. } if key == "effects.opacity.bar")
    );

    let absent = tokens_with("component.json", |text| {
        replaced(
            text,
            r#""l": { "$value": "40px" }"#,
            r#""xl": { "$value": "40px" }"#,
        )
    });
    assert!(
        matches!(build(absent.path()).unwrap_err(), ThemeError::MissingToken { ref key, .. } if key == "component.barPanel.height.l")
    );

    let flat = tokens_with("flat.json", |_| {
        r#"{"space.huge": {"$value": "96px"}}"#.to_owned()
    });
    assert_eq!(
        build(flat.path()).unwrap_err(),
        ThemeError::FlatMap {
            file: "flat.json".into(),
            key: "space.huge".into()
        }
    );

    let alias = tokens_with("aliases.json", |_| {
        r#"{"color.surface": {"to": "color.bg.none", "since": "0.1"}}"#.to_owned()
    });
    assert!(
        matches!(build(alias.path()).unwrap_err(), ThemeError::BadContract { ref key, .. } if key == "color.surface")
    );

    let contract = tokens_with("contract.json", |_| r#"{"contract": 0}"#.to_owned());
    assert!(
        matches!(build(contract.path()).unwrap_err(), ThemeError::BadContract { ref key, .. } if key == "contract")
    );
}
