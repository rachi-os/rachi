//! The ipc face (05.1, ADR-0033 rule 5): a shell is an ipc client that may be away; the daemon on a
//! private bus keeps every notification meanwhile.

use std::collections::HashMap;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rachi_ipc::client::Client;
use rachi_ipc::server::{Options, Server, Stopper};
use rachi_notify_core::CloseReason;
use rachi_notify_core::NotificationStore;
use rachi_notifyd::clock::FakeClock;
use rachi_notifyd::ipc::NotifyService;
use rachi_notifyd::ipc::topics::{
    CLEAR, DISMISS, EVENT, FORGET, INVOKE_ACTION, NotifyState, NotifyView, SEEN, SET_DND, STATE,
    VIEW,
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
        self.post_from("app", summary, 1, actions)
    }

    /// From `app`, with the urgency byte (0 low, 1 normal, 2 critical); it never expires by itself.
    fn post_from(&self, app: &str, summary: &str, urgency: u8, actions: &[&str]) -> u32 {
        let mut hints = HashMap::<&str, Variant<'_>>::new();
        hints.insert("urgency", Variant::U8(urgency));
        block_on(async {
            Proxy::new(&self.client, BUS_NAME, OBJECT_PATH, BUS_NAME)
                .await
                .unwrap()
                .call(
                    "Notify",
                    &(app, 0_u32, "", summary, "body", actions, hints, 0_i32),
                )
                .await
                .unwrap()
        })
    }

    fn step_progress(&self, replaces_id: u32, value: i32) -> u32 {
        let mut hints = HashMap::<&str, Variant<'_>>::new();
        hints.insert("value", Variant::I32(value));
        block_on(async {
            Proxy::new(&self.client, BUS_NAME, OBJECT_PATH, BUS_NAME)
                .await
                .unwrap()
                .call(
                    "Notify",
                    &(
                        "copy",
                        replaces_id,
                        "",
                        "Copying",
                        "",
                        NO_ACTIONS,
                        hints,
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

fn view_of(value: Value) -> NotifyView {
    serde_json::from_value(value).unwrap()
}

fn ids(items: &[rachi_notifyd::ipc::topics::ItemView]) -> Vec<u32> {
    items.iter().map(|item| item.id).collect()
}

/// The view the shell draws (T63): worked out by the daemon, published whole after every change.
#[test]
fn the_view_is_the_history_grouped_with_the_toasts_and_what_is_unread() {
    let world = World::new();
    let mut shell = world.shell();
    let subscribed = shell.subscribe(&[VIEW]).unwrap();
    assert_eq!(view_of(subscribed.state[VIEW].clone()).count, 0);

    let chat = world.post_from("Chat", "Anna", 1, &["reply", "Reply"]);
    let quiet = world.post_from("Downloads", "Report.pdf", 0, NO_ACTIONS);
    let power = world.post_from("Power", "7 % left", 2, NO_ACTIONS);
    let again = world.post_from("Chat", "Anna again", 1, NO_ACTIONS);
    let gone = world.post_from("Chat", "Withdrawn", 1, NO_ACTIONS);
    shell.request(DISMISS, json!({"id": gone})).unwrap();
    world
        .daemon
        .with_store(|store| store.close(chat, CloseReason::Expired, 1).unwrap());
    let view = view_of(shell.request(VIEW, json!({})).unwrap());
    assert_eq!(
        ids(&view.items),
        [again, power, quiet, chat],
        "dismissed is gone, expired stays"
    );
    assert!(!view.items[3].active);
    assert_eq!(view.items[3].actions[0].key, "reply");
    let groups: Vec<(&str, Vec<u32>)> = view
        .groups
        .iter()
        .map(|group| (group.app.as_str(), ids(&group.items)))
        .collect();
    assert_eq!(
        groups,
        [
            ("Chat", vec![again, chat]),
            ("Power", vec![power]),
            ("Downloads", vec![quiet])
        ]
    );
    assert_eq!(ids(&view.toasts), [power, again], "low does not pop");
    assert!(view.pinned, "a critical one holds the stack");
    assert_eq!((view.count, view.unread, view.urgent), (4, 4, true));

    let seen = shell.request(SEEN, json!({})).unwrap();
    assert_eq!(seen, json!({"seen": again}));
    let read = view_of(shell.request(VIEW, json!({})).unwrap());
    assert_eq!((read.unread, read.urgent), (0, false));

    assert_eq!(
        shell.request(FORGET, json!({"id": power})).unwrap(),
        json!({"forgotten": false}),
        "an active one is not forgotten"
    );
    assert_eq!(
        shell.request(FORGET, json!({"id": chat})).unwrap(),
        json!({"forgotten": true})
    );
    let cleared = shell.request(CLEAR, json!({"active": true})).unwrap();
    assert_eq!(cleared, json!({"removed": 4}));
    let mut last = None;
    while let Ok(Some(event)) = shell.next_event(Some(Duration::from_millis(500))) {
        assert_eq!(event.topic, VIEW);
        last = Some(view_of(event.data));
    }
    let last = last.expect("a view after the changes");
    assert_eq!((last.count, last.toasts.len(), last.pinned), (0, 0, false));
}

#[test]
fn steps_of_a_progress_give_few_views_and_the_last_is_the_newest() {
    let world = World::new();
    let mut shell = world.shell();
    shell.subscribe(&[VIEW]).unwrap();
    let started = std::time::Instant::now();
    let id = world.step_progress(0, 0);
    for value in 1..=60 {
        world.step_progress(id, value);
    }
    let elapsed = started.elapsed();
    let mut views = Vec::new();
    while let Ok(Some(event)) = shell.next_event(Some(Duration::from_millis(600))) {
        views.push(view_of(event.data));
    }
    let allowed = elapsed.as_millis() / 100 + 2;
    assert!(
        (views.len() as u128) <= allowed,
        "{} views in {elapsed:?}",
        views.len()
    );
    let last = views.last().expect("a view");
    assert_eq!(last.items[0].progress, Some(60));
}

#[test]
fn under_do_not_disturb_only_critical_pops() {
    let world = World::new();
    let mut shell = world.shell();
    shell.request(SET_DND, json!({"on": true})).unwrap();
    world.post_from("Chat", "held", 1, NO_ACTIONS);
    let critical = world.post_from("Power", "through", 2, NO_ACTIONS);
    let view = view_of(shell.request(VIEW, json!({})).unwrap());
    assert!(view.dnd);
    assert_eq!(ids(&view.toasts), [critical]);
    assert_eq!(view.count, 2, "the held one is in the history");
}

#[test]
fn the_schemas_of_the_topics() {
    insta::assert_json_snapshot!(
        "notify_topic_schemas",
        rachi_notifyd::ipc::topics::schemas()
    );
}
