//! The bar's user layer over a base (spec 05.10), in a temporary directory.

use std::fs;

use proptest::prelude::*;
use rachi_config::{Bar, Config, Edit, Islands, Lane, Lanes, Position, Preset};
use tempfile::TempDir;

fn lane_strategy() -> impl Strategy<Value = Lane> {
    prop_oneof![Just(Lane::Start), Just(Lane::Center), Just(Lane::End)]
}

fn id_strategy() -> impl Strategy<Value = String> {
    prop_oneof![
        Just("workspaces".to_owned()),
        Just("clock".to_owned()),
        Just("network".to_owned()),
        Just("sound".to_owned()),
        Just("battery".to_owned()),
        Just("tray".to_owned()),
    ]
}

fn edit_strategy() -> impl Strategy<Value = Edit> {
    prop_oneof![
        (
            id_strategy(),
            lane_strategy(),
            proptest::option::of(id_strategy())
        )
            .prop_map(|(id, lane, after)| Edit::Add { id, lane, after }),
        id_strategy().prop_map(|id| Edit::Remove { id }),
        (
            id_strategy(),
            lane_strategy(),
            proptest::option::of(id_strategy())
        )
            .prop_map(|(id, lane, after)| Edit::Move { id, lane, after }),
    ]
}

fn without(lanes: &Lanes, id: &str) -> Lanes {
    let keep = |lane: &Vec<String>| lane.iter().filter(|name| *name != id).cloned().collect();
    Lanes {
        start: keep(&lanes.start),
        center: keep(&lanes.center),
        end: keep(&lanes.end),
    }
}

fn count(lanes: &Lanes, id: &str) -> usize {
    [&lanes.start, &lanes.center, &lanes.end]
        .iter()
        .flat_map(|lane| lane.iter())
        .filter(|name| *name == id)
        .count()
}

proptest! {
    #[test]
    fn user_layer_survives_new_base_module(
        edits in proptest::collection::vec(edit_strategy(), 0..12),
        lane in lane_strategy(),
        index in 0usize..6,
    ) {
        let old_base = Lanes::standard();
        let mut new_base = old_base.clone();
        let target = match lane {
            Lane::Start => &mut new_base.start,
            Lane::Center => &mut new_base.center,
            Lane::End => &mut new_base.end,
        };
        target.insert(index.min(target.len()), "new-module".to_owned());

        let bar = Bar { edits, ..Bar::default() };
        let before = bar.resolve(&old_base, None).lanes;
        let after = bar.resolve(&new_base, None).lanes;

        prop_assert_eq!(count(&after, "new-module"), 1);
        prop_assert_eq!(without(&after, "new-module"), before);
    }
}

#[test]
fn per_monitor_override_is_a_separate_key() {
    let sandbox = TempDir::new().unwrap();
    let config = Config::at(sandbox.path().join("user"), sandbox.path().join("system"));
    config
        .set(
            "bar.monitor.DP-1.edits",
            r#"[{ op = "remove", id = "battery" }]"#,
            false,
        )
        .unwrap();

    let text = fs::read_to_string(sandbox.path().join("user/bar.toml")).unwrap();
    let written: toml::Table = text.parse().unwrap();
    assert_eq!(written.keys().collect::<Vec<_>>(), ["monitor"]);
    assert!(config.validate().is_empty(), "{:?}", config.validate());

    let bar: Bar = text.parse::<toml::Table>().unwrap().try_into().unwrap();
    let base = Lanes::standard();
    assert!(bar.resolve(&base, Some("DP-1")).lanes.end == ["network", "sound"]);
    assert_eq!(bar.resolve(&base, Some("HDMI-A-1")).lanes, base);
    assert_eq!(bar.resolve(&base, None).lanes, base);
}

#[test]
fn inset_on_fixed_warns_and_is_ignored() {
    let mut bar = Bar::default();
    bar.look.preset = Preset::Fixed;
    bar.look.inset = 12.0;
    let fixed = bar.resolve(&Lanes::standard(), None);
    assert_eq!(fixed.look.inset, 0.0);
    assert_eq!(fixed.warnings.len(), 1);
    assert_eq!(fixed.warnings[0].key, "bar.inset");

    bar.look.preset = Preset::Floating;
    let floating = bar.resolve(&Lanes::standard(), None);
    assert_eq!(floating.look.inset, 12.0);
    assert!(floating.warnings.is_empty());
}

#[test]
fn rail_on_a_horizontal_edge_warns_and_uses_a_side() {
    let mut bar = Bar::default();
    bar.look.preset = Preset::Rail;
    bar.look.position = Position::Bottom;
    let resolved = bar.resolve(&Lanes::standard(), None);
    assert_eq!(resolved.look.position, Position::Start);
    assert_eq!(resolved.warnings[0].key, "bar.position");
}

#[test]
fn no_full_snapshot_is_ever_stored() {
    let sandbox = TempDir::new().unwrap();
    let config = Config::at(sandbox.path().join("user"), sandbox.path().join("system"));
    config.set("bar.preset", "floating", false).unwrap();
    config
        .set(
            "bar.edits",
            r#"[{ op = "add", id = "tray", lane = "end" }]"#,
            false,
        )
        .unwrap();
    config.set("bar.position", "top", false).unwrap();

    let text = fs::read_to_string(sandbox.path().join("user/bar.toml")).unwrap();
    let written: toml::Table = text.parse().unwrap();
    let mut keys: Vec<&String> = written.keys().collect();
    keys.sort();
    assert_eq!(keys, ["edits", "preset"]);
    for lane in ["start", "center", "end"] {
        assert!(!text.contains(&format!("{lane} =")), "{text}");
    }
}

#[test]
fn a_file_with_a_wrong_name_of_a_preset_is_refused() {
    let sandbox = TempDir::new().unwrap();
    let config = Config::at(sandbox.path().join("user"), sandbox.path().join("system"));
    assert!(config.set("bar.preset", "tiled", false).is_err());
}

fn parsed(text: &str) -> Result<Bar, toml::de::Error> {
    text.parse::<toml::Table>().unwrap().try_into()
}

#[test]
fn small_islands_are_the_default_and_one_island_is_a_setting() {
    let base = Lanes::standard();
    let bar = Bar::default();
    assert_eq!(bar.look.islands, Islands::Small);
    assert_eq!(bar.resolve(&base, None).look.islands, Islands::Small);
    let one = parsed("islands = \"one\"\n").unwrap();
    let resolved = one.resolve(&base, None);
    assert_eq!(resolved.look.islands, Islands::One);
    assert!(resolved.warnings.is_empty());
    assert!(parsed("islands = \"two\"\n").is_err());
}

#[test]
fn one_island_is_ignored_where_there_are_no_islands() {
    let base = Lanes::standard();
    for preset in ["fixed", "floating"] {
        let bar = parsed(&format!("preset = \"{preset}\"\nislands = \"one\"\n")).unwrap();
        let resolved = bar.resolve(&base, None);
        assert_eq!(resolved.look.islands, Islands::Small, "{preset}");
        assert_eq!(resolved.warnings.len(), 1, "{preset}");
        assert_eq!(resolved.warnings[0].key, "bar.islands");
    }
}
