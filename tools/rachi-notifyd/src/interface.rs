//! `org.freedesktop.Notifications`: the bus face of the store.

use std::collections::HashMap;
use std::sync::Arc;

use rachi_notify_core::{CloseReason, Closed, StoreError};
use zbus::OwnedVariant;
use zbus::fdo;
use zbus::object_server::SignalEmitter;

use crate::shared::Shared;
use crate::wire::NotifyArgs;

/// What `GetCapabilities` says, exactly what is done: buttons and a plain-text body.
pub const CAPABILITIES: [&str; 2] = ["actions", "body"];

/// The version of the specification this follows.
pub const SPEC_VERSION: &str = "1.2";

pub struct Notifications {
    shared: Arc<Shared>,
}

impl Notifications {
    pub fn new(shared: Arc<Shared>) -> Self {
        Self { shared }
    }
}

pub fn failed(error: StoreError) -> fdo::Error {
    fdo::Error::Failed(error.to_string())
}

/// `NotificationClosed` for each of `closed`; nobody has to listen, so a failed send is no error.
pub async fn announce_closed(emitter: &SignalEmitter<'_>, closed: &[Closed]) {
    for item in closed {
        let _ = Notifications::notification_closed(emitter, item.id, item.reason.code()).await;
    }
}

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Notifications {
    #[allow(clippy::too_many_arguments)]
    async fn notify(
        &self,
        app_name: String,
        replaces_id: u32,
        app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, OwnedVariant>,
        expire_timeout: i32,
    ) -> fdo::Result<u32> {
        let args = NotifyArgs {
            app: app_name,
            replaces_id,
            icon: app_icon,
            summary,
            body,
            actions,
            hints,
            expire_timeout,
        };
        self.shared.notify(args.into_incoming()).map_err(failed)
    }

    /// An id that is not active (never was, or already closed) is not an error: nothing happens and
    /// no signal is sent, as in the common servers.
    async fn close_notification(
        &self,
        id: u32,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        let closed = self
            .shared
            .close(id, CloseReason::ClosedByCall)
            .map_err(failed)?;
        announce_closed(&emitter, closed.as_slice()).await;
        Ok(())
    }

    async fn get_capabilities(&self) -> Vec<String> {
        CAPABILITIES.iter().map(|name| (*name).to_owned()).collect()
    }

    /// Name, vendor, version, specification version.
    async fn get_server_information(&self) -> (String, String, String, String) {
        (
            "rachi-notifyd".to_owned(),
            "RachiOS".to_owned(),
            env!("CARGO_PKG_VERSION").to_owned(),
            SPEC_VERSION.to_owned(),
        )
    }

    #[zbus(signal)]
    pub async fn notification_closed(
        emitter: &SignalEmitter<'_>,
        id: u32,
        reason: u32,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    pub async fn action_invoked(
        emitter: &SignalEmitter<'_>,
        id: u32,
        action_key: &str,
    ) -> zbus::Result<()>;
}
