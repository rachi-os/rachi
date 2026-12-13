//! Group 2: both branches of a capability, and the version of the contract.
//! A case asks the fixture whether the capability is claimed and expects
//! code 6 without it, the effect with it.

use std::time::{Duration, Instant};

use rachi_caps::Cap;
use rachi_caps::wm;

use super::Fixture;
use super::watch::{Watch, assert_code_6, window_now, windows_now, workspaces_now};
use crate::compositor::{CONTRACT_VERSION, check_contract};
use crate::model::{
    FocusTarget, LayoutMode, LayoutOpts, Rect, TilingVariant, WindowAction, WindowId, WmEvent,
    WorkspaceId,
};

const APP: &str = "rachi.contract";
const PRIVATE_TITLE: &str = "rachi-contract-private-title-4f9c1";

/// A workspace without windows when there is one, so that a layout set by a
/// case disturbs nobody's windows.
fn quiet_workspace(fixture: &dyn Fixture, case: &str) -> WorkspaceId {
    let workspaces = workspaces_now(fixture, case);
    workspaces
        .iter()
        .find(|workspace| workspace.windows.is_empty())
        .or_else(|| workspaces.first())
        .unwrap_or_else(|| panic!("{case}: a workspace is listed"))
        .id
}

fn mode_cap(mode: LayoutMode) -> Cap {
    match mode {
        LayoutMode::Scrolling => wm::LAYOUT_SCROLLING,
        LayoutMode::Tiling => wm::LAYOUT_TILING,
        LayoutMode::Floating => wm::LAYOUT_FLOATING,
    }
}

/// Scrolling is last: it is what niri starts with.
pub(super) fn apply_layout_without_cap_is_code_6_with_cap_applies(fixture: &dyn Fixture) {
    let case = "apply_layout_without_cap_is_code_6_with_cap_applies";
    let compositor = fixture.compositor();
    let workspace = quiet_workspace(fixture, case);
    for mode in [
        LayoutMode::Tiling,
        LayoutMode::Floating,
        LayoutMode::Scrolling,
    ] {
        if fixture.has(mode_cap(mode)) {
            let watch = Watch::open(fixture, case);
            compositor
                .apply_layout(workspace, mode, &LayoutOpts::default())
                .unwrap_or_else(|error| panic!("{case}: {mode:?} applies: {error:?}"));
            watch.wait_for(case, |event| {
                matches!(event, WmEvent::LayoutChanged { workspace: changed, mode: set }
                    if *changed == workspace && *set == mode)
            });
        } else {
            assert_code_6(
                compositor.apply_layout(workspace, mode, &LayoutOpts::default()),
                case,
            );
        }
    }
}

/// A field the compositor lacks is refused, never ignored: `columns` where
/// there is no scrolling, the dwindle variant where there is no
/// `layout.dwindle`.
pub(super) fn unsupported_layout_opts_are_code_6(fixture: &dyn Fixture) {
    let case = "unsupported_layout_opts_are_code_6";
    let compositor = fixture.compositor();
    let workspace = quiet_workspace(fixture, case);
    if !fixture.has(wm::LAYOUT_TILING) {
        return;
    }
    if !fixture.has(wm::LAYOUT_SCROLLING) {
        let opts = LayoutOpts {
            columns: Some(2),
            ..LayoutOpts::default()
        };
        assert_code_6(
            compositor.apply_layout(workspace, LayoutMode::Tiling, &opts),
            case,
        );
    }
    let dwindle = LayoutOpts {
        variant: Some(TilingVariant::Dwindle),
        ..LayoutOpts::default()
    };
    let answer = compositor.apply_layout(workspace, LayoutMode::Tiling, &dwindle);
    if fixture.has(wm::LAYOUT_DWINDLE) {
        answer.unwrap_or_else(|error| panic!("{case}: dwindle applies: {error:?}"));
    } else {
        assert_code_6(answer, case);
    }
    let master_stack = LayoutOpts {
        variant: Some(TilingVariant::MasterStack),
        ..LayoutOpts::default()
    };
    compositor
        .apply_layout(workspace, LayoutMode::Tiling, &master_stack)
        .unwrap_or_else(|error| panic!("{case}: master-stack applies: {error:?}"));
}

