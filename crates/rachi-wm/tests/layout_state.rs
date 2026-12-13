//! The pure layout model: events in, actions out, no compositor (04.3).

use proptest::prelude::*;
use rachi_wm::layout::{
    Action, CASCADE_ORIGIN, CASCADE_STEP, DEFAULT_WINDOW_SIZE, Decision, JOURNAL_CAPACITY, State,
    on_event,
};
use rachi_wm::{
    LayoutMode, Mode, Output, Point, Rect, Transform, Window, WindowId, WindowState, WmEvent,
    WorkspaceId,
};

const WORKSPACE: WorkspaceId = WorkspaceId(1);

fn window(id: u64, app_id: Option<&str>) -> Window {
    Window {
        id: WindowId(id),
        app_id: app_id.map(str::to_owned),
        title: None,
        workspace: Some(WORKSPACE),
        output: Some("out".into()),
        geometry: None,
        state: WindowState::default(),
        pid: None,
    }
}

fn opened(id: u64, app_id: Option<&str>) -> WmEvent {
    WmEvent::WindowOpened {
        window: window(id, app_id),
    }
}

fn output(width: u32, height: u32) -> WmEvent {
    let mode = Mode {
        width,
        height,
        refresh_millihertz: 60_000,
    };
    WmEvent::OutputsChanged {
        outputs: vec![Output {
            name: "out".into(),
            make: String::new(),
            model: String::new(),
            modes: vec![mode],
            current: mode,
            scale: 1.0,
            transform: Transform::Normal,
            position: Point { x: 0, y: 0 },
            enabled: true,
        }],
    }
}

fn moves(decisions: &[Decision]) -> Vec<(u64, i32, i32)> {
    decisions
        .iter()
        .filter_map(|decision| match &decision.action {
            Action::MoveFloating { window, x, y } => Some((window.0, *x, *y)),
            Action::SetFloating { .. } | Action::Tile(_) => None,
        })
        .collect()
}

#[test]
fn floating_new_windows_cascade_by_the_step() {
    let mut state = State::new(LayoutMode::Floating);
    let mut seen = Vec::new();
    for id in 1..=3 {
        seen.extend(moves(&on_event(&mut state, opened(id, None))));
    }
    let (x0, y0) = (CASCADE_ORIGIN.x, CASCADE_ORIGIN.y);
    let (dx, dy) = (CASCADE_STEP.x, CASCADE_STEP.y);
    assert_eq!(
        seen,
        vec![
            (1, x0, y0),
            (2, x0 + dx, y0 + dy),
            (3, x0 + 2 * dx, y0 + 2 * dy)
        ]
    );
}

#[test]
fn floating_cascade_wraps_within_the_output() {
    let mut state = State::new(LayoutMode::Floating);
    on_event(&mut state, output(800, 600));
    for id in 1..=200 {
        for (_, x, y) in moves(&on_event(&mut state, opened(id, None))) {
            assert!(x >= 0 && y >= 0);
            assert!(x + DEFAULT_WINDOW_SIZE.0 <= 800, "x {x}");
            assert!(y + DEFAULT_WINDOW_SIZE.1 <= 600, "y {y}");
        }
    }
    let mut again = State::new(LayoutMode::Floating);
    let last = (1..=200)
        .flat_map(|id| moves(&on_event(&mut again, opened(id, None))))
        .map(|(_, x, y)| (x, y))
        .collect::<Vec<_>>();
    assert!(last.contains(&(CASCADE_ORIGIN.x, CASCADE_ORIGIN.y)));
    assert!(
        last.iter()
            .filter(|&&place| place == (CASCADE_ORIGIN.x, CASCADE_ORIGIN.y))
            .count()
            > 1
    );
}

#[test]
fn remembered_position_wins_over_cascade() {
    let mut state = State::new(LayoutMode::Floating);
    on_event(&mut state, opened(1, Some("term")));
    let mut dragged = window(1, Some("term"));
    dragged.state.floating = true;
    dragged.geometry = Some(Rect {
        x: 333,
        y: 222,
        width: 400,
        height: 300,
    });
    on_event(&mut state, WmEvent::WindowMoved { window: dragged });
    on_event(&mut state, WmEvent::WindowClosed { id: WindowId(1) });

    on_event(&mut state, opened(2, Some("other")));
    let actions = on_event(&mut state, opened(3, Some("term")));
    assert_eq!(moves(&actions), vec![(3, 333, 222)]);
    let next = on_event(&mut state, opened(4, Some("other")));
    let (_, x, y) = moves(&next)[0];
    assert_eq!(
        (x, y),
        (
            CASCADE_ORIGIN.x + 2 * CASCADE_STEP.x,
            CASCADE_ORIGIN.y + 2 * CASCADE_STEP.y
        ),
        "a remembered placement does not advance the cascade"
    );
}

