//! niri events -> `WmEvent`, scripted; no niri, no socket.

use niri_ipc::Event;
use rachi_niri_bridge::events::Translator;
use rachi_wm::WmEvent;
use serde_json::{Value, json};

fn window(id: u64, title: &str, workspace: u64, focused: bool, x: f64) -> Value {
    json!({"id": id, "title": title, "app_id": "app", "pid": 100 + id, "workspace_id": workspace,
        "is_focused": focused, "is_floating": false, "is_urgent": false,
        "layout": {"pos_in_scrolling_layout": [1, 1], "tile_size": [100.0, 100.0],
            "window_size": [100, 100], "tile_pos_in_workspace_view": [x, 0.0],
            "window_offset_in_tile": [0.0, 0.0]},
        "focus_timestamp": null})
}

fn workspace(id: u64, output: &str, active: bool) -> Value {
    json!({"id": id, "idx": id, "name": null, "output": output, "is_urgent": false,
        "is_active": active, "is_focused": active, "active_window_id": null})
}

/// A case: its name, the events after the start, and what each of them tells.
type Row = (&'static str, Vec<Value>, Vec<Vec<&'static str>>);

fn event(value: Value) -> Event {
    serde_json::from_value(value).expect("an event of niri-ipc 26.4.0")
}

/// One word per told event, the way a reader of the table wants it.
fn describe(told: &WmEvent) -> String {
    match told {
        WmEvent::WindowOpened { window } => {
            format!(
                "opened {} ws={:?}",
                window.id.0,
                window.workspace.map(|id| id.0)
            )
        }
        WmEvent::WindowMoved { window } => {
            format!(
                "moved {} ws={:?} title={:?}",
                window.id.0,
                window.workspace.map(|id| id.0),
                window.title
            )
        }
        WmEvent::WindowClosed { id } => format!("closed {}", id.0),
        WmEvent::WindowFocused { id } => format!("focused {:?}", id.map(|each| each.0)),
        WmEvent::WorkspaceChanged { workspace } => format!(
            "workspace {} active={} windows={:?}",
            workspace.id.0,
            workspace.active,
            workspace.windows.iter().map(|id| id.0).collect::<Vec<_>>()
        ),
        WmEvent::ConfigReloaded => "reloaded".to_owned(),
        other => format!("{other:?}"),
    }
}

fn told_by(script: Vec<Value>) -> Vec<Vec<String>> {
    let mut translator = Translator::new();
    script
        .into_iter()
        .map(|each| translator.apply(event(each)).iter().map(describe).collect())
        .collect()
}

fn started() -> Vec<Value> {
    vec![
        json!({"WorkspacesChanged": {"workspaces": [workspace(1, "a", true), workspace(2, "a", false)]}}),
        json!({"WindowsChanged": {"windows": [window(10, "shell", 1, true, 0.0)]}}),
    ]
}

fn after_start(more: Vec<Value>) -> Vec<Vec<String>> {
    let mut script = started();
    script.extend(more);
    told_by(script).split_off(2)
}

#[test]
fn the_state_niri_starts_with_is_told_first() {
    let told = told_by(started());
    assert_eq!(
        told[0],
        [
            "workspace 1 active=true windows=[]",
            "workspace 2 active=false windows=[]"
        ]
    );
    assert_eq!(
        told[1],
        [
            "opened 10 ws=Some(1)",
            "focused Some(10)",
            "workspace 1 active=true windows=[10]"
        ]
    );
}

#[test]
fn niri_events_become_wm_events() {
    let table: Vec<Row> = vec![
        (
            "a new window is opened, and focus follows it",
            vec![json!({"WindowOpenedOrChanged": {"window": window(11, "notes", 1, true, 100.0)}})],
            vec![vec![
                "opened 11 ws=Some(1)",
                "focused Some(11)",
                "workspace 1 active=true windows=[10, 11]",
            ]],
        ),
        (
            "a known window with a new title is moved, not opened",
            vec![json!({"WindowOpenedOrChanged": {"window": window(10, "vim", 1, true, 0.0)}})],
            vec![vec!["moved 10 ws=Some(1) title=Some(\"vim\")"]],
        ),
        (
            "the same window again tells nothing",
            vec![json!({"WindowOpenedOrChanged": {"window": window(10, "shell", 1, true, 0.0)}})],
            vec![vec![]],
        ),
        (
            "a window on another workspace is moved and both workspaces change",
            vec![json!({"WindowOpenedOrChanged": {"window": window(10, "shell", 2, true, 0.0)}})],
            vec![vec![
                "moved 10 ws=Some(2) title=Some(\"shell\")",
                "workspace 1 active=true windows=[]",
                "workspace 2 active=false windows=[10]",
            ]],
        ),
        (
            "a closed window and its workspace",
            vec![json!({"WindowClosed": {"id": 10}})],
            vec![vec!["closed 10", "workspace 1 active=true windows=[]"]],
        ),
        (
            "a window that was never there closes silently",
            vec![json!({"WindowClosed": {"id": 99}})],
            vec![vec![]],
        ),
        (
            "focus goes to nothing, and is not told twice",
            vec![
                json!({"WindowFocusChanged": {"id": null}}),
                json!({"WindowFocusChanged": {"id": null}}),
            ],
            vec![vec!["focused None"], vec![]],
        ),
        (
            "the other workspace becomes active on its output",
            vec![json!({"WorkspaceActivated": {"id": 2, "focused": true}})],
            vec![vec![
                "workspace 1 active=false windows=[10]",
                "workspace 2 active=true windows=[]",
            ]],
        ),
        (
            "a new layout of a window is a move",
            vec![json!({"WindowLayoutsChanged": {"changes": [[10, {
                "pos_in_scrolling_layout": [1, 1], "tile_size": [100.0, 100.0],
                "window_size": [100, 100], "tile_pos_in_workspace_view": [50.0, 0.0],
                "window_offset_in_tile": [0.0, 0.0]}]]}})],
            vec![vec!["moved 10 ws=Some(1) title=Some(\"shell\")"]],
        ),
        (
            "a layout of an unknown window is ignored",
            vec![json!({"WindowLayoutsChanged": {"changes": [[77, {
                "pos_in_scrolling_layout": null, "tile_size": [1.0, 1.0], "window_size": [1, 1],
                "tile_pos_in_workspace_view": null, "window_offset_in_tile": [0.0, 0.0]}]]}})],
            vec![vec![]],
        ),
        (
            "a replaced window set closes what is gone",
            vec![json!({"WindowsChanged": {"windows": [window(12, "new", 1, false, 0.0)]}})],
            vec![vec![
                "closed 10",
                "opened 12 ws=Some(1)",
                "workspace 1 active=true windows=[12]",
            ]],
        ),
        (
            "config loaded is told, a failed load is not",
            vec![
                json!({"ConfigLoaded": {"failed": false}}),
                json!({"ConfigLoaded": {"failed": true}}),
            ],
            vec![vec!["reloaded"], vec![]],
        ),
        (
            "what the model has no place for is dropped",
            vec![
                json!({"WindowUrgencyChanged": {"id": 10, "urgent": true}}),
                json!({"OverviewOpenedOrClosed": {"is_open": true}}),
                json!({"WorkspaceUrgencyChanged": {"id": 1, "urgent": true}}),
                json!({"KeyboardLayoutSwitched": {"idx": 1}}),
            ],
            vec![vec![], vec![], vec![], vec![]],
        ),
    ];
    for (name, script, expected) in table {
        assert_eq!(after_start(script), expected, "{name}");
    }
}
