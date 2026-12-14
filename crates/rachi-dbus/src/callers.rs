//! Who is calling: the process behind a unique bus name, as the bus itself says.
//!
//! A service that must treat some callers differently (plugin services, ADR-0041) asks the bus
//! `GetConnectionUnixProcessID` for the caller of the message, at the moment of the call.

use std::future::Future;

use rachi_agent::AgentError;
use zbus::{Connection, Proxy};

const SERVICE: &str = "org.freedesktop.DBus";
const PATH: &str = "/org/freedesktop/DBus";
const INTERFACE: &str = "org.freedesktop.DBus";

pub trait Callers {
    /// The process id of the unique bus name `caller` (`:1.42`). `Err` when the bus does not know it.
    fn pid_of(&self, caller: &str) -> impl Future<Output = Result<u32, AgentError>> + Send;
}

/// The bus the service is connected to.
#[derive(Clone)]
pub struct BusCallers {
    connection: Connection,
}

impl BusCallers {
    pub fn new(connection: Connection) -> Self {
        Self { connection }
    }
}

impl Callers for BusCallers {
    async fn pid_of(&self, caller: &str) -> Result<u32, AgentError> {
        let bus = Proxy::new(&self.connection, SERVICE, PATH, INTERFACE)
            .await
            .map_err(AgentError::internal)?;
        bus.call("GetConnectionUnixProcessID", &(caller,))
            .await
            .map_err(|cause| {
                AgentError::internal(format!("the bus does not know {caller}: {cause}"))
            })
    }
}
