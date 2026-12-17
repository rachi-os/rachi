//! The Notifications interface (05.1) through a client on a bus of its own: a real `dbus-daemon`
//! the test starts, so the session bus of the person running the tests is never touched.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::Duration;

use futures_util::{FutureExt, StreamExt};
use rachi_notify_core::{CloseReason, Entry, Expire, Hint, NotificationStore, Urgency};
use rachi_notifyd::clock::{Clock, FakeClock, SystemClock};
use rachi_notifyd::{BUS_NAME, CAPABILITIES, Daemon, OBJECT_PATH};
use rachi_paths::UserPaths;
use zbus::Variant;
use zbus::connection::Builder;
use zbus::proxy::SignalStream;
use zbus::{Connection, Proxy, block_on};

#[path = "../../../tests/support/isolation.rs"]
mod bus;
use bus::Bus;

const ACTION_NONE: &[&str] = &[];

struct Fixture {
    daemon: Daemon,
    clock: Arc<FakeClock>,
    client: Connection,
    _bus: Bus,
    _home: tempfile::TempDir,
}

fn store_in(home: &tempfile::TempDir) -> NotificationStore {
    let root = home.path().to_owned();
    let paths =
        UserPaths::from_lookup(|name| (name == "HOME").then(|| root.clone().into_os_string()))
            .unwrap();
    NotificationStore::open(paths.notify_history_file(), 50).unwrap()
}

fn fixture_with(clock: Arc<dyn Clock>, fake: Arc<FakeClock>) -> Fixture {
    let bus = Bus::start();
    let home = tempfile::tempdir().unwrap();
    let daemon = block_on(Daemon::serve(
        Builder::address(bus.address.as_str()),
        store_in(&home),
        clock,
    ))
    .unwrap();
    let client = block_on(Builder::address(bus.address.as_str()).build()).unwrap();
    Fixture {
        daemon,
        clock: fake,
        client,
        _bus: bus,
        _home: home,
    }
}

fn fixture() -> Fixture {
    let clock = Arc::new(FakeClock::default());
    fixture_with(clock.clone(), clock)
}

impl Fixture {
    async fn proxy(&self) -> Proxy<'_> {
        Proxy::new(&self.client, BUS_NAME, OBJECT_PATH, BUS_NAME)
            .await
            .unwrap()
    }

    async fn notify(
        &self,
        replaces_id: u32,
        actions: &[&str],
        hints: HashMap<&str, Variant<'_>>,
        expire_timeout: i32,
    ) -> u32 {
        self.proxy()
            .await
            .call(
                "Notify",
                &(
                    "app",
                    replaces_id,
                    "",
                    "summary",
                    "body",
                    actions,
                    hints,
                    expire_timeout,
                ),
            )
            .await
            .unwrap()
    }

    async fn plain(&self, expire_timeout: i32) -> u32 {
        self.notify(0, ACTION_NONE, HashMap::new(), expire_timeout)
            .await
    }

    async fn closed_signals(&self) -> SignalStream<'static> {
        self.proxy()
            .await
            .receive_signal("NotificationClosed")
            .await
            .unwrap()
    }

    fn entries(&self) -> Vec<Entry> {
        self.daemon.with_store(|store| store.history().to_vec())
    }
}

async fn closed(stream: &mut SignalStream<'static>) -> (u32, u32) {
    stream.next().await.unwrap().body().deserialize().unwrap()
}

fn nothing_pending(stream: &mut SignalStream<'static>) -> bool {
    stream.next().now_or_never().is_none()
}

#[test]
fn capabilities_are_what_is_implemented() {
    let fixture = fixture();
    block_on(async {
        let proxy = fixture.proxy().await;
        let mut capabilities: Vec<String> = proxy.call("GetCapabilities", &()).await.unwrap();
        capabilities.sort();
        assert_eq!(capabilities, ["actions", "body"]);
        assert_eq!(CAPABILITIES, ["actions", "body"]);
        let (name, vendor, version, spec): (String, String, String, String) =
            proxy.call("GetServerInformation", &()).await.unwrap();
        assert_eq!(
            (name.as_str(), vendor.as_str()),
            ("rachi-notifyd", "RachiOS")
        );
        assert_eq!(version, env!("CARGO_PKG_VERSION"));
        assert_eq!(spec, "1.2");
    });
}

