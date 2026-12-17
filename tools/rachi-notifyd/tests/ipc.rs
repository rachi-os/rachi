//! The ipc face (05.1, ADR-0033 rule 5): a shell is an ipc client that may be away; the daemon on a
//! private bus keeps every notification meanwhile.

use std::collections::HashMap;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rachi_ipc::client::Client;
use rachi_ipc::server::{Options, Server, Stopper};
use rachi_notify_core::NotificationStore;
use rachi_notifyd::clock::FakeClock;
use rachi_notifyd::ipc::NotifyService;
use rachi_notifyd::ipc::topics::{
    CLEAR, DISMISS, EVENT, INVOKE_ACTION, NotifyState, SET_DND, STATE,
};
use rachi_notifyd::{BUS_NAME, Daemon, OBJECT_PATH};
use rachi_paths::UserPaths;
use serde_json::{Value, json};
use zbus::connection::Builder;
use zbus::{Connection, Proxy, Variant, block_on};

#[path = "../../../tests/support/isolation.rs"]
mod bus;
use bus::Bus;

const PATIENCE: Option<Duration> = Some(Duration::from_secs(5));
const NO_ACTIONS: &[&str] = &[];

struct World {
    socket: std::path::PathBuf,
    client: Connection,
    daemon: Arc<Daemon>,
    stopper: Stopper,
    serving: Option<JoinHandle<()>>,
    _bus: Bus,
    _home: tempfile::TempDir,
}

impl World {
    fn new() -> Self {
        let bus = Bus::start();
        let home = tempfile::tempdir().unwrap();
        let root = home.path().to_owned();
        let paths =
            UserPaths::from_lookup(|name| (name == "HOME").then(|| root.clone().into_os_string()))
                .unwrap();
        let store = NotificationStore::open(paths.notify_history_file(), 50).unwrap();
        let daemon = Arc::new(
            block_on(Daemon::serve(
                Builder::address(bus.address.as_str()),
                store,
                Arc::new(FakeClock::default()),
            ))
            .unwrap(),
        );
        let socket = home.path().join("notify.sock");
        let service = NotifyService::new(Arc::clone(&daemon));
        let server = Server::bind(&socket, Arc::new(service.clone()), Options::default()).unwrap();
        service.publish_through(&server.publisher());
        let client = block_on(Builder::address(bus.address.as_str()).build()).unwrap();
        Self {
            socket,
            client,
            daemon,
            stopper: server.stopper(),
            serving: Some(thread::spawn(move || server.run())),
            _bus: bus,
            _home: home,
        }
    }

    fn shell(&self) -> Client {
        Client::connect(&self.socket).unwrap()
    }

    fn post(&self, summary: &str, actions: &[&str]) -> u32 {
        block_on(async {
            Proxy::new(&self.client, BUS_NAME, OBJECT_PATH, BUS_NAME)
                .await
                .unwrap()
                .call(
                    "Notify",
                    &(
                        "app",
                        0_u32,
                        "",
                        summary,
                        "body",
                        actions,
                        HashMap::<&str, Variant<'_>>::new(),
                        0_i32,
                    ),
                )
                .await
                .unwrap()
        })
    }
}

impl Drop for World {
    fn drop(&mut self) {
        self.stopper.stop();
        if let Some(serving) = self.serving.take() {
            let _ = serving.join();
        }
    }
}

fn state_of(subscribed: &rachi_ipc::types::Subscribed) -> NotifyState {
    serde_json::from_value(subscribed.state[EVENT].clone()).unwrap()
}

fn summaries(state: &NotifyState) -> Vec<&str> {
    state
        .active
        .iter()
        .map(|entry| entry.summary.as_str())
        .collect()
}