/// Without `wm.window_actions` every action is code 6 and the window stays
/// as it was; with it, `float` toggles and toggles back. An action that needs
/// a capability of its own (always-on-top, pip, scratchpad) is code 6 where
/// that capability is not claimed and is accepted where it is.
/// A floating window moves to the asked position; a tiled one is
/// `input.invalid`; without `wm.window_actions` it is code 6.
pub(super) fn move_floating_moves_a_floating_window(fixture: &dyn Fixture) {
    let case = "move_floating_moves_a_floating_window";
    let compositor = fixture.compositor();
    let id = fixture.spawn_window(APP, "moved");
    let target = WindowAction::MoveFloating { x: 40, y: 60 };
    if !fixture.has(wm::WINDOW_ACTIONS) {
        assert_code_6(compositor.window_action(id, target), case);
        fixture.close_window(id);
        return;
    }
    let floating = |wanted: bool| {
        let current = window_now(fixture, id, case).map(|window| window.state.floating);
        if current != Some(wanted) {
            compositor
                .window_action(id, WindowAction::Float)
                .unwrap_or_else(|error| panic!("{case}: float toggles: {error:?}"));
        }
    };
    floating(false);
    let refused = compositor
        .window_action(id, target.clone())
        .expect_err("a tiled window does not move");
    assert_eq!(refused.id(), "input.invalid", "{case}: {refused:?}");
    floating(true);
    compositor
        .window_action(id, target)
        .unwrap_or_else(|error| panic!("{case}: a floating window moves: {error:?}"));
    let place = window_now(fixture, id, case)
        .and_then(|window| window.geometry)
        .map(|rect| (rect.x, rect.y));
    assert_eq!(
        place,
        Some((40, 60)),
        "{case}: the window is where it was sent"
    );
    fixture.close_window(id);
}

