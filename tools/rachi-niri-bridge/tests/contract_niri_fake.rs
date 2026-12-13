//! The contract of `rachi-wm` on wm.niri, over a fake niri socket: the
//! client (`BridgeCompositor`) talks to the bridge loop in this process,
//! which talks to `FakeNiri`. The test lives here because only this crate
//! sees both sides. Never the host's niri.

use std::io::{BufReader, pipe};
use std::thread;

use rachi_niri_bridge::fake::FakeNiri;
use rachi_niri_bridge::{NiriCompositor, server};
use rachi_wm::Compositor;
use rachi_wm::WindowId;
use rachi_wm::bridge::BridgeCompositor;
use rachi_wm::contract::{CASES, Fixture, run_all};

struct NiriFakeFixture {
    fake: FakeNiri,
    client: BridgeCompositor,
}

impl NiriFakeFixture {
    fn start() -> Self {
        let fake = FakeNiri::start().unwrap();
        let (requests_in, requests_out) = pipe().unwrap();
        let (replies_in, replies_out) = pipe().unwrap();
        let niri = NiriCompositor::new(fake.socket());
        thread::spawn(move || {
            let _ = server::serve(BufReader::new(requests_in), replies_out, &niri);
        });
        let client =
            BridgeCompositor::over(Box::new(BufReader::new(replies_in)), Box::new(requests_out));
        Self { fake, client }
    }
}

impl Fixture for NiriFakeFixture {
    fn compositor(&self) -> &dyn Compositor {
        &self.client
    }

    fn spawn_window(&self, app_id: &str, title: &str) -> WindowId {
        WindowId(self.fake.spawn_window(app_id, title))
    }

    fn close_window(&self, id: WindowId) {
        self.fake.close_window(id.0);
    }

    fn reload_state(&self) {}
}

#[test]
fn the_contract_holds_on_wm_niri_over_the_fake_socket() {
    run_all(&NiriFakeFixture::start());
}

#[test]
fn every_case_holds_on_a_fixture_of_its_own() {
    for (name, case) in CASES {
        let fixture = NiriFakeFixture::start();
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| case(&fixture)));
        assert!(outcome.is_ok(), "case {name} failed");
    }
}
