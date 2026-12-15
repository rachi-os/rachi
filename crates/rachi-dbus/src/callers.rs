//! Who is calling: the process and the user behind a unique bus name, as the bus itself says.
//!
//! A service that must treat some callers differently (plugin services, ADR-0041, ADR-0066) asks
//! the bus `GetConnectionCredentials` for the caller of the message, at the moment of the call.
//! Nothing of it comes from the message.

use std::future::Future;

use rachi_agent::AgentError;
use zbus::Connection;
use zbus::fdo::DBusProxy;
use zbus::names::BusName;

/// The process that opened the connection and the user it ran as then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BusPeer {
    pub pid: u32,
    pub uid: u32,
}

pub trait Callers {
    /// Who holds the unique bus name `caller` (`:1.42`). `Err` when the bus does not know the
    /// name or does not say both the process and the user.
    fn peer_of(&self, caller: &str) -> impl Future<Output = Result<BusPeer, AgentError>> + Send;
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
    async fn peer_of(&self, caller: &str) -> Result<BusPeer, AgentError> {
        let unknown = |cause: String| {
            AgentError::internal(format!("the bus does not know {caller}: {cause}"))
        };
        let name = BusName::try_from(caller).map_err(|cause| unknown(cause.to_string()))?;
        let bus = DBusProxy::new(&self.connection)
            .await
            .map_err(AgentError::internal)?;
        let credentials = bus
            .get_connection_credentials(name)
            .await
            .map_err(|cause| unknown(cause.to_string()))?;
        match (credentials.process_id(), credentials.unix_user_id()) {
            (Some(pid), Some(uid)) => Ok(BusPeer { pid, uid }),
            _ => Err(unknown(
                "no process or no user in its credentials".to_owned(),
            )),
        }
    }
}
