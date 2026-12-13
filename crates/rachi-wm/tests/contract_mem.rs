//! The contract of the compositor trait on the compositor in memory, with
//! the capabilities it has and with few of them, so that both branches of
//! every capability are run.

use rachi_caps::{Cap, wm};
use rachi_wm::contract::{self, Fixture};
use rachi_wm::{Caps, Compositor, MemCompositor, WindowId};

struct MemFixture {
    mem: MemCompositor,
    claimed_without: Option<Cap>,
}

impl MemFixture {
    fn new(mem: MemCompositor) -> Self {
        Self {
            mem,
            claimed_without: None,
        }
    }

    fn with_caps(caps: &[Cap]) -> Self {
        Self::new(MemCompositor::with_caps(Caps::of(caps)))
    }
}

impl Fixture for MemFixture {
    fn compositor(&self) -> &dyn Compositor {
        &self.mem
    }

    fn spawn_window(&self, app_id: &str, title: &str) -> WindowId {
        self.mem.spawn_window(app_id, title)
    }

    fn close_window(&self, id: WindowId) {
        self.mem.close_window(id);
    }

    fn reload_state(&self) {}

    fn has(&self, cap: Cap) -> bool {
        self.claimed_without != Some(cap) && self.mem.caps().has(cap)
    }
}

fn run_each_case(make: impl Fn() -> MemFixture) {
    for (name, case) in contract::CASES {
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| case(&make())));
        assert!(outcome.is_ok(), "case {name} does not hold");
    }
}

#[test]
fn the_contract_holds_with_the_caps_of_the_memory_compositor() {
    run_each_case(|| MemFixture::new(MemCompositor::new()));
}

#[test]
fn the_contract_holds_with_one_mode_and_nothing_else() {
    run_each_case(|| MemFixture::with_caps(&[wm::LAYOUT_TILING]));
}

#[test]
fn the_contract_holds_with_actions_and_sessions_but_no_tiling() {
    run_each_case(|| {
        MemFixture::with_caps(&[wm::LAYOUT_FLOATING, wm::WINDOW_ACTIONS, wm::SESSION_RESTORE])
    });
}

#[test]
fn the_cases_hold_one_after_another_on_one_compositor_with_windows() {
    let fixture = MemFixture::new(MemCompositor::new());
    let foreign = fixture.mem.spawn_window("not.of.the.contract", "foreign");
    contract::run_all(&fixture);
    let windows = fixture.mem.windows().unwrap();
    assert_eq!(windows.len(), 1, "only the window of the test is left");
    assert_eq!(windows[0].id, foreign);
}

#[test]
fn a_fixture_claims_what_its_compositor_has() {
    let fixture = MemFixture::with_caps(&[wm::LAYOUT_TILING]);
    assert!(fixture.has(wm::LAYOUT_TILING));
    assert!(!fixture.has(wm::LAYOUT_SCROLLING));
    assert!(!fixture.has(wm::WINDOW_ACTIONS));
}

#[test]
#[should_panic(expected = "apply_layout_without_cap_is_code_6_with_cap_applies")]
fn the_contract_notices_a_compositor_that_does_not_claim_what_it_does() {
    let mut fixture = MemFixture::new(MemCompositor::new());
    fixture.claimed_without = Some(wm::LAYOUT_FLOATING);
    contract::run_all(&fixture);
}
