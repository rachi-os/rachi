//! The fake niri answers every request the bridge sends; never the host's niri.

use niri_ipc::socket::Socket;
use niri_ipc::{Action, Event, OutputAction, Request, Response, WorkspaceReferenceArg};
use rachi_niri_bridge::fake::FakeNiri;
use rachi_niri_bridge::{NiriCompositor, NiriSocket};
use rachi_wm::{FocusTarget, WindowAction, WindowId, WorkspaceId};

fn reply(fake: &FakeNiri, request: Request) -> Result<Response, String> {
    Socket::connect_to(fake.socket_path())
        .unwrap()
        .send(request)
        .unwrap()
}

fn action(fake: &FakeNiri, action: Action) -> Result<Response, String> {
    reply(fake, Request::Action(action))
}

fn compositor(fake: &FakeNiri) -> NiriCompositor {
    NiriCompositor::new(NiriSocket::at(fake.socket_path()))
}

#[test]
fn the_reads_answer_through_the_bridge_code() {
    let fake = FakeNiri::start().unwrap();
    let niri = compositor(&fake);
    assert!(niri.version().unwrap().contains("fake"));
    let outputs = niri.outputs().unwrap();
    assert_eq!(outputs.len(), 1);
    assert!(outputs[0].enabled);
    assert_eq!(niri.workspaces().unwrap().len(), 2);
    assert!(niri.windows().unwrap().is_empty());
}

#[test]
fn a_spawned_window_is_listed_on_the_active_workspace_and_focused() {
    let fake = FakeNiri::start().unwrap();
    let niri = compositor(&fake);
    let id = fake.spawn_window("app", "title");
    let windows = niri.windows().unwrap();
    assert_eq!(windows.len(), 1);
    assert_eq!(windows[0].id, WindowId(id));
    assert_eq!(windows[0].app_id.as_deref(), Some("app"));
    assert!(windows[0].state.focused);
    assert!(windows[0].geometry.is_some());
    let home = windows[0].workspace.unwrap();
    let workspaces = niri.workspaces().unwrap();
    let listed = workspaces.iter().find(|each| each.id == home).unwrap();
    assert_eq!(listed.windows, vec![WindowId(id)]);
    fake.close_window(id);
    assert!(niri.windows().unwrap().is_empty());
}

#[test]
fn the_event_stream_gives_the_state_then_every_change() {
    let fake = FakeNiri::start().unwrap();
    let before = fake.spawn_window("app", "before");
    let mut next = NiriSocket::at(fake.socket_path()).events().unwrap();
    assert!(
        matches!(next().unwrap(), Event::WorkspacesChanged { workspaces } if workspaces.len() == 2)
    );
    assert!(matches!(next().unwrap(), Event::WindowsChanged { windows } if windows.len() == 1));
    let after = fake.spawn_window("app", "after");
    assert!(
        matches!(next().unwrap(), Event::WindowOpenedOrChanged { window } if window.id == after)
    );
    assert!(matches!(next().unwrap(), Event::WindowFocusChanged { id } if id == Some(after)));
    fake.close_window(after);
    assert!(matches!(next().unwrap(), Event::WindowClosed { id } if id == after));
    assert!(matches!(
        next().unwrap(),
        Event::WindowFocusChanged { id: None }
    ));
    assert_eq!(fake.window_ids(), vec![before]);
}

#[test]
fn focus_close_move_and_float_change_the_model() {
    let fake = FakeNiri::start().unwrap();
    let niri = compositor(&fake);
    let first = fake.spawn_window("app", "first");
    let second = fake.spawn_window("app", "second");
    niri.focus(&FocusTarget::Window(WindowId(first))).unwrap();
    let focused: Vec<_> = niri
        .windows()
        .unwrap()
        .into_iter()
        .filter(|window| window.state.focused)
        .map(|window| window.id)
        .collect();
    assert_eq!(focused, vec![WindowId(first)]);
    niri.window_action(WindowId(first), &WindowAction::Float)
        .unwrap();
    assert!(niri.windows().unwrap()[0].state.floating);
    niri.window_action(
        WindowId(first),
        &WindowAction::MoveToWorkspace {
            workspace: WorkspaceId(2),
        },
    )
    .unwrap();
    let moved = niri.windows().unwrap();
    assert_eq!(moved[0].workspace, Some(WorkspaceId(2)));
    niri.window_action(WindowId(second), &WindowAction::Close)
        .unwrap();
    assert_eq!(fake.window_ids(), vec![first]);
}