#[test]
fn journal_names_the_event_for_each_action() {
    let mut state = State::new(LayoutMode::Floating);
    let first = on_event(&mut state, opened(1, None));
    on_event(&mut state, opened(2, None));
    let mut dragged = window(3, Some("foot"));
    dragged.state.floating = true;
    dragged.geometry = Some(Rect {
        x: 10,
        y: 20,
        width: 100,
        height: 100,
    });
    on_event(&mut state, WmEvent::WindowMoved { window: dragged });
    on_event(&mut state, opened(4, Some("foot")));

    let entries: Vec<_> = state.journal().entries().collect();
    assert_eq!(
        entries.len(),
        6,
        "float + move for two cascaded, float + move for foot"
    );
    assert!(entries.iter().all(|entry| entry.event == "window-opened"));
    assert_eq!(
        entries
            .iter()
            .map(|entry| entry.sequence)
            .collect::<Vec<_>>(),
        (0..6).collect::<Vec<_>>()
    );
    assert_eq!(first[1].reason, entries[1].decision.reason);
    assert_eq!(
        entries[1].decision.reason,
        "window 1 opened on workspace 1 in floating: cascade step 0"
    );
    assert!(entries[3].decision.reason.ends_with("cascade step 1"));
    assert!(
        entries[5]
            .decision
            .reason
            .ends_with("remembered position for app_id foot")
    );
    assert!(entries[0].decision.reason.contains("window 1"));
}

#[test]
fn the_journal_is_bounded() {
    let mut state = State::new(LayoutMode::Floating);
    for id in 1..=(JOURNAL_CAPACITY as u64 + 50) {
        on_event(&mut state, opened(id, None));
    }
    assert_eq!(state.journal().len(), JOURNAL_CAPACITY);
    let oldest = state.journal().entries().next().unwrap();
    assert!(oldest.sequence > 0, "the oldest entries dropped first");
}

#[test]
fn a_moved_window_marks_the_positions_changed_once() {
    let mut state = State::new(LayoutMode::Floating);
    let mut dragged = window(1, Some("foot"));
    dragged.state.floating = true;
    dragged.geometry = Some(Rect {
        x: 5,
        y: 6,
        width: 1,
        height: 1,
    });
    on_event(
        &mut state,
        WmEvent::WindowMoved {
            window: dragged.clone(),
        },
    );
    assert!(state.take_positions_changed());
    on_event(&mut state, WmEvent::WindowMoved { window: dragged });
    assert!(
        !state.take_positions_changed(),
        "the same place is no change"
    );
}

#[test]
fn a_window_seen_twice_is_placed_once() {
    let mut state = State::new(LayoutMode::Floating);
    assert!(!on_event(&mut state, opened(1, None)).is_empty());
    assert!(on_event(&mut state, opened(1, None)).is_empty());
}

#[test]
fn layout_changed_switches_the_mode_of_the_workspace() {
    let mut state = State::new(LayoutMode::Scrolling);
    assert!(on_event(&mut state, opened(1, None)).is_empty());
    on_event(
        &mut state,
        WmEvent::LayoutChanged {
            workspace: WORKSPACE,
            mode: LayoutMode::Floating,
        },
    );
    assert!(!on_event(&mut state, opened(2, None)).is_empty());
}

fn event_strategy() -> impl Strategy<Value = WmEvent> {
    prop_oneof![
        (1u64..40, proptest::option::of("[a-c]")).prop_map(|(id, app)| opened(id, app.as_deref())),
        (1u64..40).prop_map(|id| WmEvent::WindowClosed { id: WindowId(id) }),
        (200u32..4000, 200u32..3000).prop_map(|(width, height)| output(width, height)),
        Just(WmEvent::ConfigReloaded),
    ]
}

proptest! {
    #[test]
    fn in_floating_every_new_window_is_floating(
        events in proptest::collection::vec(event_strategy(), 0..60)
    ) {
        let mut state = State::new(LayoutMode::Floating);
        let mut known = std::collections::BTreeSet::new();
        for event in events {
            let fresh = match &event {
                WmEvent::WindowOpened { window } => known.insert(window.id).then_some(window.id),
                WmEvent::WindowClosed { id } => { known.remove(id); None }
                _ => None,
            };
            let actions = on_event(&mut state, event);
            if let Some(id) = fresh {
                let floated = Action::SetFloating { window: id, floating: true };
                prop_assert!(actions.iter().any(|decision| decision.action == floated));
                prop_assert_eq!(moves(&actions).len(), 1);
            } else {
                prop_assert!(actions.is_empty());
            }
        }
    }

    #[test]
    fn in_scrolling_there_are_no_actions(
        events in proptest::collection::vec(event_strategy(), 0..60)
    ) {
        let mut state = State::new(LayoutMode::Scrolling);
        for event in events {
            prop_assert!(on_event(&mut state, event).is_empty());
        }
    }
}
