//! Switching the mode of a workspace that has windows, on the compositor in
//! memory: nothing is lost, and what is left is what the mode holds.

use proptest::prelude::*;
use rachi_wm::layout::{DEFAULT_MASTER_RATIO, State, on_event};
use rachi_wm::{
    Compositor, LayoutMode, MemCompositor, Rect, Window, WindowId, WmEvent, WorkspaceId,
};
use rachi_wm_runtime::layout::apply::apply;

const MAIN: WorkspaceId = WorkspaceId(1);
const WIDTH: i32 = 1920;
const HEIGHT: i32 = 1080;

/// The layout model fed like the daemon feeds it, decisions applied at once.
struct Rig {
    mem: MemCompositor,
    state: State,
}

impl Rig {
    fn new(mode: LayoutMode) -> Self {
        let mem = MemCompositor::new();
        let mut state = State::new(mode);
        state.learn_workspaces(&mem.workspaces().unwrap());
        Self { mem, state }
    }

    fn feed(&mut self, event: WmEvent) {
        for decision in on_event(&mut self.state, event) {
            apply(&self.mem, &decision.action).unwrap_or_else(|error| {
                panic!("{:?} ({}): {error:?}", decision.action, decision.reason)
            });
        }
    }

    /// What the event stream of a live compositor tells between two steps.
    fn refresh(&mut self) {
        for window in self.mem.windows().unwrap() {
            self.feed(WmEvent::WindowMoved { window });
        }
    }

    fn open(&mut self) -> WindowId {
        let id = self.mem.spawn_window_on(MAIN, "app", "t");
        let window = self.window(id);
        self.feed(WmEvent::WindowOpened { window });
        id
    }

    fn close(&mut self, id: WindowId) {
        self.mem.close_window(id);
        self.feed(WmEvent::WindowClosed { id });
    }

    fn switch(&mut self, mode: LayoutMode) {
        self.refresh();
        self.feed(WmEvent::LayoutChanged {
            workspace: MAIN,
            mode,
        });
    }

    fn window(&self, id: WindowId) -> Window {
        self.mem
            .windows()
            .unwrap()
            .into_iter()
            .find(|window| window.id == id)
            .expect("the window is there")
    }

    fn windows(&self) -> Vec<Window> {
        self.mem.windows().unwrap()
    }
}

fn place(window: &Window) -> Rect {
    window.geometry.expect("a window has a place")
}

fn assert_tiling(windows: &[Window]) {
    assert!(
        windows.iter().all(|window| !window.state.floating),
        "{windows:?}"
    );
    let mut places: Vec<Rect> = windows.iter().map(place).collect();
    places.sort_by_key(|rect| (rect.x, rect.y));
    for rect in &places {
        assert!(rect.x >= 0 && rect.y >= 0, "{rect:?}");
        assert!(rect.x + rect.width as i32 <= WIDTH, "{rect:?}");
        assert!(rect.y + rect.height as i32 <= HEIGHT, "{rect:?}");
    }
    match places.as_slice() {
        [] => {}
        [only] => assert_eq!(only.width as i32, WIDTH),
        [master, stack @ ..] => {
            let master_width = (DEFAULT_MASTER_RATIO * f64::from(WIDTH)).round() as i32;
            assert_eq!(master.width as i32, master_width, "one master of the ratio");
            assert_eq!(master.x, 0);
            assert_eq!(master.height as i32, HEIGHT);
            assert!(
                stack.iter().all(|rect| rect.x == master_width),
                "one stack column"
            );
            let heights: Vec<i32> = stack.iter().map(|rect| rect.height as i32).collect();
            let (low, high) = (heights.iter().min().unwrap(), heights.iter().max().unwrap());
            assert!(high - low <= 1, "equal heights {heights:?}");
            assert!((heights.iter().sum::<i32>() - HEIGHT).abs() <= heights.len() as i32);
        }
    }
}

#[test]
fn mode_switch_keeps_every_window() {
    let mut rig = Rig::new(LayoutMode::Scrolling);
    let opened: Vec<WindowId> = (0..4).map(|_| rig.open()).collect();
    for mode in [
        LayoutMode::Tiling,
        LayoutMode::Floating,
        LayoutMode::Scrolling,
        LayoutMode::Floating,
        LayoutMode::Tiling,
        LayoutMode::Scrolling,
    ] {
        rig.switch(mode);
        let windows = rig.windows();
        let mut ids: Vec<WindowId> = windows.iter().map(|window| window.id).collect();
        ids.sort();
        assert_eq!(ids, opened, "every window is still there in {mode:?}");
        match mode {
            LayoutMode::Floating => assert!(windows.iter().all(|window| window.state.floating)),
            LayoutMode::Tiling => assert_tiling(&windows),
            LayoutMode::Scrolling => assert!(windows.iter().all(|window| !window.state.floating)),
        }
    }
}

#[test]
fn scrolling_leaves_the_widths_alone() {
    let mut rig = Rig::new(LayoutMode::Tiling);
    for _ in 0..3 {
        rig.open();
    }
    let before: Vec<Option<Rect>> = rig.windows().iter().map(|window| window.geometry).collect();
    rig.switch(LayoutMode::Scrolling);
    let after: Vec<Option<Rect>> = rig.windows().iter().map(|window| window.geometry).collect();
    assert_eq!(before, after);
}

#[test]
fn the_journal_says_why_a_switch_moved_a_window() {
    let mut rig = Rig::new(LayoutMode::Scrolling);
    rig.open();
    rig.switch(LayoutMode::Floating);
    let reasons: Vec<String> = rig
        .state
        .journal()
        .entries()
        .map(|entry| entry.decision.reason.clone())
        .collect();
    assert!(
        reasons.iter().any(|reason| reason.contains("switched")),
        "{reasons:?}"
    );
}

#[derive(Clone, Debug)]
enum Step {
    Open,
    CloseNth(usize),
    Switch(LayoutMode),
}

fn steps() -> impl Strategy<Value = Vec<Step>> {
    let mode = prop_oneof![
        Just(LayoutMode::Scrolling),
        Just(LayoutMode::Tiling),
        Just(LayoutMode::Floating)
    ];
    prop::collection::vec(
        prop_oneof![
            3 => Just(Step::Open),
            1 => (0usize..8).prop_map(Step::CloseNth),
            3 => mode.prop_map(Step::Switch),
        ],
        1..14,
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn any_switch_sequence_ends_with_the_invariants_of_its_mode(sequence in steps()) {
        let mut rig = Rig::new(LayoutMode::Scrolling);
        let mut mode = LayoutMode::Scrolling;
        let mut alive: Vec<WindowId> = Vec::new();
        for step in sequence {
            match step {
                Step::Open => alive.push(rig.open()),
                Step::CloseNth(index) if !alive.is_empty() => {
                    let id = alive.remove(index % alive.len());
                    rig.close(id);
                }
                Step::CloseNth(_) => {}
                Step::Switch(next) => {
                    rig.switch(next);
                    mode = next;
                }
            }
            let windows = rig.windows();
            let mut ids: Vec<WindowId> = windows.iter().map(|window| window.id).collect();
            ids.sort();
            let mut expected = alive.clone();
            expected.sort();
            prop_assert_eq!(ids, expected, "no window is lost or invented");
            match mode {
                LayoutMode::Floating => prop_assert!(windows.iter().all(|window| window.state.floating)),
                LayoutMode::Scrolling => prop_assert!(windows.iter().all(|window| !window.state.floating)),
                LayoutMode::Tiling => assert_tiling(&windows),
            }
        }
    }
}
