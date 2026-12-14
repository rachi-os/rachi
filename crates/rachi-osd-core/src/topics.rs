//! The `osd.*` topics: names and schemas.

use rachi_agent::output_schema;
use serde_json::{Map, Value};

use crate::event::{OsdEvent, OsdState};

/// The name of the service, as in its socket `osd.sock`.
pub const SERVICE: &str = "osd";
/// The event topic: its state is [`OsdState`], its events are [`OsdEvent`]. The service answers no
/// request.
pub const EVENT: &str = "osd.event";

pub const ALL: [&str; 1] = [EVENT];

/// The JSON Schemas of the topic: the state and the events.
pub fn schemas() -> Value {
    let mut schemas = Map::new();
    schemas.insert(format!("{EVENT}.state"), output_schema::<OsdState>());
    schemas.insert(EVENT.to_owned(), output_schema::<OsdEvent>());
    Value::Object(schemas)
}
