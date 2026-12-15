//! The power source from upower: `OnBattery` of `org.freedesktop.UPower` and its change signal.
//! No upower on the bus means mains; that is logged once.

use std::thread;
use std::time::Duration;

use futures_util::StreamExt;
use rachi_idle_core::{Event, PowerSource};
use zbus::{Connection, Proxy, block_on};

use crate::message::{Mailbox, Message, Report};

const DESTINATION: &str = "org.freedesktop.UPower";
const PATH: &str = "/org/freedesktop/UPower";
const INTERFACE: &str = "org.freedesktop.UPower";
const PROPERTY: &str = "OnBattery";
const RETRY: Duration = Duration::from_secs(30);

fn source(on_battery: bool) -> PowerSource {
    if on_battery {
        PowerSource::Battery
    } else {
        PowerSource::Ac
    }
}

fn proxy(connection: &Connection) -> zbus::Result<Proxy<'static>> {
    block_on(Proxy::new(connection, DESTINATION, PATH, INTERFACE))
}

/// What upower says now; `None` when it is not on the bus.
pub fn read(connection: &Connection) -> Option<PowerSource> {
    let value = proxy(connection)
        .and_then(|proxy| block_on(proxy.get_property::<bool>(PROPERTY)))
        .ok()?;
    Some(source(value))
}

/// Posts every change of the power source. When upower is missing the source is mains; the thread
/// looks again every half minute and says so only once.
pub fn watch(connection: Connection, mailbox: Mailbox) {
    thread::spawn(move || {
        let mut said = false;
        loop {
            match follow(&connection, &mailbox) {
                Followed::MailboxClosed => return,
                Followed::Ended => {}
                Followed::Missing => {
                    if !std::mem::replace(&mut said, true) {
                        Report::say(
                            "upower is not on the system bus: treating the machine as on mains",
                        );
                    }
                }
            }
            thread::sleep(RETRY);
        }
    });
}

enum Followed {
    Missing,
    Ended,
    MailboxClosed,
}

fn follow(connection: &Connection, mailbox: &Mailbox) -> Followed {
    let Ok(upower) = proxy(connection) else {
        return Followed::Missing;
    };
    let mut changes = block_on(upower.receive_property_changed::<bool>(PROPERTY));
    let Ok(now) = block_on(upower.get_property::<bool>(PROPERTY)) else {
        return Followed::Missing;
    };
    let post = |value: bool| {
        mailbox
            .send(Message::Event(Event::PowerSourceChanged(source(value))))
            .is_ok()
    };
    if !post(now) {
        return Followed::MailboxClosed;
    }
    block_on(async {
        while let Some(change) = changes.next().await {
            if let Ok(value) = change.get().await
                && !post(value)
            {
                return Followed::MailboxClosed;
            }
        }
        Followed::Ended
    })
}
