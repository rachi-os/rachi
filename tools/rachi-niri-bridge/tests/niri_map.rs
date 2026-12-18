//! The read mapping niri-ipc -> rachi-wm model, on fixtures written from the
//! shapes niri-ipc 26.4.0 documents (09.1 only fixes the winit output: 1280x800@60,
//! scale 1.0, transform Flipped180).

use niri_ipc::{Reply, Response};
use rachi_niri_bridge::map;
use rachi_wm::{Mode, Point, Rect, Transform, WindowId, WorkspaceId};

fn response(text: &str) -> Response {
    let reply: Reply = serde_json::from_str(text).expect("fixture parses as a niri reply");
    reply.expect("fixture is an Ok reply")
}

fn outputs() -> Vec<rachi_wm::Output> {
    let Response::Outputs(outputs) = response(include_str!("fixtures/outputs.json")) else {
        panic!("outputs fixture");
    };
    map::outputs(&outputs)
}

fn niri_workspaces() -> Vec<niri_ipc::Workspace> {
    let Response::Workspaces(workspaces) = response(include_str!("fixtures/workspaces.json"))
    else {
        panic!("workspaces fixture");
    };
    workspaces
}

fn niri_windows() -> Vec<niri_ipc::Window> {
    let Response::Windows(windows) = response(include_str!("fixtures/windows.json")) else {
        panic!("windows fixture");
    };
    windows
}

#[test]
fn niri_output_transform_is_not_assumed_identity() {
    let all = outputs();
    let winit = all.iter().find(|output| output.name == "winit").unwrap();
    assert_eq!(winit.transform, Transform::FlippedRotate180);
    assert_ne!(winit.transform, Transform::Normal);
    let panel = all.iter().find(|output| output.name == "DP-1").unwrap();
    assert_eq!(panel.transform, Transform::Rotate90);
}

#[test]
fn every_niri_transform_has_its_own_model_transform() {
    use niri_ipc::Transform as Niri;
    let table = [
        (Niri::Normal, Transform::Normal),
        (Niri::_90, Transform::Rotate90),
        (Niri::_180, Transform::Rotate180),
        (Niri::_270, Transform::Rotate270),
        (Niri::Flipped, Transform::Flipped),
        (Niri::Flipped90, Transform::FlippedRotate90),
        (Niri::Flipped180, Transform::FlippedRotate180),
        (Niri::Flipped270, Transform::FlippedRotate270),
    ];
    for (niri, expected) in table {
        assert_eq!(map::transform(niri), expected);
    }
}

#[test]
fn outputs_map_modes_scale_position_and_are_sorted_by_name() {
    let all = outputs();
    let names: Vec<_> = all.iter().map(|output| output.name.as_str()).collect();
    assert_eq!(names, ["DP-1", "HDMI-A-1", "winit"]);

    let winit = &all[2];
    assert_eq!(
        winit.current,
        Mode {
            width: 1280,
            height: 800,
            refresh_millihertz: 60_000
        }
    );
    assert_eq!(winit.scale, 1.0);
    assert!(winit.enabled);

    let panel = &all[0];
    assert_eq!(panel.modes.len(), 2);
    assert_eq!(panel.current.refresh_millihertz, 59_997);
    assert_eq!(panel.scale, 2.0);
    assert_eq!(panel.position, Point { x: 1280, y: 0 });
    assert_eq!(
        (panel.make.as_str(), panel.model.as_str()),
        ("Dell", "U2720Q")
    );
}

#[test]
fn a_disabled_output_is_disabled_and_keeps_its_preferred_mode() {
    let all = outputs();
    let off = all.iter().find(|output| output.name == "HDMI-A-1").unwrap();
    assert!(!off.enabled);
    assert_eq!(off.current.width, 1920);
    assert_eq!(off.position, Point { x: 0, y: 0 });
}

#[test]
fn workspaces_map_ids_names_activity_and_their_windows() {
    let workspaces = map::workspaces(&niri_workspaces(), &niri_windows());
    let ids: Vec<_> = workspaces.iter().map(|workspace| workspace.id).collect();
    assert_eq!(ids, [WorkspaceId(1), WorkspaceId(2), WorkspaceId(3)]);

    let main = &workspaces[0];
    assert_eq!(main.name.as_deref(), Some("main"));
    assert_eq!(main.output.as_deref(), Some("winit"));
    assert!(main.active);
    assert_eq!(
        main.windows,
        [WindowId(10), WindowId(11)],
        "tiled first, then floating"
    );

    assert_eq!(workspaces[1].name, None);
    assert!(!workspaces[1].active);
    assert!(workspaces[1].windows.is_empty());
    assert_eq!(workspaces[2].output, None);
}

#[test]
fn windows_map_state_geometry_and_output_of_their_workspace() {
    let windows = map::windows(&niri_windows(), &niri_workspaces());
    let ids: Vec<_> = windows.iter().map(|window| window.id).collect();
    assert_eq!(ids, [WindowId(10), WindowId(11), WindowId(12)]);

    let shell = &windows[0];
    assert_eq!(shell.app_id.as_deref(), Some("Alacritty"));
    assert_eq!(shell.title.as_deref(), Some("shell"));
    assert_eq!(shell.workspace, Some(WorkspaceId(1)));
    assert_eq!(shell.output.as_deref(), Some("winit"));
    assert_eq!(shell.pid, Some(4100));
    assert!(shell.state.focused);
    assert!(!shell.state.floating);
    assert_eq!(
        shell.geometry,
        Some(Rect {
            x: 0,
            y: 0,
            width: 640,
            height: 800
        })
    );

    let notes = &windows[1];
    assert!(notes.state.floating && notes.state.urgent && !notes.state.focused);
    assert_eq!(
        notes.geometry,
        Some(Rect {
            x: 100,
            y: 51,
            width: 400,
            height: 300
        })
    );

    let orphan = &windows[2];
    assert_eq!(
        (orphan.workspace, orphan.output.clone(), orphan.geometry),
        (None, None, None)
    );
    assert_eq!(
        (orphan.app_id.clone(), orphan.title.clone(), orphan.pid),
        (None, None, None)
    );
}

#[test]
fn niri_has_no_fullscreen_flag_so_the_model_says_not_fullscreen() {
    let windows = map::windows(&niri_windows(), &niri_workspaces());
    assert!(windows.iter().all(|window| !window.state.fullscreen));
}

/// M9 T85: the bar numbers a workspace by its place on its output as niri counts it (`idx`), and niri's ids
/// say nothing of that place: a workspace moved up keeps its id. The record carries the place, and the list
/// is in the order of the places, output by output.
#[test]
fn workspaces_carry_their_place_on_the_output_and_come_in_that_order() {
    let mut niri = niri_workspaces();
    for workspace in &mut niri {
        match workspace.id {
            1 => workspace.idx = 2,
            2 => workspace.idx = 1,
            _ => {}
        }
    }
    let workspaces = map::workspaces(&niri, &niri_windows());
    let seen: Vec<_> = workspaces
        .iter()
        .map(|workspace| (workspace.id, workspace.index))
        .collect();
    assert_eq!(
        seen,
        [
            (WorkspaceId(2), 1),
            (WorkspaceId(1), 2),
            (WorkspaceId(3), 1)
        ],
        "by output (one without an output last), then by place"
    );
}
