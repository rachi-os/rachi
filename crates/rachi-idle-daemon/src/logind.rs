//! logind over zbus: the sleep inhibitor, `Suspend`, and the signals `PrepareForSleep` and `Lock`.

use futures_util::StreamExt;
use rachi_idle_core::Event;
use zbus::{Connection, OwnedFd, Proxy, block_on};

use crate::message::{Mailbox, Message, Report};

const DESTINATION: &str = "org.freedesktop.login1";
const MANAGER_PATH: &str = "/org/freedesktop/login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";
const SESSION: &str = "org.freedesktop.login1.Session";
/// logind's own name for the session of the caller, or the user's display session.
const AUTO_SESSION: &str = "/org/freedesktop/login1/session/auto";

fn manager(connection: &Connection) -> zbus::Result<Proxy<'static>> {
    block_on(Proxy::new(connection, DESTINATION, MANAGER_PATH, MANAGER))
}

/// The object path of the session, the one named by `session_id` (`XDG_SESSION_ID`) or the user's display
/// session. A user unit has no session of its own, and logind sends `Lock` from the session's real path,
/// never from `auto`, so `auto` only answers which session it stands for.
pub fn session_path(connection: &Connection, session_id: Option<&str>) -> zbus::Result<String> {
    let identifier = match session_id {
        Some(identifier) => identifier.to_owned(),
        None => {
            let auto = block_on(Proxy::new(connection, DESTINATION, AUTO_SESSION, SESSION))?;
            block_on(auto.get_property::<String>("Id"))?
        }
    };
    let path = block_on(
        manager(connection)?.call::<_, _, zbus::OwnedObjectPath>("GetSession", &(identifier,)),
    )?;
    Ok(path.to_string())
}

/// The delay inhibitor on sleep, and `Suspend`.
pub struct Logind {
    connection: Connection,
    inhibitor: Option<OwnedFd>,
}

impl Logind {
    pub fn new(connection: Connection) -> Self {
        Self {
            connection,
            inhibitor: None,
        }
    }

    /// Takes the delay inhibitor; `false` when logind refused (the daemon goes on without it).
    pub fn take_inhibitor(&mut self) -> bool {
        let taken = manager(&self.connection).and_then(|proxy| {
            block_on(proxy.call::<_, _, OwnedFd>(
                "Inhibit",
                &(
                    "sleep",
                    "rachi-idled",
                    "lock the screen before the machine sleeps",
                    "delay",
                ),
            ))
        });
        match taken {
            Ok(descriptor) => {
                self.inhibitor = Some(descriptor);
                true
            }
            Err(cause) => {
                Report::say(&format!("the sleep inhibitor was refused: {cause}"));
                false
            }
        }
    }

    pub fn release_inhibitor(&mut self) {
        self.inhibitor = None;
    }

    pub fn suspend(&self) {
        let asked = manager(&self.connection)
            .and_then(|proxy| block_on(proxy.call::<_, _, ()>("Suspend", &(false,))));
        if let Err(cause) = asked {
            Report::say(&format!("suspend failed: {cause}"));
        }
    }
}

/// Posts `PrepareForSleep` from logind until the bus goes away.
pub fn watch_sleep(connection: &Connection, mailbox: Mailbox) -> zbus::Result<()> {
    let proxy = manager(connection)?;
    let mut signals = block_on(proxy.receive_signal("PrepareForSleep"))?;
    std::thread::spawn(move || {
        block_on(async {
            while let Some(signal) = signals.next().await {
                if let Ok(starting) = signal.body().deserialize::<bool>() {
                    let _ = mailbox.send(Message::Event(Event::PrepareForSleep(starting)));
                }
            }
        });
    });
    Ok(())
}

/// Posts the `Lock` signal of the session.
pub fn watch_lock(connection: &Connection, session: &str, mailbox: Mailbox) -> zbus::Result<()> {
    let proxy = block_on(Proxy::new(
        connection,
        DESTINATION,
        session.to_owned(),
        SESSION,
    ))?;
    let mut signals = block_on(proxy.receive_signal("Lock"))?;
    std::thread::spawn(move || {
        block_on(async {
            while signals.next().await.is_some() {
                let _ = mailbox.send(Message::Event(Event::LogindLock));
            }
        });
    });
    Ok(())
}
