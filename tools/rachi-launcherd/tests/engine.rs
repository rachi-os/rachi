//! The engine: one worker per provider, a deadline, and a newer query that drops the older one.

mod common;

use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{Gated, item};
use rachi_launcher_core::{FrecencyStore, Mode, Provider, ProviderError, Query};
use rachi_launcherd::engine::{Engine, QueryEvent, SharedProvider, Sink};

const SOON: Duration = Duration::from_secs(5);
const GRACE: Duration = Duration::from_millis(300);

struct Failing;

impl Provider for Failing {
    fn name(&self) -> &str {
        "failing"
    }

    fn modes(&self) -> &[Mode] {
        &[Mode::Default]
    }

    fn query(&self, _query: &Query) -> Result<Vec<rachi_launcher_core::Item>, ProviderError> {
        Err(ProviderError::Failed("broken".to_owned()))
    }
}

struct Calm;

impl Provider for Calm {
    fn name(&self) -> &str {
        "calm"
    }

    fn modes(&self) -> &[Mode] {
        &[Mode::Default]
    }

    fn query(&self, query: &Query) -> Result<Vec<rachi_launcher_core::Item>, ProviderError> {
        Ok(vec![item(&query.text)])
    }
}

fn engine(providers: Vec<SharedProvider>, deadline: Duration) -> (Engine, tempfile::TempDir) {
    let directory = tempfile::tempdir().unwrap();
    let frecency = FrecencyStore::open(directory.path().join("frecency.json"), 10).unwrap();
    (
        Engine::new(providers, frecency, Arc::new(|| 1_000), deadline),
        directory,
    )
}

fn channel_sink() -> (Sink, mpsc::Receiver<QueryEvent>) {
    let (sender, receiver) = mpsc::channel();
    let sender = Mutex::new(sender);
    let sink: Sink = Arc::new(move |event| {
        let _ = sender.lock().unwrap().send(event);
    });
    (sink, receiver)
}

fn gated() -> (SharedProvider, Sender<()>) {
    let (release, receiver) = mpsc::channel();
    (
        Arc::new(Gated {
            release: Mutex::new(receiver),
        }),
        release,
    )
}

#[test]
fn query_cancel_on_newer_query() {
    let (slow, release) = gated();
    let (engine, _directory) = engine(vec![slow], Duration::from_secs(30));
    let (sink, events) = channel_sink();
    engine.start("old", "slow", Arc::clone(&sink));
    engine.start("new", "quick", sink);
    assert_eq!(
        events.recv_timeout(SOON).unwrap(),
        QueryEvent::Results {
            query_id: "new".to_owned(),
            provider: "gated".to_owned(),
            items: vec![item("quick")],
        }
    );
    assert_eq!(
        events.recv_timeout(SOON).unwrap(),
        QueryEvent::Done {
            query_id: "new".to_owned()
        }
    );
    drop(release);
    assert!(
        events.recv_timeout(GRACE).is_err(),
        "the old query sent late"
    );
}

#[test]
fn a_slow_provider_is_unavailable_and_does_not_hold_the_others() {
    let (slow, release) = gated();
    let (engine, _directory) = engine(
        vec![slow, Arc::new(Failing), Arc::new(Calm)],
        Duration::from_millis(100),
    );
    let (sink, events) = channel_sink();
    engine.start("one", "slow", sink);
    let mut seen = Vec::new();
    loop {
        let event = events.recv_timeout(SOON).unwrap();
        let done = matches!(event, QueryEvent::Done { .. });
        seen.push(event);
        if done {
            break;
        }
    }
    assert_eq!(seen.len(), 4);
    assert!(
        seen.iter().any(
            |event| matches!(event, QueryEvent::Results { provider, .. } if provider == "calm")
        )
    );
    assert!(seen.iter().any(|event| matches!(event, QueryEvent::Failed { provider, reason, .. } if provider == "failing" && reason == "broken")));
    assert!(seen.iter().any(
        |event| matches!(event, QueryEvent::Unavailable { provider, .. } if provider == "gated")
    ));
    drop(release);
    assert!(
        events.recv_timeout(GRACE).is_err(),
        "the late answer was sent"
    );
}

#[test]
fn a_mode_without_providers_is_done_at_once() {
    let (engine, _directory) = engine(vec![Arc::new(Calm)], Duration::from_secs(1));
    let (sink, events) = channel_sink();
    engine.start("calc", "=1+1", sink);
    assert_eq!(
        events.recv_timeout(SOON).unwrap(),
        QueryEvent::Done {
            query_id: "calc".to_owned()
        }
    );
}
