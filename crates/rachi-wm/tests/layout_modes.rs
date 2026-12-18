//! Per-workspace modes from `layouts.toml` rows, and the decisions of the
//! tiling mode, on the pure state.

use rachi_wm::layout::{Action, LayoutsToml, State, TilingAction, on_event};
use rachi_wm::{LayoutMode, Window, WindowId, WindowState, WmEvent, Workspace, WorkspaceId};

fn workspace(id: u64, name: Option<&str>, output: &str) -> Workspace {
    Workspace {
        id: WorkspaceId(id),
        name: name.map(str::to_owned),
        output: Some(output.to_owned()),
        index: 1,
        active: false,
        windows: Vec::new(),
    }
}

fn state_with(rows: &str, workspaces: &[Workspace]) -> State {
    let parsed = LayoutsToml::parse_checked(rows).unwrap();
    let mut state = State::new(parsed.default_mode()).with_rows(parsed.workspace);
    state.learn_workspaces(workspaces);
    state
}

fn window(id: u64, workspace: u64) -> Window {
    Window {
        id: WindowId(id),
        app_id: None,
        title: None,
        workspace: Some(WorkspaceId(workspace)),
        output: None,
        geometry: None,
        state: WindowState::default(),
        pid: None,
    }
}

#[test]
fn workspace_by_index_and_output() {
    let state = state_with(
        r#"
        default = "scrolling"
        [[workspace]]
        index = 2
        output = "DP-1"
        mode = "tiling"
        [[workspace]]
        index = 1
        output = "HDMI-1"
        mode = "floating"
        [[workspace]]
        name = "chat"
        mode = "floating"
        master_ratio = 0.7
        "#,
        &[
            workspace(10, None, "DP-1"),
            workspace(11, None, "DP-1"),
            workspace(12, None, "HDMI-1"),
            workspace(13, Some("chat"), "DP-1"),
        ],
    );
    assert_eq!(state.mode(WorkspaceId(10)), LayoutMode::Scrolling);
    assert_eq!(state.mode(WorkspaceId(11)), LayoutMode::Tiling);
    assert_eq!(state.mode(WorkspaceId(12)), LayoutMode::Floating);
    assert_eq!(state.mode(WorkspaceId(13)), LayoutMode::Floating);
    assert_eq!(state.mode(WorkspaceId(99)), LayoutMode::Scrolling);
}

#[test]
fn a_mode_set_by_hand_beats_the_row() {
    let mut state = state_with(
        "[[workspace]]\nname = \"chat\"\nmode = \"floating\"\n",
        &[workspace(1, Some("chat"), "DP-1")],
    );
    on_event(
        &mut state,
        WmEvent::LayoutChanged {
            workspace: WorkspaceId(1),
            mode: LayoutMode::Scrolling,
        },
    );
    assert_eq!(state.mode(WorkspaceId(1)), LayoutMode::Scrolling);
}

#[test]
fn tiling_uses_the_ratio_of_its_row_and_journals_the_reasons() {
    let mut state = state_with(
        "[[workspace]]\nname = \"dev\"\nmode = \"tiling\"\nmaster_ratio = 0.7\n",
        &[workspace(1, Some("dev"), "DP-1")],
    );
    on_event(
        &mut state,
        WmEvent::WindowOpened {
            window: window(1, 1),
        },
    );
    let second = on_event(
        &mut state,
        WmEvent::WindowOpened {
            window: window(2, 1),
        },
    );
    let widths: Vec<f64> = second
        .iter()
        .filter_map(|decision| match decision.action {
            Action::Tile(TilingAction::SetColumnWidth { proportion, .. }) => Some(proportion),
            _ => None,
        })
        .collect();
    assert_eq!(widths.len(), 2);
    assert!((widths[0] - 0.7).abs() < 1e-9);
    assert!(
        second
            .iter()
            .all(|decision| decision.reason.contains("workspace 1 in tiling"))
    );
    assert_eq!(state.journal().entries().count(), 3);
}

#[test]
fn closing_the_master_promotes_the_first_of_the_stack() {
    let mut state = state_with(
        "[[workspace]]\nname = \"dev\"\nmode = \"tiling\"\n",
        &[workspace(1, Some("dev"), "DP-1")],
    );
    for id in [1, 2, 3] {
        on_event(
            &mut state,
            WmEvent::WindowOpened {
                window: window(id, 1),
            },
        );
    }
    let closed = on_event(&mut state, WmEvent::WindowClosed { id: WindowId(1) });
    assert!(matches!(
        closed[0].action,
        Action::Tile(TilingAction::ConsumeOrExpelLeft {
            window: WindowId(2)
        })
    ));
}
