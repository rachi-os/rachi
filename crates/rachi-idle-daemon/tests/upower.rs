//! The power source from a FAKE upower on a private bus.

#[path = "../../../tools/rachi/tests/common/bus.rs"]
mod bus;

use std::sync::mpsc;
use std::time::Duration;

use rachi_idle_core::{Event, PowerSource};
use rachi_idle_daemon::message::Message;
use rachi_idle_daemon::upower;
use zbus::connection::Builder;
use zbus::{Connection, block_on};

const PATH: &str = "/org/freedesktop/UPower";

struct Upower {
    on_battery: bool,
}

#[zbus::interface(name = "org.freedesktop.UPower")]
impl Upower {
    #[zbus(property)]
    fn on_battery(&self) -> bool {
        self.on_battery
    }
}

fn connect(address: &str) -> Connection {
    block_on(Builder::address(address).build()).unwrap()
}

fn fake_upower(address: &str, on_battery: bool) -> Connection {
    let builder = Builder::address(address)
        .name("org.freedesktop.UPower")
        .serve_at(PATH, Upower { on_battery });
    block_on(builder.build()).unwrap()
}

fn next_source(inbox: &mpsc::Receiver<Message>) -> PowerSource {
    match inbox.recv_timeout(Duration::from_secs(5)).unwrap() {
        Message::Event(Event::PowerSourceChanged(source)) => source,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_source_follows_on_battery_of_upower() {
    let bus = bus::Bus::start();
    let upower_side = fake_upower(&bus.address, false);
    let client = connect(&bus.address);
    assert_eq!(upower::read(&client), Some(PowerSource::Ac));
    let (mailbox, inbox) = mpsc::channel();
    upower::watch(client, mailbox);
    assert_eq!(next_source(&inbox), PowerSource::Ac);
    block_on(async {
        let interface = upower_side
            .object_server()
            .interface::<_, Upower>(PATH)
            .await
            .unwrap();
        interface.get_mut().await.on_battery = true;
        interface
            .get()
            .await
            .on_battery_changed(interface.signal_emitter())
            .await
            .unwrap();
    });
    let mut seen = vec![next_source(&inbox)];
    while seen.last() == Some(&PowerSource::Ac) && seen.len() < 4 {
        seen.push(next_source(&inbox));
    }
    assert_eq!(seen.last(), Some(&PowerSource::Battery), "{seen:?}");
}

#[test]
fn no_upower_means_mains() {
    let bus = bus::Bus::start();
    let client = connect(&bus.address);
    assert_eq!(upower::read(&client), None);
}
