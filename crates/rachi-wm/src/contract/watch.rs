//! What the cases share: a subscription that is read with a time limit, the
//! window of a case that is closed at its end, and the refusal of code 6.

use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use rachi_agent::{AgentError, ExitCode};

use super::Fixture;
use crate::compositor::Result;
use crate::model::{Window, WindowId, WmEvent, Workspace};

const WAIT: Duration = Duration::from_secs(5);

/// The windows a subscriber starts from, and the events after it.
///
/// The stream is opened before the state is read, so nothing that happens in
/// between is lost; a compositor that replays its state on subscription
/// shows a window in both, which the cases allow. A subscriber that must not
/// miss a change reads this way (ADR-0033, rule 5): state first, then the
/// events that follow it.
pub(super) struct Watch {
    pub windows: Vec<Window>,
    events: Receiver<Result<WmEvent>>,
}

impl Watch {
    pub(super) fn open(fixture: &dyn Fixture, case: &str) -> Self {
        let compositor = fixture.compositor();
        let stream = compositor
            .events()
            .unwrap_or_else(|error| panic!("{case}: events are subscribed: {error:?}"));
        let (sender, events) = mpsc::channel();
        std::thread::spawn(move || {
            for event in stream {
                if sender.send(event).is_err() {
                    break;
                }
            }
        });
        fixture.reload_state();
        Self {
            windows: compositor
                .windows()
                .unwrap_or_else(|error| panic!("{case}: windows are read: {error:?}")),
            events,
        }
    }

    /// The first event after the last one taken for which `wanted` holds;
    /// the events before it are not of this case and are passed over.
    pub(super) fn wait_for(&self, case: &str, wanted: impl Fn(&WmEvent) -> bool) -> WmEvent {
        loop {
            match self.events.recv_timeout(WAIT) {
                Ok(Ok(event)) if wanted(&event) => return event,
                Ok(Ok(_)) => {}
                Ok(Err(error)) => panic!("{case}: the stream failed: {error:?}"),
                Err(_) => panic!("{case}: the event did not come in {WAIT:?}"),
            }
        }
    }
}

pub(super) fn windows_now(fixture: &dyn Fixture, case: &str) -> Vec<Window> {
    fixture.reload_state();
    fixture
        .compositor()
        .windows()
        .unwrap_or_else(|error| panic!("{case}: windows are read: {error:?}"))
}

pub(super) fn window_now(fixture: &dyn Fixture, id: WindowId, case: &str) -> Option<Window> {
    windows_now(fixture, case)
        .into_iter()
        .find(|window| window.id == id)
}

pub(super) fn workspaces_now(fixture: &dyn Fixture, case: &str) -> Vec<Workspace> {
    fixture.reload_state();
    fixture
        .compositor()
        .workspaces()
        .unwrap_or_else(|error| panic!("{case}: workspaces are read: {error:?}"))
}

pub(super) fn assert_code_6<Answer: std::fmt::Debug>(answer: Result<Answer>, case: &str) {
    let error: AgentError = match answer {
        Err(error) => error,
        Ok(value) => panic!("{case}: code 6 was expected, got {value:?}"),
    };
    assert_eq!(error.id(), "module.unsupported", "{case}: {error:?}");
    assert_eq!(error.code(), ExitCode::Unsupported, "{case}");
}
