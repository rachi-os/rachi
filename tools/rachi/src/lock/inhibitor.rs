//! The logind sleep inhibitor of `rachi lock`: delay type, so the machine does not suspend before the
//! lock reports `locked`. Held as the file descriptor logind gives; closing it releases it.

use zbus::{Connection, OwnedFd, Proxy, block_on};

const SERVICE: &str = "org.freedesktop.login1";
const PATH: &str = "/org/freedesktop/login1";
const INTERFACE: &str = "org.freedesktop.login1.Manager";

const WHAT: &str = "sleep";
const WHO: &str = "rachi lock";
const WHY: &str = "Locking the screen before the machine sleeps";
const MODE: &str = "delay";

/// A taken inhibitor. Dropping it (or [`Inhibitor::release`]) lets logind go on.
pub struct Inhibitor {
    descriptor: OwnedFd,
}

impl Inhibitor {
    /// `None` when logind is not reachable or refuses: the lock is worth more than the inhibitor,
    /// so the caller goes on without it and says so.
    pub fn take() -> Option<Self> {
        block_on(Self::ask()).ok()
    }

    async fn ask() -> zbus::Result<Self> {
        let connection = Connection::system().await?;
        let manager = Proxy::new(&connection, SERVICE, PATH, INTERFACE).await?;
        let descriptor: OwnedFd = manager.call("Inhibit", &(WHAT, WHO, WHY, MODE)).await?;
        Ok(Self { descriptor })
    }

    pub fn release(self) {
        drop(self.descriptor);
    }
}
