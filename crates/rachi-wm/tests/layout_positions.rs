//! `layout-positions.json`: remembered positions survive a restart, and a
//! file that cannot be used is refused clearly (04.3).

use std::fs;

use rachi_host::RealHost;
use rachi_wm::layout::{State, load_positions, on_event, save_positions};
use rachi_wm::{LayoutMode, Rect, Window, WindowId, WindowState, WmEvent, WorkspaceId};

fn window(id: u64, app_id: &str, geometry: Option<Rect>, floating: bool) -> Window {
    Window {
        id: WindowId(id),
        app_id: Some(app_id.to_owned()),
        title: None,
        workspace: Some(WorkspaceId(1)),
        output: None,
        geometry,
        state: WindowState {
            floating,
            ..WindowState::default()
        },
        pid: None,
    }
}

fn place_of(state: &mut State, id: u64) -> Option<(i32, i32)> {
    let decisions = on_event(
        state,
        WmEvent::WindowOpened {
            window: window(id, "foot", None, false),
        },
    );
    decisions.iter().find_map(|decision| match decision.action {
        rachi_wm::layout::Action::MoveFloating { x, y, .. } => Some((x, y)),
        rachi_wm::layout::Action::SetFloating { .. } | rachi_wm::layout::Action::Tile(_) => None,
    })
}

#[test]
fn positions_survive_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state/layout-positions.json");
    let mut host = RealHost;

    let mut state = State::new(LayoutMode::Floating);
    let dragged = window(
        1,
        "foot",
        Some(Rect {
            x: 300,
            y: 200,
            width: 10,
            height: 10,
        }),
        true,
    );
    on_event(&mut state, WmEvent::WindowMoved { window: dragged });
    assert!(state.take_positions_changed());
    save_positions(&mut host, &path, state.remembered()).unwrap();

    let loaded = load_positions(&mut host, &path).unwrap();
    assert_eq!(loaded.warning, None);
    let mut restarted = State::new(LayoutMode::Floating).with_remembered(loaded.positions);
    assert_eq!(place_of(&mut restarted, 7), Some((300, 200)));

    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"schemaVersion\": 1"), "{text}");
}

#[test]
fn a_missing_file_is_empty_and_quiet() {
    let dir = tempfile::tempdir().unwrap();
    let loaded = load_positions(&mut RealHost, &dir.path().join("none.json")).unwrap();
    assert!(loaded.positions.is_empty());
    assert_eq!(loaded.warning, None);
}

#[test]
fn a_corrupt_or_newer_file_is_refused_and_kept_aside() {
    for (text, expected) in [
        ("{ not json", "not readable"),
        (
            r#"{"schemaVersion": 2, "positions": {"foot": {"x": 1, "y": 2}}}"#,
            "schemaVersion 2",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("layout-positions.json");
        fs::write(&path, text).unwrap();

        let loaded = load_positions(&mut RealHost, &path).unwrap();

        assert!(loaded.positions.is_empty());
        let warning = loaded.warning.expect("the refusal is said");
        assert!(warning.contains(expected), "{warning}");
        assert!(
            warning.contains("layout-positions.json.refused"),
            "{warning}"
        );
        assert!(!path.exists());
        assert_eq!(
            fs::read_to_string(dir.path().join("layout-positions.json.refused")).unwrap(),
            text,
            "the refused file is kept for the build that wrote it"
        );
    }
}
