//! The Bluetooth source of the shell (`Rachi.Shell.Sources.BluetoothSource`) against a FAKE bluez on a private
//! `dbus-daemon`: Quickshell offscreen runs `apps/rachi-shell/tests/bluetooth-probe.qml` with that bus as its
//! system bus. The bluez of the machine and its devices are never in reach.
//!
//! The bus is the shared one of `tests/support/isolation.rs`, which can start nothing, and Quickshell has the
//! environment that file gives it.

mod common;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::bus::Bus;
use common::quickshell::{Probe, quickshell_missing, runtime_dir};
use tempfile::TempDir;
use zbus::connection::Builder;
use zbus::fdo::ObjectManager;
use zbus::{Connection, OwnedObjectPath, block_on};

const ADAPTER_PATH: &str = "/org/bluez/hci0";

struct Adapter;

#[zbus::interface(name = "org.bluez.Adapter1")]
impl Adapter {
    #[zbus(property)]
    fn address(&self) -> &str {
        "00:00:00:00:00:01"
    }

    #[zbus(property)]
    fn name(&self) -> &str {
        "fake"
    }

    #[zbus(property)]
    fn alias(&self) -> &str {
        "fake"
    }

    #[zbus(property)]
    fn powered(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn power_state(&self) -> &str {
        "on"
    }

    #[zbus(property)]
    fn discoverable(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn discoverable_timeout(&self) -> u32 {
        0
    }

    #[zbus(property)]
    fn discovering(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn pairable(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn pairable_timeout(&self) -> u32 {
        0
    }
}

/// What a fake device is; the test changes `connected`.
struct State {
    address: String,
    name: String,
    icon: String,
    connected: bool,
}

struct Device {
    state: Arc<Mutex<State>>,
}

#[zbus::interface(name = "org.bluez.Device1")]
impl Device {
    #[zbus(property)]
    fn address(&self) -> String {
        self.state.lock().unwrap().address.clone()
    }

    #[zbus(property)]
    fn name(&self) -> String {
        self.state.lock().unwrap().name.clone()
    }

    #[zbus(property)]
    fn alias(&self) -> String {
        self.state.lock().unwrap().name.clone()
    }

    #[zbus(property)]
    fn icon(&self) -> String {
        self.state.lock().unwrap().icon.clone()
    }

    #[zbus(property)]
    fn connected(&self) -> bool {
        self.state.lock().unwrap().connected
    }

    #[zbus(property)]
    fn paired(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn bonded(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn trusted(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn blocked(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn wake_allowed(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn adapter(&self) -> OwnedObjectPath {
        OwnedObjectPath::try_from(ADAPTER_PATH).unwrap()
    }
}

/// The battery of a device, as bluez gives it beside `Device1`.
struct Battery;

#[zbus::interface(name = "org.bluez.Battery1")]
impl Battery {
    #[zbus(property)]
    fn percentage(&self) -> u8 {
        80
    }
}

fn path_of(address: &str) -> String {
    format!("{ADAPTER_PATH}/dev_{}", address.replace(':', "_"))
}

/// A device appears at the fake bluez, as one that was just found or paired does.
fn add(
    connection: &Connection,
    address: &str,
    name: &str,
    icon: &str,
    connected: bool,
    battery: bool,
) -> Arc<Mutex<State>> {
    let state = Arc::new(Mutex::new(State {
        address: address.to_owned(),
        name: name.to_owned(),
        icon: icon.to_owned(),
        connected,
    }));
    let device = Device {
        state: Arc::clone(&state),
    };
    let path = path_of(address);
    block_on(async {
        let server = connection.object_server();
        server.at(path.as_str(), device).await.unwrap();
        if battery {
            server.at(path.as_str(), Battery).await.unwrap();
        }
    });
    state
}

struct Stage {
    _scratch: TempDir,
    _bus: Bus,
    connection: Connection,
    probe: Probe,
    /// The lines of the probe that came after the one `said` returned.
    later: RefCell<VecDeque<String>>,
}

impl Stage {
    /// A fake bluez with one adapter and the `devices` given as (address, name, icon, connected), and the
    /// probe on it.
    fn start(devices: &[(&str, &str, &str, bool)]) -> Option<(Self, Vec<Arc<Mutex<State>>>)> {
        if quickshell_missing() {
            return None;
        }
        let scratch = TempDir::new().unwrap();
        let runtime = runtime_dir(scratch.path());
        let bus = Bus::start();
        let connection = block_on(
            Builder::address(bus.address.as_str())
                .name("org.bluez")
                .serve_at("/", ObjectManager)
                .serve_at(ADAPTER_PATH, Adapter)
                .build(),
        )
        .unwrap();
        let states = devices
            .iter()
            .map(|(address, name, icon, connected)| {
                add(&connection, address, name, icon, *connected, false)
            })
            .collect();
        // The system bus is the one of the test; everything else stays where the helper points it.
        let extra = [("DBUS_SYSTEM_BUS_ADDRESS", bus.address.clone())];
        let probe = Probe::start("bluetooth-probe.qml", &runtime, &[], &extra);
        let stage = Self {
            _scratch: scratch,
            _bus: bus,
            connection,
            probe,
            later: RefCell::new(VecDeque::new()),
        };
        Some((stage, states))
    }

    /// What the probe says within `window` from now, what `said` had left over first.
    fn rest(&self, window: Duration) -> Vec<String> {
        let mut found: Vec<String> = self.later.borrow_mut().drain(..).collect();
        found.extend(self.probe.drain(window));
        found
    }

    fn connect(&self, state: &Arc<Mutex<State>>, connected: bool) {
        let path = path_of(&state.lock().unwrap().address);
        state.lock().unwrap().connected = connected;
        block_on(async {
            let device = self
                .connection
                .object_server()
                .interface::<_, Device>(path.as_str())
                .await
                .unwrap();
            device
                .get()
                .await
                .connected_changed(device.signal_emitter())
                .await
                .unwrap();
        });
    }

    /// The next line of the probe that starts with `prefix`, within half a minute; the lines before it are
    /// returned too, for the test that says nothing else was said.
    fn said(&self, prefix: &str) -> (String, Vec<String>) {
        let until = Instant::now() + Duration::from_secs(30);
        let mut before = Vec::new();
        let mut later = self.later.borrow_mut();
        while Instant::now() < until {
            later.extend(self.probe.drain(Duration::from_millis(100)));
            while let Some(line) = later.pop_front() {
                if line.starts_with(prefix) {
                    return (line, before);
                }
                before.push(line);
            }
        }
        panic!("no PROBE line `{prefix}` in time; said: {before:?}");
    }
}

#[test]
fn a_device_that_becomes_connected_is_said_and_one_that_was_is_not() {
    let Some((stage, devices)) = Stage::start(&[
        ("AA:00:00:00:00:01", "Old keyboard", "input-keyboard", true),
        ("AA:00:00:00:00:02", "Buds", "audio-headset", false),
    ]) else {
        return;
    };
    // The adapter and its devices arrive one by one; the line that has all of them is waited for.
    let (_, before) = stage.said("bluetooth true|true|1");
    let quiet = stage.rest(Duration::from_millis(700));
    assert!(
        before
            .iter()
            .chain(&quiet)
            .all(|line| !line.starts_with("joined")),
        "a device that was connected when the shell started is no news: {before:?} {quiet:?}"
    );

    stage.connect(&devices[1], true);
    stage.said("bluetooth true|true|2");
    assert_eq!(stage.said("joined").0, "joined Buds|headphones|-1");

    // It goes: counted, and nothing is said of a device that left.
    stage.connect(&devices[1], false);
    let (_, before) = stage.said("bluetooth true|true|1");
    assert!(
        before.iter().all(|line| !line.starts_with("joined")),
        "{before:?}"
    );

    // A device bluez did not know when the shell started, with a battery.
    let mouse = add(
        &stage.connection,
        "AA:00:00:00:00:03",
        "Travel mouse",
        "input-mouse",
        false,
        true,
    );
    std::thread::sleep(Duration::from_millis(500));
    stage.connect(&mouse, true);
    assert_eq!(stage.said("joined").0, "joined Travel mouse|mouse|80");

    // And again the first one: every time it becomes connected.
    stage.connect(&devices[1], true);
    stage.said("bluetooth true|true|3");
    assert_eq!(stage.said("joined").0, "joined Buds|headphones|-1");
}

#[test]
fn the_kind_follows_what_bluez_calls_the_device() {
    let Some((stage, devices)) = Stage::start(&[
        ("AA:00:00:00:00:01", "Board", "input-keyboard", false),
        ("AA:00:00:00:00:02", "Phone", "phone", false),
        ("AA:00:00:00:00:03", "Speaker", "audio-card", false),
    ]) else {
        return;
    };
    stage.said("bluetooth true|true|0");
    std::thread::sleep(Duration::from_millis(500));
    stage.connect(&devices[0], true);
    assert_eq!(stage.said("joined").0, "joined Board|keyboard|-1");
    stage.connect(&devices[1], true);
    assert_eq!(stage.said("joined").0, "joined Phone|generic|-1");
    stage.connect(&devices[2], true);
    assert_eq!(stage.said("joined").0, "joined Speaker|headphones|-1");
}

#[test]
fn without_bluez_the_source_is_not_available() {
    if quickshell_missing() {
        return;
    }
    let scratch = TempDir::new().unwrap();
    let runtime = runtime_dir(scratch.path());
    let bus = Bus::start();
    let extra = [("DBUS_SYSTEM_BUS_ADDRESS", bus.address.clone())];
    let probe = Probe::start("bluetooth-probe.qml", &runtime, &[], &extra);
    assert_eq!(probe.next_matching("bluetooth"), "bluetooth false|false|0");
}
