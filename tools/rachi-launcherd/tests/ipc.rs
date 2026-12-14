//! `launcher.*` over a real socket in a temporary directory, with the providers that need no host.

mod common;

use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use common::Gated;
use rachi_ipc::client::{Client, ClientError};
use rachi_ipc::server::{Options, Server, Stopper};
use rachi_launcher_core::{FrecencyStore, Mode, Provider, ProviderError, Query};
use rachi_launcherd::engine::{Engine, SharedProvider};
use rachi_launcherd::ipc::LauncherService;
use rachi_launcherd::ipc::topics::{EVENT, QUERY, RUN};
use rachi_launcherd::providers::calc::CalculatorProvider;
use serde_json::{Value, json};

const SOON: Option<Duration> = Some(Duration::from_secs(5));
const GRACE: Option<Duration> = Some(Duration::from_millis(300));

struct Running {
    directory: tempfile::TempDir,
    stopper: Stopper,
    serving: Option<JoinHandle<()>>,
}

impl Running {
    fn start(providers: Vec<SharedProvider>) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let frecency = FrecencyStore::open(directory.path().join("frecency.json"), 10).unwrap();
        let engine = Engine::new(
            providers,
            frecency,
            Arc::new(|| 5_000),
            Duration::from_secs(30),
        );
        let service = LauncherService::new(Arc::new(engine));
        let server = Server::bind(
            &directory.path().join("launcher.sock"),
            Arc::new(service.clone()),
            Options::default(),
        )
        .unwrap();
        service.publish_through(&server.publisher());
        Self {
            stopper: server.stopper(),
            serving: Some(thread::spawn(move || server.run())),
            directory,
        }
    }

    fn client(&self) -> Client {
        Client::connect(&self.directory.path().join("launcher.sock")).unwrap()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stopper.stop();
        if let Some(serving) = self.serving.take() {
            let _ = serving.join();
        }
    }
}

fn next(client: &mut Client) -> Value {
    client.next_event(SOON).unwrap().expect("an event").data
}

#[test]
fn query_cancel_on_newer_query() {
    let (release, receiver) = mpsc::channel();
    let gated: SharedProvider = Arc::new(Gated {
        release: Mutex::new(receiver),
    });
    let running = Running::start(vec![gated]);
    let mut shell = running.client();
    let state = shell.subscribe(&[EVENT]).unwrap();
    assert_eq!(state.state[EVENT], json!({"providers": ["gated"]}));
    let accepted = shell
        .request(QUERY, json!({"query_id": "q1", "text": "slow"}))
        .unwrap();
    assert_eq!(accepted, json!({"query_id": "q1"}));
    shell
        .request(QUERY, json!({"query_id": "q2", "text": "quick"}))
        .unwrap();
    let results = next(&mut shell);
    assert_eq!(results["type"], "results");
    assert_eq!(results["query_id"], "q2");
    assert_eq!(results["provider"], "gated");
    assert_eq!(results["items"][0]["title"], "quick");
    assert_eq!(results["items"][0]["kind"], "other");
    assert_eq!(next(&mut shell), json!({"type": "done", "query_id": "q2"}));
    drop(release);
    assert!(
        shell.next_event(GRACE).unwrap().is_none(),
        "late results of q1 were sent"
    );
}

#[test]
fn calculator_streams_over_the_socket_and_bad_requests_are_refused() {
    let running = Running::start(vec![Arc::new(CalculatorProvider)]);
    let mut shell = running.client();
    shell.subscribe(&[EVENT]).unwrap();
    shell
        .request(QUERY, json!({"query_id": "sum", "text": "= 2 × (3 + 4)"}))
        .unwrap();
    let results = next(&mut shell);
    assert_eq!(results["items"][0]["title"], "14");
    assert_eq!(results["items"][0]["kind"], "calculation");
    assert_eq!(next(&mut shell)["type"], "done");
    for bad in [
        json!({"query_id": "", "text": "x"}),
        json!({"query_id": "x"}),
        json!({"query_id": "x", "text": "y".repeat(513)}),
    ] {
        let refused = shell.request(QUERY, bad).unwrap_err();
        assert!(matches!(refused, ClientError::Refused(_)), "{refused}");
    }
}

#[test]
fn run_records_frecency_in_the_file() {
    struct Idle;
    impl Provider for Idle {
        fn name(&self) -> &str {
            "idle"
        }
        fn modes(&self) -> &[Mode] {
            &[]
        }
        fn query(&self, _query: &Query) -> Result<Vec<rachi_launcher_core::Item>, ProviderError> {
            Ok(Vec::new())
        }
    }
    let running = Running::start(vec![Arc::new(Idle)]);
    let mut shell = running.client();
    let ran = shell
        .request(RUN, json!({"action_id": "fox.desktop"}))
        .unwrap();
    assert_eq!(ran, json!({"recorded": true}));
    assert!(shell.request(RUN, json!({"action_id": ""})).is_err());
    let store = FrecencyStore::open(running.directory.path().join("frecency.json"), 10).unwrap();
    assert!(store.score("fox.desktop", 5_000) > 0.9);
}

#[test]
fn the_schemas_of_the_topics() {
    insta::assert_json_snapshot!(
        "launcher_topic_schemas",
        rachi_launcherd::ipc::topics::schemas()
    );
}