#[test]
fn notify_maps_urgency_hint() {
    let fixture = fixture();
    block_on(async {
        for (hint, expected) in [
            (Some(0_u8), Urgency::Low),
            (Some(1), Urgency::Normal),
            (Some(2), Urgency::Critical),
            (Some(9), Urgency::Normal),
            (None, Urgency::Normal),
        ] {
            let mut hints = HashMap::new();
            if let Some(level) = hint {
                hints.insert("urgency", Variant::U8(level));
            }
            fixture.notify(0, ACTION_NONE, hints, -1).await;
            let last = fixture.entries().pop().unwrap();
            assert_eq!(last.notification.urgency, expected, "hint {hint:?}");
            assert!(!last.notification.hints.contains_key("urgency"));
        }
    });
}

#[test]
fn notify_maps_actions_hints_and_text() {
    let fixture = fixture();
    block_on(async {
        let mut hints = HashMap::new();
        hints.insert("category", Variant::from("email"));
        hints.insert("resident", Variant::Bool(true));
        hints.insert("x", Variant::I32(7));
        let id = fixture
            .notify(0, &["open", "Open", "mute", "Mute", "orphan"], hints, -1)
            .await;
        assert_ne!(id, 0);
        let notification = fixture.entries().pop().unwrap().notification;
        assert_eq!(notification.id, id);
        assert_eq!(
            (notification.app.as_str(), notification.summary.as_str()),
            ("app", "summary")
        );
        assert_eq!(notification.body, "body");
        let pairs: Vec<(&str, &str)> = notification
            .actions
            .iter()
            .map(|action| (action.key.as_str(), action.label.as_str()))
            .collect();
        assert_eq!(pairs, [("open", "Open"), ("mute", "Mute")]);
        assert_eq!(notification.hints["category"], Hint::Text("email".into()));
        assert_eq!(notification.hints["resident"], Hint::Bool(true));
        assert_eq!(notification.hints["x"], Hint::Int(7));
    });
}

#[test]
fn replaces_id_replaces_in_place_and_zero_makes_a_new_one() {
    let fixture = fixture();
    block_on(async {
        let first = fixture.plain(-1).await;
        let second = fixture.plain(-1).await;
        assert_ne!(first, second);
        let again = fixture.notify(first, ACTION_NONE, HashMap::new(), -1).await;
        assert_eq!(again, first);
        let fresh = fixture.notify(0, ACTION_NONE, HashMap::new(), -1).await;
        assert!(fresh != first && fresh != second);
        assert_eq!(fixture.entries().len(), 3);
        let unknown = fixture.notify(999, ACTION_NONE, HashMap::new(), -1).await;
        assert_ne!(
            unknown, 999,
            "an id nobody holds is not reused for the sender's wish"
        );
    });
}

#[test]
fn expire_timeout_closes_with_reason_1_when_the_clock_gets_there() {
    let fixture = fixture();
    block_on(async {
        let mut signals = fixture.closed_signals().await;
        let timed = fixture.plain(2_000).await;
        let default = fixture.plain(-1).await;
        let never = fixture.plain(0).await;
        fixture.clock.advance(1_999);
        fixture.daemon.tick().await.unwrap();
        fixture
            .proxy()
            .await
            .call::<_, _, Vec<String>>("GetCapabilities", &())
            .await
            .unwrap();
        assert!(nothing_pending(&mut signals));
        fixture.clock.advance(1);
        fixture.daemon.tick().await.unwrap();
        assert_eq!(closed(&mut signals).await, (timed, 1));
        fixture.clock.advance(3_000);
        fixture.daemon.tick().await.unwrap();
        assert_eq!(closed(&mut signals).await, (default, 1));
        fixture.clock.advance(1_000_000);
        fixture.daemon.tick().await.unwrap();
        fixture
            .proxy()
            .await
            .call::<_, _, Vec<String>>("GetCapabilities", &())
            .await
            .unwrap();
        assert!(nothing_pending(&mut signals));
        let alive = fixture.daemon.with_store(|store| {
            store
                .active()
                .map(|entry| entry.notification.id)
                .collect::<Vec<_>>()
        });
        assert_eq!(alive, [never]);
    });
}

