//! Per-workspace modes from `layouts.toml` rows, and the decisions of the
//! tiling mode, on the pure state.

use rachi_wm::layout::{Action, LayoutsToml, State, TilingAction, on_event};
use rachi_wm::{LayoutMode, Window, WindowId, WindowState, WmEvent, Workspace, WorkspaceId};

fn workspace(id: u64, name: Option<&str>, output: &str) -> Workspace {
    placed(id, name, output, 1)
}

/// A workspace at `index` of its output: the place the compositor gives and the bar prints.
fn placed(id: u64, name: Option<&str>, output: &str, index: u32) -> Workspace {
    Workspace {
        id: WorkspaceId(id),
        name: name.map(str::to_owned),
        output: Some(output.to_owned()),
        index,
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
            placed(10, None, "DP-1", 1),
            placed(11, None, "DP-1", 2),
            placed(12, None, "HDMI-1", 1),
            placed(13, Some("chat"), "DP-1", 3),
        ],
    );
    assert_eq!(state.mode(WorkspaceId(10)), LayoutMode::Scrolling);
    assert_eq!(state.mode(WorkspaceId(11)), LayoutMode::Tiling);
    assert_eq!(state.mode(WorkspaceId(12)), LayoutMode::Floating);
    assert_eq!(state.mode(WorkspaceId(13)), LayoutMode::Floating);
    assert_eq!(state.mode(WorkspaceId(99)), LayoutMode::Scrolling);
}

/// The row of `index = N` is the workspace the bar numbers N: both read `Workspace.index`, the place
/// the compositor gives, never the order of the ids.
#[test]
fn a_row_by_index_is_the_workspace_the_bar_numbers_so() {
    let rows = "[[workspace]]\nindex = 1\noutput = \"DP-1\"\nmode = \"tiling\"\n";
    let state = state_with(
        rows,
        &[placed(10, None, "DP-1", 2), placed(11, None, "DP-1", 1)],
    );
    assert_eq!(state.mode(WorkspaceId(11)), LayoutMode::Tiling);
    assert_eq!(state.mode(WorkspaceId(10)), LayoutMode::Scrolling);
}

#[test]
fn a_reorder_in_the_compositor_moves_the_row_with_the_number() {
    let rows = "[[workspace]]\nindex = 1\noutput = \"DP-1\"\nmode = \"tiling\"\n";
    let mut state = state_with(
        rows,
        &[placed(10, None, "DP-1", 1), placed(11, None, "DP-1", 2)],
    );
    assert_eq!(state.mode(WorkspaceId(10)), LayoutMode::Tiling);

    for workspace in [placed(10, None, "DP-1", 2), placed(11, None, "DP-1", 1)] {
        let numbered = workspace.index;
        let id = workspace.id;
        on_event(&mut state, WmEvent::WorkspaceChanged { workspace });
        let wanted = if numbered == 1 {
            LayoutMode::Tiling
        } else {
            LayoutMode::Scrolling
        };
        assert_eq!(state.mode(id), wanted, "the workspace numbered {numbered}");
    }
}

#[test]
fn an_index_counts_within_the_output_of_the_workspace() {
    let rows = "[[workspace]]\nindex = 1\nmode = \"floating\"\n";
    let state = state_with(
        rows,
        &[
            placed(20, None, "DP-1", 1),
            placed(21, None, "HDMI-1", 1),
            placed(22, None, "HDMI-1", 2),
        ],
    );
    assert_eq!(state.mode(WorkspaceId(20)), LayoutMode::Floating);
    assert_eq!(state.mode(WorkspaceId(21)), LayoutMode::Floating);
    assert_eq!(state.mode(WorkspaceId(22)), LayoutMode::Scrolling);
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
