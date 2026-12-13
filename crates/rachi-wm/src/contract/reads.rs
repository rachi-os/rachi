//! Group 1: what is read and what is announced.

use rachi_caps::wm;

use super::Fixture;
use super::watch::{Watch, window_now, windows_now, workspaces_now};
use crate::model::{FocusTarget, WindowAction, WmEvent};

const APP: &str = "rachi.contract";

pub(super) fn workspaces_and_windows_are_listed(fixture: &dyn Fixture) {
    let case = "workspaces_and_windows_are_listed";
    let compositor = fixture.compositor();
    let outputs = compositor.outputs().expect("the outputs are read");
    assert!(!outputs.is_empty(), "{case}: an output is listed");
    let id = fixture.spawn_window(APP, "listed");
    let workspaces = workspaces_now(fixture, case);
    let windows = windows_now(fixture, case);
    assert!(!workspaces.is_empty(), "{case}: a workspace is listed");
    let ids: Vec<_> = workspaces.iter().map(|workspace| workspace.id).collect();
    for (index, workspace) in workspaces.iter().enumerate() {
        assert!(
            !ids[..index].contains(&workspace.id),
            "{case}: a workspace is listed once"
        );
    }
    for window in &windows {
        if let Some(workspace) = window.workspace {
            assert!(ids.contains(&workspace), "{case}: {window:?} is placed");
        }
    }
    let own = windows
        .iter()
        .find(|window| window.id == id)
        .unwrap_or_else(|| panic!("{case}: the window of the case is listed"));
    assert_eq!(own.app_id.as_deref(), Some(APP), "{case}");
    let home = own
        .workspace
        .unwrap_or_else(|| panic!("{case}: the window is on a workspace"));
    let listed_there = workspaces
        .iter()
        .find(|workspace| workspace.id == home)
        .unwrap_or_else(|| panic!("{case}: the workspace of the window is listed"));
    assert!(listed_there.windows.contains(&id), "{case}");
    fixture.close_window(id);
}

pub(super) fn a_spawned_window_is_listed_and_opens_an_event(fixture: &dyn Fixture) {
    let case = "a_spawned_window_is_listed_and_opens_an_event";
    let watch = Watch::open(fixture, case);
    let id = fixture.spawn_window(APP, "opened");
    let event = watch.wait_for(
        case,
        |event| matches!(event, WmEvent::WindowOpened { window } if window.id == id),
    );
    let WmEvent::WindowOpened { window } = event else {
        unreachable!("{case}: the wanted event is an opening");
    };
    assert_eq!(window.app_id.as_deref(), Some(APP), "{case}");
    assert!(window_now(fixture, id, case).is_some(), "{case}: listed");
    fixture.close_window(id);
}

pub(super) fn closing_a_window_sends_closed(fixture: &dyn Fixture) {
    let case = "closing_a_window_sends_closed";
    let id = fixture.spawn_window(APP, "closed");
    let watch = Watch::open(fixture, case);
    fixture.close_window(id);
    watch.wait_for(
        case,
        |event| matches!(event, WmEvent::WindowClosed { id: closed } if *closed == id),
    );
    assert!(window_now(fixture, id, case).is_none(), "{case}: gone");
}

/// The state read at the subscription holds what was before it, the events
/// bring what is after it, and together they miss nothing.
pub(super) fn subscribe_gives_state_then_events(fixture: &dyn Fixture) {
    let case = "subscribe_gives_state_then_events";
    let before = fixture.spawn_window(APP, "before");
    let watch = Watch::open(fixture, case);
    assert!(
        watch.windows.iter().any(|window| window.id == before),
        "{case}: the state read first has the window made before the subscription"
    );
    let after = fixture.spawn_window(APP, "after");
    assert!(
        watch.windows.iter().all(|window| window.id != after),
        "{case}: the state read first is a state of its moment"
    );
    watch.wait_for(
        case,
        |event| matches!(event, WmEvent::WindowOpened { window } if window.id == after),
    );
    fixture.close_window(after);
    fixture.close_window(before);
}

pub(super) fn focus_moves_focus_and_sends_event(fixture: &dyn Fixture) {
    let case = "focus_moves_focus_and_sends_event";
    let first = fixture.spawn_window(APP, "first");
    let second = fixture.spawn_window(APP, "second");
    let watch = Watch::open(fixture, case);
    fixture
        .compositor()
        .focus(FocusTarget::Window(first))
        .unwrap_or_else(|error| panic!("{case}: the focus moves: {error:?}"));
    watch.wait_for(
        case,
        |event| matches!(event, WmEvent::WindowFocused { id: Some(focused) } if *focused == first),
    );
    let focused: Vec<_> = windows_now(fixture, case)
        .into_iter()
        .filter(|window| window.state.focused)
        .map(|window| window.id)
        .collect();
    assert_eq!(focused, vec![first], "{case}: one window has the focus");
    fixture.close_window(second);
    fixture.close_window(first);
}

/// Needs `wm.window_actions`; without it the refusal is the business of
/// `window_action_without_cap_is_code_6_or_applies`.
pub(super) fn window_action_close_and_move_to_workspace(fixture: &dyn Fixture) {
    let case = "window_action_close_and_move_to_workspace";
    if !fixture.has(wm::WINDOW_ACTIONS) {
        return;
    }
    let compositor = fixture.compositor();
    let id = fixture.spawn_window(APP, "acted on");
    let home = window_now(fixture, id, case)
        .and_then(|window| window.workspace)
        .unwrap_or_else(|| panic!("{case}: the window is on a workspace"));
    let other = workspaces_now(fixture, case)
        .into_iter()
        .map(|workspace| workspace.id)
        .find(|workspace| *workspace != home);
    let watch = Watch::open(fixture, case);
    if let Some(target) = other {
        compositor
            .window_action(id, WindowAction::MoveToWorkspace { workspace: target })
            .unwrap_or_else(|error| panic!("{case}: the window moves: {error:?}"));
        watch.wait_for(case, |event| {
            matches!(event, WmEvent::WindowMoved { window }
                if window.id == id && window.workspace == Some(target))
        });
        let moved = window_now(fixture, id, case).map(|window| window.workspace);
        assert_eq!(moved, Some(Some(target)), "{case}: the window is there");
    }
    compositor
        .window_action(id, WindowAction::Close)
        .unwrap_or_else(|error| panic!("{case}: the window closes: {error:?}"));
    watch.wait_for(
        case,
        |event| matches!(event, WmEvent::WindowClosed { id: closed } if *closed == id),
    );
    assert!(window_now(fixture, id, case).is_none(), "{case}: gone");
}
