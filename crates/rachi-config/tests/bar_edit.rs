//! Writing the bar's edits and finding the anchor of an index, in a temporary directory.

use std::fs;

use rachi_config::{Bar, Config, Edit, Lane, Lanes};
use tempfile::TempDir;

fn config(sandbox: &TempDir) -> Config {
    Config::at(sandbox.path().join("user"), sandbox.path().join("system"))
}

fn written(sandbox: &TempDir) -> String {
    fs::read_to_string(sandbox.path().join("user/bar.toml")).unwrap()
}

fn tray_at_the_end() -> Edit {
    Edit::Add {
        id: "tray".to_owned(),
        lane: Lane::End,
        after: Some("battery".to_owned()),
    }
}

#[test]
fn an_edit_is_appended_to_the_ones_already_there() {
    let sandbox = TempDir::new().unwrap();
    let config = config(&sandbox);
    config
        .push_bar_edit(
            None,
            &Edit::Remove {
                id: "clock".to_owned(),
            },
            false,
        )
        .unwrap();
    config
        .push_bar_edit(None, &tray_at_the_end(), false)
        .unwrap();

    let bar = config.bar().unwrap();
    assert_eq!(bar.edits.len(), 2);
    assert_eq!(bar.edits[1], tray_at_the_end());
    assert!(config.validate().is_empty());
    let resolved = bar.resolve(&Lanes::standard(), None);
    assert_eq!(
        Lanes::standard().edited(&bar.edits).end.last().unwrap(),
        "tray"
    );
    assert!(!resolved.lanes.end.contains(&"tray".to_owned()));
    assert!(!resolved.lanes.center.contains(&"clock".to_owned()));
}

#[test]
fn a_dry_run_writes_nothing() {
    let sandbox = TempDir::new().unwrap();
    let config = config(&sandbox);
    let applied = config
        .push_bar_edit(None, &tray_at_the_end(), true)
        .unwrap();
    assert!(applied.dry_run);
    assert_eq!(applied.changes.len(), 1);
    assert!(!sandbox.path().join("user/bar.toml").exists());
}

#[test]
fn the_edit_of_a_monitor_goes_under_its_own_key() {
    let sandbox = TempDir::new().unwrap();
    let config = config(&sandbox);
    config
        .push_bar_edit(Some("DP-1"), &tray_at_the_end(), false)
        .unwrap();

    let text = written(&sandbox);
    let table: toml::Table = text.parse().unwrap();
    assert_eq!(table.keys().collect::<Vec<_>>(), ["monitor"]);
    let bar: Bar = config.bar().unwrap();
    assert!(bar.edits.is_empty());
    assert_eq!(bar.monitor["DP-1"].edits, [tray_at_the_end()]);
}

#[test]
fn the_anchor_of_an_index_is_the_module_before_it() {
    let lanes = Lanes::standard();
    assert_eq!(lanes.anchor(Lane::End, 0, None), None);
    assert_eq!(
        lanes.anchor(Lane::End, 1, None).as_deref(),
        Some("microphone")
    );
    assert_eq!(
        lanes.anchor(Lane::End, 99, None).as_deref(),
        Some("battery")
    );
    assert_eq!(lanes.anchor(Lane::Start, 0, Some("workspaces")), None);
}

#[test]
fn the_anchor_skips_the_module_that_moves() {
    let lanes = Lanes::standard();
    assert_eq!(
        lanes.anchor(Lane::End, 2, Some("layout")).as_deref(),
        Some("network")
    );
}

#[test]
fn an_index_lands_where_it_says() {
    for index in 0..=6 {
        let lanes = Lanes::standard();
        let edit = Edit::Add {
            id: "tray".to_owned(),
            lane: Lane::End,
            after: lanes.anchor(Lane::End, index, None),
        };
        let placed = lanes.edited(&[edit]).end;
        assert_eq!(
            placed.iter().position(|id| id == "tray"),
            Some(index.min(5))
        );
    }
}
