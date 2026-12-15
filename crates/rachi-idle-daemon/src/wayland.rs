//! `ext-idle-notify-v1` over `wayland-client` with the pure Rust backend. The plain
//! `get_idle_notification` is used: idle inhibitors of clients hold the timers back, as the protocol
//! has it by default.

use std::sync::Mutex;
use std::sync::PoisonError;
use std::thread;

use rachi_idle_core::{Event, Schedule, Stage};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::protocol::wl_seat::{self, WlSeat};
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notification_v1::{
    self, ExtIdleNotificationV1,
};
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notifier_v1::ExtIdleNotifierV1;

use crate::message::{Mailbox, Message};
use crate::system::Arm;

struct State {
    mailbox: Mailbox,
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as wayland_client::Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlSeat, ()> for State {
    fn event(
        _: &mut Self,
        _: &WlSeat,
        _: wl_seat::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ExtIdleNotifierV1, ()> for State {
    fn event(
        _: &mut Self,
        _: &ExtIdleNotifierV1,
        _: <ExtIdleNotifierV1 as wayland_client::Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ExtIdleNotificationV1, Stage> for State {
    fn event(
        state: &mut Self,
        _: &ExtIdleNotificationV1,
        event: ext_idle_notification_v1::Event,
        stage: &Stage,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let event = match event {
            ext_idle_notification_v1::Event::Idled => Event::IdleReached(*stage),
            ext_idle_notification_v1::Event::Resumed => Event::Resumed,
            _ => return,
        };
        let _ = state.mailbox.send(Message::Event(event));
    }
}

/// The notifications that are watched now; `arm` replaces them.
pub struct WaylandIdle {
    connection: Connection,
    queue: QueueHandle<State>,
    notifier: ExtIdleNotifierV1,
    seat: WlSeat,
    watched: Mutex<Vec<ExtIdleNotificationV1>>,
}

/// Connects to the compositor of `WAYLAND_DISPLAY`, binds the notifier and the seat and starts the
/// thread that reads the events. When the connection breaks the thread posts `CompositorGone`.
pub fn connect(mailbox: Mailbox) -> Result<WaylandIdle, String> {
    let connection =
        Connection::connect_to_env().map_err(|cause| format!("the compositor: {cause}"))?;
    let (globals, mut queue) = registry_queue_init::<State>(&connection)
        .map_err(|cause| format!("the compositor's globals: {cause}"))?;
    let handle = queue.handle();
    let notifier = globals
        .bind::<ExtIdleNotifierV1, _, _>(&handle, 1..=1, ())
        .map_err(|_| "the compositor does not offer ext-idle-notify-v1".to_owned())?;
    let seat = globals
        .bind::<WlSeat, _, _>(&handle, 1..=1, ())
        .map_err(|_| "the compositor offers no seat".to_owned())?;
    let mut state = State {
        mailbox: mailbox.clone(),
    };
    thread::spawn(move || {
        while queue.blocking_dispatch(&mut state).is_ok() {}
        let _ = mailbox.send(Message::CompositorGone);
    });
    Ok(WaylandIdle {
        connection,
        queue: handle,
        notifier,
        seat,
        watched: Mutex::new(Vec::new()),
    })
}

impl Arm for WaylandIdle {
    fn arm(&self, schedule: &Schedule) {
        let mut watched = self.watched.lock().unwrap_or_else(PoisonError::into_inner);
        for old in watched.drain(..) {
            old.destroy();
        }
        for (stage, seconds) in &schedule.0 {
            let milliseconds = seconds.saturating_mul(1000);
            watched.push(self.notifier.get_idle_notification(
                milliseconds,
                &self.seat,
                &self.queue,
                *stage,
            ));
        }
        let _ = self.connection.flush();
    }
}