#[test]
fn close_reason_codes() {
    let codes = [
        (CloseReason::Expired, 1),
        (CloseReason::Dismissed, 2),
        (CloseReason::ClosedByCall, 3),
        (CloseReason::Undefined, 4),
    ];
    for (reason, code) in codes {
        assert_eq!(reason.code(), code);
    }
    let fixture = fixture();
    block_on(async {
        let mut signals = fixture.closed_signals().await;
        let expiring = fixture.plain(10).await;
        let dismissed = fixture.plain(0).await;
        let by_call = fixture.plain(0).await;
        fixture.clock.advance(10);
        fixture.daemon.tick().await.unwrap();
        assert_eq!(closed(&mut signals).await, (expiring, 1));
        assert!(fixture.daemon.dismiss(dismissed).await.unwrap());
        assert_eq!(closed(&mut signals).await, (dismissed, 2));
        fixture
            .proxy()
            .await
            .call::<_, _, ()>("CloseNotification", &(by_call,))
            .await
            .unwrap();
        assert_eq!(closed(&mut signals).await, (by_call, 3));
    });
}

#[test]
fn closing_what_is_not_active_is_quiet() {
    let fixture = fixture();
    block_on(async {
        let mut signals = fixture.closed_signals().await;
        let proxy = fixture.proxy().await;
        proxy
            .call::<_, _, ()>("CloseNotification", &(4242_u32,))
            .await
            .unwrap();
        let id = fixture.plain(0).await;
        proxy
            .call::<_, _, ()>("CloseNotification", &(id,))
            .await
            .unwrap();
        assert_eq!(closed(&mut signals).await, (id, 3));
        proxy
            .call::<_, _, ()>("CloseNotification", &(id,))
            .await
            .unwrap();
        assert!(nothing_pending(&mut signals));
        assert!(!fixture.daemon.dismiss(id).await.unwrap());
    });
}

#[test]
fn action_invoked_then_closed_unless_resident() {
    let fixture = fixture();
    block_on(async {
        let proxy = fixture.proxy().await;
        let mut invoked = proxy.receive_signal("ActionInvoked").await.unwrap();
        let mut signals = fixture.closed_signals().await;
        let plain = fixture
            .notify(0, &["open", "Open"], HashMap::new(), 0)
            .await;
        assert!(
            !fixture
                .daemon
                .invoke_action(plain, "missing")
                .await
                .unwrap()
        );
        assert!(fixture.daemon.invoke_action(plain, "open").await.unwrap());
        let (id, key): (u32, String) = invoked.next().await.unwrap().body().deserialize().unwrap();
        assert_eq!((id, key.as_str()), (plain, "open"));
        assert_eq!(closed(&mut signals).await, (plain, 2));
        assert!(!fixture.daemon.invoke_action(plain, "open").await.unwrap());

        let mut hints = HashMap::new();
        hints.insert("resident", Variant::Bool(true));
        let resident = fixture.notify(0, &["open", "Open"], hints, 0).await;
        assert!(
            fixture
                .daemon
                .invoke_action(resident, "open")
                .await
                .unwrap()
        );
        invoked.next().await.unwrap();
        proxy
            .call::<_, _, Vec<String>>("GetCapabilities", &())
            .await
            .unwrap();
        assert!(nothing_pending(&mut signals));
    });
}

#[test]
fn the_timer_closes_by_the_system_clock() {
    let fixture = {
        let mut fixture = fixture_with(Arc::new(SystemClock), Arc::default());
        fixture.daemon.start_timer();
        fixture
    };
    let (sender, receiver) = mpsc::channel();
    let id = block_on(async {
        let mut signals = fixture.closed_signals().await;
        let id = fixture.plain(150).await;
        std::thread::spawn(move || sender.send(block_on(closed(&mut signals))).unwrap());
        id
    });
    let reply = receiver
        .recv_timeout(Duration::from_secs(10))
        .expect("the timer fired");
    assert_eq!(reply, (id, 1));
}

#[test]
fn never_expiring_notification_is_stored_with_its_timeout() {
    let fixture = fixture();
    block_on(async {
        let id = fixture.plain(0).await;
        let stored = fixture.entries();
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].notification.id, id);
        assert_eq!(stored[0].notification.expire, Expire::Never);
    });
}