#[test]
fn an_unknown_window_id_is_handled_and_changes_nothing() {
    let fake = FakeNiri::start().unwrap();
    let id = fake.spawn_window("app", "only");
    assert!(matches!(
        action(&fake, Action::FocusWindow { id: 999 }),
        Ok(Response::Handled)
    ));
    assert!(matches!(
        action(&fake, Action::CloseWindow { id: Some(999) }),
        Ok(Response::Handled)
    ));
    assert_eq!(fake.window_ids(), vec![id]);
}

#[test]
fn fullscreen_is_handled_and_shows_nothing() {
    let fake = FakeNiri::start().unwrap();
    let id = fake.spawn_window("app", "only");
    let before = reply(&fake, Request::Windows).unwrap();
    assert!(matches!(
        action(&fake, Action::FullscreenWindow { id: Some(id) }),
        Ok(Response::Handled)
    ));
    let after = reply(&fake, Request::Windows).unwrap();
    assert_eq!(format!("{before:?}"), format!("{after:?}"));
}

#[test]
fn reload_is_announced_on_the_stream() {
    let fake = FakeNiri::start().unwrap();
    let mut next = NiriSocket::at(fake.socket_path()).events().unwrap();
    next().unwrap();
    next().unwrap();
    compositor(&fake).reload().unwrap();
    assert!(matches!(
        next().unwrap(),
        Event::ConfigLoaded { failed: false }
    ));
}

#[test]
fn a_workspace_can_be_focused_by_id_and_a_bad_one_is_refused() {
    let fake = FakeNiri::start().unwrap();
    let niri = compositor(&fake);
    niri.focus(&FocusTarget::Workspace(WorkspaceId(2))).unwrap();
    let active: Vec<_> = niri
        .workspaces()
        .unwrap()
        .into_iter()
        .filter(|each| each.active)
        .map(|each| each.id)
        .collect();
    assert_eq!(active, vec![WorkspaceId(2)]);
    assert!(
        action(
            &fake,
            Action::FocusWorkspace {
                reference: WorkspaceReferenceArg::Id(77)
            }
        )
        .is_err()
    );
}

#[test]
fn an_output_request_is_answered_output_config_changed() {
    let fake = FakeNiri::start().unwrap();
    let answer = reply(
        &fake,
        Request::Output {
            output: "FAKE-1".to_owned(),
            action: OutputAction::Off,
        },
    );
    assert!(matches!(answer, Ok(Response::OutputConfigChanged(_))));
    assert!(!compositor(&fake).outputs().unwrap()[0].enabled);
}

#[test]
fn the_bridge_refuses_an_unknown_window_id_that_niri_would_accept() {
    let fake = FakeNiri::start().unwrap();
    let niri = compositor(&fake);
    let id = fake.spawn_window("app", "only");
    let unknown = WindowId(id + 100);
    let focus = niri.focus(&FocusTarget::Window(unknown)).unwrap_err();
    assert_eq!(focus.code(), rachi_agent::ExitCode::InvalidInput);
    let close = niri
        .window_action(unknown, &WindowAction::Close)
        .unwrap_err();
    assert_eq!(close.code(), rachi_agent::ExitCode::InvalidInput);
    assert_eq!(fake.window_ids(), vec![id]);
}

#[test]
fn set_outputs_takes_the_answer_niri_gives_to_an_output_request() {
    use rachi_wm::{OutputSetting, OutputsConfig};
    let fake = FakeNiri::start().unwrap();
    let niri = compositor(&fake);
    let setting = |name: &str| OutputSetting {
        name: name.to_owned(),
        mode: None,
        scale: Some(2.0),
        transform: None,
        position: None,
        enabled: None,
    };
    niri.set_outputs(&OutputsConfig {
        outputs: vec![setting("FAKE-1")],
    })
    .unwrap();
    assert_eq!(niri.outputs().unwrap()[0].scale, 2.0);
    let missing = niri
        .set_outputs(&OutputsConfig {
            outputs: vec![setting("NOPE-9")],
        })
        .unwrap_err();
    assert!(format!("{missing:?}").contains("NOPE-9"));
}
