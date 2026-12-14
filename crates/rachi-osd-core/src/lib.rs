//! The `osd.*` topic of the shell without a daemon: what an on-screen display is told (volume,
//! brightness, keyboard layout) and the publisher that keeps the rate down (05.1, 01.6).
//!
//! No daemon owns the topic yet and no real source of volume or brightness exists (M9, owner 5):
//! whoever publishes owns the socket `osd.sock`. [`OsdService`] is what that owner serves.

mod event;
mod limiter;
mod publisher;
mod service;
pub mod topics;

pub use event::{Kind, OsdEvent, OsdState, Percent};
pub use limiter::{Limiter, Limits};
pub use publisher::{Clock, OsdPublisher, Sink, SystemClock};
pub use service::{IpcSink, OsdService};
