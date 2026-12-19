//! A notification server on a private bus for `rachi notify send`: it records what `Notify` was
//! called with and says the capabilities the test gave it. A replacement keeps the id, as `rachi-notifyd` does.

use std::collections::HashMap;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::{Value, json};
use zbus::connection::Builder;
use zbus::{OwnedVariant, Variant, block_on};

use super::bus::{Bus, isolate};

/// One `Notify` call, the hints as JSON: a byte, an integer or a boolean is a number or a boolean.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub app: String,
    pub replaces_id: u32,
    pub icon: String,
    pub summary: String,
    pub body: String,
    pub actions: Vec<String>,
    pub hints: Value,
    pub expire_timeout: i32,
}

type Calls = Arc<Mutex<Vec<Call>>>;

struct Server {
    capabilities: Vec<String>,
    calls: Calls,
    next: AtomicU32,
}

fn hint_json(variant: &Variant<'_>) -> Value {
    match variant {
        Variant::Bool(flag) => json!(flag),
        Variant::U8(number) => json!({"byte": number}),
        Variant::I32(number) => json!({"int32": number}),
        Variant::I64(number) => json!({"int64": number}),
        Variant::Str(text) => json!(text.as_str()),
        other => json!(format!("{other:?}")),
    }
}

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Server {
    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        app: String,
        replaces_id: u32,
        icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, OwnedVariant>,
        expire_timeout: i32,
    ) -> u32 {
        let hints = hints
            .iter()
            .map(|(name, value)| (name.clone(), hint_json(value)))
            .collect();
        self.calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Call {
                app,
                replaces_id,
                icon,
                summary,
                body,
                actions,
                hints: Value::Object(hints),
                expire_timeout,
            });
        if replaces_id == 0 {
            self.next.fetch_add(1, Ordering::Relaxed)
        } else {
            replaces_id
        }
    }

    fn get_capabilities(&self) -> Vec<String> {
        self.capabilities.clone()
    }
}

/// The private bus, with a server on it or without one, and a home for the child.
pub struct World {
    bus: Bus,
    home: tempfile::TempDir,
    calls: Calls,
    _server: Option<zbus::Connection>,
}

impl World {
    pub fn with_capabilities(capabilities: &[&str]) -> Self {
        let mut world = Self::without_server();
        let server = Server {
            capabilities: capabilities.iter().map(|name| (*name).to_owned()).collect(),
            calls: Arc::clone(&world.calls),
            next: AtomicU32::new(1),
        };
        world._server = Some(
            block_on(
                Builder::address(world.bus.address.as_str())
                    .name("org.freedesktop.Notifications")
                    .serve_at("/org/freedesktop/Notifications", server)
                    .build(),
            )
            .unwrap(),
        );
        world
    }

    pub fn without_server() -> Self {
        Self {
            bus: Bus::start(),
            home: tempfile::tempdir().unwrap(),
            calls: Calls::default(),
            _server: None,
        }
    }

    pub fn calls(&self) -> Vec<Call> {
        self.calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn home(&self) -> &Path {
        self.home.path()
    }

    pub fn rachi(&self, arguments: &[&str]) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rachi"));
        isolate(&mut command, self.home.path())
            .args(["notify", "send"])
            .args(arguments)
            .arg("--json")
            .env("DBUS_SESSION_BUS_ADDRESS", &self.bus.address)
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }
}