#[test]
fn subscribe_gives_state_then_events() {
    let world = World::new();
    let first = world.post("before", NO_ACTIONS);
    let mut shell = world.shell();
    let subscribed = shell.subscribe(&[EVENT]).unwrap();
    assert_eq!(summaries(&state_of(&subscribed)), ["before"]);

    let second = world.post("after", NO_ACTIONS);
    let posted = shell.next_event(PATIENCE).unwrap().unwrap();
    assert_eq!(posted.topic, EVENT);
    assert_eq!(posted.data["type"], "posted");
    assert_eq!(posted.data["notification"]["id"], second);
    assert_eq!(posted.data["toast"], true);

    shell.request(DISMISS, json!({"id": first})).unwrap();
    let closed = shell.next_event(PATIENCE).unwrap().unwrap();
    assert_eq!(
        closed.data,
        json!({"type": "closed", "id": first, "reason": "dismissed", "code": 2})
    );

    shell.request(SET_DND, json!({"on": true})).unwrap();
    let dnd = shell.next_event(PATIENCE).unwrap().unwrap();
    assert_eq!(dnd.data, json!({"type": "dnd_changed", "on": true}));
}

#[test]
fn shell_restart_loses_no_notification() {
    let world = World::new();
    let mut shell = world.shell();
    let subscribed = shell.subscribe(&[EVENT]).unwrap();
    assert!(state_of(&subscribed).active.is_empty());
    drop(shell);

    let first = world.post("while away 1", NO_ACTIONS);
    world.post("while away 2", NO_ACTIONS);
    world.post("while away 3", NO_ACTIONS);
    block_on(world.daemon.dismiss(first)).unwrap();

    let mut shell = world.shell();
    let state = state_of(&shell.subscribe(&[EVENT]).unwrap());
    assert_eq!(summaries(&state), ["while away 2", "while away 3"]);
    assert_eq!(state.history_count, 3);
    assert_eq!(state.recent.len(), 1);
    assert_eq!(state.recent[0].notification.summary, "while away 1");
    assert_eq!(state.recent[0].code, 2);
}

#[test]
fn state_is_also_a_read() {
    let world = World::new();
    world.post("one", NO_ACTIONS);
    let mut shell = world.shell();
    let state: NotifyState =
        serde_json::from_value(shell.request(STATE, json!({})).unwrap()).unwrap();
    assert_eq!(summaries(&state), ["one"]);
    assert!(!state.dnd);
}

#[test]
fn dismiss_and_invoke_action_say_whether_they_matched() {
    let world = World::new();
    let id = world.post("with button", &["open", "Open"]);
    let mut shell = world.shell();
    let wrong = shell
        .request(INVOKE_ACTION, json!({"id": id, "key": "nope"}))
        .unwrap();
    assert_eq!(wrong, json!({"invoked": false}));
    let right = shell
        .request(INVOKE_ACTION, json!({"id": id, "key": "open"}))
        .unwrap();
    assert_eq!(right, json!({"invoked": true}));
    let again = shell.request(DISMISS, json!({"id": id})).unwrap();
    assert_eq!(again, json!({"dismissed": false}));
}

#[test]
fn clear_forgets_closed_entries_and_says_how_many() {
    let world = World::new();
    let gone = world.post("gone", NO_ACTIONS);
    world.post("stays", NO_ACTIONS);
    let mut shell = world.shell();
    shell.request(DISMISS, json!({"id": gone})).unwrap();
    let subscribed = shell.subscribe(&[EVENT]).unwrap();
    assert_eq!(state_of(&subscribed).history_count, 2);
    let cleared = shell.request(CLEAR, json!({})).unwrap();
    assert_eq!(cleared, json!({"removed": 1}));
    let event = shell.next_event(PATIENCE).unwrap().unwrap();
    assert_eq!(event.data, json!({"type": "cleared", "removed": 1}));
}

#[test]
fn set_dnd_holds_new_notifications_without_a_toast() {
    let world = World::new();
    let mut shell = world.shell();
    shell.subscribe(&[EVENT]).unwrap();
    let answer = shell.request(SET_DND, json!({"on": true})).unwrap();
    assert_eq!(answer, json!({"dnd": true, "changed": true}));
    let _ = shell.next_event(PATIENCE).unwrap();
    world.post("quiet", NO_ACTIONS);
    let posted: Value = shell.next_event(PATIENCE).unwrap().unwrap().data;
    assert_eq!(posted["toast"], false);
    assert_eq!(posted["notification"]["held"], true);
    let again = shell.request(SET_DND, json!({"on": true})).unwrap();
    assert_eq!(again, json!({"dnd": true, "changed": false}));
}

#[test]
fn the_schemas_of_the_topics() {
    insta::assert_json_snapshot!(
        "notify_topic_schemas",
        rachi_notifyd::ipc::topics::schemas()
    );
}