/// The window with `id` read until `wanted` holds of its place, for
/// compositors that settle a layout change a moment after the answer.
fn place_when(
    fixture: &dyn Fixture,
    id: WindowId,
    case: &str,
    wanted: impl Fn(&Rect) -> bool,
) -> Rect {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut brought_into_view = false;
    loop {
        let place = window_now(fixture, id, case).and_then(|window| window.geometry);
        match place {
            Some(rect) if wanted(&rect) => return rect,
            _ if Instant::now() >= deadline => {
                let windows = windows_now(fixture, case);
                panic!(
                    "{case}: window {} did not get the wanted place: {place:?}; windows: {windows:?}",
                    id.0
                )
            }
            None if !brought_into_view => {
                // A compositor reports no place for a window scrolled out of
                // its view; focusing it scrolls it back in.
                brought_into_view = true;
                let _ = fixture.compositor().focus(FocusTarget::Window(id));
            }
            _ => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

fn make_tiled(fixture: &dyn Fixture, id: WindowId, case: &str) {
    if window_now(fixture, id, case).is_some_and(|window| window.state.floating) {
        fixture
            .compositor()
            .window_action(id, WindowAction::Float)
            .unwrap_or_else(|error| panic!("{case}: float toggles: {error:?}"));
    }
}

/// The column actions of a tiled window. Without `wm.window_actions` they
/// are code 6; with it: the second window joins the column of the first
/// (same left edge, lower), a column is as wide and a window as high as the
/// share asked (compared between two shares, not against pixels, since gaps
/// and borders differ), and a second consume-or-expel puts it out again, in a column of its own on the left of the first. A
/// floating window has no column: `input.invalid`.
pub(super) fn column_actions_arrange_tiled_windows(fixture: &dyn Fixture) {
    let case = "column_actions_arrange_tiled_windows";
    let compositor = fixture.compositor();
    let first = fixture.spawn_window(APP, "column one");
    let second = fixture.spawn_window(APP, "column two");
    if !fixture.has(wm::WINDOW_ACTIONS) {
        for action in [
            WindowAction::ConsumeOrExpelLeft,
            WindowAction::SetColumnWidth { proportion: 0.5 },
            WindowAction::SetWindowHeight { proportion: 0.5 },
        ] {
            assert_code_6(compositor.window_action(first, action), case);
        }
        fixture.close_window(first);
        fixture.close_window(second);
        return;
    }
    make_tiled(fixture, first, case);
    make_tiled(fixture, second, case);
    let act = |id: WindowId, action: WindowAction| {
        compositor
            .window_action(id, action.clone())
            .unwrap_or_else(|error| panic!("{case}: {action:?} applies: {error:?}"));
    };
    let left_edge = place_when(fixture, first, case, |_| true).x;
    act(second, WindowAction::ConsumeOrExpelLeft);
    let joined = place_when(fixture, second, case, |rect| rect.x == left_edge);
    let above = place_when(fixture, first, case, |rect| rect.y < joined.y);
    assert_eq!(above.x, joined.x, "{case}: both are in one column");
    act(first, WindowAction::SetColumnWidth { proportion: 0.3 });
    let narrow = place_when(fixture, first, case, |_| true).width;
    act(first, WindowAction::SetColumnWidth { proportion: 0.7 });
    place_when(fixture, first, case, |rect| rect.width > narrow);
    act(first, WindowAction::SetWindowHeight { proportion: 0.3 });
    let low = place_when(fixture, first, case, |_| true).height;
    act(first, WindowAction::SetWindowHeight { proportion: 0.6 });
    place_when(fixture, first, case, |rect| rect.height > low);
    act(second, WindowAction::ConsumeOrExpelLeft);
    let expelled = place_when(fixture, second, case, |rect| rect.y == above.y);
    place_when(fixture, first, case, |rect| rect.x > expelled.x);
    for bad in [0.0, 1.5] {
        let refused = compositor
            .window_action(first, WindowAction::SetColumnWidth { proportion: bad })
            .expect_err("a share outside (0, 1] is refused");
        assert_eq!(refused.id(), "input.invalid", "{case}: {refused:?}");
    }
    act(second, WindowAction::Float);
    let refused = compositor
        .window_action(second, WindowAction::ConsumeOrExpelLeft)
        .expect_err("a floating window has no column");
    assert_eq!(refused.id(), "input.invalid", "{case}: {refused:?}");
    fixture.close_window(first);
    fixture.close_window(second);
}

pub(super) fn window_action_without_cap_is_code_6_or_applies(fixture: &dyn Fixture) {
    let case = "window_action_without_cap_is_code_6_or_applies";
    let compositor = fixture.compositor();
    let id = fixture.spawn_window(APP, "acted on");
    let before = window_now(fixture, id, case)
        .unwrap_or_else(|| panic!("{case}: the window is listed"))
        .state;
    if fixture.has(wm::WINDOW_ACTIONS) {
        compositor
            .window_action(id, WindowAction::Float)
            .unwrap_or_else(|error| panic!("{case}: float applies: {error:?}"));
        let toggled = window_now(fixture, id, case).map(|window| window.state.floating);
        assert_eq!(toggled, Some(!before.floating), "{case}: float toggles");
        compositor
            .window_action(id, WindowAction::Float)
            .unwrap_or_else(|error| panic!("{case}: float toggles back: {error:?}"));
    } else {
        for action in [
            WindowAction::Float,
            WindowAction::Fullscreen,
            WindowAction::Close,
        ] {
            assert_code_6(compositor.window_action(id, action), case);
        }
        let after = window_now(fixture, id, case).map(|window| window.state);
        assert_eq!(after, Some(before), "{case}: the window is as it was");
    }
    for (action, cap) in [
        (WindowAction::AlwaysOnTop, wm::ALWAYS_ON_TOP),
        (WindowAction::Pip, wm::PIP),
        (WindowAction::Scratchpad, wm::SCRATCHPAD),
    ] {
        if fixture.has(wm::WINDOW_ACTIONS) && !fixture.has(cap) {
            assert_code_6(compositor.window_action(id, action), case);
        }
    }
    fixture.close_window(id);
}

/// A saved session has the app of a window and no title; without
/// `wm.session_restore` saving and restoring are code 6. A restore with the
/// capability is not run here: it would open windows nobody asked for.
pub(super) fn session_save_restore_without_titles(fixture: &dyn Fixture) {
    let case = "session_save_restore_without_titles";
    let compositor = fixture.compositor();
    let id = fixture.spawn_window(APP, PRIVATE_TITLE);
    if fixture.has(wm::SESSION_RESTORE) {
        let session = compositor
            .save_session()
            .unwrap_or_else(|error| panic!("{case}: the session is saved: {error:?}"));
        assert!(
            session.windows.iter().any(|window| window.app_id == APP),
            "{case}: the app of the window is saved"
        );
        let json = serde_json::to_string(&session).expect("a session is JSON");
        assert!(!json.contains(PRIVATE_TITLE), "{case}: no title is saved");
    } else {
        assert_code_6(compositor.save_session(), case);
        let empty = crate::session::WindowSession {
            schema_version: 1,
            windows: Vec::new(),
        };
        assert_code_6(compositor.restore_session(&empty), case);
    }
    fixture.close_window(id);
}

pub(super) fn contract_version_is_stable(fixture: &dyn Fixture) {
    let case = "contract_version_is_stable";
    let compositor = fixture.compositor();
    assert_eq!(
        CONTRACT_VERSION, 1,
        "{case}: a new version is a deliberate change of the wm.* topics"
    );
    assert_eq!(compositor.contract(), CONTRACT_VERSION, "{case}");
    assert_eq!(compositor.contract(), compositor.contract(), "{case}");
    assert_eq!(compositor.ensure_contract(), Ok(()), "{case}");
    assert_code_6(
        check_contract(&compositor.module(), CONTRACT_VERSION + 1),
        case,
    );
}
